use anyplay_app::app::view_model;
use anyplay_app::live::{Capture, Memory, Selection, Watch, choose, mode_text, resolve};
use anyplay_app::session::{LiveState, PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_capture::url::Platform;
use anyplay_capture::{AudioInput, Camera, Devices, ListError, Mode, Permission};
use anyplay_player::live::{LiveError, LiveRequest, Permissions, Wanted};
use anyplay_player::{EndReason, Event, LogLevel, LogLine};
use anyplay_ui::model::{FaultKind, Session as UiSession};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

fn mode(w: u32, h: u32, fps: f64) -> Mode {
    Mode {
        width: w,
        height: h,
        fps,
    }
}

fn camera(name: &str) -> Camera {
    Camera {
        name: name.into(),
        unique_id: format!("id-{name}"),
        modes: vec![
            mode(1920, 1080, 30.0),
            mode(1280, 720, 60.0),
            mode(640, 480, 29.97),
        ],
    }
}

fn input(name: &str) -> AudioInput {
    AudioInput {
        name: name.into(),
        unique_id: format!("id-{name}"),
    }
}

fn devices(cameras: &[&str], inputs: &[&str]) -> Devices {
    Devices {
        cameras: cameras.iter().map(|n| camera(n)).collect(),
        audio_inputs: inputs.iter().map(|n| input(n)).collect(),
        camera_permission: Permission::Granted,
        audio_permission: Permission::Granted,
    }
}

/// The lists change between calls, as they do when a camera is plugged in.
struct FakeCapture(Mutex<Devices>);

impl Capture for FakeCapture {
    fn devices(&self) -> Result<Devices, ListError> {
        Ok(self.0.lock().unwrap().clone())
    }
}

type Log = Rc<RefCell<Vec<String>>>;
type Events = Rc<RefCell<Vec<PlayerEvent>>>;

struct Fake {
    log: Log,
    id: usize,
    events: Events,
}

impl Player for Fake {
    fn load(&mut self, path: &Path) -> Result<(), String> {
        self.log
            .borrow_mut()
            .push(format!("load#{} {}", self.id, path.display()));
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.log.borrow_mut().push(format!("release#{}", self.id));
        None
    }
}

struct Rig {
    session: Session,
    capture: Arc<FakeCapture>,
    log: Log,
    events: Events,
    requests: Rc<RefCell<Vec<LiveRequest>>>,
}

fn rig(d: Devices) -> Rig {
    let log: Log = Rc::default();
    let events: Events = Rc::default();
    let requests: Rc<RefCell<Vec<LiveRequest>>> = Rc::default();
    let capture = Arc::new(FakeCapture(Mutex::new(d)));
    let (l, e, r) = (log.clone(), events.clone(), requests.clone());
    let mut n = 0;
    let session = Session::new(Box::new(|| Err("no files here".into()))).with_live(
        capture.clone(),
        Box::new(move |request, _perms| {
            n += 1;
            r.borrow_mut().push(request.clone());
            l.borrow_mut().push(format!("create#{n}"));
            Ok(Box::new(Fake {
                log: l.clone(),
                id: n,
                events: e.clone(),
            }) as Box<dyn Player>)
        }),
    );
    Rig {
        session,
        capture,
        log,
        events,
        requests,
    }
}

fn expected(d: &Devices, s: Selection) -> LiveRequest {
    let camera = &d.cameras[s.camera];
    LiveRequest::new(
        Platform::current(),
        Some((camera, s.camera)),
        s.audio.map(|i| (&d.audio_inputs[i], i)),
        camera.modes.get(s.mode),
        None,
    )
    .unwrap()
}

fn open_and_show(r: &mut Rig) {
    r.session.open_camera();
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    assert_eq!(*r.session.state(), State::Live(LiveState::Ready));
}

#[test]
fn open_camera_uses_last_or_first() {
    let d = devices(&["Alpha", "Beta", "Gamma"], &["Mic"]);
    let mut r = rig(d.clone());

    // Nothing remembered: the first camera.
    r.session.open_camera();
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    assert_eq!(
        r.requests.borrow()[0],
        expected(
            &d,
            Selection {
                camera: 0,
                mode: 0,
                audio: None
            }
        )
    );
    assert_eq!(r.session.live_selectors().0.selected, Some(0));

    // The remembered camera wins, with its remembered mode and NO AUDIO.
    let beta = d.cameras[1].clone();
    r.session
        .memory_mut()
        .remember_choice(&beta, Some(beta.modes[1]), Some(&d.audio_inputs[0]));
    r.session.open_camera();
    assert_eq!(
        r.requests.borrow()[1],
        expected(
            &d,
            Selection {
                camera: 1,
                mode: 1,
                audio: Some(0)
            }
        )
    );
    let (video, modes, audio) = r.session.live_selectors();
    assert_eq!(video.selected, Some(1));
    assert_eq!(modes.selected, Some(1));
    assert_eq!(modes.options[1], "1280x720 60 fps");
    assert_eq!(audio.selected, Some(0));
    // The first session was released before the second opened.
    let urls: Vec<_> = r.requests.borrow().iter().map(|q| q.url.clone()).collect();
    let want = vec![
        "create#1".to_owned(),
        format!("load#1 {}", urls[0]),
        "release#1".to_owned(),
        "create#2".to_owned(),
        format!("load#2 {}", urls[1]),
    ];
    assert_eq!(*r.log.borrow(), want);

    // The remembered camera is gone: the first one opens.
    *r.capture.0.lock().unwrap() = devices(&["Alpha", "Gamma"], &["Mic"]);
    r.session.open_camera();
    assert_eq!(r.session.live_selectors().0.selected, Some(0));
    assert_eq!(r.requests.borrow().len(), 3);
}

#[test]
fn remembered_pairing_and_mode_are_per_camera() {
    let d = devices(&["Alpha", "Beta"], &["Alpha", "Beta", "Mic"]);
    let mut m = Memory::default();
    // By name when nothing is remembered.
    assert_eq!(
        choose(&d, &m),
        Some(Selection {
            camera: 0,
            mode: 0,
            audio: Some(0)
        })
    );
    // NO AUDIO is a choice: the pairing by name does not come back against it.
    m.remember_choice(&d.cameras[0], None, None);
    assert_eq!(choose(&d, &m).unwrap().audio, None);
    // A remembered input that is gone falls back to the pairing by name.
    let gone = AudioInput {
        name: "Unplugged".into(),
        unique_id: "x".into(),
    };
    m.remember_choice(&d.cameras[1], Some(mode(1280, 720, 60.0)), Some(&gone));
    assert_eq!(
        choose(&d, &m),
        Some(Selection {
            camera: 1,
            mode: 1,
            audio: Some(1)
        })
    );
    // A remembered mode that the camera no longer lists gives the first mode.
    m.remember_choice(&d.cameras[1], Some(mode(3840, 2160, 30.0)), None);
    assert_eq!(choose(&d, &m).unwrap().mode, 0);
}

#[test]
fn open_camera_no_devices() {
    let mut r = rig(devices(&[], &["Mic"]));
    r.session.open_camera();
    assert_eq!(*r.session.state(), State::Live(LiveState::NoCamera));
    assert!(r.log.borrow().is_empty(), "no player was made");
    assert!(r.session.player_ref().is_none());
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.session, UiSession::Live);
    assert!(vm.video_in.options.is_empty());
    assert_eq!(vm.video_in.selected, None);
    assert!(vm.faults.is_empty());
    // A list that cannot be read looks the same.
    struct Broken;
    impl Capture for Broken {
        fn devices(&self) -> Result<Devices, ListError> {
            Err(ListError::TimedOut)
        }
    }
    let mut s = Session::new(Box::new(|| Err("x".into())))
        .with_live(Arc::new(Broken), Box::new(|_, _| Err("never".into())));
    s.open_camera();
    assert_eq!(*s.state(), State::Live(LiveState::NoCamera));
    // Then a camera appears and OPEN CAMERA works.
    r.capture.0.lock().unwrap().cameras.push(camera("New"));
    r.session.open_camera();
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
}

#[test]
fn selector_change_reopens() {
    let d = devices(&["Alpha", "Beta"], &["Mic", "Line"]);
    let mut r = rig(d.clone());
    open_and_show(&mut r);

    // A new audio input: the session closes through the release steps and opens the new URL.
    r.session.open_camera_with(0, 0, Some(1));
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    assert_eq!(
        r.log
            .borrow()
            .iter()
            .filter(|l| l.starts_with("release"))
            .count(),
        1
    );
    let last = r.requests.borrow().last().unwrap().clone();
    assert_eq!(
        last,
        expected(
            &d,
            Selection {
                camera: 0,
                mode: 0,
                audio: Some(1)
            }
        )
    );
    assert_ne!(r.requests.borrow()[0].url, last.url);
    assert!(last.wanted.audio);
    // The choice is remembered.
    assert_eq!(choose(&d, r.session.memory()).unwrap().audio, Some(1));

    // A new mode keeps the camera and the input.
    r.session.open_camera_with(0, 2, Some(1));
    let last = r.requests.borrow().last().unwrap().clone();
    assert!(
        last.lavf_options
            .contains(&("video_size".into(), "640x480".into()))
    );
    assert!(
        last.lavf_options
            .contains(&("framerate".into(), "30000/1001".into()))
    );

    // NO AUDIO.
    r.session.open_camera_with(0, 2, None);
    assert!(!r.requests.borrow().last().unwrap().wanted.audio);
    assert_eq!(r.session.live_selectors().2.selected, None);

    // A new camera takes its own mode: the bar sent the indexes of the old one.
    r.session.open_camera_with(1, 2, Some(1));
    let last = r.requests.borrow().last().unwrap().clone();
    assert_eq!(
        last,
        expected(
            &d,
            Selection {
                camera: 1,
                mode: 0,
                audio: None
            }
        )
    );
    assert_eq!(r.session.live_selectors().0.selected, Some(1));

    // Indexes outside the lists change nothing.
    let n = r.requests.borrow().len();
    r.session.open_camera_with(9, 0, None);
    assert_eq!(r.requests.borrow().len(), n);
    r.session.open_camera_with(1, 99, Some(99));
    let last = r.requests.borrow().last().unwrap().clone();
    assert_eq!(
        last,
        expected(
            &d,
            Selection {
                camera: 1,
                mode: 2,
                audio: None
            }
        )
    );
}

#[test]
fn resolve_checks_the_indexes() {
    let d = devices(&["Alpha"], &["Mic"]);
    let m = Memory::default();
    assert_eq!(resolve(&d, &m, Some(0), 1, 0, None), None);
    assert_eq!(
        resolve(&d, &m, Some(0), 0, 7, Some(7)),
        Some(Selection {
            camera: 0,
            mode: 2,
            audio: None
        })
    );
}

#[test]
fn device_loss_gives_failed() {
    let mut r = rig(devices(&["Alpha"], &[]));
    open_and_show(&mut r);
    r.events
        .borrow_mut()
        .push(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    assert!(r.session.poll());
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::CameraDisconnected))
    );
    // The release steps ran, and no player is left.
    assert_eq!(*r.log.borrow().last().unwrap(), "release#1");
    assert!(r.session.player_ref().is_none());
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.session, UiSession::Live);
    assert!(
        vm.faults
            .iter()
            .any(|f| f.kind == FaultKind::CameraDisconnected)
    );
    assert_eq!(
        vm.picture.error.as_ref().unwrap().0.kind,
        FaultKind::CameraDisconnected
    );
    // The bar still shows the device, so the operator can open it again.
    assert_eq!(vm.video_in.selected, Some(0));
    // No reconnect: a late event does nothing, and OPEN CAMERA opens again.
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    assert!(matches!(
        r.session.state(),
        State::Live(LiveState::Failed(_))
    ));
    r.session.open_camera();
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    let vm = view_model(&mut r.session, false);
    assert!(vm.picture.error.is_none());
    assert!(vm.faults.is_empty());
}

#[test]
fn failure_while_opening_runs_the_release_steps() {
    let mut r = rig(devices(&["Alpha"], &[]));
    r.session.open_camera();
    r.events
        .borrow_mut()
        .push(PlayerEvent::LiveFailed(LiveError::Other(
            "could not open".into(),
        )));
    r.session.poll();
    assert!(matches!(
        r.session.state(),
        State::Live(LiveState::Failed(LiveError::Other(_)))
    ));
    assert_eq!(*r.log.borrow().last().unwrap(), "release#1");
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.picture.error.as_ref().unwrap().1, "could not open");
}

#[test]
fn permission_denied_gives_failed() {
    let mut d = devices(&["Alpha"], &["Mic"]);
    d.camera_permission = Permission::Denied;
    let mut r = rig(d.clone());
    r.session.open_camera();
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::NoCameraPermission))
    );
    assert!(r.log.borrow().is_empty(), "no player was made");
    let vm = view_model(&mut r.session, false);
    assert_eq!(
        vm.picture.error.as_ref().unwrap().0.kind,
        FaultKind::NoCameraPermission
    );
    assert!(
        vm.faults
            .iter()
            .any(|f| f.kind == FaultKind::NoCameraPermission)
    );

    // A denied microphone fails only a session that wants audio.
    d.camera_permission = Permission::Granted;
    d.audio_permission = Permission::Denied;
    *r.capture.0.lock().unwrap() = d;
    // The bar's lists come from the last read, which a selector opening makes.
    r.session.refresh_devices();
    r.session.open_camera_with(0, 0, Some(0));
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::NoAudioInputPermission))
    );
    assert!(r.log.borrow().is_empty());
    r.session.refresh_devices();
    r.session.open_camera_with(0, 0, None);
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
}

#[test]
fn live_has_no_jobs() {
    let mut r = rig(devices(&["Alpha"], &["Mic"]));
    open_and_show(&mut r);
    r.session.measure_file();
    assert_eq!(r.session.measure_job_count(), 0);
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.job, anyplay_ui::model::Job::Idle);
    // Transport commands do nothing either.
    r.session.command(anyplay_app::transport::Cmd::Play, 0.0);
    assert!(!r.session.transport().playing);
}

#[test]
fn live_view_has_the_device_rows_and_no_file() {
    let mut r = rig(devices(&["Alpha"], &["Alpha"]));
    open_and_show(&mut r);
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.top_bar.name, "Alpha");
    assert!(vm.top_bar.path.is_empty());
    assert_eq!(vm.top_bar.summary.as_deref(), Some("1920x1080 30 fps"));
    let rows: Vec<_> = vm.tabs.file.rows.iter().map(|r| r.name).collect();
    assert_eq!(rows, ["VIDEO IN", "MODE", "AUDIO IN"]);
    assert_eq!(vm.audio_in.selected, Some(0));
}

#[test]
fn opening_a_file_ends_the_camera() {
    let mut r = rig(devices(&["Alpha"], &[]));
    open_and_show(&mut r);
    r.session.open(Path::new("/definitely/missing.mov"));
    assert!(matches!(r.session.state(), State::Failed { .. }));
    assert_eq!(*r.log.borrow().last().unwrap(), "release#1");
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.session, UiSession::File);
    // Close frees the camera too.
    open_and_show(&mut r);
    r.session.close();
    assert_eq!(*r.session.state(), State::Empty);
    assert_eq!(*r.log.borrow().last().unwrap(), "release#2");
}

#[test]
fn mode_text_keeps_the_exact_rate() {
    assert_eq!(mode_text(&mode(1920, 1080, 30.0)), "1920x1080 30 fps");
    assert_eq!(mode_text(&mode(1920, 1080, 29.97)), "1920x1080 29.97 fps");
    assert_eq!(mode_text(&mode(1920, 1080, 59.94)), "1920x1080 59.94 fps");
    assert_eq!(mode_text(&mode(1280, 720, 29.9999)), "1280x720 30 fps");
}

fn log(text: &str) -> Vec<LogLine> {
    vec![LogLine {
        level: LogLevel::Error,
        prefix: "ffmpeg/demuxer".into(),
        text: text.into(),
    }]
}

const GRANTED: Permissions = Permissions {
    camera: Permission::Granted,
    audio: Permission::Granted,
};
const CAM: Wanted = Wanted {
    video: true,
    audio: false,
};

fn watch(perms: Permissions) -> (Watch, Instant) {
    let t0 = Instant::now();
    (Watch::new(CAM, perms, t0, Duration::from_secs(3)), t0)
}

#[test]
fn watch_reads_a_failed_open_after_the_log_lines() {
    let (mut w, t0) = watch(GRANTED);
    let none = || Vec::new();
    let failed = Event::LoadFailed {
        code: -1,
        reason: "Failed to open av://avfoundation:5".into(),
    };
    assert_eq!(w.event(&failed, t0, &none), None);
    // The log lines come later, so the answer waits.
    assert_eq!(w.poll(t0 + Duration::from_millis(50), &none), None);
    assert!(w.pending());
    let lines = || log("Selected video device not found");
    assert_eq!(
        w.poll(t0 + Duration::from_millis(200), &lines),
        Some(LiveError::CameraDisconnected)
    );
    assert!(!w.pending());
    // Said once.
    assert_eq!(w.poll(t0 + Duration::from_secs(9), &none), None);
}

#[test]
fn watch_reads_a_permission_failure() {
    let (mut w, t0) = watch(Permissions {
        camera: Permission::NotDetermined,
        audio: Permission::Granted,
    });
    let lines = || log("Failed to create AV capture input device: Cannot Open");
    let failed = Event::LoadFailed {
        code: -1,
        reason: "Failed to open".into(),
    };
    w.event(&failed, t0, &lines);
    assert_eq!(
        w.poll(t0 + Duration::from_millis(200), &lines),
        Some(LiveError::NoCameraPermission)
    );
}

#[test]
fn watch_times_out_while_the_permission_is_undecided() {
    let (mut w, t0) = watch(Permissions {
        camera: Permission::NotDetermined,
        audio: Permission::Granted,
    });
    let none = || Vec::new();
    assert_eq!(w.poll(t0 + Duration::from_secs(2), &none), None);
    assert_eq!(
        w.poll(t0 + Duration::from_secs(3), &none),
        Some(LiveError::NoCameraPermission)
    );
    // With the permission granted a timeout is an ordinary failure.
    let (mut w, t0) = watch(GRANTED);
    assert!(matches!(
        w.poll(t0 + Duration::from_secs(3), &none),
        Some(LiveError::Other(_))
    ));
}

#[test]
fn watch_reads_a_lost_device_once_open() {
    let none = || Vec::new();
    let (mut w, t0) = watch(GRANTED);
    assert_eq!(w.event(&Event::FileLoaded, t0, &none), None);
    // An open camera has no deadline.
    assert_eq!(w.poll(t0 + Duration::from_secs(60), &none), None);
    assert!(!w.pending());
    assert_eq!(
        w.event(&Event::EndFile(EndReason::Eof), t0, &none),
        Some(LiveError::CameraDisconnected)
    );
    assert_eq!(w.event(&Event::EndFile(EndReason::Eof), t0, &none), None);

    // Whatever the text says, a stream that was running and failed is a lost device.
    let (mut w, t0) = watch(GRANTED);
    w.event(&Event::FileLoaded, t0, &none);
    let failed = Event::PlaybackFailed {
        code: -1,
        reason: "Something odd".into(),
    };
    assert_eq!(
        w.event(&failed, t0, &none),
        Some(LiveError::CameraDisconnected)
    );
}

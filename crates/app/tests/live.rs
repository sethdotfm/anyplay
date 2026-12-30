use anyplay_app::app::view_model;
use anyplay_app::audio::AudioCmd;
use anyplay_app::faults::{PlayerFault, PlayerFaultKind};
use anyplay_app::live::{Capture, Memory, Selection, Watch, choose, mode_text};
use anyplay_app::session::{LiveState, PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_capture::url::Platform;
use anyplay_capture::{
    AudioInput, Camera, Devices, ListError, Media, Mode, Pending, Permission, Requester,
};
use anyplay_meters::model::Ballistics;
use anyplay_player::live::{LiveError, LiveRequest, Permissions, Wanted};
use anyplay_player::{EndReason, Event, LogLevel, LogLine};
use anyplay_ui::model::{AccessWait, EventKind, FaultKind, Session as UiSession};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

fn mode(w: u32, h: u32, fps: f64) -> Mode {
    Mode {
        width: w,
        height: h,
        fps,
        format: None,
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
        busy: Vec::new(),
    }
}

/// The lists change between calls, as they do when a camera is plugged in.
struct FakeCapture(Mutex<Devices>);

impl Capture for FakeCapture {
    fn devices(&self) -> Result<Devices, ListError> {
        Ok(self.0.lock().unwrap().clone())
    }
}

/// Stands in for the system prompt. The test answers through the senders, early, late or never.
#[derive(Default)]
struct FakeAccess {
    asked: Mutex<Vec<(Media, Sender<Permission>)>>,
}

impl FakeAccess {
    fn media(&self) -> Vec<Media> {
        self.asked.lock().unwrap().iter().map(|(m, _)| *m).collect()
    }

    /// `Err` once the session dropped its end, which is what cancel must do.
    fn answer(&self, media: Media, p: Permission) -> Result<(), ()> {
        let asked = self.asked.lock().unwrap();
        // The newest request: an older one belongs to a wait that was cancelled.
        let (_, tx) = asked.iter().rfind(|(m, _)| *m == media).expect("asked");
        tx.send(p).map_err(|_| ())
    }
}

impl Requester for FakeAccess {
    fn request(&self, media: Media) -> Pending {
        let (tx, pending) = Pending::channel();
        self.asked.lock().unwrap().push((media, tx));
        pending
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
    fn audio_command(&mut self, cmd: AudioCmd) {
        self.log
            .borrow_mut()
            .push(format!("audio#{} {cmd:?}", self.id));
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
    access: Arc<FakeAccess>,
    perms: Rc<RefCell<Vec<Permissions>>>,
}

fn rig(d: Devices) -> Rig {
    let log: Log = Rc::default();
    let events: Events = Rc::default();
    let requests: Rc<RefCell<Vec<LiveRequest>>> = Rc::default();
    let capture = Arc::new(FakeCapture(Mutex::new(d)));
    let (l, e, r) = (log.clone(), events.clone(), requests.clone());
    let access = Arc::new(FakeAccess::default());
    let perms: Rc<RefCell<Vec<Permissions>>> = Rc::default();
    let p = perms.clone();
    let mut n = 0;
    let session = Session::new(Box::new(|| Err("no files here".into())))
        .with_live(
            capture.clone(),
            Box::new(move |request, perms| {
                n += 1;
                p.borrow_mut().push(perms);
                r.borrow_mut().push(request.clone());
                l.borrow_mut().push(format!("create#{n}"));
                Ok(Box::new(Fake {
                    log: l.clone(),
                    id: n,
                    events: e.clone(),
                }) as Box<dyn Player>)
            }),
        )
        .with_access(access.clone());
    Rig {
        session,
        capture,
        log,
        events,
        requests,
        access,
        perms,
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

/// Polls until the second device list is in: until then the session opens with no player.
fn settle(s: &mut Session) {
    let t0 = Instant::now();
    while *s.state() == State::Live(LiveState::Opening) && s.player_ref().is_none() {
        assert!(t0.elapsed() < Duration::from_secs(5), "no device list");
        std::thread::sleep(Duration::from_millis(1));
        s.poll();
    }
}

/// OPEN in the panel with the choices at these places of the lists that the session read.
fn open_at(s: &mut Session, camera: usize, mode: usize, audio: Option<usize>) {
    let sources = s.sources();
    let mut inputs = Vec::new();
    for choice in sources.list.iter().flat_map(|c| &c.audio) {
        if !inputs.contains(&choice.id) {
            inputs.push(choice.id.clone());
        }
    }
    let source = &sources.list[camera];
    let mode = source.modes().get(mode).copied();
    let audio = audio.and_then(|i| inputs.get(i));
    s.open_source(&source.id, mode, audio.map(String::as_str));
}

/// The id of the camera that the session shows.
fn in_use(s: &Session) -> Option<String> {
    s.sources().in_use.map(|u| u.id)
}

fn choose_and_settle(r: &mut Rig, camera: usize, mode: usize, audio: Option<usize>) {
    open_at(&mut r.session, camera, mode, audio);
    settle(&mut r.session);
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
    assert_eq!(in_use(&r.session).as_deref(), Some("id-Alpha"));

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
    let shown = r.session.sources().in_use.expect("open");
    assert_eq!(shown.id, "id-Beta");
    assert_eq!(shown.mode.map(|m| (m.width, m.fps)), Some((1280, 60.0)));
    assert_eq!(shown.audio.map(|a| a.id).as_deref(), Some("id-Mic"));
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
    assert_eq!(in_use(&r.session).as_deref(), Some("id-Alpha"));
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
    // A remembered mode that the camera no longer lists gives the nearest one.
    m.remember_choice(&d.cameras[1], Some(mode(3840, 2160, 30.0)), None);
    assert_eq!(choose(&d, &m).unwrap().mode, 0);
}

#[test]
fn the_open_panel_sees_devices_come_and_go() {
    let mut r = rig(devices(&["Alpha"], &[]));
    r.session.refresh_devices();
    *r.capture.0.lock().unwrap() = devices(&["Alpha", "Beta"], &[]);
    // A list from a moment ago is not read again.
    r.session.watch_devices();
    r.session.poll();
    assert_eq!(r.session.sources().list.len(), 1);
    let t0 = Instant::now();
    while r.session.sources().list.len() == 1 {
        assert!(t0.elapsed() < Duration::from_secs(10), "no scan");
        std::thread::sleep(Duration::from_millis(20));
        r.session.watch_devices();
        r.session.poll();
    }
    assert!(r.log.borrow().is_empty(), "a scan opened a device");
}

#[test]
fn an_ndi_source_and_a_card_are_told_from_a_camera() {
    let mut d = with_card(devices(&["Alpha"], &["Mic"]));
    let id = format!("{}STUDIO (Program)", anyplay_capture::ndi::ID_PREFIX);
    d.busy = vec!["id-Alpha".into()];
    let mut r = rig(d);
    r.session
        .set_ndi_sources(vec![anyplay_ndi_client::protocol::SourceInfo {
            name: "STUDIO (Program)".into(),
            url: None,
        }]);
    r.session.refresh_devices();
    let s = r.session.sources();
    let kinds: Vec<_> = s.list.iter().map(|x| x.kind).collect();
    use anyplay_ui::source::{Formats, SourceKind};
    assert_eq!(
        kinds,
        [SourceKind::Camera, SourceKind::Card, SourceKind::Ndi]
    );
    let [cam, card, ndi] = &s.list[..] else {
        panic!("{s:?}")
    };
    assert_eq!(
        (ndi.name.as_str(), &ndi.formats),
        ("STUDIO (Program)", &Formats::FromSource)
    );
    assert_eq!(ndi.default_audio.as_ref(), Some(&id));
    assert!(cam.busy && cam.playable && !card.playable);
    // Each kind of source offers only the sound that can go with it.
    let inputs = |x: &anyplay_ui::source::Source| -> Vec<String> {
        x.audio.iter().map(|a| a.name.clone()).collect()
    };
    assert_eq!(inputs(cam), ["Mic"]);
    assert_eq!(inputs(card), ["Card \u{b7} SDI AUDIO"]);
    assert_eq!(ndi.audio.len(), 1);
    assert_eq!(ndi.audio[0].id, id);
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
    assert!(vm.sources.list.is_empty());
    assert!(!vm.sources.list_failed);
    assert_eq!(vm.sources.in_use, None);
    assert!(vm.faults.is_empty());
    // A list that cannot be read opens nothing either, and the panel says why.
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
    assert!(s.sources().list_failed);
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
    choose_and_settle(&mut r, 0, 0, Some(1));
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
    choose_and_settle(&mut r, 0, 2, Some(1));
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
    choose_and_settle(&mut r, 0, 2, None);
    assert!(!r.requests.borrow().last().unwrap().wanted.audio);
    assert_eq!(r.session.sources().in_use.unwrap().audio, None);

    // The panel sends every choice, so a new camera takes them as sent.
    choose_and_settle(&mut r, 1, 2, Some(1));
    let want = Selection {
        camera: 1,
        mode: 2,
        audio: Some(1),
    };
    assert_eq!(*r.requests.borrow().last().unwrap(), expected(&d, want));
    assert_eq!(in_use(&r.session).as_deref(), Some("id-Beta"));

    // A device that left the list opens nothing.
    let n = r.requests.borrow().len();
    r.session.open_source("id-Gone", None, None);
    settle(&mut r.session);
    assert_eq!(r.requests.borrow().len(), n);
}

#[test]
fn a_paired_input_that_is_away_keeps_its_pairing() {
    let mut r = rig(devices(&["Alpha"], &["Mic", "Line"]));
    r.session.refresh_devices();
    choose_and_settle(&mut r, 0, 0, Some(1));
    r.session.close();
    let line = r.capture.0.lock().unwrap().audio_inputs.pop().unwrap();
    r.session.refresh_devices();
    let source = r.session.sources().list.remove(0);
    assert_eq!(source.default_audio, None);
    assert_eq!(source.missing_audio.as_deref(), Some("Line"));

    // OPEN with the panel as it stands.
    r.session.open_source("id-Alpha", None, None);
    settle(&mut r.session);
    r.session.close();
    r.capture.0.lock().unwrap().audio_inputs.push(line);
    r.session.refresh_devices();
    let source = r.session.sources().list.remove(0);
    assert_eq!(source.default_audio.as_deref(), Some("id-Line"));
    assert_eq!(source.missing_audio, None);

    // NO AUDIO while the input is there is a choice, and stays.
    r.session.open_source("id-Alpha", None, None);
    settle(&mut r.session);
    r.session.refresh_devices();
    let source = r.session.sources().list.remove(0);
    assert_eq!((source.default_audio, source.missing_audio), (None, None));
}

#[test]
fn an_input_that_leaves_before_open_fails_the_open() {
    let mut r = rig(devices(&["Alpha"], &["Mic"]));
    r.session.refresh_devices();
    r.session.open_source("id-Alpha", None, Some("id-Gone"));
    settle(&mut r.session);
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::CameraDisconnected))
    );
    assert!(r.requests.borrow().is_empty(), "no player was made");
}

/// The system devices, then one card input with its embedded audio, as `merge` lists them.
fn with_card(mut d: Devices) -> Devices {
    let id = format!("{}1234/0", anyplay_capture::aja::ID_PREFIX);
    d.cameras.push(Camera {
        unique_id: id.clone(),
        ..camera("Card")
    });
    d.audio_inputs.push(AudioInput {
        name: "Card \u{b7} SDI AUDIO".into(),
        unique_id: id,
    });
    d
}

#[test]
fn a_card_input_gives_an_error_and_opens_nothing() {
    let mut r = rig(with_card(devices(&["Alpha"], &["Mic"])));
    r.session.refresh_devices();
    open_at(&mut r.session, 1, 0, None);
    assert!(r.requests.borrow().is_empty(), "{:?}", r.requests.borrow());
    let vm = view_model(&mut r.session, false);
    let (fault, reason) = vm.picture.error.as_ref().expect("an error");
    assert_eq!(
        fault.kind,
        FaultKind::CannotOpenMode("1920X1080 30 FPS".into())
    );
    assert_eq!(reason, "Card");
}

#[test]
fn a_card_audio_input_opens_no_other_input() {
    let mut r = rig(with_card(devices(&["Alpha"], &["Mic"])));
    r.session.open_camera();
    let n = r.requests.borrow().len();
    open_at(&mut r.session, 0, 0, Some(1));
    assert_eq!(r.requests.borrow().len(), n);
    assert!(matches!(
        r.session.state(),
        State::Live(LiveState::Failed(LiveError::Other(_)))
    ));
}

#[test]
fn open_camera_never_picks_a_card_by_itself() {
    let mut m = Memory::default();
    let only_card = with_card(devices(&[], &[]));
    assert_eq!(choose(&only_card, &m), None);
    let d = with_card(devices(&["Alpha"], &["Mic"]));
    m.remember_camera(&d.cameras[1]);
    assert_eq!(choose(&d, &m).unwrap().camera, 0);
    // The pairing by name does not reach the audio of a card.
    let named = with_card(devices(&["Card"], &["Mic"]));
    assert_eq!(choose(&named, &m).unwrap().audio, None);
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
    let shown = vm.sources.in_use.expect("the device");
    assert_eq!((shown.id.as_str(), shown.running), ("id-Alpha", false));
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
    // The reason line names the camera, not the player's text.
    assert_eq!(vm.picture.error.as_ref().unwrap().1, "Alpha");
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
    open_at(&mut r.session, 0, 0, Some(0));
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::NoAudioInputPermission))
    );
    assert!(r.log.borrow().is_empty());
    r.session.refresh_devices();
    open_at(&mut r.session, 0, 0, None);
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
    assert!(vm.sources.in_use.is_some_and(|u| u.audio.is_some()));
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

fn undecided(camera: Permission, audio: Permission) -> Devices {
    // The input has the camera's name, so the pairing by name picks it.
    let mut d = devices(&["Alpha"], &["Alpha"]);
    d.camera_permission = camera;
    d.audio_permission = audio;
    d
}

fn waiting_rig() -> Rig {
    let mut r = rig(undecided(Permission::NotDetermined, Permission::Granted));
    r.session.open_camera();
    r
}

const WAITING: State = State::Live(LiveState::WaitingForAccess);

#[test]
fn undecided_camera_asks_first_and_opens_nothing() {
    let mut r = waiting_rig();
    assert_eq!(*r.session.state(), WAITING);
    assert_eq!(r.access.media(), [Media::Camera]);
    assert!(
        r.log.borrow().is_empty(),
        "a player was made before the answer"
    );
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.session, UiSession::Live);
    assert_eq!(vm.live_wait, Some(AccessWait::Camera));
    assert!(vm.picture.error.is_none());
    assert!(vm.faults.is_empty());
}

#[test]
fn waiting_has_no_deadline() {
    let mut r = waiting_rig();
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(20));
        assert!(!r.session.poll());
    }
    assert_eq!(*r.session.state(), WAITING);
    assert!(r.log.borrow().is_empty());
    assert_eq!(r.access.media().len(), 1, "it asked again");
}

#[test]
fn a_late_grant_starts_the_normal_open() {
    let mut r = waiting_rig();
    assert!(!r.session.poll());
    r.access.answer(Media::Camera, Permission::Granted).unwrap();
    assert!(r.session.poll());
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    settle(&mut r.session);
    assert_eq!(
        *r.log.borrow(),
        vec![
            "create#1".to_string(),
            format!("load#1 {}", r.requests.borrow()[0].url)
        ]
    );
    // The player gets the new answer, so its own deadline rules apply.
    assert_eq!(r.perms.borrow()[0].camera, Permission::Granted);
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.live_wait, None);
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    assert_eq!(*r.session.state(), State::Live(LiveState::Ready));
}

#[test]
fn a_denial_shows_the_permission_fault_and_makes_no_player() {
    let mut r = waiting_rig();
    r.access.answer(Media::Camera, Permission::Denied).unwrap();
    assert!(r.session.poll());
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::NoCameraPermission))
    );
    assert!(r.log.borrow().is_empty());
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.live_wait, None);
    assert_eq!(
        vm.picture.error.as_ref().unwrap().0.kind,
        FaultKind::NoCameraPermission
    );
    // The next press asks the system again, which answers without a prompt now.
    r.session.refresh_devices();
}

#[test]
fn close_while_waiting_cancels_and_leaves_nothing() {
    let mut r = waiting_rig();
    r.session.close();
    assert_eq!(*r.session.state(), State::Empty);
    assert!(r.log.borrow().is_empty());
    assert_eq!(r.session.waiting_for(), None);
    // The prompt may still be answered later. Nobody listens, and nothing opens.
    assert!(r.access.answer(Media::Camera, Permission::Granted).is_err());
    assert!(!r.session.poll());
    assert_eq!(*r.session.state(), State::Empty);
    assert!(r.log.borrow().is_empty());
}

#[test]
fn a_second_press_while_waiting_does_not_ask_again() {
    let mut r = waiting_rig();
    r.session.open_camera();
    assert_eq!(*r.session.state(), WAITING);
    assert_eq!(r.access.media(), [Media::Camera]);
    // The answer to the first request is still the one that counts.
    r.access.answer(Media::Camera, Permission::Granted).unwrap();
    r.session.poll();
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    settle(&mut r.session);
    assert_eq!(
        r.log
            .borrow()
            .iter()
            .filter(|l| l.starts_with("create"))
            .count(),
        1
    );
}

#[test]
fn opening_a_file_while_waiting_cancels_the_wait() {
    let mut r = waiting_rig();
    r.session.open(Path::new("/no/such/file.mov"));
    assert!(!matches!(*r.session.state(), State::Live(_)));
    assert_eq!(r.session.waiting_for(), None);
    assert!(r.access.answer(Media::Camera, Permission::Granted).is_err());
    assert!(r.log.borrow().is_empty());
}

#[test]
fn a_new_choice_while_waiting_restarts_the_wait() {
    let mut r = waiting_rig();
    open_at(&mut r.session, 0, 0, None);
    // No audio is wanted now, and the camera is still undecided, so it waits for the camera.
    assert_eq!(*r.session.state(), WAITING);
    assert_eq!(r.access.media(), [Media::Camera, Media::Camera]);
    assert!(r.access.answer(Media::Camera, Permission::Granted).is_ok());
}

#[test]
fn undecided_microphone_asks_only_when_audio_is_wanted() {
    let mut r = rig(undecided(Permission::Granted, Permission::NotDetermined));
    // OPEN CAMERA pairs the input of the same name, so the microphone is asked at once.
    r.session.open_camera();
    assert_eq!(*r.session.state(), WAITING);
    assert_eq!(r.access.media(), [Media::Microphone]);
    // NO AUDIO needs no microphone: the choice cancels the wait and opens.
    open_at(&mut r.session, 0, 0, None);
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    assert_eq!(r.access.media(), [Media::Microphone]);
    assert!(
        r.access
            .answer(Media::Microphone, Permission::Granted)
            .is_err()
    );

    open_at(&mut r.session, 0, 0, Some(0));
    assert_eq!(*r.session.state(), WAITING);
    assert_eq!(r.access.media().len(), 2);
    assert_eq!(
        view_model(&mut r.session, false).live_wait,
        Some(AccessWait::Microphone)
    );
    r.access
        .answer(Media::Microphone, Permission::Denied)
        .unwrap();
    r.session.poll();
    assert_eq!(
        *r.session.state(),
        State::Live(LiveState::Failed(LiveError::NoAudioInputPermission))
    );
}

#[test]
fn both_accesses_are_asked_and_both_must_be_granted() {
    let mut r = rig(undecided(
        Permission::NotDetermined,
        Permission::NotDetermined,
    ));
    r.session.refresh_devices();
    open_at(&mut r.session, 0, 0, Some(0));
    assert_eq!(r.access.media(), [Media::Camera, Media::Microphone]);
    r.access.answer(Media::Camera, Permission::Granted).unwrap();
    assert!(!r.session.poll());
    assert_eq!(*r.session.state(), WAITING);
    assert!(r.log.borrow().is_empty());
    r.access
        .answer(Media::Microphone, Permission::Granted)
        .unwrap();
    r.session.poll();
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));
    settle(&mut r.session);
    let p = r.perms.borrow()[0];
    assert_eq!(
        (p.camera, p.audio),
        (Permission::Granted, Permission::Granted)
    );
}

#[test]
fn decided_permissions_never_ask() {
    for (c, a) in [
        (Permission::Granted, Permission::Granted),
        (Permission::Granted, Permission::Denied),
        (Permission::Denied, Permission::Granted),
    ] {
        let mut r = rig(undecided(c, a));
        r.session.refresh_devices();
        open_at(&mut r.session, 0, 0, None);
        r.session.open_camera();
        assert!(r.access.media().is_empty(), "{c:?} {a:?} asked");
    }
}

#[test]
fn a_session_without_a_requester_never_prompts() {
    let capture = Arc::new(FakeCapture(Mutex::new(undecided(
        Permission::NotDetermined,
        Permission::Granted,
    ))));
    let mut s = Session::new(Box::new(|| Err("no files here".into())))
        .with_live(capture, Box::new(|_, _| Err("no player".into())));
    s.open_camera();
    s.poll();
    assert_eq!(
        *s.state(),
        State::Live(LiveState::Failed(LiveError::NoCameraPermission))
    );
}

fn failed_open(r: &mut Rig) {
    r.events
        .borrow_mut()
        .push(PlayerEvent::LiveFailed(LiveError::Other(
            "Unrecognized file format".into(),
        )));
    assert!(r.session.poll());
    settle(&mut r.session);
}

/// A device that takes the first place in both lists, as FFmpeg can put a new one.
fn plug_in_first(r: &Rig) -> Devices {
    let mut d = r.capture.0.lock().unwrap();
    d.cameras.insert(0, camera("New"));
    d.audio_inputs.insert(0, input("New Mic"));
    d.clone()
}

#[test]
fn a_choice_opens_its_device_after_the_list_changed() {
    let mut r = rig(devices(&["Alpha", "Beta"], &["Mic", "Beta"]));
    r.session.refresh_devices();
    let now = plug_in_first(&r);
    choose_and_settle(&mut r, 1, 0, Some(1));
    // Beta and its input, each one place further on.
    let want = Selection {
        camera: 2,
        mode: 0,
        audio: Some(2),
    };
    assert_eq!(*r.requests.borrow(), [expected(&now, want)]);
    assert_eq!(in_use(&r.session).as_deref(), Some("id-Beta"));
}

#[test]
fn a_grant_opens_the_picked_device_after_the_list_changed() {
    let mut r = waiting_rig();
    let now = plug_in_first(&r);
    r.access.answer(Media::Camera, Permission::Granted).unwrap();
    r.session.poll();
    settle(&mut r.session);
    let want = Selection {
        camera: 1,
        mode: 0,
        audio: Some(1),
    };
    assert_eq!(*r.requests.borrow(), [expected(&now, want)]);
}

#[test]
fn a_device_that_left_the_list_reads_as_disconnected() {
    for camera_gone in [true, false] {
        let mut r = rig(devices(&["Alpha", "Beta"], &["Alpha", "Mic"]));
        r.session.refresh_devices();
        {
            let mut d = r.capture.0.lock().unwrap();
            if camera_gone {
                d.cameras.remove(0);
            } else {
                d.audio_inputs.remove(0);
            }
        }
        choose_and_settle(&mut r, 0, 0, Some(0));
        assert_eq!(
            *r.session.state(),
            State::Live(LiveState::Failed(LiveError::CameraDisconnected)),
            "camera gone: {camera_gone}"
        );
        assert!(r.requests.borrow().is_empty(), "no player was made");
    }
}

#[test]
fn audio_only_fallback_finds_its_input_after_the_list_changed() {
    let mut r = rig(devices(&["Alpha"], &["Alpha"]));
    r.session.open_camera();
    let now = plug_in_first(&r);
    failed_open(&mut r);
    let want = LiveRequest::new(
        Platform::current(),
        None,
        Some((&now.audio_inputs[1], 1)),
        None,
        None,
    )
    .unwrap();
    assert_eq!(r.requests.borrow()[1], want);
}

/// A device list that takes until the test lets it go.
struct SlowCapture {
    list: Devices,
    hold: AtomicBool,
}

impl Capture for SlowCapture {
    fn devices(&self) -> Result<Devices, ListError> {
        let t0 = Instant::now();
        while self.hold.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(self.list.clone())
    }
}

#[test]
fn a_slow_second_list_does_not_block_and_close_cancels_it() {
    let capture = Arc::new(SlowCapture {
        list: devices(&["Alpha"], &[]),
        hold: AtomicBool::new(false),
    });
    let made = Rc::new(std::cell::Cell::new(0));
    let m = made.clone();
    let mut s = Session::new(Box::new(|| Err("no files here".into()))).with_live(
        capture.clone(),
        Box::new(move |_, _| {
            m.set(m.get() + 1);
            Err("no player".into())
        }),
    );
    s.refresh_devices();
    capture.hold.store(true, Ordering::SeqCst);
    let t0 = Instant::now();
    open_at(&mut s, 0, 0, None);
    s.poll();
    assert!(t0.elapsed() < Duration::from_secs(4), "the window waited");
    assert_eq!(*s.state(), State::Live(LiveState::Opening));
    assert_eq!(made.get(), 0, "opened before the list was in");
    s.close();
    capture.hold.store(false, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(50));
    s.poll();
    assert_eq!(*s.state(), State::Empty);
    assert_eq!(made.get(), 0, "opened after the close");
}

#[test]
fn failed_video_leaves_audio_running() {
    // The input has the camera's name, so the pairing picks it.
    let d = devices(&["Alpha"], &["Alpha"]);
    let mut r = rig(d);
    r.session.open_camera();
    assert_eq!(
        r.requests.borrow()[0].wanted,
        Wanted {
            video: true,
            audio: true
        }
    );
    failed_open(&mut r);

    // The first player is gone and a second one runs the audio input alone.
    let requests = r.requests.borrow().clone();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].wanted,
        Wanted {
            video: false,
            audio: true
        }
    );
    // No video part in the URL on either platform (macOS names devices by index).
    let url = &requests[1].url;
    assert!(
        !url.contains("video=") && !url.contains("avfoundation:0"),
        "{url}"
    );
    assert!(r.log.borrow().contains(&"release#1".to_owned()));
    assert!(!matches!(
        r.session.state(),
        State::Live(LiveState::Failed(_))
    ));
    assert_eq!(*r.session.state(), State::Live(LiveState::Opening));

    // The audio runs. The picture area names the camera and the mode.
    r.events.borrow_mut().push(PlayerEvent::FirstFrame);
    r.session.poll();
    assert_eq!(*r.session.state(), State::Live(LiveState::Ready));
    let vm = view_model(&mut r.session, false);
    let (fault, reason) = vm.picture.error.as_ref().unwrap();
    assert_eq!(
        fault.kind,
        FaultKind::CannotOpenMode("1920X1080 30 FPS".into())
    );
    assert_eq!(reason, "Alpha");
    assert!(!fault.label().to_lowercase().contains("file"));
    assert!(vm.faults.iter().any(|f| f.kind == fault.kind));
}

#[test]
fn audio_only_fallback_keeps_the_fader_and_the_ballistics() {
    let mut r = rig(devices(&["Alpha"], &["Alpha"]));
    r.session.set_volume(-60.0);
    r.session.set_ballistics(Ballistics::Vu);
    r.session.open_camera();
    failed_open(&mut r);
    let of = |id: usize| -> Vec<String> {
        let tag = format!("audio#{id} ");
        let log = r.log.borrow();
        log.iter()
            .filter_map(|l| l.strip_prefix(&tag))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(of(1), ["SetBallistics(Vu)", "SetVolume(-60.0)"]);
    assert_eq!(of(2), of(1), "the player of the audio alone");
}

#[test]
fn failed_audio_after_failed_video_fails_the_session() {
    let mut r = rig(devices(&["Alpha"], &["Alpha"]));
    r.session.open_camera();
    failed_open(&mut r);
    r.events
        .borrow_mut()
        .push(PlayerEvent::LiveFailed(LiveError::Other("audio".into())));
    r.session.poll();
    assert!(matches!(
        r.session.state(),
        State::Live(LiveState::Failed(LiveError::Other(_)))
    ));
    // One fallback only: no third player.
    assert_eq!(r.requests.borrow().len(), 2);
}

#[test]
fn failed_mode_without_audio_fails_with_live_wording() {
    let mut r = rig(devices(&["Alpha"], &[]));
    r.session.open_camera();
    failed_open(&mut r);
    assert!(matches!(
        r.session.state(),
        State::Live(LiveState::Failed(LiveError::Other(_)))
    ));
    assert_eq!(r.requests.borrow().len(), 1);
    let vm = view_model(&mut r.session, false);
    let (fault, reason) = vm.picture.error.as_ref().unwrap();
    assert_eq!(
        fault.kind,
        FaultKind::CannotOpenMode("1920X1080 30 FPS".into())
    );
    assert_eq!(reason, "Alpha");
    assert!(!reason.to_lowercase().contains("unrecognized"));
}

#[test]
fn a_lost_camera_still_fails_the_whole_session() {
    // A camera that stops while it runs ends the session, whatever the audio does (SPEC 5.4).
    let mut r = rig(devices(&["Alpha"], &["Alpha"]));
    open_and_show(&mut r);
    r.events
        .borrow_mut()
        .push(PlayerEvent::LiveFailed(LiveError::Other("odd".into())));
    r.session.poll();
    assert!(matches!(
        r.session.state(),
        State::Live(LiveState::Failed(_))
    ));
    assert_eq!(r.requests.borrow().len(), 1);
}

/// A player whose meters stamp frames with the stream time of a device, as a camera does.
struct Metered {
    events: Events,
    position: Rc<std::cell::Cell<f64>>,
}

const DEVICE_START: f64 = 85_002.0;
const CLOCK_START: f64 = 14.0 * 3600.0 + 32.0 * 60.0 + 5.0;

struct Fixed;

impl anyplay_app::audio::TimeOfDay for Fixed {
    fn seconds(&self) -> f64 {
        CLOCK_START
    }
}

impl Player for Metered {
    fn load(&mut self, _path: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
    fn transport(&self) -> anyplay_app::transport::TransportState {
        anyplay_app::transport::TransportState {
            position: self.position.get(),
            ..Default::default()
        }
    }
    fn dropped_frames(&self) -> u64 {
        if self.position.get() >= 12.0 { 3 } else { 0 }
    }
    fn faults(&self) -> Vec<PlayerFault> {
        // Before the first frame, as a stream that is joined between two keyframes gives.
        [0.0, 5.0]
            .into_iter()
            .map(|time| PlayerFault {
                kind: PlayerFaultKind::Decode,
                time,
                text: "Error while decoding frame!".into(),
            })
            .collect()
    }
    fn audio_pts(&self) -> Option<f64> {
        Some(DEVICE_START + self.position.get())
    }
    fn audio(&self) -> Option<anyplay_app::audio::AudioSnapshot> {
        use anyplay_meters::model::ChannelMeter;
        use anyplay_meters::parse::{Loudness, LoudnessSource};
        Some(anyplay_app::audio::AudioSnapshot {
            tracks: vec![anyplay_app::audio::TrackInfo {
                channels: 1,
                layout: "mono".into(),
            }],
            channels: vec![ChannelMeter {
                bar_db: -20.0,
                rms_db: -23.0,
                hold_db: -18.0,
                highest_db: 0.0,
                no_signal: false,
                clip_pts: Some(DEVICE_START + 2.0),
                no_signal_pts: None,
            }],
            channels_not_shown: 0,
            events: Vec::new(),
            uncounted_events: Vec::new(),
            loudness: Some(Loudness {
                momentary_lufs: -20.0,
                short_term_lufs: -20.0,
                integrated_lufs: -20.0,
                range_lu: 0.0,
                true_peak_dbtp: 1.5,
            }),
            source: LoudnessSource::Pair,
        })
    }
}

fn metered() -> (Session, Events, Rc<std::cell::Cell<f64>>) {
    let events: Events = Rc::default();
    let position = Rc::new(std::cell::Cell::new(0.0));
    let (e, p) = (events.clone(), position.clone());
    let capture = Arc::new(FakeCapture(Mutex::new(devices(&["Alpha"], &["Alpha"]))));
    let session = Session::new(Box::new(|| Err("no files here".into())))
        .with_live(
            capture,
            Box::new(move |_, _| {
                Ok(Box::new(Metered {
                    events: e.clone(),
                    position: p.clone(),
                }) as Box<dyn Player>)
            }),
        )
        .with_live_clock(anyplay_app::audio::LiveClock::new(Box::new(Fixed)));
    (session, events, position)
}

#[test]
fn live_view_puts_every_time_on_one_clock() {
    let (mut session, events, position) = metered();
    session.open_camera();
    events.borrow_mut().push(PlayerEvent::FirstFrame);
    session.poll();
    position.set(12.0);

    let vm = view_model(&mut session, false);
    assert!(vm.transport.clock_time);
    // The readout still counts since open.
    assert_eq!(vm.transport.position, 12.0);
    let time_of = |kind: FaultKind| {
        vm.faults
            .iter()
            .find(|f| f.kind == kind)
            .and_then(|f| f.first_time)
            .unwrap_or_else(|| panic!("{kind:?} in {:?}", vm.faults))
    };
    assert_eq!(time_of(FaultKind::ChClip(1)), CLOCK_START + 2.0);
    assert_eq!(time_of(FaultKind::TruePeak), CLOCK_START + 12.0);
    if let Some(from) = vm.loudness.counted_from {
        assert!(
            (CLOCK_START..CLOCK_START + 13.0).contains(&from),
            "FROM {from} is not on the clock"
        );
    }
}

#[test]
fn live_player_faults_are_on_the_live_clock() {
    let (mut session, events, position) = metered();
    session.open_camera();
    // A view before the first frame, so that nothing stays from a clock that did not run.
    view_model(&mut session, false);
    events.borrow_mut().push(PlayerEvent::FirstFrame);
    session.poll();
    view_model(&mut session, false);
    position.set(12.0);

    let vm = view_model(&mut session, false);
    let times = |kind: EventKind| -> Vec<(f64, Option<f64>)> {
        vm.events
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| (e.start, e.end))
            .collect()
    };
    let at = |t: f64| (CLOCK_START + t, Some(CLOCK_START + t));
    assert_eq!(times(EventKind::DecodeError), [at(0.0), at(5.0)]);
    assert_eq!(
        times(EventKind::PlayerDroppedFrames),
        [(CLOCK_START + 12.0, None)]
    );
    let decode = vm.faults.iter().find(|f| f.kind == FaultKind::DecodeError);
    assert_eq!(decode.unwrap().first_time, Some(CLOCK_START));
}

/// Timecode numbers at 29.97 fps run 3.6 s an hour behind the clock.
#[test]
fn a_camera_shows_the_real_time_since_open() {
    let (mut session, events, position) = metered();
    session.open_camera();
    open_at(&mut session, 0, 2, None);
    settle(&mut session);
    events.borrow_mut().push(PlayerEvent::FirstFrame);
    session.poll();
    assert_eq!(
        session.time.rate.map(|r| (r.num, r.den)),
        Some((30000, 1001))
    );
    position.set(3601.0);
    let vm = view_model(&mut session, false);
    assert_eq!(vm.transport.timecode, "01:00:01");
}

//! NDI in the session, with a stand-in player: the list, the open, NO SIGNAL, a change of the
//! format and a failure. No helper and no libmpv.

use anyplay_app::app::view_model;
use anyplay_app::live::Capture;
use anyplay_app::ndi::NdiNow;
use anyplay_app::session::{LiveState, PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_capture::{Devices, ListError, Permission};
use anyplay_ndi_client::protocol::{Bandwidth, Codec, Format, SourceInfo};
use anyplay_player::live::LiveRequest;
use anyplay_player::ndi::Signal;
use anyplay_ui::model::{EventKind, FaultKind};
use anyplay_ui::source::SourceKind;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const CAMERA_1: &str = "ndi:STUDIO-PC (Camera 1)";

struct NoCameras;

impl Capture for NoCameras {
    fn devices(&self) -> Result<Devices, ListError> {
        Ok(Devices {
            cameras: Vec::new(),
            audio_inputs: Vec::new(),
            camera_permission: Permission::NotDetermined,
            audio_permission: Permission::NotDetermined,
            busy: Vec::new(),
        })
    }
}

#[derive(Default)]
struct Shared {
    now: NdiNow,
    events: Vec<PlayerEvent>,
    requests: Vec<LiveRequest>,
    released: usize,
}

struct Fake(Rc<RefCell<Shared>>);

impl Player for Fake {
    fn load(&mut self, _path: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn ndi(&self) -> Option<NdiNow> {
        Some(self.0.borrow().now.clone())
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.0.borrow_mut().released += 1;
        None
    }
}

fn session() -> (Session, Rc<RefCell<Shared>>) {
    let shared: Rc<RefCell<Shared>> = Rc::default();
    let s = shared.clone();
    let mut session = Session::new(Box::new(|| Err("no files here".into()))).with_live(
        Arc::new(NoCameras),
        Box::new(move |request, _| {
            s.borrow_mut().requests.push(request.clone());
            Ok(Box::new(Fake(s.clone())) as Box<dyn Player>)
        }),
    );
    session.set_ndi_sources(
        ["STUDIO-PC (Camera 1)", "EDIT-MAC (Program)"]
            .map(|name| SourceInfo {
                name: name.into(),
                url: None,
            })
            .to_vec(),
    );
    (session, shared)
}

fn format(width: u32) -> Format {
    Format {
        codec: Codec::Full,
        width,
        height: 1080,
        fps_num: 30000,
        fps_den: 1000,
        progressive: true,
        audio_channels: 2,
        sample_rate: 48000,
        bandwidth: Bandwidth::Highest,
    }
}

/// Opens the second source of the list and gives its first picture.
fn open(s: &mut Session, shared: &Rc<RefCell<Shared>>) {
    s.open_camera();
    s.open_source(CAMERA_1, None, Some(CAMERA_1));
    shared.borrow_mut().events.push(PlayerEvent::FirstFrame);
    shared.borrow_mut().now.status.signal = Signal::Running;
    shared.borrow_mut().now.status.format = Some(format(1920));
    s.poll();
}

#[test]
fn ndi_sources_are_listed_and_open_with_a_press_and_no_prompt() {
    let (mut s, shared) = session();
    s.open_camera();
    assert_eq!(
        *s.state(),
        State::Live(LiveState::NoCamera),
        "OPEN CAMERA picks no source by itself"
    );
    let list = s.sources().list;
    let names: Vec<_> = list.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["EDIT-MAC (Program)", "STUDIO-PC (Camera 1)"]);
    assert!(
        list.iter()
            .all(|x| x.kind == SourceKind::Ndi && x.audio.len() == 1)
    );
    open(&mut s, &shared);
    let listed = s.ndi_sources();
    let one = listed.iter().find(|x| x.source == "Camera 1").unwrap();
    assert_eq!(one.host, "STUDIO-PC");
    assert_eq!(one.signal, Some(Signal::Running));
    assert_eq!(one.format, Some(format(1920)));
    assert_eq!(listed.iter().filter(|x| x.signal.is_some()).count(), 1);
    let request = shared.borrow().requests[0].clone();
    assert_eq!(request.url, "ndi:STUDIO-PC (Camera 1)");
    assert!(request.wanted.video && request.wanted.audio);
    assert_eq!(*s.state(), State::Live(LiveState::Ready));
    let in_use = s.sources().in_use.expect("the open source");
    assert_eq!(in_use.audio.expect("its own audio").id, CAMERA_1);
    assert_eq!(in_use.rate.as_deref(), Some("30 fps"));
    assert_eq!(in_use.mode, None, "nothing to apply");
    assert_eq!(
        s.memory().last_camera(),
        None,
        "OPEN CAMERA stays on cameras"
    );
    let mode = s.live_mode().expect("the format of the source");
    assert_eq!((mode.width, mode.height, mode.fps), (1920, 1080, 30.0));
    // Another source's audio with this picture does not exist: nothing changes.
    s.open_source(CAMERA_1, None, Some("ndi:EDIT-MAC (Program)"));
    assert_eq!(shared.borrow().requests.len(), 1);
    // NO AUDIO does.
    s.open_source(CAMERA_1, None, None);
    assert!(!shared.borrow().requests[1].wanted.audio);
    // A new list does not take the open source out of the panel.
    s.set_ndi_sources(Vec::new());
    assert_eq!(s.sources().list[0].id, CAMERA_1);
}

#[test]
fn a_device_scan_keeps_the_ndi_sources() {
    let (mut s, _) = session();
    s.watch_devices();
    let end = Instant::now() + Duration::from_secs(10);
    while !s.poll() {
        assert!(Instant::now() < end, "the scan did not end");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.sources().list.len(), 2);
}

#[test]
fn a_lost_ndi_source_shows_no_signal_and_one_dropout() {
    let (mut s, shared) = session();
    open(&mut s, &shared);
    shared.borrow_mut().now.status.signal = Signal::NoSignal;
    s.poll();
    let vm = view_model(&mut s, false);
    assert!(vm.faults.iter().any(|f| f.kind == FaultKind::NoSignal));
    assert!(vm.picture.error.is_some());
    assert!(vm.sources.in_use.is_some(), "the bar stays, to leave");
    shared.borrow_mut().now.status.signal = Signal::Running;
    s.poll();
    let vm = view_model(&mut s, false);
    assert!(!vm.faults.iter().any(|f| f.kind == FaultKind::NoSignal));
    assert!(vm.picture.error.is_none());
    let dropouts: Vec<_> = vm
        .events
        .iter()
        .filter(|e| e.kind == EventKind::StreamNoSignal)
        .collect();
    assert_eq!(dropouts.len(), 1);
    assert!(dropouts[0].end.is_some());
    assert_eq!(shared.borrow().released, 0, "the player stays");
}

#[test]
fn an_ndi_source_that_returns_in_another_format_is_one_dropout_on_the_source_clock() {
    let (mut s, shared) = session();
    open(&mut s, &shared);
    shared.borrow_mut().now.timecode = Some(36_000.0);
    s.poll();
    shared.borrow_mut().now.status.signal = Signal::NoSignal;
    s.poll();
    shared.borrow_mut().now.status.changed = true;
    s.poll();
    assert_eq!(shared.borrow().requests.len(), 2);
    // The new player has pictures from the source, and none of them is on screen yet.
    shared.borrow_mut().now.status.changed = false;
    shared.borrow_mut().now.status.signal = Signal::Running;
    shared.borrow_mut().now.status.format = Some(format(1280));
    shared.borrow_mut().now.timecode = None;
    s.poll();
    assert!(view_model(&mut s, false).no_decode);
    let ndi = s.ndi().unwrap();
    assert!(ndi.is_lost(), "no picture on screen yet");
    shared.borrow_mut().events.push(PlayerEvent::FirstFrame);
    shared.borrow_mut().now.timecode = Some(36_009.0);
    s.poll();
    assert!(!s.ndi().unwrap().is_lost());
    assert_eq!(s.live_mode().unwrap().width, 1280);
    let events = s.ndi().unwrap().events();
    assert_eq!(events.len(), 1);
    let (start, end) = (events[0].start, events[0].end.expect("it ended"));
    assert!((36_000.0..36_001.0).contains(&start), "{start}");
    assert!((36_009.0..36_010.0).contains(&end), "{end}");
}

#[test]
fn a_new_ndi_format_makes_a_new_player() {
    let (mut s, shared) = session();
    open(&mut s, &shared);
    shared.borrow_mut().now.status.changed = true;
    s.poll();
    assert_eq!(shared.borrow().released, 1);
    assert_eq!(shared.borrow().requests.len(), 2);
    assert_eq!(shared.borrow().requests[1], shared.borrow().requests[0]);
    assert_eq!(*s.state(), State::Live(LiveState::Opening));
}

#[test]
fn an_ndi_failure_shows_its_reason_and_close_releases() {
    let (mut s, shared) = session();
    open(&mut s, &shared);
    shared.borrow_mut().now.status.error = Some("The NDI runtime is not installed.".into());
    s.poll();
    let vm = view_model(&mut s, false);
    let (fault, reason) = vm.picture.error.expect("the reason");
    assert_eq!(fault.label(), "CANNOT OPEN NDI SOURCE");
    assert_eq!(reason, "The NDI runtime is not installed.");
    assert_eq!(shared.borrow().released, 1);
    s.close();
    assert!(s.ndi().is_none());
}

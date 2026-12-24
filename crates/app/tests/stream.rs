//! Streams in the session and the settings file (SPEC 5.8), with a fake player: no network.

use anyplay_app::app::view_model;
use anyplay_app::audio::{AudioCmd, LiveClock, TimeOfDay};
use anyplay_app::faults::{PlayerFault, PlayerFaultKind};
use anyplay_app::session::{LiveState, PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_app::settings::{Persist, Store};
use anyplay_app::stream::StreamStats;
use anyplay_meters::model::Ballistics;
use anyplay_player::live::LiveError;
use anyplay_player::srt::SrtStats;
use anyplay_stream::StreamSpec;
use anyplay_ui::labels;
use anyplay_ui::model::{EventKind, FactId, Field, StreamStatus};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PASS: &str = "correcthorsebattery";

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anyplay-stream-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn srt_with_passphrase() -> StreamSpec {
    StreamSpec::parse(&format!(
        "srt://10.0.0.2:9000?passphrase={PASS}&streamid=cam1"
    ))
    .unwrap()
}

#[test]
fn settings_file_never_holds_a_passphrase() {
    let d = dir("passphrase");
    let path = d.join("settings.json");
    let (mut persist, memory) = Persist::new(Some(Store::new(path.clone())));
    persist.stream_opened(&srt_with_passphrase(), &memory);
    let rtsp = StreamSpec::parse("rtsp://op:secretpw@10.0.0.3/live").unwrap();
    persist.stream_opened(&rtsp, &memory);

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains(PASS), "passphrase in the file: {text}");
    assert!(!text.contains("secretpw"), "password in the file: {text}");
    assert!(text.contains("srt://10.0.0.2:9000"), "{text}");

    // The list comes back newest first, and a damaged entry with a secret is cleaned on load.
    std::fs::write(
        &path,
        format!(r#"{{"recent_streams": ["rtsp://10.0.0.3/live", "srt://10.0.0.2:9000?passphrase={PASS}", 7, "bad"]}}"#),
    )
    .unwrap();
    let (persist, _) = Persist::new(Some(Store::new(path)));
    assert_eq!(
        persist.settings.recent_streams,
        ["rtsp://10.0.0.3:554/live", "srt://10.0.0.2:9000"]
    );
    let _ = std::fs::remove_dir_all(d);
}

/// A clock the test moves.
#[derive(Clone)]
struct Day(Arc<Mutex<f64>>);

impl TimeOfDay for Day {
    fn seconds(&self) -> f64 {
        *self.0.lock().unwrap()
    }
}

type Events = Rc<RefCell<Vec<PlayerEvent>>>;

struct Fake {
    events: Events,
    audio: Rc<RefCell<Vec<Vec<String>>>>,
    id: usize,
    stats: Option<StreamStats>,
    framing: Rc<RefCell<Vec<(usize, f64)>>>,
}

/// The fourth player has it at its first frame.
fn decode_fault() -> PlayerFault {
    PlayerFault {
        kind: PlayerFaultKind::Decode,
        time: 0.0,
        text: "Error while decoding frame!".into(),
    }
}

impl Player for Fake {
    fn faults(&self) -> Vec<PlayerFault> {
        Vec::from_iter((self.id == 3).then(decode_fault))
    }
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn stream_stats(&self) -> Option<StreamStats> {
        self.stats.clone()
    }
    fn set_framing(&mut self, zoom: f64, _: (f64, f64)) {
        self.framing.borrow_mut().push((self.id, zoom));
    }
    fn audio_command(&mut self, cmd: AudioCmd) {
        self.audio.borrow_mut()[self.id].push(format!("{cmd:?}"));
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

struct Rig {
    session: Session,
    day: Day,
    events: Events,
    /// The audio commands that each player got.
    audio: Rc<RefCell<Vec<Vec<String>>>>,
    made: Rc<RefCell<Vec<String>>>,
    /// The number of the player and the zoom that it got.
    framing: Rc<RefCell<Vec<(usize, f64)>>>,
    /// The factory fails while this is set, as a connect to a stopped sender does.
    refuse: Rc<RefCell<bool>>,
}

fn rig(stats: Option<StreamStats>) -> Rig {
    let day = Day(Arc::new(Mutex::new(36_000.0)));
    let events: Events = Rc::default();
    let made: Rc<RefCell<Vec<String>>> = Rc::default();
    let refuse = Rc::new(RefCell::new(false));
    let (e, m, r) = (events.clone(), made.clone(), refuse.clone());
    let audio: Rc<RefCell<Vec<Vec<String>>>> = Rc::default();
    let a = audio.clone();
    let framing: Rc<RefCell<Vec<(usize, f64)>>> = Rc::default();
    let f = framing.clone();
    let session = Session::new(Box::new(|| Err("no file player".into())))
        .with_live_clock(LiveClock::new(Box::new(day.clone())))
        .with_streams(Box::new(move |spec: &StreamSpec| {
            m.borrow_mut().push(spec.display_url());
            if *r.borrow() {
                return Err("connection refused".into());
            }
            a.borrow_mut().push(Vec::new());
            Ok(Box::new(Fake {
                events: e.clone(),
                audio: a.clone(),
                id: a.borrow().len() - 1,
                stats: stats.clone(),
                framing: f.clone(),
            }) as Box<dyn Player>)
        }));
    Rig {
        session,
        day,
        events,
        audio,
        framing,
        made,
        refuse,
    }
}

impl Rig {
    fn send(&mut self, ev: PlayerEvent) {
        self.events.borrow_mut().push(ev);
        self.session.poll();
    }
    fn at(&self, seconds: f64) {
        *self.day.0.lock().unwrap() = seconds;
    }
}

#[test]
fn stream_no_signal_is_still_an_event() {
    // A silent audio channel makes no event, but a stream that stops is a fault of the input.
    let mut r = rig(None);
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    r.at(36_005.0);
    r.send(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    let vm = view_model(&mut r.session, false);
    assert!(
        vm.events
            .iter()
            .any(|e| e.kind == EventKind::StreamNoSignal),
        "{:?}",
        vm.events
    );
    let entries = anyplay_ui::panels::alarm_sidebar::entries(&vm);
    assert!(
        entries.iter().any(|e| e.kind == labels::NO_SIGNAL),
        "{entries:?}"
    );
}

#[test]
fn dropout_raises_no_signal_with_its_time_range() {
    let mut r = rig(None);
    let t0 = Instant::now();
    r.session.open_stream(srt_with_passphrase());
    assert_eq!(r.session.state(), &State::Live(LiveState::Opening));
    r.send(PlayerEvent::FirstFrame);
    assert_eq!(r.session.state(), &State::Live(LiveState::Ready));

    // The sender stops at 10:00:05 of the clock.
    r.at(36_005.0);
    r.send(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    let vm = view_model(&mut r.session, false);
    let stream = vm.stream.clone().expect("stream view");
    assert!(
        matches!(stream.status, StreamStatus::NoSignal { next_try_s: 1 }),
        "{stream:?}"
    );
    let no_signal: Vec<_> = vm
        .events
        .iter()
        .filter(|e| e.kind == EventKind::StreamNoSignal)
        .collect();
    assert_eq!(no_signal.len(), 1);
    assert_eq!(no_signal[0].end, None, "open while the stream is down");

    // The first try is 1 s later, and the sender is still gone.
    *r.refuse.borrow_mut() = true;
    r.session.poll_stream(t0);
    assert_eq!(r.made.borrow().len(), 1, "tried at once");
    r.session.poll_stream(t0 + Duration::from_millis(1100));
    assert_eq!(r.made.borrow().len(), 2);
    // Then 2 s.
    r.session.poll_stream(t0 + Duration::from_millis(2500));
    assert_eq!(r.made.borrow().len(), 2, "tried before 2 s passed");
    r.session.poll_stream(t0 + Duration::from_millis(3300));
    assert_eq!(r.made.borrow().len(), 3);

    // The sender is back at 10:00:12.
    *r.refuse.borrow_mut() = false;
    r.session.poll_stream(t0 + Duration::from_secs(8));
    assert_eq!(r.made.borrow().len(), 4);
    r.at(36_012.0);
    r.send(PlayerEvent::FirstFrame);
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.stream.unwrap().status, StreamStatus::Playing);
    let no_signal: Vec<_> = vm
        .events
        .iter()
        .filter(|e| e.kind == EventKind::StreamNoSignal)
        .collect();
    assert_eq!(no_signal.len(), 1);
    assert_eq!(no_signal[0].start, 36_005.0);
    assert_eq!(no_signal[0].end, Some(36_012.0));
    // The URL never holds the passphrase, in the view or the factory's list.
    assert!(r.made.borrow().iter().all(|u| !u.contains(PASS)));
    assert!(!format!("{:?}", vm.top_bar).contains(PASS));

    r.session.close();
    assert!(view_model(&mut r.session, false).stream.is_none());
}

#[test]
fn stream_and_its_reconnect_keep_the_fader_and_the_ballistics() {
    let mut r = rig(None);
    r.session.set_volume(-60.0);
    r.session.set_ballistics(Ballistics::Vu);
    let t0 = Instant::now();
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    r.send(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    r.session.poll_stream(t0 + Duration::from_secs(8));
    let want = ["SetBallistics(Vu)", "SetVolume(-60.0)"];
    assert_eq!(*r.audio.borrow(), [want, want], "one list for each player");
}

#[test]
fn no_signal_uses_the_live_clock() {
    let mut r = rig(None);
    r.at(50_000.0);
    r.session
        .open_stream(StreamSpec::parse("rtsp://10.0.0.3/live").unwrap());
    r.send(PlayerEvent::FirstFrame);
    r.at(50_030.5);
    r.send(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    let vm = view_model(&mut r.session, false);
    assert!(vm.transport.clock_time);
    let e = vm
        .events
        .iter()
        .find(|e| e.kind == EventKind::StreamNoSignal)
        .expect("NO SIGNAL");
    assert_eq!(e.start, 50_030.5);
    assert_eq!(e.kind.level(), anyplay_ui::model::Level::Warning);
}

#[test]
fn stream_events_stay_in_order_after_midnight() {
    let mut r = rig(None);
    let t0 = Instant::now();
    r.at(86_000.0);
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    // One dropout in the evening, one across midnight, one in the morning.
    for (i, (lost, back)) in [(86_300.0, 86_310.0), (86_398.0, 5.0), (60.0, 70.0)]
        .into_iter()
        .enumerate()
    {
        r.at(lost);
        r.send(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
        r.at(back);
        r.session
            .poll_stream(t0 + Duration::from_secs(10 * (i as u64 + 1)));
        r.send(PlayerEvent::FirstFrame);
    }
    let vm = view_model(&mut r.session, false);
    let time = |t| anyplay_ui::panels::timeline::timecode_at(&vm.transport, t);
    let ranges: Vec<_> = vm
        .events
        .iter()
        .filter(|e| e.kind == EventKind::StreamNoSignal)
        .map(|e| (time(e.start), time(e.end.unwrap())))
        .collect();
    let want = [
        ("23:58:20", "23:58:30"),
        ("23:59:58", "00:00:05"),
        ("00:01:00", "00:01:10"),
    ];
    assert_eq!(ranges, want.map(|(a, b)| (a.to_owned(), b.to_owned())));
    // The sidebar names the first one.
    let entries = anyplay_ui::panels::alarm_sidebar::entries(&vm);
    let entry = entries.iter().find(|e| e.kind == labels::NO_SIGNAL);
    assert_eq!(entry.unwrap().first.map(time).as_deref(), Some("23:58:20"));
    // The last player has a fault, which comes after them all.
    let last = vm.events.last().unwrap();
    assert_eq!(last.kind, EventKind::DecodeError);
    assert_eq!(time(last.start), "00:01:10");
}

#[test]
fn a_listener_waits_for_its_sender() {
    let mut r = rig(None);
    r.session
        .open_stream(StreamSpec::parse("srt://:9000").unwrap());
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.stream.unwrap().status, StreamStatus::WaitingForSender);
}

#[test]
fn a_stream_with_no_events_is_still_polled() {
    let mut r = rig(None);
    let now = Instant::now();
    assert_eq!(r.session.opening_deadline(now), None);
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    let wait = r.session.opening_deadline(now).expect("a timer");
    assert!(wait <= Duration::from_secs(1), "{wait:?}");
    r.session.close();
    assert_eq!(r.session.opening_deadline(now), None);
}

#[test]
fn stream_view_fills_the_file_tab_and_the_bit_rate_cell() {
    let stats = StreamStats {
        bit_rate: None,
        srt: Some(SrtStats {
            rtt_ms: Some(12.4),
            lost: 3,
            retransmitted: 5,
            bytes: 0,
            peer: Some("10.0.0.2:9000".into()),
        }),
    };
    let mut r = rig(Some(stats));
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    r.session.poll_stream(Instant::now());
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.top_bar.name, "srt://10.0.0.2:9000?streamid=cam1");
    let row = |name: &str| {
        vm.tabs
            .file
            .rows
            .iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("{name} row"))
            .value
            .clone()
    };
    assert_eq!(row(labels::PROTOCOL), Field::Header(labels::SRT.into()));
    assert_eq!(
        row(labels::REMOTE_ADDRESS),
        Field::Header("10.0.0.2:9000".into())
    );
    assert_eq!(row(labels::ROUND_TRIP), Field::Measured("12 ms".into()));
    assert_eq!(row(labels::PACKET_LOSS), Field::Measured("3".into()));
    assert_eq!(row(labels::RETRANSMITTED), Field::Measured("5".into()));
    let cell = vm.fact_strip.cell(FactId::BitRate);
    assert!(!cell.tags.iter().any(|t| t.text == labels::SRT));
    // Loss counted from the first sample is in the last ten seconds.
    assert!(cell.tags.iter().any(|t| t.text == labels::LOSS), "{cell:?}");
}

#[path = "../../player/tests/stream_support/mod.rs"]
mod stream_support;

/// The real player against a local SRT sender: it stops, NO SIGNAL shows, it comes back, and
/// the session reconnects on its own and closes the NO SIGNAL range.
#[test]
#[ignore = "long"]
fn stream_reconnects_after_the_sender_stops() {
    use anyplay_app::mpv_player::MpvPlayer;
    use stream_support::{free_port, send};
    let port = free_port();
    let sender = |seconds| {
        send(
            &[
                "-f",
                "mpegts",
                &format!("srt://127.0.0.1:{port}?mode=listener"),
            ],
            seconds,
        )
    };
    let tx = sender(30);
    std::thread::sleep(Duration::from_millis(500));
    let mut session = Session::new(Box::new(|| Err("no file player".into()))).with_streams(
        Box::new(|spec: &StreamSpec| {
            MpvPlayer::headless_stream(spec, &anyplay_player::Options::headless())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
    );
    session.open_stream(StreamSpec::parse(&format!("srt://127.0.0.1:{port}")).unwrap());

    let wait = |session: &mut Session, what: &str, done: &dyn Fn(&mut Session) -> bool| {
        let until = Instant::now() + Duration::from_secs(20);
        while !done(session) {
            assert!(Instant::now() < until, "timed out waiting for {what}");
            session.poll();
            session.poll_stream(Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let status = |s: &mut Session| view_model(s, false).stream.unwrap().status;
    wait(&mut session, "the first frame", &|s| {
        status(s) == StreamStatus::Playing
    });
    tx.stop();
    wait(&mut session, "NO SIGNAL", &|s| {
        matches!(status(s), StreamStatus::NoSignal { .. })
    });
    let _tx = sender(30);
    wait(&mut session, "the reconnect", &|s| {
        status(s) == StreamStatus::Playing
    });
    let vm = view_model(&mut session, false);
    let no_signal: Vec<_> = vm
        .events
        .iter()
        .filter(|e| e.kind == EventKind::StreamNoSignal)
        .collect();
    assert_eq!(no_signal.len(), 1);
    let (start, end) = (no_signal[0].start, no_signal[0].end.expect("closed"));
    assert!(end > start, "{start} .. {end}");
    session.close();
    session.wait_released(Duration::from_secs(5));
}

/// SPEC 5.8: 5 s with no data is a lost signal, also when the RTSP connection stays open.
#[cfg(unix)]
#[test]
#[ignore = "long"]
fn an_rtsp_stream_with_no_media_shows_no_signal() {
    use anyplay_app::mpv_player::MpvPlayer;
    use stream_support::{RtspServer, send};
    let server = RtspServer::start();
    let rtp = format!("rtp://127.0.0.1:{}", server.rtp_port);
    let tx = send(&["-f", "rtp_mpegts", &rtp], 40);
    let mut session = Session::new(Box::new(|| Err("no file player".into()))).with_streams(
        Box::new(|spec: &StreamSpec| {
            MpvPlayer::headless_stream(spec, &anyplay_player::Options::headless())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
    );
    session.open_stream(StreamSpec::parse(&server.url()).unwrap());
    let wait = |session: &mut Session, limit: u64, done: &dyn Fn(StreamStatus) -> bool| {
        let from = Instant::now();
        while !done(view_model(session, false).stream.unwrap().status) {
            assert!(from.elapsed() < Duration::from_secs(limit), "{limit} s");
            session.poll();
            session.poll_stream(Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
        from.elapsed()
    };
    wait(&mut session, 20, &|s| s == StreamStatus::Playing);
    tx.pause();
    let after = wait(&mut session, 9, &|s| {
        matches!(s, StreamStatus::NoSignal { .. })
    });
    assert!(after > Duration::from_secs(4), "{after:?}");
    session.close();
    session.wait_released(Duration::from_secs(5));
}

#[test]
fn a_reconnect_keeps_the_zoom_and_a_new_open_resets_it() {
    let mut r = rig(None);
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    let vm = view_model(&mut r.session, false);
    r.session.set_framing(4.0, (0.25, 0.5));
    r.send(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    r.session
        .poll_stream(Instant::now() + Duration::from_millis(1100));
    r.send(PlayerEvent::FirstFrame);
    // The window keeps its zoom, so the new player must get it too.
    let again = view_model(&mut r.session, false);
    assert_eq!(again.open_count, vm.open_count);
    assert_eq!(again.top_bar.path, vm.top_bar.path);
    assert_eq!(*r.framing.borrow(), [(0, 4.0), (1, 4.0)]);

    // The same stream opened again starts at fit, in the window and in the player.
    r.session.open_stream(srt_with_passphrase());
    let new = view_model(&mut r.session, false);
    assert_ne!(new.open_count, vm.open_count);
    assert_eq!(r.framing.borrow().len(), 2);
}

/// A stream gives no frame rate, and the time since open does not need one.
#[test]
fn a_stream_shows_its_time_since_open() {
    let mut r = rig(None);
    r.session.open_stream(srt_with_passphrase());
    r.send(PlayerEvent::FirstFrame);
    let vm = view_model(&mut r.session, false);
    assert_eq!(vm.transport.timecode, "00:00:00");
}

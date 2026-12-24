//! A file that cannot be read any more during play (SPEC 9): a fault, never a normal stop.

use anyplay_app::faults::{PlayerFault, PlayerFaultKind};
use anyplay_app::session::{FailKind, PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_app::transport::{Cmd, TransportState};
use anyplay_ui::action::Action;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Mpv {
    transport: TransportState,
    read_faults: usize,
    released: bool,
}

struct Fake(Rc<RefCell<Mpv>>, Vec<PlayerEvent>);

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.1)
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn command(&mut self, cmd: Cmd, _: f64) {
        match cmd {
            Cmd::Play => self.0.borrow_mut().transport.playing = true,
            Cmd::Pause => self.0.borrow_mut().transport.playing = false,
            _ => {}
        }
    }
    fn transport(&self) -> TransportState {
        self.0.borrow().transport
    }
    fn faults(&self) -> Vec<PlayerFault> {
        let fault = PlayerFault {
            kind: PlayerFaultKind::Read,
            time: 0.0,
            text: "Invalid NAL unit size".into(),
        };
        vec![fault; self.0.borrow().read_faults]
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.0.borrow_mut().released = true;
        None
    }
}

/// A 40 s file that plays at 3 s.
fn playing(name: &str) -> (Session, Rc<RefCell<Mpv>>, PathBuf) {
    let path = std::env::temp_dir().join(format!("anyplay-read-{name}-{}.mkv", std::process::id()));
    std::fs::write(&path, [0u8; 4000]).unwrap();
    let mpv = Rc::new(RefCell::new(Mpv::default()));
    mpv.borrow_mut().transport.duration = 40.0;
    let m = mpv.clone();
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake(m.clone(), vec![PlayerEvent::FirstFrame])) as Box<dyn Player>)
    }));
    s.open(&path);
    s.poll();
    s.command(Cmd::Play, 0.0);
    mpv.borrow_mut().transport.position = 3.0;
    s.poll();
    assert!(matches!(s.state(), State::Ready { .. }));
    (s, mpv, path)
}

/// Polls until the session failed, or for a time that a read of a local file never needs.
fn settle(s: &mut Session) {
    let end = Instant::now() + Duration::from_millis(500);
    while Instant::now() < end && !matches!(s.state(), State::Failed { .. }) {
        s.poll();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn assert_cannot_read(s: &Session, mpv: &RefCell<Mpv>) {
    match s.state() {
        State::Failed { failure, .. } => assert_eq!(failure.kind, FailKind::CannotRead),
        other => panic!("not failed: {other:?}"),
    }
    assert!(mpv.borrow().released, "the file is still open");
}

#[test]
fn a_file_that_goes_away_during_play_is_cannot_read() {
    let (mut s, mpv, path) = playing("gone");
    // mpv takes a read error as the end of the file, and logs nothing for MKV and TS.
    std::fs::remove_file(&path).unwrap();
    mpv.borrow_mut().transport.playing = false;
    settle(&mut s);
    assert_cannot_read(&s, &mpv);
}

#[test]
fn a_read_fault_of_a_file_that_went_away_is_cannot_read() {
    let (mut s, mpv, path) = playing("fault");
    std::fs::remove_file(&path).unwrap();
    mpv.borrow_mut().read_faults = 1;
    settle(&mut s);
    assert_cannot_read(&s, &mpv);
}

#[test]
fn a_loop_that_wraps_before_out_on_a_lost_file_is_cannot_read() {
    let (mut s, mpv, path) = playing("loop");
    s.range_action(&Action::SetIn(1.0));
    s.range_action(&Action::SetOut(20.0));
    if !s.range().looping() {
        s.range_action(&Action::ToggleLoop);
    }
    s.poll();
    std::fs::remove_file(&path).unwrap();
    mpv.borrow_mut().transport.position = 1.0;
    settle(&mut s);
    assert_cannot_read(&s, &mpv);
}

#[test]
fn an_early_stop_of_a_file_that_reads_stays_open() {
    // The header names 40 s, and the file is cut or damaged: that is no read error.
    let (mut s, mpv, path) = playing("short");
    mpv.borrow_mut().read_faults = 1;
    mpv.borrow_mut().transport.playing = false;
    settle(&mut s);
    assert!(matches!(s.state(), State::Ready { .. }), "{:?}", s.state());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_pause_and_the_end_of_the_file_read_nothing() {
    let (mut s, mpv, path) = playing("pause");
    std::fs::remove_file(&path).unwrap();
    s.command(Cmd::Pause, 1.0);
    settle(&mut s);
    assert!(matches!(s.state(), State::Ready { .. }), "{:?}", s.state());
    s.command(Cmd::Play, 2.0);
    mpv.borrow_mut().transport.position = 39.96;
    s.poll();
    mpv.borrow_mut().transport.playing = false;
    settle(&mut s);
    assert!(matches!(s.state(), State::Ready { .. }), "{:?}", s.state());
}

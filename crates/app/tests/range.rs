//! The IN and OUT range of the open file (SPEC 4.3, 7.7): keys, the session state, and the loop
//! that the session asks of the player.

use anyplay_app::app::view_model;
use anyplay_app::keys::{self, ALT, Binding, NONE};
use anyplay_app::live::Capture;
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_app::transport::{Cmd, TransportState};
use anyplay_capture::{Devices, ListError, Permission};
use anyplay_ui::action::Action;
use anyplay_ui::model::Session as UiSession;
use eframe::egui::{self, Key, Modifiers};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};

type Log = Rc<RefCell<Vec<Cmd>>>;

struct Fake {
    position: Rc<Cell<f64>>,
    log: Log,
}

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        vec![PlayerEvent::FirstFrame]
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn command(&mut self, cmd: Cmd, _now: f64) {
        self.log.borrow_mut().push(cmd);
    }
    fn transport(&self) -> TransportState {
        TransportState {
            position: self.position.get(),
            duration: 100.0,
            ..TransportState::default()
        }
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

struct Rig {
    session: Session,
    position: Rc<Cell<f64>>,
    log: Log,
}

fn rig() -> Rig {
    let position: Rc<Cell<f64>> = Rc::default();
    let log: Log = Rc::default();
    let (p, l) = (position.clone(), log.clone());
    let mut session = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            position: p.clone(),
            log: l.clone(),
        }) as Box<dyn Player>)
    }));
    let file: PathBuf = std::env::temp_dir().join(format!("anyplay-range-{}", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    session.open(&file);
    session.poll();
    Rig {
        session,
        position,
        log,
    }
}

impl Rig {
    fn at(&mut self, seconds: f64, action: Action) {
        self.position.set(seconds);
        self.session.range_action(&action);
    }

    fn range(&mut self) -> (Option<f64>, Option<f64>) {
        let r = view_model(&mut self.session, false).range;
        (r.in_point, r.out_point)
    }

    fn last_loop(&self) -> Option<Option<(f64, f64)>> {
        self.log.borrow().iter().rev().find_map(|c| match c {
            Cmd::SetLoop(l) => Some(*l),
            _ => None,
        })
    }
}

fn key_event(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn pressed(key: Key, modifiers: Modifiers) -> Vec<Binding> {
    let ctx = egui::Context::default();
    let mut out = Vec::new();
    let input = egui::RawInput {
        events: vec![key_event(key, modifiers)],
        ..Default::default()
    };
    let mut o = ctx.run_ui(input, |ui| out = keys::poll(ui.ctx()));
    o.textures_delta.clear();
    out
}

#[test]
fn key_i_sets_in_at_playhead() {
    assert_eq!(pressed(Key::I, NONE), vec![Binding::Action(Action::MarkIn)]);
    let mut r = rig();
    r.at(12.0, Action::MarkIn);
    assert_eq!(r.range(), (Some(12.0), None));
}

#[test]
fn key_o_sets_out_at_playhead() {
    assert_eq!(
        pressed(Key::O, NONE),
        vec![Binding::Action(Action::MarkOut)]
    );
    let mut r = rig();
    r.at(40.0, Action::MarkOut);
    assert_eq!(r.range(), (None, Some(40.0)));
}

#[test]
fn key_x_clears_the_range() {
    assert_eq!(
        pressed(Key::X, NONE),
        vec![Binding::Action(Action::ClearRange)]
    );
    let mut r = rig();
    r.at(12.0, Action::MarkIn);
    r.at(40.0, Action::MarkOut);
    r.at(0.0, Action::ClearRange);
    assert_eq!(r.range(), (None, None));
    assert_eq!(r.last_loop(), Some(None), "the loop is off with no range");
}

#[test]
fn in_after_out_resets_out() {
    let mut r = rig();
    r.at(20.0, Action::MarkOut);
    r.at(30.0, Action::MarkIn);
    assert_eq!(r.range(), (Some(30.0), None), "OUT goes back to the end");
    r.at(10.0, Action::MarkOut);
    assert_eq!(r.range(), (None, Some(10.0)), "IN goes back to the start");
    r.at(5.0, Action::MarkIn);
    r.at(5.0, Action::MarkOut);
    assert_eq!(r.range(), (None, Some(5.0)), "equal points are not a range");
}

#[test]
fn loop_is_on_when_a_range_is_set() {
    let mut r = rig();
    assert!(!view_model(&mut r.session, false).range.looping());
    r.at(10.0, Action::MarkIn);
    r.at(20.0, Action::MarkOut);
    assert!(view_model(&mut r.session, false).range.looping());
    assert_eq!(r.last_loop(), Some(Some((10.0, 20.0))));
    // IN alone loops from IN to the end of the file.
    r.at(0.0, Action::ClearRange);
    r.at(10.0, Action::MarkIn);
    assert_eq!(r.last_loop(), Some(Some((10.0, 100.0))));
}

#[test]
fn loop_off_plays_through_out() {
    assert_eq!(
        pressed(Key::L, SHIFT),
        vec![Binding::Action(Action::ToggleLoop)]
    );
    let mut r = rig();
    r.at(10.0, Action::MarkIn);
    r.at(20.0, Action::MarkOut);
    r.at(0.0, Action::ToggleLoop);
    assert_eq!(r.last_loop(), Some(None), "mpv gets no loop points");
    let vm = view_model(&mut r.session, false);
    assert!(!vm.range.looping());
    assert_eq!(
        (vm.range.in_point, vm.range.out_point),
        (Some(10.0), Some(20.0))
    );
    // A press turns it on again, and moving a point keeps a loop that is off.
    r.at(0.0, Action::ToggleLoop);
    assert_eq!(r.last_loop(), Some(Some((10.0, 20.0))));
    r.at(0.0, Action::ToggleLoop);
    r.at(30.0, Action::SetOut(30.0));
    assert_eq!(r.last_loop(), Some(None));
}

#[test]
fn loop_with_no_range_loops_the_whole_file() {
    let mut r = rig();
    r.at(0.0, Action::ToggleLoop);
    assert!(view_model(&mut r.session, false).range.looping());
    assert_eq!(r.last_loop(), Some(Some((0.0, 100.0))));
    r.at(0.0, Action::ToggleLoop);
    assert_eq!(r.last_loop(), Some(None));
}

#[test]
fn option_i_clears_in() {
    assert_eq!(pressed(Key::I, ALT), vec![Binding::Action(Action::ClearIn)]);
    let mut r = rig();
    r.at(10.0, Action::MarkIn);
    r.at(20.0, Action::MarkOut);
    r.at(0.0, Action::ClearIn);
    assert_eq!(r.range(), (None, Some(20.0)));
}

#[test]
fn option_o_clears_out() {
    assert_eq!(
        pressed(Key::O, ALT),
        vec![Binding::Action(Action::ClearOut)]
    );
    let mut r = rig();
    r.at(10.0, Action::MarkIn);
    r.at(20.0, Action::MarkOut);
    r.at(0.0, Action::ClearOut);
    assert_eq!(r.range(), (Some(10.0), None));
}

#[test]
fn x_clears_both_points() {
    let mut r = rig();
    r.at(10.0, Action::MarkIn);
    r.at(20.0, Action::MarkOut);
    r.at(0.0, Action::ClearRange);
    assert_eq!(r.range(), (None, None));
}

#[test]
fn range_lasts_until_the_file_closes() {
    let mut r = rig();
    r.at(10.0, Action::MarkIn);
    r.session.close();
    assert_eq!(r.range(), (None, None));
}

struct NoCamera;
impl Capture for NoCamera {
    fn devices(&self) -> Result<Devices, ListError> {
        Ok(Devices {
            cameras: Vec::new(),
            audio_inputs: Vec::new(),
            camera_permission: Permission::Granted,
            audio_permission: Permission::Granted,
            busy: Vec::new(),
        })
    }
}

#[test]
fn live_mode_has_no_range() {
    let mut session = Session::new(Box::new(|| Err("no files".into())))
        .with_live(Arc::new(NoCamera), Box::new(|_, _| Err("none".into())));
    session.open_camera();
    assert!(session.is_live());
    for a in [Action::MarkIn, Action::MarkOut, Action::SetIn(5.0)] {
        session.range_action(&a);
    }
    let vm = view_model(&mut session, false);
    assert_eq!(vm.session, UiSession::Live);
    assert!(!vm.range.is_set());
}

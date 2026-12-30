//! A click on the timeline is the final target, also when a key follows before mpv took it.

use anyplay_player::{Backend, Error, Event, Transport};
use std::cell::RefCell;

#[derive(Default)]
struct Mock(RefCell<Vec<String>>);

impl Backend for Mock {
    fn command(&self, args: &[&str]) -> Result<(), Error> {
        self.0.borrow_mut().push(args.join(" "));
        Ok(())
    }
    fn set_property(&self, _: &str, _: &str) -> Result<(), Error> {
        Ok(())
    }
    fn property_f64(&self, name: &str) -> Option<f64> {
        match name {
            "time-pos" => Some(2.0),
            "duration" => Some(60.0),
            _ => None,
        }
    }
}

const CLICK: &str = "seek 50.000000 absolute+exact";

/// A click at 10 s runs in mpv and a click at 50 s waits for it. Then `act`, and mpv is done.
fn seeks_after(act: impl FnOnce(&mut Transport, &Mock)) -> Vec<String> {
    let (m, mut t) = (Mock::default(), Transport::new());
    t.seek(&m, 10.0, 0.0).unwrap();
    t.seek(&m, 50.0, 0.1).unwrap();
    act(&mut t, &m);
    t.on_event(&m, &Event::PlaybackRestart, 0.3).unwrap();
    for i in 0..10 {
        t.tick(&m, 0.4 + f64::from(i) * 0.1).unwrap();
    }
    m.0.into_inner()
}

#[test]
fn a_waiting_click_survives_play_and_pause() {
    let none = seeks_after(|_, _| {});
    assert!(none.iter().any(|c| c == CLICK), "no key: {none:?}");
    for (key, sent) in [
        ("K", seeks_after(|t, m| t.pause(m, 0.2).unwrap())),
        ("Space", seeks_after(|t, m| t.toggle(m, 0.2).unwrap())),
        ("L", seeks_after(|t, m| t.press_l(m, 0.2).unwrap())),
    ] {
        let clicks = sent.iter().filter(|c| *c == CLICK).count();
        assert_eq!(clicks, 1, "{key}: {sent:?}");
        assert_eq!(sent.last().map(String::as_str), Some(CLICK), "{key}");
    }
}

#[test]
fn a_waiting_click_does_not_undo_start_or_end() {
    for (name, last, sent) in [
        (
            "END",
            "seek 100 absolute-percent+exact",
            seeks_after(|t, m| t.go_to_end(m, 0.2).unwrap()),
        ),
        (
            "HOME",
            "seek 0 absolute+exact",
            seeks_after(|t, m| t.go_to_start(m, 0.2).unwrap()),
        ),
    ] {
        assert_eq!(
            sent.last().map(String::as_str),
            Some(last),
            "{name}: {sent:?}"
        );
    }
}

#[test]
fn a_frame_step_starts_from_the_waiting_click() {
    let sent = seeks_after(|t, m| t.step_forward(m, 0.2).unwrap());
    let click = sent.iter().position(|c| c == CLICK);
    let step = sent.iter().position(|c| c == "frame-step");
    assert!(click.is_some() && click < step, "{sent:?}");
}

/// J starts from the click, not from the place that mpv still shows.
#[test]
fn backward_play_starts_from_the_waiting_click() {
    let sent = seeks_after(|t, m| {
        t.press_j(m, 0.2).unwrap();
        for i in 0..5 {
            let now = 0.25 + f64::from(i) * 0.01;
            t.on_event(m, &Event::PlaybackRestart, now).unwrap();
            t.tick(m, now).unwrap();
        }
    });
    let to = |c: &String| c.split(' ').nth(1).unwrap().parse::<f64>().unwrap();
    assert!(sent.len() > 2, "{sent:?}");
    assert!(sent[1..].iter().all(|c| to(c) > 48.0), "{sent:?}");
}

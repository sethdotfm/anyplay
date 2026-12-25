//! The picture ring of a backward play on a real core, with software pictures in place of the
//! app's textures. The number burned into each frame says which one is on screen. The ring runs
//! with its own limits here, so the speed of the machine does not matter.

mod common;
mod rig;

use anyplay_player::{RingRule, Screen};
use common::*;
use rig::*;
use std::time::{Duration, Instant};

const FPS: f64 = 25.0;

/// The frame that the readout names.
fn named(r: &Rig) -> i64 {
    let at = r.t.position(r.h.core.property_f64("time-pos")).unwrap();
    (at * FPS).round() as i64
}

fn burned_in(r: &Rig) -> i64 {
    i64::from(sw::read_burn_in(&r.ring.screen, r.h.w * 4))
}

/// Plays backward from `from` until `done`, and gives the numbers on screen of each new picture.
fn play(r: &mut Rig, from: f64, mut done: impl FnMut(&Rig, i64) -> bool) -> Vec<i64> {
    r.seek_and_settle(from);
    let now = r.now();
    r.t.press_j(&r.h.core, now).unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    let mut numbers: Vec<i64> = Vec::new();
    loop {
        assert!(Instant::now() < end, "{numbers:?}");
        r.update();
        let n = burned_in(r);
        if numbers.last() != Some(&n) {
            numbers.push(n);
        }
        if r.t.ring_play() {
            assert_eq!(named(r), n, "the readout names the picture on screen");
        }
        if done(r, n) {
            return numbers;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn goes_down(numbers: &[i64]) -> bool {
    numbers.windows(2).all(|w| w[1] < w[0])
}

#[test]
#[ignore = "long"]
fn ring_shows_each_frame_once_and_stops_on_the_one_on_screen() {
    let _g = serial();
    let mut r = Rig::open("h264_709.mp4");
    r.t.set_ring_rule(RingRule::always());
    let mut in_ring = Vec::new();
    // More pictures than the ring holds.
    let all = play(&mut r, 4.4, |r, n| {
        if r.t.ring_play() && in_ring.last() != Some(&n) {
            in_ring.push(n);
        }
        in_ring.len() > 65
    });
    assert!(goes_down(&all), "{all:?}");
    let each = in_ring.windows(2).all(|w| w[1] == w[0] - 1);
    assert!(each, "a frame is left out: {in_ring:?}");
    let on_screen = burned_in(&r);
    let now = r.now();
    r.t.stop(&r.h.core, now).unwrap();
    // Until the seek lands the same picture stays, and never one that mpv drew for the ring.
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        r.update();
        assert_eq!(burned_in(&r), on_screen);
        assert_eq!(named(&r), on_screen);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(r.ring.link.screen(), Screen::Mpv);
    assert!(!r.t.seeking());
    assert_eq!(r.h.core.property_string("untimed").as_deref(), Some("no"));
}

/// The ring takes over and is found too late at once. The chain goes on below its picture.
#[test]
#[ignore = "long"]
fn ring_that_is_late_gives_back_to_the_seek_chain_with_no_jump() {
    let _g = serial();
    let mut r = Rig::open("h264_709.mp4");
    r.t.set_ring_rule(RingRule {
        max_late_s: -1.0,
        ..RingRule::always()
    });
    let (mut was_ring, mut left, mut next) = (false, None, None);
    let mut after = 0;
    let all = play(&mut r, 4.4, |r, n| {
        let ring = r.ring.link.screen() == Screen::Kept;
        if was_ring && !ring && left.is_none() {
            left = Some((n, Instant::now()));
        }
        was_ring = ring;
        if let Some((from, at)) = left
            && n < from
        {
            next.get_or_insert((n, at.elapsed().as_secs_f64()));
            after += 1;
        }
        after > 40
    });
    assert!(goes_down(&all), "{all:?}");
    let ((left, _), (next, took)) = (left.unwrap(), next.unwrap());
    // The chain drops the frames whose time is up, and no more.
    let due = (took * FPS).ceil() as i64 + 2;
    assert!(left - next <= due, "from {left} to {next} in {took:.3} s");
    // The play stays on the chain.
    assert_ne!(r.ring.link.screen(), Screen::Kept);
}

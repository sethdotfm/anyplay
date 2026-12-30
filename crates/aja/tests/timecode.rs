//! RP 188 from an AJA input becomes the live clock (tickets 109 and 122).

use anyplay_aja::{CardInfo, Fake, LiveClock, Rp188, feed_live_clock};
use anyplay_probe::Timecode;

#[derive(Default)]
struct Clock(Option<Timecode>);

impl LiveClock for Clock {
    fn set_source_timecode(&mut self, tc: Timecode) {
        self.0 = Some(tc);
    }
}

fn card() -> CardInfo {
    CardInfo {
        serial: "00T12345".into(),
        name: "KONA 5".into(),
        inputs: 4,
        modes: vec![],
        audio_channels: 16,
    }
}

/// 23:59:59;29 with drop frame, as an SDI input sends it.
fn late_df() -> Rp188 {
    Rp188 {
        dbb: 0,
        lo: 9 | (2 << 8) | (1 << 10) | (9 << 16) | (5 << 24),
        hi: 9 | (5 << 8) | (3 << 16) | (2 << 24),
    }
}

#[test]
fn rp188_bcd_reads_every_digit_and_the_drop_frame_flag() {
    let tc = late_df().timecode().unwrap();
    assert_eq!(
        (tc.hours, tc.minutes, tc.seconds, tc.frames, tc.drop_frame),
        (23, 59, 59, 29, true)
    );
    // The user bits between the digits are not part of the time.
    let mut with_user_bits = late_df();
    with_user_bits.lo |= 0xf0 | (0xf0 << 16);
    with_user_bits.hi |= 0xf0 | (0xf0 << 16);
    assert_eq!(with_user_bits.timecode(), late_df().timecode());
}

#[test]
fn rp188_that_is_not_bcd_or_absent_gives_no_timecode() {
    assert_eq!(Rp188::NONE.timecode(), None);
    let bad = Rp188 {
        dbb: 0,
        lo: 0xa,
        hi: 0,
    };
    assert_eq!(bad.timecode(), None);
    // Every digit is BCD here, but the time does not exist.
    let parts = |sec_tens: u32, min_tens: u32, hours: (u32, u32)| {
        Rp188 {
            dbb: 0,
            lo: sec_tens << 24,
            hi: (min_tens << 8) | (hours.1 << 16) | (hours.0 << 24),
        }
        .timecode()
    };
    assert_eq!(parts(6, 0, (0, 0)), None, "60 seconds");
    assert_eq!(parts(0, 6, (0, 0)), None, "60 minutes");
    assert_eq!(parts(0, 0, (2, 4)), None, "24 hours");
    assert!(parts(5, 5, (2, 3)).is_some());
}

#[test]
fn rp188_timecode_from_aja_feeds_the_live_clock() {
    let fake = Fake::with_cards(vec![card()]);
    fake.set_rp188("00T12345", 1, late_df());
    let mut clock = Clock::default();
    assert!(feed_live_clock(&fake, "00T12345", 1, &mut clock));
    let tc = clock.0.expect("the clock got the card's timecode");
    assert_eq!((tc.hours, tc.frames, tc.drop_frame), (23, 29, true));
}

#[test]
fn aja_without_rp188_keeps_the_live_clock() {
    let fake = Fake::with_cards(vec![card()]);
    let before = Timecode {
        hours: 1,
        minutes: 0,
        seconds: 0,
        frames: 0,
        drop_frame: false,
    };
    let mut clock = Clock(Some(before));
    // No timecode at all on input 0, and the SDK's empty value on input 2.
    assert!(!feed_live_clock(&fake, "00T12345", 0, &mut clock));
    fake.set_rp188("00T12345", 2, Rp188::NONE);
    assert!(!feed_live_clock(&fake, "00T12345", 2, &mut clock));
    assert_eq!(clock.0, Some(before));
}

/// On a computer without a card (every CI runner) the layer of this build lists nothing, with
/// or without the SDK linked. With the SDK, this goes through the C shim.
#[test]
fn system_layer_without_a_card_lists_nothing() {
    let layer = anyplay_aja::system_layer();
    eprintln!("AJA SDK loaded: {}", anyplay_aja::has_sdk());
    assert!(layer.list().cards().is_empty());
    assert_eq!(layer.rp188("no-such-card", 0), None);
}

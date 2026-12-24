use anyplay_stream::{Backoff, BitRate, Dropouts, LossWindow};
use std::time::Duration;

#[test]
fn reconnect_waits_1_2_4_then_8_seconds() {
    let mut b = Backoff::default();
    let waits: Vec<u64> = (0..6).map(|_| b.next_wait().as_secs()).collect();
    assert_eq!(waits, [1, 2, 4, 8, 8, 8]);
    // A connection that delivered frames starts the series again.
    b.reset();
    assert_eq!(b.next_wait(), Duration::from_secs(1));
}

#[test]
fn dropouts_hold_their_time_range() {
    let mut d = Dropouts::default();
    assert!(d.current().is_none());
    d.lost(100.0);
    // A second loss before the signal comes back is the same dropout.
    d.lost(103.0);
    assert_eq!(d.current(), Some(100.0));
    d.back(107.5);
    d.back(108.0);
    assert_eq!(d.ranges(), [(100.0, Some(107.5))]);
    d.lost(200.0);
    assert_eq!(d.ranges(), [(100.0, Some(107.5)), (200.0, None)]);
    d.clear();
    assert!(d.ranges().is_empty());
}

#[test]
fn bit_rate_is_measured_over_the_last_second() {
    let mut r = BitRate::default();
    assert_eq!(r.bits_per_second(0.0), None);
    for i in 0..10 {
        r.add(f64::from(i) * 0.1, 12_500);
    }
    // 125 000 bytes in the last second is 1 Mb/s.
    assert_eq!(r.bits_per_second(1.0), Some(1_000_000));
    // Old samples fall out of the window.
    assert_eq!(r.bits_per_second(3.0), Some(0));
}

#[test]
fn loss_window_counts_the_last_ten_seconds() {
    let mut l = LossWindow::default();
    l.sample(0.0, 0);
    l.sample(1.0, 0);
    assert!(!l.recent_loss(1.0));
    l.sample(2.0, 3);
    assert!(l.recent_loss(2.0));
    assert!(l.recent_loss(11.9));
    l.sample(12.5, 3);
    assert!(!l.recent_loss(12.5));
}

/// The live clock is the time of day, so it starts again at 0 at midnight.
#[test]
fn a_dropout_over_midnight_keeps_its_length() {
    let mut d = Dropouts::default();
    d.lost(86_398.0);
    d.back(5.0);
    let (start, end) = d.ranges()[0];
    assert_eq!((end.unwrap() - start).rem_euclid(86_400.0), 7.0);
}

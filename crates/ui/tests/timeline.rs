//! The playhead tag, hover readout, minor ticks and elapsed/remaining of the timeline band.
mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::timeline;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape, vec2};
use egui_kittest::Harness;

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];

fn band_rect(size: [f32; 2]) -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))).timeline
}

fn track(size: [f32; 2]) -> Rect {
    timeline::track_rect(band_rect(size))
}

fn line<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.timeline, timeline::show);
    h.run();
    h
}

fn at_fraction(size: [f32; 2], f: f32) -> Pos2 {
    let t = track(size);
    Pos2::new(t.left() + f * t.width(), t.center().y)
}

fn rect_of(h: &Harness<Panel>, text: &str) -> Option<Rect> {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| r)
}

/// The filled rectangle behind a painted text: the tag.
fn tag_behind(h: &Harness<Panel>, text: &str) -> Option<(Rect, Color32)> {
    let r = rect_of(h, text)?;
    shapes(h).into_iter().find_map(|s| match s {
        Shape::Rect(b) if b.fill != Color32::TRANSPARENT && b.rect.contains_rect(r) => {
            let small = b.rect.height() <= theme::TIMELINE_TAG_HEIGHT;
            small.then_some((b.rect, b.fill))
        }
        _ => None,
    })
}

/// Thin full-height lines in `color`, as (x, rect).
fn lines_in(h: &Harness<Panel>, color: Color32, width: f32) -> Vec<Rect> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.fill == color && r.rect.width() == width => Some(r.rect),
            _ => None,
        })
        .collect()
}

/// The hover line spans the whole track, unlike the short tick lines of the same color.
fn hover_lines(h: &Harness<Panel>) -> Vec<Rect> {
    lines_in(h, theme::TEXT_MUTED, theme::TIMELINE_HOVER_WIDTH)
        .into_iter()
        .filter(|r| r.height() >= theme::TIMELINE_HEIGHT)
        .collect()
}

fn playhead_x(size: [f32; 2], seconds: f64, duration: f64) -> f32 {
    timeline::x_at(track(size), seconds, duration)
}

#[test]
fn playhead_tag_shows_timecode() {
    for size in [W1440, W1280] {
        let mut vm = testing::normal_file();
        vm.transport.frame_number = None;
        let h = line(vm, size);
        let (tag, fill) = tag_behind(&h, "01:00:12:05").expect("no playhead tag");
        assert_eq!(fill, theme::TEXT);
        assert_eq!(text_color(&h, "01:00:12:05"), Some(theme::SURFACE_BASE));
        assert_eq!(tag.height(), theme::TIMELINE_TAG_HEIGHT);
        // Above the track, centered on the playhead.
        let t = track(size);
        assert!(tag.top() < t.top(), "{tag:?} is not above {t:?}");
        let x = playhead_x(size, 12.0, 120.0);
        assert!((tag.center().x - x).abs() < 0.5, "{tag:?} not on {x}");
        // The 2 px line runs from the tag down past the track.
        let heads = lines_in(&h, theme::TEXT, theme::TIMELINE_PLAYHEAD_WIDTH);
        assert!(
            heads.iter().any(|r| (r.center().x - x).abs() < 0.01
                && r.top() <= tag.bottom() + 0.5
                && r.bottom() > t.bottom()),
            "{heads:?}"
        );
    }
}

#[test]
fn playhead_tag_shows_frame_number_when_known() {
    let h = line(testing::normal_file(), W1440);
    let full = format!("01:00:12:05{}300", labels::SEPARATOR);
    assert!(tag_behind(&h, &full).is_some(), "{:?}", texts(&h));

    let mut vm = testing::normal_file();
    vm.transport.frame_approximate = true;
    let h = line(vm, W1440);
    let approx = format!("01:00:12:05{}~300", labels::SEPARATOR);
    assert!(tag_behind(&h, &approx).is_some(), "{:?}", texts(&h));

    let mut vm = testing::normal_file();
    vm.transport.frame_number = None;
    let h = line(vm, W1440);
    assert!(tag_behind(&h, "01:00:12:05").is_some(), "{:?}", texts(&h));
    assert!(!texts(&h).iter().any(|t| t.contains("300")));
}

#[test]
fn playhead_tag_stays_inside_band_at_start_and_end() {
    for size in [W1440, W1280] {
        for position in [0.0, 120.0] {
            let mut vm = testing::normal_file();
            vm.transport.position = position;
            let h = line(vm, size);
            let text = format!("01:00:12:05{}300", labels::SEPARATOR);
            let (tag, _) = tag_behind(&h, &text).expect("no playhead tag");
            let band = band_rect(size);
            assert!(
                band.contains_rect(tag),
                "{position}: {tag:?} leaves {band:?}"
            );
            let t = track(size);
            assert!(
                tag.left() >= t.left() && tag.right() <= t.right(),
                "{position}: {tag:?} leaves the track ends {t:?}"
            );
            // The line itself stays at the true time.
            let x = playhead_x(size, position, 120.0);
            let heads = lines_in(&h, theme::TEXT, theme::TIMELINE_PLAYHEAD_WIDTH);
            assert!(
                heads.iter().any(|r| (r.center().x - x).abs() < 0.01),
                "{position}: {heads:?}"
            );
        }
    }
}

#[test]
fn hover_tag_shows_time_under_pointer() {
    let size = W1440;
    let mut h = line(testing::normal_file(), size);
    assert!(hover_lines(&h).is_empty(), "a hover line with no pointer");
    // Half of 120 s is 60 s: 48 s after 01:00:12:05 at 25 fps.
    let p = at_fraction(size, 0.5);
    h.hover_at(p);
    h.run();
    h.run();
    let (tag, fill) = tag_behind(&h, "01:01:00:05").expect("no hover tag");
    assert_eq!(fill, theme::SURFACE_BASE);
    assert_eq!(text_color(&h, "01:01:00:05"), Some(theme::TEXT));
    assert!((tag.center().x - p.x).abs() < 0.5);
    let hover = hover_lines(&h);
    assert!(
        hover.iter().any(|r| (r.center().x - p.x).abs() < 0.01),
        "{hover:?}"
    );
    // The playhead tag still shows the play position.
    assert!(tag_behind(&h, &format!("01:00:12:05{}300", labels::SEPARATOR)).is_some());

    // Off the track: no hover tag.
    h.hover_at(Pos2::new(p.x, band_rect(size).top() - 40.0));
    h.run();
    h.run();
    assert!(rect_of(&h, "01:01:00:05").is_none());
}

#[test]
fn hover_time_follows_drop_frame_and_falls_back_to_clock() {
    let mut t = testing::normal_file().transport;
    assert_eq!(timeline::timecode_at(&t, 12.0), "01:00:12:05");
    assert_eq!(timeline::timecode_at(&t, 13.0), "01:00:13:05");
    // Before the first frame clamps to frame zero of the file.
    assert_eq!(timeline::timecode_at(&t, -50.0), "01:00:00:05");
    // Drop frame at 29.97: minute 1 starts at frame 2, minute 10 keeps frame 0.
    t.timecode = "00:00:59;29".into();
    t.drop_frame = true;
    t.frame_rate = Some(30000.0 / 1001.0);
    t.position = 10.0;
    assert_eq!(
        timeline::timecode_at(&t, 10.0 + 1001.0 / 30000.0),
        "00:01:00;02"
    );
    t.timecode = "00:09:59;29".into();
    assert_eq!(
        timeline::timecode_at(&t, 10.0 + 1001.0 / 30000.0),
        "00:10:00;00"
    );
    // No timecode or no rate: hours, minutes, seconds and milliseconds of the file.
    t.frame_rate = None;
    assert_eq!(timeline::timecode_at(&t, 3723.5), "01:02:03.500");
    t.frame_rate = Some(25.0);
    t.timecode = String::new();
    assert_eq!(timeline::timecode_at(&t, 61.25), "00:01:01.250");
}

#[test]
fn scrub_tag_shows_scrub_time() {
    let size = W1440;
    let mut h = line(testing::normal_file(), size);
    let start = at_fraction(size, 0.25);
    h.hover_at(start);
    h.run();
    h.drag_at(start);
    h.run();
    let end = at_fraction(size, 0.6);
    h.hover_at(end);
    h.run();
    h.run();
    // 72 s is 60 s (1500 frames) after the play position. The model has not moved yet.
    let text = format!("01:01:12:05{}1800", labels::SEPARATOR);
    let (tag, fill) = tag_behind(&h, &text).unwrap_or_else(|| panic!("{:?}", texts(&h)));
    assert_eq!(fill, theme::TEXT);
    assert!((tag.center().x - end.x).abs() < 0.5);
    assert!(
        rect_of(&h, &format!("01:00:12:05{}300", labels::SEPARATOR)).is_none(),
        "the old position still shows during a scrub"
    );
    // No second, hover tag under the same pointer.
    assert!(rect_of(&h, "01:01:12:05").is_none());
    assert!(hover_lines(&h).is_empty());
    // Elapsed follows the scrub too.
    assert!(rect_of(&h, "01:12").is_some(), "{:?}", texts(&h));
    h.drop_at(end);
    h.run();
    h.run();
    assert!(rect_of(&h, &format!("01:00:12:05{}300", labels::SEPARATOR)).is_some());
}

#[test]
fn minor_ticks_between_major_ticks() {
    // 12 min: majors every 2 min, minors every 30 s.
    let minors = timeline::minor_ticks(720.0);
    let expected: Vec<f64> = (1..24)
        .map(|k| f64::from(k) * 30.0)
        .filter(|t| t % 120.0 != 0.0)
        .collect();
    assert_eq!(minors, expected);
    assert!(timeline::minor_ticks(0.0).is_empty());
    assert!(timeline::minor_ticks(f64::NAN).is_empty());

    let mut d = 1.0;
    while d <= 36000.0 {
        let majors: Vec<f64> = timeline::ticks(d).into_iter().map(|(t, _)| t).collect();
        let minors = timeline::minor_ticks(d);
        assert!(!minors.is_empty() || d < 2.0, "{d} s has no minor ticks");
        let step = timeline::tick_step(d);
        for m in &minors {
            assert!(*m > 0.0 && *m <= d, "{d} s: {m} outside the file");
            assert!(!majors.contains(m), "{d} s: {m} is a major tick");
            let k = (m / step).floor();
            let between = k * step < *m && *m < (k + 1.0) * step;
            assert!(between, "{d} s: {m} not between majors");
        }
        // Evenly spaced inside one major step, and never more than six to a step.
        let per_step = minors.iter().filter(|m| **m < step).count();
        assert!(per_step <= 5, "{d} s: {per_step} minors in a step");
        d += 7.3;
    }

    // Painted: a short line at each minor tick on the bottom of the track.
    let mut vm = testing::normal_file();
    vm.transport.duration = 720.0;
    let h = line(vm, W1440);
    let t = track(W1440);
    let painted = lines_in(&h, theme::TEXT_DISABLED, theme::TIMELINE_TICK_WIDTH);
    assert_eq!(painted.len(), expected.len(), "{painted:?}");
    for (r, seconds) in painted.iter().zip(&expected) {
        let x = timeline::x_at(t, *seconds, 720.0);
        assert!((r.center().x - x).abs() < 0.01, "{seconds}: {r:?}");
        assert_eq!(r.bottom(), t.bottom());
        assert_eq!(r.height(), theme::TIMELINE_TICK_MINOR_HEIGHT);
    }
    // Majors inside the file get a taller line in secondary text.
    let majors = lines_in(&h, theme::TEXT_MUTED, theme::TIMELINE_TICK_WIDTH);
    assert_eq!(majors.len(), 5, "02:00 to 10:00: {majors:?}");
    for r in &majors {
        assert_eq!(r.height(), theme::TIMELINE_TICK_HEIGHT);
        assert!(r.height() > theme::TIMELINE_TICK_MINOR_HEIGHT);
    }
}

#[test]
fn elapsed_and_remaining_at_band_ends() {
    for size in [W1440, W1280] {
        let h = line(testing::normal_file(), size);
        let t = track(size);
        let elapsed = rect_of(&h, "00:12").unwrap_or_else(|| panic!("{:?}", texts(&h)));
        let remaining_text = format!("{}01:48", labels::MINUS);
        let remaining = rect_of(&h, &remaining_text).unwrap_or_else(|| panic!("{:?}", texts(&h)));
        assert_eq!(text_color(&h, "00:12"), Some(theme::TEXT_MUTED));
        assert_eq!(text_color(&h, &remaining_text), Some(theme::TEXT_MUTED));
        assert!(t.contains_rect(elapsed) && t.contains_rect(remaining));
        assert!(
            elapsed.left() - t.left() <= theme::SPACE_4 + 1.0,
            "{elapsed:?}"
        );
        assert!(
            t.right() - remaining.right() <= theme::SPACE_4 + 1.0,
            "{remaining:?}"
        );
        // Under the tags, clear of the tick labels.
        let tag = tag_behind(&h, &format!("01:00:12:05{}300", labels::SEPARATOR))
            .unwrap()
            .0;
        assert!(elapsed.top() >= tag.bottom());
        for (text, r) in text_rects(&h) {
            if text.len() == 5 && text != "00:12" && text.contains(':') {
                assert!(!r.intersects(elapsed), "{text} {r:?} over elapsed");
                assert!(!r.intersects(remaining), "{text} {r:?} over remaining");
            }
        }
    }
    // An hour or more shows hours, like the tick labels.
    let mut vm = testing::normal_file();
    vm.transport.duration = 7200.0;
    vm.transport.position = 3725.0;
    let h = line(vm, W1440);
    assert!(rect_of(&h, "1:02:05").is_some(), "{:?}", texts(&h));
    assert!(rect_of(&h, &format!("{}0:57:55", labels::MINUS)).is_some());
    // No duration: nothing to count (the Empty state).
    let h = line(testing::empty(), W1440);
    assert!(texts(&h).is_empty(), "{:?}", texts(&h));
}

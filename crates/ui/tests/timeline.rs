//! The playhead tag, hover readout, minor ticks and elapsed/remaining of the timeline band.
mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::alarm_sidebar;
use anyplay_ui::panels::timeline;
use anyplay_ui::shell::{EventKey, Regions};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape, vec2};
use egui_kittest::{Harness, kittest::Queryable};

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

/// Presses at `fraction` of the track and holds, so the view is in a scrub.
fn scrubbing<'a>(vm: ViewModel, size: [f32; 2], fraction: f32) -> Harness<'a, Panel> {
    let mut h = line(vm, size);
    let p = at_fraction(size, fraction);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.run();
    h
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
        Shape::Rect(b) if b.fill != Color32::TRANSPARENT && b.rect.contains(r.center()) => {
            let small = b.rect.height() <= theme::TIMELINE_HOVER_TAG_HEIGHT;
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
        let h = scrubbing(vm, size, 0.1);
        let (tag, fill) = tag_behind(&h, "01:00:12:05").expect("no playhead tag");
        assert_eq!(fill, theme::TEXT);
        assert_eq!(text_color(&h, "01:00:12:05"), Some(theme::SURFACE_BASE));
        assert_eq!(tag.height(), theme::TIMELINE_TAG_HEIGHT);
        // In the strip above the track, centered on the playhead.
        let t = track(size);
        assert!(tag.bottom() <= t.top(), "{tag:?} is not above {t:?}");
        let x = playhead_x(size, 12.0, 120.0);
        assert!((tag.center().x - x).abs() < 0.5, "{tag:?} not on {x}");
        // The 2 px line runs from 6 px above the track to 4 px below it.
        let heads = lines_in(&h, theme::TEXT, theme::TIMELINE_PLAYHEAD_WIDTH);
        assert!(
            heads.iter().any(|r| (r.center().x - x).abs() < 0.01
                && r.top() == t.top() - 6.0
                && r.bottom() == t.bottom() + 4.0),
            "{heads:?}"
        );
    }
}

#[test]
fn playhead_tag_shows_only_during_scrub() {
    let size = W1440;
    let has_tag = |h: &Harness<Panel>| texts(h).iter().any(|t| t.contains(labels::SEPARATOR));
    let mut h = line(testing::normal_file(), size);
    assert!(!has_tag(&h), "{:?}", texts(&h));
    // The 2 px line stays at rest.
    let x = playhead_x(size, 12.0, 120.0);
    let heads = lines_in(&h, theme::TEXT, theme::TIMELINE_PLAYHEAD_WIDTH);
    assert!(heads.iter().any(|r| (r.center().x - x).abs() < 0.01));
    let p = at_fraction(size, 0.5);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.run();
    assert!(has_tag(&h), "{:?}", texts(&h));
    h.drop_at(p);
    h.run();
    h.run();
    assert!(!has_tag(&h), "{:?}", texts(&h));
}

#[test]
fn playhead_tag_shows_frame_number_when_known() {
    let h = scrubbing(testing::normal_file(), W1440, 0.1);
    let full = format!("01:00:12:05{}300", labels::SEPARATOR);
    assert!(tag_behind(&h, &full).is_some(), "{:?}", texts(&h));

    let mut vm = testing::normal_file();
    vm.transport.frame_approximate = true;
    let h = scrubbing(vm, W1440, 0.1);
    let approx = format!("01:00:12:05{}~300", labels::SEPARATOR);
    assert!(tag_behind(&h, &approx).is_some(), "{:?}", texts(&h));

    let mut vm = testing::normal_file();
    vm.transport.frame_number = None;
    let h = scrubbing(vm, W1440, 0.1);
    assert!(tag_behind(&h, "01:00:12:05").is_some(), "{:?}", texts(&h));
    assert!(!texts(&h).iter().any(|t| t.contains("300")));
}

#[test]
fn playhead_tag_stays_inside_band_at_start_and_end() {
    for size in [W1440, W1280] {
        for fraction in [0.0, 1.0] {
            let h = scrubbing(testing::normal_file(), size, fraction);
            let text = texts(&h)
                .into_iter()
                .find(|t| t.contains(labels::SEPARATOR))
                .expect("no playhead tag");
            let (tag, _) = tag_behind(&h, &text).expect("no playhead tag");
            let band = band_rect(size);
            assert!(
                band.contains_rect(tag),
                "{fraction}: {tag:?} leaves {band:?}"
            );
            let t = track(size);
            assert!(
                tag.left() >= t.left() && tag.right() <= t.right(),
                "{fraction}: {tag:?} leaves the track ends {t:?}"
            );
            // The line itself stays at the true time.
            let x = playhead_x(size, f64::from(fraction) * 120.0, 120.0);
            let heads = lines_in(&h, theme::TEXT, theme::TIMELINE_PLAYHEAD_WIDTH);
            assert!(
                heads.iter().any(|r| (r.center().x - x).abs() < 0.01),
                "{fraction}: {heads:?}"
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
    let p = at_fraction(size, 0.55);
    h.hover_at(p);
    h.run();
    h.run();
    let (tag, fill) = tag_behind(&h, "01:01:06:05").expect("no hover tag");
    assert_eq!(fill, theme::SURFACE_BASE);
    assert_eq!(tag.height(), theme::TIMELINE_HOVER_TAG_HEIGHT);
    assert_eq!(text_color(&h, "01:01:06:05"), Some(theme::TEXT));
    assert!((tag.center().x - p.x).abs() < 0.5);
    let hover = hover_lines(&h);
    assert!(
        hover.iter().any(|r| (r.center().x - p.x).abs() < 0.01),
        "{hover:?}"
    );
    // The playhead tag stays away outside a scrub.
    assert!(rect_of(&h, &format!("01:00:12:05{}300", labels::SEPARATOR)).is_none());

    // Off the track: no hover tag.
    h.hover_at(Pos2::new(p.x, band_rect(size).top() - 40.0));
    h.run();
    h.run();
    assert!(rect_of(&h, "01:01:06:05").is_none());
}

#[test]
fn hover_time_follows_drop_frame_and_falls_back_to_clock() {
    let mut t = testing::normal_file().transport;
    assert_eq!(timeline::timecode_at(&t, 12.0), "01:00:12:05");
    assert_eq!(timeline::timecode_at(&t, 13.0), "01:00:13:05");
    // Before the first frame clamps to frame zero of the file.
    assert_eq!(timeline::timecode_at(&t, -50.0), "01:00:00:05");
    // Drop frame at 29.97: minute 1 starts at frame 2, minute 10 keeps frame 0.
    let rate = 30000.0 / 1001.0;
    t.timecode = "00:00:59;29".into();
    t.drop_frame = true;
    t.frame_rate = Some(rate);
    t.frame_number = Some(300);
    t.position = 300.0 / rate;
    assert_eq!(timeline::timecode_at(&t, 301.0 / rate), "00:01:00;02");
    t.timecode = "00:09:59;29".into();
    assert_eq!(timeline::timecode_at(&t, 301.0 / rate), "00:10:00;00");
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
    // The to-end readout follows the scrub too.
    assert!(rect_of(&h, &format!("{}00:00:48:00", labels::MINUS)).is_some());
    h.drop_at(end);
    h.run();
    h.run();
    assert!(rect_of(&h, &format!("01:00:12:05{}300", labels::SEPARATOR)).is_none());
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
    // Frame 300 at 00:00:12:00: timecode seconds are file seconds.
    vm.transport.timecode = "00:00:12:00".into();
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
fn to_end_readout_shows_runtime_over_the_time_left() {
    for size in [W1440, W1280] {
        let h = line(testing::normal_file(), size);
        let band = band_rect(size);
        let value = format!("{}00:01:48:00", labels::MINUS);
        let v = rect_of(&h, &value).unwrap_or_else(|| panic!("{:?}", texts(&h)));
        // The runtime takes the caption's place, over the time left.
        let c = rect_of(&h, "00:02:00:00").unwrap_or_else(|| panic!("{:?}", texts(&h)));
        assert!(rect_of(&h, labels::TO_END).is_none());
        assert_eq!(text_color(&h, &value), Some(theme::TEXT_MUTED));
        // Right-aligned, so the minus sign hangs left and the digits line up.
        assert!(c.bottom() <= v.top() + 1.0, "{c:?} {v:?}");
        assert!((c.right() - v.right()).abs() < 0.5, "{c:?} {v:?}");
        let cell = Rect::from_min_max(
            Pos2::new(
                band.right() - theme::SPACE_5 - theme::TIMELINE_TO_END_WIDTH,
                band.top(),
            ),
            Pos2::new(band.right() - theme::SPACE_5, band.bottom()),
        );
        // The longest value, HH:MM:SS:FF with the minus sign, fits its cell (the fit rule).
        assert!(
            cell.contains_rect(v) && cell.contains_rect(c),
            "{cell:?} {v:?}"
        );
        assert!(track(size).right() < cell.left());
        // The elapsed time left the band.
        assert!(!texts(&h).iter().any(|t| t == "00:12"));
    }
    // It follows the position, and without a frame rate counts whole seconds up.
    let mut vm = testing::normal_file();
    vm.transport.frame_rate = None;
    vm.transport.position = 3.5;
    let h = line(vm, W1440);
    assert!(
        rect_of(&h, &format!("{}00:01:57", labels::MINUS)).is_some(),
        "{:?}",
        texts(&h)
    );
    // 100 s at 29.97 is 2997 frames, so the count is 3 frames short of 100 s.
    let t = framed(NTSC_30, "", 100.0);
    assert_eq!(timeline::runtime_text(&t), "00:01:39:27");
    // No duration: nothing to count (the Empty state).
    let h = line(testing::empty(), W1440);
    assert!(texts(&h).is_empty(), "{:?}", texts(&h));
}

#[test]
fn ruler_labels_use_file_timecode() {
    let h = line(testing::normal_file(), W1440);
    let shown = texts(&h);
    // Ticks at whole timecode seconds, 30 s apart. The file starts at 01:00:00:05, so the first
    // tick is 01:00:30:00. The last label stays and takes the room of the one before it.
    for l in ["1:00:30", "1:01:00", "1:02:00"] {
        assert!(shown.iter().any(|t| t == l), "{l} in {shown:?}");
        assert_eq!(text_color(&h, l), Some(theme::TEXT_MUTED), "{l}");
    }
    // Without a timecode the labels are the time in the file.
    let mut vm = testing::normal_file();
    vm.transport.timecode.clear();
    let h = line(vm, W1440);
    let shown = texts(&h);
    for l in ["0:00", "0:30", "1:30"] {
        assert!(shown.iter().any(|t| t == l), "{l} in {shown:?}");
    }
    // The widest label never touches the next one at the narrowest window.
    let h = line(testing::normal_file(), W1280);
    let mut rects: Vec<Rect> = text_rects(&h)
        .into_iter()
        .filter(|(t, _)| t.starts_with("1:0") && !t.contains(labels::SEPARATOR))
        .map(|(_, r)| r)
        .collect();
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert!(rects.len() >= 3);
    for w in rects.windows(2) {
        assert!(w[0].right() < w[1].left(), "{w:?}");
    }
    assert!(
        rect_of(&h, "1:02:00").is_some(),
        "the end label stays at 1280: {:?}",
        texts(&h)
    );
}

fn event(kind: EventKind, channels: &[usize], start: f64, end: Option<f64>) -> FaultEvent {
    FaultEvent {
        kind,
        data: EventData {
            channels: channels.to_vec(),
            peak_db: Some(-0.04),
            frames: Some(12),
        },
        start,
        end,
    }
}

fn with_events(events: Vec<FaultEvent>) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.occurrences = group_occurrences(&events);
    vm.events = events;
    vm
}

/// Rectangles painted in `color` on the top edge of the track, 12 px high.
fn mark_rects(h: &Harness<Panel>, size: [f32; 2], color: Color32) -> Vec<Rect> {
    let t = track(size);
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r)
                if r.fill == color
                    && r.rect.top() == t.top()
                    && r.rect.height() == theme::TIMELINE_MARK_HEIGHT =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn fault_range_is_drawn_from_start_to_end() {
    let size = W1440;
    let vm = with_events(vec![
        event(EventKind::Clip, &[2], 30.0, Some(60.0)),
        event(EventKind::FramesMissingInFile, &[], 40.0, Some(50.0)),
    ]);
    let h = line(vm, size);
    let t = track(size);
    let red = mark_rects(&h, size, theme::LAMP_ERROR);
    assert_eq!(red.len(), 1, "{red:?}");
    assert!((red[0].left() - timeline::x_at(t, 30.0, 120.0)).abs() < 0.01);
    assert!((red[0].right() - timeline::x_at(t, 60.0, 120.0)).abs() < 0.01);
    let amber = mark_rects(&h, size, theme::LAMP_WARN);
    assert_eq!(amber.len(), 1, "{amber:?}");
    assert!((amber[0].left() - timeline::x_at(t, 40.0, 120.0)).abs() < 0.01);
    // Red draws over amber.
    let order = |color| {
        shapes(&h).into_iter().position(|s| matches!(s, Shape::Rect(r) if r.fill == color && r.rect.height() == theme::TIMELINE_MARK_HEIGHT))
    };
    assert!(order(theme::LAMP_ERROR) > order(theme::LAMP_WARN));
}

#[test]
fn fault_mark_is_at_least_4_px_wide() {
    let size = W1440;
    let vm = with_events(vec![
        event(EventKind::Clip, &[2], 30.0, Some(30.04)),
        event(EventKind::DecodeError, &[], 90.0, None),
    ]);
    let h = line(vm, size);
    let t = track(size);
    let marks = mark_rects(&h, size, theme::LAMP_ERROR);
    assert_eq!(marks.len(), 2, "{marks:?}");
    for r in &marks {
        assert_eq!(r.width(), theme::TIMELINE_MARK_MIN_WIDTH, "{r:?}");
    }
    // A fault of one frame is centered on its time.
    let x = timeline::x_at(t, 30.0, 120.0);
    assert!(marks.iter().any(|r| (r.center().x - x).abs() < 0.01));
    // A mark at the end of the file stays on the track.
    let vm = with_events(vec![event(EventKind::Clip, &[2], 120.0, Some(120.0))]);
    let h = line(vm, size);
    let marks = mark_rects(&h, size, theme::LAMP_ERROR);
    assert!(marks[0].right() <= t.right());
    // A bare mark of the older model has the same minimum.
    let mut vm = testing::normal_file();
    vm.marks = vec![Mark {
        seconds: 30.0,
        level: Level::Warning,
    }];
    let h = line(vm, size);
    assert_eq!(mark_rects(&h, size, theme::LAMP_ERROR)[0].width(), 4.0);
}

fn over_mark(size: [f32; 2], seconds: f64) -> Pos2 {
    let t = track(size);
    Pos2::new(timeline::x_at(t, seconds, 120.0), t.top() + 6.0)
}

#[test]
fn mark_hover_shows_kind_data_and_time() {
    let size = W1440;
    let vm = with_events(vec![
        event(EventKind::Clip, &[2], 30.0, Some(31.0)),
        event(EventKind::FramesMissingInFile, &[], 30.5, Some(30.6)),
    ]);
    let mut h = line(vm, size);
    assert!(!texts(&h).iter().any(|t| t == "CLIP"));
    h.hover_at(over_mark(size, 30.5));
    h.run();
    h.run();
    let shown = texts(&h);
    let want = [
        "CLIP",
        "CH 2  \u{2009}  \u{2212}0.0 dBFS  \u{2009}  12 FRAMES",
        "01:00:30:05 TO 01:00:31:05",
        "FRAMES MISSING IN FILE",
        "12 FRAMES",
    ];
    for w in want {
        assert!(shown.iter().any(|t| t == w), "{w} missing in {shown:?}");
    }
    // Warnings first, over the band.
    let at = |w: &str| rect_of(&h, w).unwrap();
    assert!(at("CLIP").top() < at("FRAMES MISSING IN FILE").top());
    assert!(at("CLIP").bottom() <= band_rect(size).top());
    // Off the marks the box closes.
    h.hover_at(over_mark(size, 80.0));
    h.run();
    h.run();
    assert!(!texts(&h).iter().any(|t| t == "CLIP"));
}

#[test]
fn mark_press_goes_to_its_start() {
    let size = W1440;
    let vm = with_events(vec![event(EventKind::Clip, &[2], 30.0, Some(60.0))]);
    let mut h = line(vm, size);
    let p = over_mark(size, 45.0);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    assert_eq!(h.state().actions.first(), Some(&Action::SeekTo(30.0)));
    // On the bare track the press seeks to the pointer.
    let mut h = line(
        with_events(vec![event(EventKind::Clip, &[2], 30.0, Some(60.0))]),
        size,
    );
    let t = track(size);
    let q = Pos2::new(timeline::x_at(t, 90.0, 120.0), t.center().y);
    h.hover_at(q);
    h.run();
    h.drag_at(q);
    h.run();
    assert!(
        matches!(h.state().actions.first(), Some(Action::SeekTo(s)) if (*s - 90.0).abs() < 0.01)
    );
}

fn clip_key() -> EventKey {
    EventKey {
        kind: EventKind::Clip,
        channels: vec![2],
    }
}

#[test]
fn mark_hover_highlights_sidebar_entry() {
    let size = W1440;
    let vm = with_events(vec![event(EventKind::Clip, &[2], 30.0, Some(31.0))]);
    let mut h = line(vm.clone(), size);
    assert_eq!(h.state().view.hovering_event, None);
    h.hover_at(over_mark(size, 30.5));
    h.run();
    assert_eq!(h.state().view.hovering_event, Some(clip_key()));

    // The sidebar draws the hovered entry with the hover fill and a 1 px outline.
    let region = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))).alarms;
    let mut side = harness(vm, size, |r| r.alarms, alarm_sidebar::show);
    side.run();
    let entry = side.get_by_label_contains("CLIP").rect();
    assert!(region.contains_rect(entry));
    assert!(!strokes_at(&side, entry).contains(&theme::ACCENT));
    side.state_mut().view.hovered_event = Some(clip_key());
    side.run();
    assert!(fills_at(&side, entry).contains(&theme::SURFACE_HOVER));
    assert!(strokes_at(&side, entry).contains(&theme::ACCENT));
    assert!(!strokes_at(&side, entry).contains(&theme::TEXT));
}

#[test]
fn entry_hover_highlights_its_marks() {
    let size = W1440;
    let vm = with_events(vec![
        event(EventKind::Clip, &[2], 30.0, Some(31.0)),
        event(EventKind::Clip, &[2], 90.0, Some(91.0)),
        event(EventKind::Clip, &[3], 60.0, Some(61.0)),
    ]);
    let mut h = line(vm.clone(), size);
    let outlined = |h: &Harness<Panel>| -> Vec<Rect> {
        shapes(h)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Rect(r)
                    if r.stroke.color == theme::ACCENT
                        && r.stroke.width == 1.0
                        && r.rect.height() == theme::TIMELINE_MARK_HEIGHT =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect()
    };
    assert!(outlined(&h).is_empty());
    h.state_mut().view.hovered_event = Some(clip_key());
    h.run();
    let marks = outlined(&h);
    assert_eq!(marks.len(), 2, "{marks:?}");
    let t = track(size);
    for s in [30.0, 90.0] {
        let x = timeline::x_at(t, s, 120.0);
        assert!(
            marks.iter().any(|r| (r.left() - x).abs() < 0.01),
            "{s}: {marks:?}"
        );
    }

    // The pointer on the sidebar entry names the event for the timeline.
    let mut side = harness(vm, size, |r| r.alarms, alarm_sidebar::show);
    side.run();
    let entry = side.get_by_label_contains("CH 2").rect();
    side.hover_at(entry.center());
    side.run();
    side.run();
    assert!(
        side.state().view.hovering_event.is_some(),
        "hover on an entry sets the shared value"
    );
}

#[test]
fn mark_hover_box_is_an_overlay() {
    let size = W1440;
    let vm = with_events(vec![event(EventKind::Clip, &[2], 30.0, Some(31.0))]);
    let mut h = line(vm, size);
    h.hover_at(over_mark(size, 30.5));
    h.run();
    h.run();
    let text = rect_of(&h, "CLIP").expect("no hover box");
    let overlay = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            Shape::Rect(r) if r.fill == theme::SURFACE_OVERLAY && r.rect.contains_rect(text) => {
                Some(r.clone())
            }
            _ => None,
        })
        .expect("hover box fill is not surface-overlay");
    assert_eq!(overlay.corner_radius, egui::CornerRadius::same(10));
    let rim = shapes(&h).into_iter().any(|s| {
        matches!(s, Shape::Rect(r)
        if r.rect == overlay.rect && r.stroke.color == theme::SHADOW_RIM && r.stroke.width == 1.0)
    });
    assert!(rim, "no 1 px shadow-rim");
    let shadow = shapes(&h).into_iter().any(|s| {
        matches!(s, Shape::Rect(r)
        if r.fill == theme::SHADOW_BLOCK && r.blur_width == 24.0
            && r.rect == overlay.rect.translate(vec2(0.0, 8.0)))
    });
    assert!(shadow, "no overlay shadow");
}

#[test]
fn player_drop_leaves_no_mark_on_the_timeline() {
    let size = W1440;
    let vm = with_events(vec![
        event(EventKind::Clip, &[2], 30.0, Some(31.0)),
        event(EventKind::PlayerDroppedFrames, &[], 70.0, Some(71.0)),
    ]);
    let h = line(vm, size);
    assert_eq!(mark_rects(&h, size, theme::LAMP_ERROR).len(), 1);
    assert!(mark_rects(&h, size, theme::LAMP_WARN).is_empty());
    assert!(mark_rects(&h, size, theme::TEXT_MUTED).is_empty());
}

// Typed IN and OUT (SPEC 7.7). `testing::normal_file` is 120 s at 25 fps.

use anyplay_ui::action::Action as Act;
use anyplay_ui::panels::timeline::{Point, Refusal, parse_point};

fn ranged(a: Option<f64>, b: Option<f64>) -> ViewModel {
    let mut vm = testing::normal_file();
    if let Some(a) = a {
        vm.range.set_in(a, 120.0);
    }
    if let Some(b) = b {
        vm.range.set_out(b, 120.0);
    }
    vm
}

/// A point inside the IN or OUT cap of the strip.
fn cap_point(vm: &ViewModel, point: Point) -> Pos2 {
    let band = band_rect(W1440);
    let tr = timeline::track_rect(band);
    let at = match point {
        Point::In => tr.left() + timeline::x_at(tr, vm.range.start(), 120.0) - tr.left() + 6.0,
        Point::Out => timeline::x_at(tr, vm.range.end(120.0), 120.0) - 6.0,
    };
    Pos2::new(at, band.top() + theme::TIMELINE_CAP_HEIGHT / 2.0)
}

fn click(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
    h.run();
}

fn field<'a>(h: &'a Harness<'_, Panel>) -> Option<egui_kittest::Node<'a>> {
    h.query_by_role(egui::accesskit::Role::TextInput)
}

fn type_and_return(h: &mut Harness<Panel>, text: &str) {
    field(h).expect("no field").type_text(text);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    h.run();
}

#[test]
fn click_on_in_cap_opens_a_timecode_field() {
    let vm = ranged(Some(30.0), Some(90.0));
    let p = cap_point(&vm, Point::In);
    let mut h = line(vm.clone(), W1440);
    assert!(field(&h).is_none());
    click(&mut h, p);
    let node = field(&h).expect("the click opened no field");
    // Filled with the point's timecode: the playhead's 01:00:12:05 at 12 s, so 30 s is 18 s on.
    assert_eq!(
        node.value().as_deref(),
        Some(timeline::timecode_at(&vm.transport, 30.0).as_str())
    );
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    assert!(
        h.ctx.egui_wants_keyboard_input(),
        "the field must hold the keys"
    );
}

#[test]
fn drag_on_in_cap_moves_the_point_and_opens_nothing() {
    let vm = ranged(Some(30.0), Some(90.0));
    let p = cap_point(&vm, Point::In);
    let mut h = line(vm, W1440);
    let to = Pos2::new(p.x + 80.0, p.y);
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.hover_at(to);
    h.run();
    h.run();
    h.drop_at(to);
    h.run();
    h.run();
    assert!(field(&h).is_none());
    let tr = timeline::track_rect(band_rect(W1440));
    let moved = f64::from(80.0 / tr.width()) * 120.0;
    let set = h
        .state()
        .actions
        .iter()
        .rev()
        .find_map(|a| match a {
            Act::SetIn(s) => Some(*s),
            _ => None,
        })
        .expect("no SetIn");
    // The grab point keeps its place in the cap, so the point moves as far as the pointer.
    assert!((set - 30.0 - moved).abs() <= 0.04, "IN at {set}");
}

#[test]
fn typed_timecode_sets_in_on_return() {
    let vm = ranged(None, Some(90.0));
    let want = timeline::timecode_at(&vm.transport, 40.0);
    let mut h = line(vm.clone(), W1440);
    click(&mut h, cap_point(&vm, Point::In));
    type_and_return(&mut h, &want);
    assert_eq!(h.state().actions, vec![Act::SetIn(40.0)]);
    assert!(field(&h).is_none(), "Return closes the field");
}

#[test]
fn typed_timecode_sets_out_on_return() {
    let vm = ranged(Some(10.0), None);
    let want = timeline::timecode_at(&vm.transport, 80.0);
    let mut h = line(vm.clone(), W1440);
    click(&mut h, cap_point(&vm, Point::Out));
    type_and_return(&mut h, &want);
    assert_eq!(h.state().actions, vec![Act::SetOut(80.0)]);
    assert!(field(&h).is_none());
}

#[test]
fn short_timecode_forms_are_accepted() {
    let vm = ranged(None, None);
    let t = &vm.transport;
    let r = &vm.range;
    // Position 12 s is 01:00:12:05. `SS:FF` keeps hours and minutes of the point (the file start).
    let start = timeline::timecode_at(t, 0.0);
    assert_eq!(start, "01:00:00:05");
    let ok = |text: &str| parse_point(t, r, Point::In, text);
    assert_eq!(ok("20:00"), Ok(Act::SetIn(20.0 - 5.0 / 25.0)));
    assert_eq!(ok("01:20:00"), Ok(Act::SetIn(80.0 - 5.0 / 25.0)));
    assert_eq!(ok("01:00:20:05"), Ok(Act::SetIn(20.0)));
    // Frames from the start of the file.
    assert_eq!(ok("+500"), Ok(Act::SetIn(20.0)));
    assert_eq!(ok("500f"), Ok(Act::SetIn(20.0)));
    assert_eq!(ok("500F"), Ok(Act::SetIn(20.0)));
    for bad in [
        "",
        "abc",
        "12",
        "+",
        "f",
        "1:2:3:4:5",
        "00:61",
        "00:00:00:25",
        "-5",
    ] {
        assert_eq!(ok(bad), Err(Refusal::NotATimecode), "{bad:?}");
    }
}

#[test]
fn drop_frame_timecode_is_parsed() {
    let mut vm = ranged(None, None);
    vm.transport.frame_rate = Some(30000.0 / 1001.0);
    vm.transport.drop_frame = true;
    vm.transport.duration = 1200.0;
    vm.transport.timecode = "00:00:10;00".into();
    vm.transport.position = 300.0 * 1001.0 / 30000.0;
    let (t, r) = (&vm.transport, &vm.range);
    let rate = 30000.0 / 1001.0;
    // 00:01:00;02 is frame 1800 of the day: one minute of drop-frame has 1798 frames.
    assert_eq!(
        parse_point(t, r, Point::In, "00:01:00;02"),
        Ok(Act::SetIn(1800.0 / rate))
    );
    assert_eq!(
        parse_point(t, r, Point::In, "00:10:00;00"),
        Ok(Act::SetIn(17982.0 / rate))
    );
    // The numbers that drop-frame skips do not exist.
    assert_eq!(
        parse_point(t, r, Point::In, "00:01:00;00"),
        Err(Refusal::NotATimecode)
    );
    assert_eq!(
        parse_point(t, r, Point::In, "00:01:00;01"),
        Err(Refusal::NotATimecode)
    );
    // The shown timecode of what was parsed is the typed one.
    assert_eq!(timeline::timecode_at(t, 1800.0 / rate), "00:01:00;02");
}

#[test]
fn in_after_out_is_refused_with_a_reason() {
    let vm = ranged(None, Some(60.0));
    let late = timeline::timecode_at(&vm.transport, 70.0);
    let mut h = line(vm.clone(), W1440);
    click(&mut h, cap_point(&vm, Point::In));
    type_and_return(&mut h, &late);
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    assert!(field(&h).is_some(), "a refusal keeps the field open");
    let (_, color) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::AFTER_OUT)
        .map(|(t, r)| (r, text_color(&h, &t).unwrap()))
        .expect("no reason text");
    assert_eq!(color, theme::now().status_warn);
    // OUT before IN, and the two ends of the file.
    let vm = ranged(Some(60.0), None);
    let (t, r) = (&vm.transport, &vm.range);
    assert_eq!(
        parse_point(t, r, Point::Out, &timeline::timecode_at(t, 30.0)),
        Err(Refusal::BeforeIn)
    );
    assert_eq!(
        parse_point(t, r, Point::Out, "+4000"),
        Err(Refusal::PastEnd)
    );
    assert_eq!(parse_point(t, r, Point::In, "+4000"), Err(Refusal::PastEnd));
    // The start and end of the file clear the point, as a drag to that end does.
    assert_eq!(parse_point(t, r, Point::In, "+0"), Ok(Act::ClearIn));
    assert_eq!(parse_point(t, r, Point::Out, "+3000"), Ok(Act::ClearOut));
}

// Frames as the time unit: every time on the ruler and in the tags is a whole frame.

const NTSC_60: f64 = 60000.0 / 1001.0;
const NTSC_30: f64 = 30000.0 / 1001.0;

/// A file at `rate` whose frame 0 is `start`, with the playhead on frame 0.
fn framed(rate: f64, start: &str, duration: f64) -> Transport {
    Transport {
        position: 0.0,
        duration,
        timecode: start.into(),
        drop_frame: start.contains(';'),
        frame_number: Some(0),
        frame_rate: Some(rate),
        ..testing::normal_file().transport
    }
}

/// The same file with the playhead on `frame`, at a time `part` of a frame past its start, as
/// mpv reports it near the end.
fn on_frame(t: &Transport, frame: u64, part: f64) -> Transport {
    let rate = t.frame_rate.unwrap();
    let start = Transport {
        position: 0.0,
        frame_number: Some(0),
        ..t.clone()
    };
    Transport {
        position: (frame as f64 + part) / rate,
        frame_number: Some(frame),
        timecode: timeline::timecode_at(&start, frame as f64 / rate),
        ..t.clone()
    }
}

#[test]
fn tick_at_two_seconds_reads_two_seconds_at_59_94() {
    let t = framed(NTSC_60, "00:00:00:00", 6.0);
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    let two = r
        .majors
        .iter()
        .find(|(s, _)| (s * NTSC_60 - 120.0).abs() < 1e-6)
        .unwrap_or_else(|| panic!("no tick on frame 120: {:?}", r.majors));
    assert_eq!(timeline::timecode_at(&t, two.0), "00:00:02:00");
    assert_eq!(two.1, "0:02");
    for (s, _) in &r.majors {
        let tc = timeline::timecode_at(&t, *s);
        assert!(tc.ends_with(":00"), "{tc} at {s}");
    }
    // Painted.
    let mut vm = testing::normal_file();
    vm.transport = t;
    let h = line(vm, W1440);
    let shown = texts(&h);
    assert!(shown.iter().any(|x| x == "0:02"), "{shown:?}");
    assert!(!shown.iter().any(|x| x.ends_with(":59")), "{shown:?}");
}

#[test]
fn ticks_sit_on_frame_starts() {
    for (rate, start) in [
        (24000.0 / 1001.0, "00:00:00:00"),
        (25.0, "01:00:00:05"),
        (NTSC_30, "00:00:00;00"),
        (NTSC_60, "10:00:00:00"),
        (50.0, "00:59:59:13"),
    ] {
        for duration in [0.4, 3.0, 13.0, 61.0, 250.0, 720.0, 4000.0] {
            let t = framed(rate, start, duration);
            for max in [2, 4, timeline::MAX_TICKS] {
                let r = timeline::ruler(&t, max);
                assert!(!r.majors.is_empty(), "{rate} {duration} {max}");
                assert!(
                    r.majors.len() <= max + 1,
                    "{rate} {duration}: {:?}",
                    r.majors
                );
                let all = r.majors.iter().map(|m| m.0).chain(r.minors.iter().copied());
                for s in all {
                    let frames = s * rate;
                    assert!(
                        (frames - frames.round()).abs() < 1e-6,
                        "{rate} fps, {duration} s: {s} is not a frame start"
                    );
                    assert!(s >= 0.0 && s <= duration + 1e-9, "{s} outside {duration}");
                }
                // The tick is on the first frame of its timecode second, or of its frame step.
                for (s, _) in &r.majors {
                    let tc = timeline::timecode_at(&t, *s);
                    let frame: f64 = tc[tc.len() - 2..].parse().unwrap();
                    let per_step = (r.step * rate.round()).round();
                    let drop_start = tc.contains(';') && frame < 3.0;
                    assert!(
                        drop_start || frame % per_step.max(1.0) == 0.0,
                        "{tc} step {}",
                        r.step
                    );
                }
            }
        }
    }
}

#[test]
fn last_frame_labels_match_the_first_frame_labels() {
    for (rate, start) in [
        (NTSC_60, "00:00:00:00"),
        (25.0, "01:00:00:05"),
        (NTSC_30, "00:59:00;02"),
    ] {
        let duration = 10.0;
        let first = framed(rate, start, duration);
        let last_frame = (duration * rate).round() as u64 - 1;
        // mpv clamps the time near the end, so it is not on the frame start.
        let last = on_frame(&first, last_frame, 0.7);
        assert_eq!(
            timeline::ruler(&first, timeline::MAX_TICKS),
            timeline::ruler(&last, timeline::MAX_TICKS),
            "{rate}"
        );
        // Also with no frame number from the player.
        let mut no_number = last.clone();
        no_number.frame_number = None;
        no_number.position = last_frame as f64 / rate + 0.3 / rate;
        assert_eq!(
            timeline::ruler(&first, timeline::MAX_TICKS),
            timeline::ruler(&no_number, timeline::MAX_TICKS),
            "{rate}"
        );
        // Painted: the same ruler labels on frame 0 and on the last frame.
        let ruler_texts = |t: Transport| {
            let mut vm = testing::normal_file();
            vm.transport = t;
            let h = line(vm, W1440);
            let band = track(W1440);
            text_rects(&h)
                .into_iter()
                .filter(|(_, r)| band.contains_rect(*r))
                .map(|(s, _)| s)
                .collect::<Vec<_>>()
        };
        let a = ruler_texts(first.clone());
        assert!(a.len() >= 3, "{a:?}");
        assert_eq!(a, ruler_texts(last), "{rate}");
    }
}

#[test]
fn timecode_at_does_not_depend_on_the_play_position() {
    for (rate, start) in [(25.0, "01:00:00:05"), (NTSC_30, "00:00:58;00")] {
        let base = framed(rate, start, 120.0);
        let probes: Vec<f64> = [0.0, 1.0, 2.0, 59.5, 60.0, 60.04, 119.99]
            .into_iter()
            .collect();
        let want: Vec<String> = probes
            .iter()
            .map(|s| timeline::timecode_at(&base, *s))
            .collect();
        for frame in [0u64, 1, 299, 1500, 2997] {
            for part in [0.0, 0.25, 0.7, 0.99] {
                let t = on_frame(&base, frame, part);
                let got: Vec<String> = probes
                    .iter()
                    .map(|s| timeline::timecode_at(&t, *s))
                    .collect();
                assert_eq!(got, want, "{rate} fps, playhead on {frame} + {part}");
            }
        }
    }
    // The frame that holds a time: 0.7 of the way into frame 50 is frame 50.
    let t = framed(25.0, "00:00:00:00", 10.0);
    assert_eq!(timeline::timecode_at(&t, 50.7 / 25.0), "00:00:02:00");
    assert_eq!(timeline::timecode_at(&t, 2.0), "00:00:02:00");
}

#[test]
fn timecode_across_midnight_does_not_depend_on_the_play_position() {
    for (rate, start) in [(25.0, "23:59:00:00"), (NTSC_30, "23:59:00;02")] {
        let base = framed(rate, start, 120.0);
        let probes = [0.0, 30.0, 59.0, 70.0, 119.0];
        let want = probes.map(|s| timeline::timecode_at(&base, s));
        assert_eq!(want[0], start);
        assert!(want[3].starts_with("00:00:"), "{want:?}");
        let ruler = timeline::ruler(&base, timeline::MAX_TICKS);
        for frame in [0u64, 1500, 1798, 1800, 2997] {
            let t = on_frame(&base, frame, 0.0);
            let got = probes.map(|s| timeline::timecode_at(&t, s));
            assert_eq!(got, want, "{rate} fps, playhead on {frame}");
            assert_eq!(timeline::ruler(&t, timeline::MAX_TICKS), ruler);
        }
    }
}

#[test]
fn typed_timecode_across_midnight_sets_the_point() {
    let r = Range::default();
    for (rate, start) in [(25.0, "23:59:00:00"), (NTSC_30, "23:59:00;02")] {
        let base = framed(rate, start, 120.0);
        for playhead in [0u64, 2500] {
            let t = on_frame(&base, playhead, 0.0);
            for frame in [750.0, 2250.0] {
                let text = timeline::timecode_at(&base, frame / rate);
                assert_eq!(
                    parse_point(&t, &r, Point::In, &text),
                    Ok(Act::SetIn(frame / rate)),
                    "{text}, playhead on {playhead}"
                );
            }
            let refused = |text: &str| parse_point(&t, &r, Point::In, text);
            assert_eq!(refused("23:58:10:00"), Err(Refusal::BeforeFile));
            assert_eq!(refused("00:10:00:00"), Err(Refusal::PastEnd));
        }
    }
    // A file inside one day: an earlier time stays before the file.
    let t = framed(25.0, "10:00:00:00", 120.0);
    assert_eq!(
        parse_point(&t, &r, Point::In, "09:00:00:00"),
        Err(Refusal::BeforeFile)
    );
}

/// A drop-frame timecode that names a number drop frame skips: frames under `drop` at the
/// start of a minute that is not a tenth minute.
fn is_dropped(tc: &str, drop: u64) -> bool {
    let f: Vec<u64> = tc.split([':', ';']).map(|p| p.parse().unwrap()).collect();
    f[2] == 0 && !f[1].is_multiple_of(10) && f[3] < drop
}

#[test]
fn drop_frame_ticks_skip_the_dropped_numbers() {
    // 12 min of timecode at 29.97 drop frame: majors every 2 min, at the first frame of each minute.
    let t = framed(NTSC_30, "00:00:00;00", 21580.0 / NTSC_30);
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    let labels: Vec<String> = r
        .majors
        .iter()
        .map(|m| timeline::timecode_at(&t, m.0))
        .collect();
    assert_eq!(
        labels,
        [
            "00:00:00;00",
            "00:02:00;02",
            "00:04:00;02",
            "00:06:00;02",
            "00:08:00;02",
            "00:10:00;00",
            "00:12:00;02"
        ]
    );
    // 00:01:00;02 is frame 1800, the frame after 00:00:59;29.
    let t = framed(NTSC_30, "00:00:00;00", 200.0);
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    let full = |t: &Transport, r: &timeline::Ruler| -> Vec<(f64, String)> {
        r.majors
            .iter()
            .map(|m| (m.0, timeline::timecode_at(t, m.0)))
            .collect()
    };
    let majors = full(&t, &r);
    let minute = majors
        .iter()
        .find(|m| m.1 == "00:01:00;02")
        .unwrap_or_else(|| panic!("{majors:?}"));
    assert!((minute.0 * NTSC_30 - 1800.0).abs() < 1e-6, "{}", minute.0);
    for (_, l) in &majors {
        assert!(!is_dropped(l, 2), "{l}");
    }
    // The label of that tick is the whole minute.
    assert!(r.majors.iter().any(|m| m.1 == "1:00"), "{:?}", r.majors);
    // 59.94 drop frame skips four numbers.
    let t = framed(NTSC_60, "00:00:30;00", 120.0);
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    let majors = full(&t, &r);
    assert!(majors.iter().any(|m| m.1 == "00:01:00;04"), "{majors:?}");
    for (_, l) in &majors {
        assert!(!is_dropped(l, 4), "{l}");
    }
}

#[test]
fn audio_only_file_keeps_whole_seconds() {
    let mut t = testing::normal_file().transport;
    t.frame_rate = None;
    t.frame_number = None;
    t.timecode.clear();
    t.duration = 13.0;
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    let labels: Vec<&str> = r.majors.iter().map(|m| m.1.as_str()).collect();
    assert_eq!(
        labels,
        ["0:00", "0:02", "0:04", "0:06", "0:08", "0:10", "0:12"]
    );
    for (s, _) in &r.majors {
        assert_eq!(s.fract(), 0.0, "{s}");
    }
    // The hover tag keeps the time in the file.
    assert_eq!(timeline::timecode_at(&t, 3.25), "00:00:03.250");
}

// Short stamps: a ruler label shows only the digits it needs.

fn ruler_labels(t: &Transport) -> Vec<String> {
    timeline::ruler(t, timeline::MAX_TICKS)
        .majors
        .into_iter()
        .map(|m| m.1)
        .collect()
}

/// The number of fields and the width of each field after the first.
fn shape(label: &str) -> Vec<usize> {
    let fields: Vec<&str> = label.split([':', ';']).collect();
    std::iter::once(fields.len())
        .chain(fields[1..].iter().map(|f| f.len()))
        .collect()
}

#[test]
fn ruler_drops_zero_leading_fields_for_a_short_file() {
    let t = framed(25.0, "00:00:00:00", 13.0);
    assert_eq!(
        ruler_labels(&t),
        ["0:00", "0:02", "0:04", "0:06", "0:08", "0:10", "0:12"]
    );
    let t = framed(25.0, "00:00:00:00", 240.0);
    let four = ruler_labels(&t);
    assert!(four.iter().all(|l| shape(l) == [2, 2]), "{four:?}");
    assert_eq!(four.first().map(String::as_str), Some("0:00"));
    assert_eq!(four.last().map(String::as_str), Some("4:00"));
    // Painted: no label repeats 00:00:.
    let mut vm = testing::normal_file();
    vm.transport = framed(25.0, "00:00:00:00", 13.0);
    let h = line(vm, W1440);
    let band = track(W1440);
    let painted: Vec<String> = text_rects(&h)
        .into_iter()
        .filter(|(_, r)| band.contains_rect(*r))
        .map(|(s, _)| s)
        .collect();
    assert!(painted.contains(&"0:12".to_owned()), "{painted:?}");
    assert!(!painted.iter().any(|l| l.starts_with("00:")), "{painted:?}");
}

#[test]
fn ruler_labels_share_one_shape() {
    for (rate, start, duration) in [
        (25.0, "00:00:00:00", 13.0),
        (25.0, "00:00:00:00", 240.0),
        (25.0, "00:00:50:00", 30.0),
        (25.0, "00:09:00:00", 120.0),
        (NTSC_30, "00:00:00;00", 900.0),
        (NTSC_60, "00:59:00:00", 180.0),
        (25.0, "00:00:00:00", 0.6),
        (25.0, "01:00:00:00", 0.6),
    ] {
        let t = framed(rate, start, duration);
        for max in [2, 4, timeline::MAX_TICKS] {
            let r = timeline::ruler(&t, max);
            let shapes: Vec<Vec<usize>> = r.majors.iter().map(|m| shape(&m.1)).collect();
            assert!(
                shapes.windows(2).all(|w| w[0] == w[1]),
                "{start} {duration}: {:?}",
                r.majors
            );
        }
    }
    // A file with no timecode too.
    let mut t = testing::normal_file().transport;
    t.timecode.clear();
    t.frame_rate = None;
    t.duration = 4000.0;
    let l = ruler_labels(&t);
    assert!(l.windows(2).all(|w| shape(&w[0]) == shape(&w[1])), "{l:?}");
}

#[test]
fn ruler_shows_hours_only_past_an_hour() {
    let t = framed(25.0, "01:00:00:00", 3600.0);
    let l = ruler_labels(&t);
    assert_eq!(l.first().map(String::as_str), Some("1:00:00"));
    assert_eq!(l.last().map(String::as_str), Some("2:00:00"));
    assert!(l.iter().all(|x| shape(x) == [3, 2, 2]), "{l:?}");
    // A file that runs past an hour shows hours on every label.
    let t = framed(25.0, "00:59:00:00", 180.0);
    let l = ruler_labels(&t);
    assert!(l.contains(&"0:59:00".to_owned()), "{l:?}");
    assert!(l.contains(&"1:00:00".to_owned()), "{l:?}");
    // Under an hour, no hours field.
    let t = framed(25.0, "00:10:00:00", 1800.0);
    let l = ruler_labels(&t);
    assert_eq!(l.first().map(String::as_str), Some("10:00"));
    assert!(l.iter().all(|x| shape(x) == [2, 2]), "{l:?}");
    // No timecode: the time in the file, the same way.
    let mut t = testing::normal_file().transport;
    t.timecode.clear();
    t.frame_rate = None;
    t.duration = 7200.0;
    let l = ruler_labels(&t);
    assert_eq!(l.first().map(String::as_str), Some("0:00:00"));
    assert_eq!(l.last().map(String::as_str), Some("2:00:00"));
}

#[test]
fn ruler_shows_frames_only_below_one_second_steps() {
    // Half a second at 25 fps: 5 frame steps, as seconds, colon, two-digit frames.
    let t = framed(25.0, "00:00:00:00", 0.5);
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    assert!(r.step < 1.0, "{}", r.step);
    let l: Vec<&str> = r.majors.iter().map(|m| m.1.as_str()).collect();
    assert_eq!(l, ["0:00", "0:05", "0:10"]);
    // From 2 s 15 f.
    let t = framed(25.0, "00:00:02:15", 0.4);
    let l = ruler_labels(&t);
    assert_eq!(l.first().map(String::as_str), Some("2:15"), "{l:?}");
    // Drop frame keeps its separator.
    let t = framed(NTSC_30, "00:00:05;00", 0.5);
    let l = ruler_labels(&t);
    assert!(l.iter().all(|x| x.contains(';')), "{l:?}");
    // Past the first minute a label with frames is the full timecode: M:SS:FF reads as H:MM:SS.
    let t = framed(25.0, "01:00:00:00", 0.5);
    let l = ruler_labels(&t);
    assert_eq!(l.first().map(String::as_str), Some("01:00:00:00"), "{l:?}");
    // Whole-second steps never show frames.
    for (rate, d) in [(25.0, 3.0), (NTSC_60, 13.0), (25.0, 600.0)] {
        let t = framed(rate, "00:00:00:00", d);
        let r = timeline::ruler(&t, timeline::MAX_TICKS);
        assert!(r.step >= 1.0);
        assert!(
            r.majors.iter().all(|m| shape(&m.1) == [2, 2]),
            "{:?}",
            r.majors
        );
    }
}

#[test]
fn playhead_tag_keeps_full_timecode() {
    let mut vm = testing::normal_file();
    vm.transport = framed(25.0, "00:00:00:00", 13.0);
    let h = scrubbing(vm.clone(), W1440, 0.5);
    let tag = texts(&h)
        .into_iter()
        .find(|t| t.contains(labels::SEPARATOR))
        .expect("the playhead tag");
    let tc = tag.split(labels::SEPARATOR).next().unwrap();
    assert_eq!(tc.len(), 11, "{tag}");
    assert!(tc.starts_with("00:00:0"), "{tag}");
    // The hover tag.
    let mut h = line(vm.clone(), W1440);
    h.hover_at(at_fraction(W1440, 0.25));
    h.run();
    assert!(
        texts(&h)
            .iter()
            .any(|t| t.len() == 11 && t.starts_with("00:00:03:")),
        "{:?}",
        texts(&h)
    );
    // The to-end readout and the IN field.
    let h = line(vm.clone(), W1440);
    assert!(
        texts(&h).contains(&"00:00:13:00".to_owned()),
        "{:?}",
        texts(&h)
    );
    let t = &vm.transport;
    assert_eq!(
        timeline::CapField::new(t, &Range::default(), t.duration, Point::In).text,
        "00:00:00:00"
    );
}

#[test]
fn more_labels_fit_with_short_stamps() {
    // The fullscreen band is narrow at 1280: the old rule measured "00:00:00:00" for every label.
    let t = framed(25.0, "00:00:00:00", 13.0);
    // A mono face: each digit and colon is one cell, plus the arrow and its gap.
    let cell = theme::METER_SCALE.size * 0.6;
    let width_of = |s: &str| s.chars().count() as f32 * cell + 8.0;
    let old = width_of("00:00:00:00");
    for width in [420.0_f32, 560.0] {
        let room =
            ((width / (old + theme::SPACE_4)).floor() as usize).clamp(2, timeline::MAX_TICKS);
        let before = timeline::ruler(&t, room).majors.len();
        let after = timeline::fitted_ruler(width, &t, width_of).majors.len();
        assert!(after > before, "{width}: {after} labels, {before} before");
    }
    // Painted at the narrowest window, every label still has room.
    let mut vm = testing::normal_file();
    vm.transport = t;
    let h = line(vm, W1280);
    let band = track(W1280);
    let mut rects: Vec<Rect> = text_rects(&h)
        .into_iter()
        .filter(|(_, r)| band.contains_rect(*r))
        .map(|(_, r)| r)
        .collect();
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert!(rects.len() >= 7, "{rects:?}");
    for w in rects.windows(2) {
        assert!(w[0].right() < w[1].left(), "{w:?}");
    }
}

#[test]
fn stream_no_signal_beside_silent_audio_shows_one_range_and_a_frame_ruler() {
    // The app makes no event for a silent channel, so the meters say NO SIGNAL and the
    // timeline has only the stream range.
    let size = W1440;
    let mut vm = with_events(vec![event(EventKind::StreamNoSignal, &[], 2.0, Some(5.0))]);
    for c in &mut vm.audio.channels {
        c.silent = true;
    }
    vm.transport = framed(NTSC_60, "00:00:00:00", 13.0);
    let h = line(vm, size);
    let t = track(size);
    let red = mark_rects(&h, size, theme::LAMP_ERROR);
    assert_eq!(red.len(), 1, "{red:?}");
    assert!((red[0].left() - timeline::x_at(t, 2.0, 13.0)).abs() < 0.01);
    assert!((red[0].right() - timeline::x_at(t, 5.0, 13.0)).abs() < 0.01);
    assert!(mark_rects(&h, size, theme::LAMP_WARN).is_empty());
    // The ruler: short stamps on whole frames.
    let r = timeline::ruler(&framed(NTSC_60, "00:00:00:00", 13.0), timeline::MAX_TICKS);
    for (s, label) in &r.majors {
        let frames = s * NTSC_60;
        assert!(
            (frames - frames.round()).abs() < 1e-6,
            "{s} is not a frame start"
        );
        assert_eq!(shape(label), [2, 2], "{label}");
    }
    let painted: Vec<String> = text_rects(&h)
        .into_iter()
        .filter(|(_, r)| t.contains_rect(*r))
        .map(|(s, _)| s)
        .collect();
    assert!(painted.contains(&"0:12".to_owned()), "{painted:?}");
    assert!(!painted.iter().any(|l| l.starts_with("00:")), "{painted:?}");
}

/// The kittest node rect of a labelled widget, such as an X beside a flag.
fn labelled_rect(h: &Harness<Panel>, label: &str) -> Option<Rect> {
    h.query_by_label(label).map(|n| n.rect())
}

#[test]
fn last_frame_at_59_94_stamps_agree_and_x_icons_stay_inside() {
    // 600 whole frames: the last is 00:00:09:59.
    let first = framed(NTSC_60, "00:00:00:00", 600.0 / NTSC_60);
    let last_frame = 599;
    let last = on_frame(&first, last_frame, 0.7);
    let stamp = last.timecode.clone();
    assert_eq!(stamp, "00:00:09:59");
    let mut vm = testing::normal_file();
    vm.transport = last.clone();
    // IN on the first frame, OUT on the playhead, as I and O set them.
    vm.range.set_in(0.0, last.duration);
    vm.range.set_out(last.position, last.duration);

    // The IN and OUT fields agree with the playhead and the ruler.
    let field = |p| timeline::CapField::new(&last, &vm.range, last.duration, p).text;
    assert_eq!(field(Point::Out), stamp);
    assert_eq!(field(Point::In), "00:00:00:00");
    assert_eq!(timeline::timecode_at(&last, last.position), stamp);

    // Each ruler label is its tick's timecode, short.
    let r = timeline::ruler(&last, timeline::MAX_TICKS);
    assert_eq!(r, timeline::ruler(&first, timeline::MAX_TICKS));
    for (s, label) in &r.majors {
        let tc = timeline::timecode_at(&last, *s);
        let fields: Vec<&str> = tc.split(':').collect();
        assert_eq!(fields[3], "00", "{tc}");
        let m: u32 = fields[1].parse().unwrap();
        assert_eq!(*label, format!("{m}:{}", fields[2]), "{tc}");
    }

    // The playhead tag of a scrub to the end names the last frame.
    let h = scrubbing(vm.clone(), W1440, 1.0);
    let tag = texts(&h)
        .into_iter()
        .find(|t| t.contains(labels::SEPARATOR))
        .expect("the playhead tag");
    assert_eq!(
        tag,
        format!("{stamp}{}{last_frame}", labels::SEPARATOR),
        "a scrub to the end shows the last frame"
    );

    // Both X icons sit inside the timeline, in the window band and in the compact band.
    let h = line(vm.clone(), W1440);
    let band = band_rect(W1440);
    for label in [labels::RESET_IN, labels::RESET_OUT] {
        let x = labelled_rect(&h, label).unwrap_or_else(|| panic!("{label}"));
        assert!(band.contains_rect(x), "{label} {x:?} outside {band:?}");
    }
    let compact = |ui: &mut egui::Ui, cx: &mut anyplay_ui::shell::Cx, rect: Rect| {
        timeline::show_with(ui, cx, rect, true)
    };
    let mut h = harness(vm, W1280, |r| r.timeline, compact);
    h.run();
    let band = band_rect(W1280);
    for label in [labels::RESET_IN, labels::RESET_OUT] {
        let x = labelled_rect(&h, label).unwrap_or_else(|| panic!("{label}"));
        assert!(
            band.contains_rect(x),
            "compact {label} {x:?} outside {band:?}"
        );
    }
}

#[test]
fn a_rounded_container_duration_ends_on_the_last_frame() {
    // 100 frames at 23.976 with the duration rounded to the millisecond: 100.004 frames.
    let rate = 24000.0 / 1001.0;
    let t = framed(rate, "00:00:00:00", 4.171);
    let last = timeline::timecode_at(&t, 99.0 / rate);
    assert_eq!(timeline::frame_timecode_at(&t, 4.171), last);
    assert_eq!(timeline::frame_timecode_at(&t, 9.0), last);
}

#[test]
fn typed_time_without_a_timecode_is_file_time() {
    let mut vm = ranged(None, None);
    vm.transport.timecode.clear();
    vm.transport.duration = 7200.0;
    for rate in [None, Some(25.0)] {
        vm.transport.frame_rate = rate;
        let ok = |text: &str| parse_point(&vm.transport, &vm.range, Point::In, text);
        for (text, seconds) in [
            ("20", 20.0),
            ("01:20", 80.0),
            ("1:02:03", 3723.0),
            ("20.5", 20.5),
            ("20.25", 20.25),
            ("01:20.125", 80.125),
        ] {
            match ok(text) {
                Ok(Act::SetIn(s)) => assert!((s - seconds).abs() < 1e-9, "{text}: {s}"),
                other => panic!("{text}: {other:?}"),
            }
        }
        for bad in ["", "abc", "1:2:3:4", "20.1234", "100", "-5", "+500", "1::2"] {
            assert_eq!(ok(bad), Err(Refusal::NotATimecode), "{bad:?}");
        }
    }
}

#[test]
fn typed_timecode_before_the_file_is_refused() {
    let vm = ranged(None, None);
    let (t, r) = (&vm.transport, &vm.range);
    // The file starts at 01:00:00:05.
    for point in [Point::In, Point::Out] {
        assert_eq!(
            parse_point(t, r, point, "00:59:59:00"),
            Err(Refusal::BeforeFile),
            "{point:?}"
        );
    }
    // OUT on the first frame leaves no frame to play.
    assert_eq!(
        parse_point(t, r, Point::Out, "01:00:00:05"),
        Err(Refusal::BeforeFile)
    );
}

#[test]
fn timecode_wraps_at_midnight() {
    let mut vm = ranged(None, None);
    vm.transport.timecode = "23:59:50:00".into();
    vm.transport.position = 0.0;
    vm.transport.frame_number = Some(0);
    let at = |s: f64| timeline::timecode_at(&vm.transport, s);
    assert_eq!(at(9.96), "23:59:59:24");
    assert_eq!(at(10.0), "00:00:00:00");
    assert_eq!(at(71.0), "00:01:01:00");
}

#[test]
fn ruler_marks_an_approximate_timecode() {
    let mut t = framed(25.0, "~01:00:00:00", 10.0);
    let all = ruler_labels(&t);
    assert!(
        !all.is_empty() && all.iter().all(|l| l.starts_with('~')),
        "{all:?}"
    );
    t.timecode = "01:00:00:00".into();
    let all = ruler_labels(&t);
    assert!(all.iter().all(|l| !l.starts_with('~')), "{all:?}");
}

/// The boxes of the marks are kept between frames, so new events, a new length and a new track
/// must each give what a first draw gives.
#[test]
fn marks_follow_the_events_and_the_track() {
    let clips = |n: usize| -> Vec<FaultEvent> {
        (0..n)
            .map(|i| event(EventKind::Clip, &[2], 5.0 * i as f64, None))
            .collect()
    };
    let mut h = line(with_events(clips(3)), W1440);
    let mut same_as_new = |vm: ViewModel, size: [f32; 2]| {
        h.state_mut().vm = vm.clone();
        h.set_size(vec2(size[0], size[1]));
        h.run();
        let kept = mark_rects(&h, size, theme::LAMP_ERROR);
        assert!(!kept.is_empty());
        assert_eq!(kept, mark_rects(&line(vm, size), size, theme::LAMP_ERROR));
        kept.len()
    };
    assert_eq!(same_as_new(with_events(clips(3)), W1440), 3);
    assert_eq!(same_as_new(with_events(clips(5)), W1440), 5);
    let mut moved = with_events(clips(5));
    moved.events[4].start = 100.0;
    assert_eq!(same_as_new(moved.clone(), W1440), 5);
    moved.transport.duration = 240.0;
    assert_eq!(same_as_new(moved.clone(), W1440), 5);
    assert_eq!(same_as_new(moved, [1280.0, 720.0]), 5);
}

/// A view with no events draws the marks of the view model, which are kept between frames too.
#[test]
fn marks_with_no_events_follow_the_view() {
    let mark = |seconds| Mark {
        seconds,
        level: Level::Warning,
    };
    let vm = |seconds: &[f64]| ViewModel {
        marks: seconds.iter().copied().map(mark).collect(),
        ..with_events(Vec::new())
    };
    let mut h = line(vm(&[5.0]), W1440);
    h.run();
    for seconds in [&[5.0][..], &[20.0], &[5.0, 20.0]] {
        h.state_mut().vm = vm(seconds);
        h.run();
        let kept = mark_rects(&h, W1440, theme::LAMP_ERROR);
        assert_eq!(kept.len(), seconds.len());
        let new = line(vm(seconds), W1440);
        assert_eq!(kept, mark_rects(&new, W1440, theme::LAMP_ERROR));
    }
}

/// The picture starts 3 s after the sound, so frame 0 is at 3 s.
#[test]
fn a_late_picture_counts_from_its_first_frame() {
    let t = Transport {
        position: 3.0,
        first_frame: 3.0,
        ..framed(25.0, "01:00:00:00", 7.0)
    };
    assert_eq!(timeline::timecode_at(&t, 3.0), "01:00:00:00");
    assert_eq!(timeline::timecode_at(&t, 4.04), "01:00:01:01");
    assert_eq!(timeline::frame_timecode_at(&t, 7.0), "01:00:03:24");
    // Nothing is on screen before the first frame.
    assert_eq!(timeline::timecode_at(&t, 1.0), "01:00:00:00");
    let r = timeline::ruler(&t, timeline::MAX_TICKS);
    assert!(!r.majors.is_empty());
    for (s, _) in &r.majors {
        assert!(*s >= 3.0, "{:?}", r.majors);
        let tc = timeline::timecode_at(&t, *s);
        if r.step >= 1.0 {
            assert!(tc.ends_with(":00"), "{tc} at {s}");
        }
    }
    let typed = |text: &str| parse_point(&t, &Range::default(), Point::In, text);
    for text in ["01:00:01:00", "+25", "25f"] {
        match typed(text) {
            Ok(Act::SetIn(s)) => assert!((s - 4.0).abs() < 1e-9, "{text}: {s}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    assert_eq!(typed("00:59:59:00"), Err(Refusal::BeforeFile));
}

/// A damaged header can give any number. The search for the step must end.
#[test]
fn an_enormous_duration_gives_a_ruler_at_once() {
    let day = 86_400.0;
    // The same steps as before for the lengths that exist.
    for (days, steps) in [(1.0, 1.0), (1.9, 1.0), (2.0, 2.0), (30.0, 16.0)] {
        assert_eq!(timeline::tick_step(days * day), steps * 21_600.0, "{days}");
    }
    for duration in [1e9, 1e15, 1e18, f64::MAX] {
        assert!(timeline::ticks(duration).len() <= timeline::MAX_TICKS + 1);
        let mut t = framed(25.0, "00:00:00:00", 10.0);
        t.duration = duration;
        assert!(timeline::ruler(&t, timeline::MAX_TICKS).majors.len() <= timeline::MAX_TICKS + 1);
    }
}

//! The analyze graph of SPEC 7.8 and 8: size, labeled axes, the hover crosshair with stats, the
//! play-position crosshair, and the audio lines.
mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::tabs;
use anyplay_ui::widgets::graph;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape, epaint::ColorMode};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 2400.0];
/// The graph height before ticket 112.
const OLD_HEIGHT: f32 = 96.0;
const DURATION: usize = 120;

fn measured(buckets: usize) -> Measured {
    Measured {
        bit_rate_graph: vec![
            (0..buckets).map(|i| 70.0 + (i % 7) as f32).collect(),
            (0..buckets).map(|i| 1.5 + (i % 3) as f32 * 0.1).collect(),
        ],
        rows: Vec::new(),
    }
}

fn file_vm(seconds: usize, position: f64, playing: bool) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.file.measured = Some(measured(seconds));
    vm.transport.position = position;
    vm.transport.duration = seconds as f64;
    vm.transport.playing = playing;
    // Frame 0 at 00:00:00:00, so timecode seconds are file seconds.
    vm.transport.timecode = "00:00:00:00".into();
    vm.transport.frame_number = Some(0);
    vm
}

fn show<'a>(vm: ViewModel, tab: Tab) -> Harness<'a, Panel> {
    let mut h = harness(vm, SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = tab;
    h.run();
    h
}

fn series(name: &str, n: usize, base: f32) -> GraphSeries {
    GraphSeries {
        name: name.into(),
        start_s: 0.0,
        step_s: 0.1,
        values: (0..n).map(|i| base - (i % 10) as f32).collect(),
    }
}

fn audio_vm(channels: usize) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.audio.channel_peaks = (1..=channels).map(|c| (c, -3.0, true)).collect();
    vm.tabs.audio.peak_series = (1..=channels)
        .map(|c| series(&labels::ch(c), 1200, -6.0))
        .collect();
    vm.tabs.audio.momentary_series = vec![series("CH 1+2", 1200, -23.0)];
    vm
}

/// The box of the graph: the one filled rectangle of the graph height.
fn graph_rect(h: &Harness<'_, Panel>) -> Rect {
    shapes(h)
        .into_iter()
        .find_map(|s| match s {
            Shape::Rect(r)
                if r.fill == theme::SURFACE_BASE
                    && (r.rect.height() - theme::GRAPH_HEIGHT).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("a graph")
}

/// The plot inside the box, from the tokens.
fn plot_of(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            rect.left() + theme::GRAPH_AXIS_Y_WIDTH,
            rect.top() + theme::SPACE_5,
        ),
        Pos2::new(
            rect.right() - theme::SPACE_5,
            rect.bottom() - theme::GRAPH_AXIS_X_HEIGHT,
        ),
    )
}

/// The data lines. The faint raw maxima under smoothed lines are in the edge color and not counted.
fn line_count(h: &Harness<'_, Panel>) -> usize {
    shapes(h)
        .into_iter()
        .filter(|s| matches!(s, Shape::Path(p) if !p.closed && matches!(p.stroke.color, ColorMode::Solid(c) if c != theme::EDGE)))
        .count()
}

/// Vertical lines of one color that run the whole plot height, in paint order.
fn crosshairs(h: &Harness<'_, Panel>, plot: Rect, color: Color32) -> Vec<(usize, f32)> {
    shapes(h)
        .into_iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            Shape::LineSegment { points, stroke }
                if stroke.color == color
                    && (points[0].x - points[1].x).abs() < 0.01
                    && (points[0].y - plot.top()).abs() < 0.5
                    && (points[1].y - plot.bottom()).abs() < 0.5 =>
            {
                Some((i, points[0].x))
            }
            _ => None,
        })
        .collect()
}

fn is_time(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() >= 8
        && b[2] == b':'
        && b[5] == b':'
        && [0, 1, 3, 4, 6, 7].iter().all(|&i| b[i].is_ascii_digit())
}

#[test]
fn analyze_graph_is_larger_than_before() {
    const { assert!(theme::GRAPH_HEIGHT >= 2.0 * OLD_HEIGHT) };
    let h = show(file_vm(DURATION, 12.0, false), Tab::File);
    assert!(graph_rect(&h).height() >= 2.0 * OLD_HEIGHT);
}

#[test]
fn graph_axes_have_labels_and_units() {
    let h = show(file_vm(DURATION, 12.0, false), Tab::File);
    let t = texts(&h);
    assert!(t.iter().any(|x| x == labels::MBPS), "the value unit: {t:?}");
    assert!(
        t.iter().filter(|x| is_time(x)).count() >= 3,
        "time labels: {t:?}"
    );
    assert!(t.iter().any(|x| x == "0"), "a value label");

    let h = show(audio_vm(2), Tab::Audio);
    let t = texts(&h);
    assert!(t.iter().any(|x| x == labels::DBFS), "{t:?}");
    assert!(t.iter().any(|x| x == labels::LUFS), "{t:?}");
    assert!(t.iter().any(|x| x == "\u{2212}30"), "a level label: {t:?}");
}

#[test]
fn hover_crosshair_shows_stats_at_the_point() {
    let mut h = show(file_vm(DURATION, 12.0, false), Tab::File);
    let plot = plot_of(graph_rect(&h));
    // 30.5 s of 120.
    let x = plot.left() + plot.width() * (30.5 / DURATION as f32);
    h.hover_at(Pos2::new(x, plot.center().y));
    h.run();
    let t = texts(&h);
    let stats = t
        .iter()
        .find(|x| x.starts_with("00:00:30:1"))
        .unwrap_or_else(|| panic!("no stats: {t:?}"));
    assert!(stats.contains(&labels::track_name(1)) || stats.contains(&labels::track_name(2)));
    assert!(stats.ends_with(labels::MBPS), "{stats}");
    assert!(
        !crosshairs(&h, plot, theme::TEXT).is_empty(),
        "the hover crosshair"
    );
}

#[test]
fn audio_over_time_names_the_channel_in_the_stats() {
    let mut h = show(audio_vm(3), Tab::Audio);
    let rect = graph_rect(&h);
    let plot = plot_of(rect);
    h.hover_at(Pos2::new(plot.center().x, plot.center().y));
    h.run();
    let t = texts(&h);
    assert!(
        t.iter()
            .any(|x| x.contains("CH ") && x.ends_with(labels::DBFS)),
        "{t:?}"
    );
}

#[test]
fn audio_series_have_one_line_per_channel() {
    for channels in [1, 2, 6] {
        let h = show(audio_vm(channels), Tab::Audio);
        // One momentary line more.
        assert_eq!(line_count(&h), channels + 1, "{channels} channels");
    }
}

#[test]
fn play_crosshair_follows_the_playhead() {
    let mut xs = Vec::new();
    for position in [12.0, 60.0] {
        let h = show(file_vm(DURATION, position, false), Tab::File);
        let plot = plot_of(graph_rect(&h));
        let c = crosshairs(&h, plot, theme::TEXT_MUTED);
        assert_eq!(c.len(), 1, "one play crosshair at {position}");
        let want = plot.left() + plot.width() * (position as f32 / DURATION as f32);
        assert!((c[0].1 - want).abs() < 1.0, "{} vs {want}", c[0].1);
        xs.push(c[0].1);
    }
    assert!(xs[1] > xs[0]);
}

#[test]
fn hover_crosshair_draws_over_the_play_crosshair() {
    let mut h = show(file_vm(DURATION, 30.0, false), Tab::File);
    let plot = plot_of(graph_rect(&h));
    h.hover_at(Pos2::new(plot.left() + plot.width() * 0.5, plot.center().y));
    h.run();
    let play = crosshairs(&h, plot, theme::TEXT_MUTED);
    let hover = crosshairs(&h, plot, theme::TEXT);
    assert_eq!((play.len(), hover.len()), (1, 1));
    assert!(hover[0].0 > play[0].0, "the hover crosshair paints later");
}

#[test]
fn time_axis_follows_the_video_while_playing() {
    let (a, b) = graph::time_window(600.0, 300.0, true);
    assert_eq!((a, b), (270.0, 330.0));
    assert_eq!(graph::time_window(600.0, 300.0, false), (0.0, 600.0));
    assert_eq!(graph::time_window(600.0, 5.0, true), (0.0, 60.0));
    assert_eq!(graph::time_window(600.0, 599.0, true), (540.0, 600.0));
    assert_eq!(graph::time_window(30.0, 10.0, true), (0.0, 30.0));

    let labels_of = |h: &Harness<'_, Panel>| -> Vec<String> {
        texts(h).into_iter().filter(|x| is_time(x)).collect()
    };
    let stopped = show(file_vm(600, 300.0, false), Tab::File);
    let l = labels_of(&stopped);
    assert_eq!(
        (l.first().unwrap().as_str(), l.last().unwrap().as_str()),
        ("00:00:00:00", "00:10:00:00")
    );
    let playing = show(file_vm(600, 300.0, true), Tab::File);
    let l = labels_of(&playing);
    assert_eq!(
        (l.first().unwrap().as_str(), l.last().unwrap().as_str()),
        ("00:04:30:00", "00:05:30:00")
    );
    // The play crosshair is in the middle of the window.
    let plot = plot_of(graph_rect(&playing));
    let c = crosshairs(&playing, plot, theme::TEXT_MUTED);
    assert!((c[0].1 - plot.center().x).abs() < 1.0);
}

/// The points of every line and of the raw maxima, in paint order.
fn paths(h: &Harness<'_, Panel>) -> Vec<Vec<Pos2>> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Path(p) if !p.closed => Some(p.points.clone()),
            _ => None,
        })
        .collect()
}

/// The lines are kept between frames, so new values, a new smoothing and a new size must each give
/// what a first draw gives.
#[test]
fn graph_lines_follow_the_values_and_the_size() {
    let mut vm = testing::normal_file();
    vm.tabs.audio.channel_peaks = vec![(1, -3.0, true)];
    vm.tabs.audio.peak_series = vec![series("CH 1", 1200, -20.0)];
    let mut h = show(vm.clone(), Tab::Audio);
    let mut check = |vm: &ViewModel, size: [f32; 2]| {
        h.state_mut().vm = vm.clone();
        h.set_size(egui::vec2(size[0], size[1]));
        h.run();
        let mut fresh = harness(vm.clone(), size, |r| r.tabs, tabs::show);
        fresh.state_mut().view.tab = Tab::Audio;
        fresh.run();
        let kept = paths(&h);
        assert!(!kept.is_empty());
        assert_eq!(kept, paths(&fresh));
    };
    check(&vm, SIZE);
    // A gap is NaN, which is not equal to itself: it must not hide a change beside it.
    vm.tabs.audio.peak_series[0].values[600] = f32::NAN;
    check(&vm, SIZE);
    vm.tabs.audio.peak_series[0].values[601] = -50.0;
    check(&vm, SIZE);
    vm.settings.smoothing = Smoothing::High;
    check(&vm, SIZE);
    vm.settings.smoothing = Smoothing::Off;
    check(&vm, SIZE);
    vm.tabs.audio.peak_series[0].step_s = 0.05;
    check(&vm, SIZE);
    check(&vm, [1280.0, 2000.0]);
}

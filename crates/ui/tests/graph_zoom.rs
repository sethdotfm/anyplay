//! Zoom and smoothing of the analyze graphs (SPEC 8): the wheel and a pinch zoom the time axis
//! about the pointer, a drag pans, a double click shows the whole file, the graphs of a tab share
//! one window, and SMOOTH changes only the drawn line.
mod common;

use anyplay_ui::action::{Action, Setting};
use anyplay_ui::model::*;
use anyplay_ui::panels::tabs;
use anyplay_ui::panels::timeline::Frames;
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::widgets::graph;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Rect, Shape, TouchPhase,
    epaint::ColorMode, vec2,
};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 2400.0];
/// Seconds of the test file: 1200 values at 100 ms.
const DURATION: f64 = 120.0;
const POINTS: usize = 1200;

fn series(name: &str, base: f32) -> GraphSeries {
    GraphSeries {
        name: name.into(),
        start_s: 0.0,
        step_s: 0.1,
        values: (0..POINTS).map(|i| base - (i % 10) as f32).collect(),
    }
}

fn audio_vm() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.duration = DURATION;
    vm.transport.position = 0.0;
    vm.transport.playing = false;
    // Frame 0 at 00:00:00:00, so timecode seconds are file seconds.
    vm.transport.timecode = "00:00:00:00".into();
    vm.transport.frame_number = Some(0);
    vm.tabs.audio.channel_peaks = vec![(1, -3.0, true), (2, -3.0, true)];
    vm.tabs.audio.peak_series = vec![series("CH 1", -6.0), series("CH 2", -9.0)];
    vm.tabs.audio.momentary_series = vec![series("CH 1+2", -23.0)];
    vm
}

/// The default step of 0.25 s is longer than the 0.3 s of a double click.
fn panel<'a>(vm: ViewModel, tab: Tab) -> Harness<'a, Panel> {
    sized(vm, tab, SIZE)
}

fn sized<'a>(vm: ViewModel, tab: Tab, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(0.02)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            anyplay_ui::fonts::install(ctx);
        })
        .build_ui_state(
            |ui, panel: &mut Panel| {
                let rect = Regions::of(ui.ctx().content_rect()).tabs;
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    tabs::show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm,
                view: ViewState::default(),
                actions: Vec::new(),
            },
        );
    h.state_mut().view.tab = tab;
    h.run();
    h
}

fn owner(h: &Harness<'_, Panel>) -> (Session, String) {
    (h.state().vm.session, h.state().vm.top_bar.path.clone())
}

fn window(h: &Harness<'_, Panel>, tab: Tab) -> Option<(f64, f64)> {
    let (s, p) = owner(h);
    graph::zoom_of(&h.ctx, tab, (s, &p)).window
}

fn set_window(h: &mut Harness<'_, Panel>, tab: Tab, w: Option<(f64, f64)>) {
    let (s, p) = owner(h);
    graph::set_zoom(&h.ctx, tab, (s, &p), GraphZoom { window: w });
    h.run();
}

/// The graph boxes, top to bottom.
fn graph_rects<S>(h: &Harness<'_, S>) -> Vec<Rect> {
    let mut r: Vec<Rect> = shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r)
                if r.fill == theme::SURFACE_BASE
                    && (r.rect.height() - theme::GRAPH_HEIGHT).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    r.sort_by(|a, b| a.top().total_cmp(&b.top()));
    r
}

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

fn x_at(plot: Rect, shown: (f64, f64), t: f64) -> f32 {
    plot.left() + ((t - shown.0) / (shown.1 - shown.0)) as f32 * plot.width()
}

/// `HH:MM:SS` or `HH:MM:SS.t` in seconds.
/// Seconds of a time label: `HH:MM:SS`, or a 25 fps `HH:MM:SS:FF` that starts at zero.
fn seconds(text: &str) -> Option<f64> {
    let b = text.as_bytes();
    if b.len() < 8 || b[2] != b':' || b[5] != b':' {
        return None;
    }
    let h: f64 = text[0..2].parse().ok()?;
    let m: f64 = text[3..5].parse().ok()?;
    let (s, f): (f64, f64) = match text[6..].split_once(':') {
        Some((s, f)) => (s.parse().ok()?, f.parse().ok()?),
        None => (text[6..].parse().ok()?, 0.0),
    };
    Some(h * 3600.0 + m * 60.0 + s + f / 25.0)
}

/// The five time labels under one graph, left to right.
fn time_labels(h: &Harness<'_, Panel>, rect: Rect) -> Vec<f64> {
    let plot = plot_of(rect);
    let mut out: Vec<(f32, f64)> = shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) if rect.contains(t.pos) && t.pos.y >= plot.bottom() => {
                seconds(t.galley.text()).map(|v| (t.pos.x, v))
            }
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, v)| v).collect()
}

/// The time range text in the corner of a graph, if it shows.
fn corner_text(h: &Harness<'_, Panel>, rect: Rect) -> Option<(String, egui::Color32, Pos2)> {
    shapes(h).into_iter().find_map(|s| match s {
        Shape::Text(t) if rect.contains(t.pos) && t.galley.text().contains('\u{2013}') => Some((
            t.galley.text().to_owned(),
            t.galley.job.sections[0].format.color,
            t.pos,
        )),
        _ => None,
    })
}

fn wheel(h: &mut Harness<'_, Panel>, at: Pos2, notches: f32) {
    h.hover_at(at);
    h.run();
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, notches),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    // egui spreads a wheel step over several frames.
    h.run_steps(40);
}

fn pinch(h: &mut Harness<'_, Panel>, at: Pos2, factor: f32) {
    h.hover_at(at);
    h.run();
    h.event(Event::Zoom(factor));
    h.run();
}

fn drag(h: &mut Harness<'_, Panel>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    for f in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(from + (to - from) * f);
        h.run();
    }
    h.drop_at(to);
    h.run();
}

fn double_click(h: &mut Harness<'_, Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    for _ in 0..2 {
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.step();
    }
    h.run();
}

/// Data lines and the raw maxima under them, as point lists.
fn paths(h: &Harness<'_, Panel>, inside: Rect) -> (Vec<Vec<Pos2>>, Vec<Vec<Pos2>>) {
    let (mut lines, mut raw) = (Vec::new(), Vec::new());
    for s in shapes(h) {
        if let Shape::Path(p) = s
            && !p.closed
            && p.points.iter().all(|q| inside.expand(2.0).contains(*q))
            && let ColorMode::Solid(c) = p.stroke.color
        {
            if c == theme::EDGE {
                raw.push(p.points.clone());
            } else {
                lines.push(p.points.clone());
            }
        }
    }
    (lines, raw)
}

#[test]
fn graph_wheel_zooms_time_around_the_pointer() {
    let mut h = panel(audio_vm(), Tab::Audio);
    let rect = graph_rects(&h)[0];
    let plot = plot_of(rect);
    assert_eq!(window(&h, Tab::Audio), None);
    let t = 30.0;
    let at = Pos2::new(x_at(plot, (0.0, DURATION), t), plot.center().y);
    wheel(&mut h, at, 3.0);
    let (a, b) = window(&h, Tab::Audio).expect("zoomed in");
    assert!(b - a < DURATION * 0.85, "narrower: {a}..{b}");
    // The time under the pointer stays under the pointer.
    let under = a + (b - a) * f64::from((at.x - plot.left()) / plot.width());
    assert!((under - t).abs() < 0.2, "{under} vs {t}");
    // The wheel zooms, it does not scroll the tab.
    assert_eq!(graph_rects(&h)[0], rect);
    let l = time_labels(&h, rect);
    assert!(l.len() >= 3, "{l:?}");
    let last = l[l.len() - 1];
    assert!((l[0] - a).abs() < 1.0 && (last - b).abs() < 1.0, "{l:?}");

    // Zooming back out returns to the whole file, not past it.
    wheel(&mut h, at, -30.0);
    assert_eq!(window(&h, Tab::Audio), None);

    // The narrowest zoom is 2 s of 100 ms values, kept inside the file.
    wheel(
        &mut h,
        Pos2::new(plot.right() - 1.0, plot.center().y),
        200.0,
    );
    let (a, b) = window(&h, Tab::Audio).expect("zoomed in");
    assert!(((b - a) - 2.0).abs() < 1e-6, "{a}..{b}");
    assert!(b <= DURATION + 1e-9);
    // The bit rate graph has 1 s values: it stops at 20 points.
    let mut vm = testing::normal_file();
    vm.tabs.file.measured = Some(Measured {
        bit_rate_graph: vec![(0..120).map(|i| 50.0 + (i % 5) as f32).collect()],
        rows: Vec::new(),
    });
    vm.transport.duration = DURATION;
    let mut f = panel(vm, Tab::File);
    let plot = plot_of(graph_rects(&f)[0]);
    wheel(&mut f, plot.center(), 200.0);
    let (a, b) = window(&f, Tab::File).expect("zoomed in");
    assert!(((b - a) - 20.0).abs() < 1e-6, "{a}..{b}");
}

#[test]
fn graph_wheel_zooms_and_does_not_scroll_the_tab() {
    // A short window, so the AUDIO tab scrolls.
    let size = [1440.0, 1500.0];
    let mut h = sized(audio_vm(), Tab::Audio, size);
    let tabs = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))).tabs;
    // Scroll the tab over its rows, until the first graph shows whole.
    wheel(&mut h, tabs.center_top() + vec2(0.0, 80.0), -6.0);
    let rect = graph_rects(&h)[0];
    assert!(tabs.contains_rect(rect), "{rect:?} in {tabs:?}");
    let plot = plot_of(rect);
    wheel(&mut h, plot.center(), 2.0);
    assert!(window(&h, Tab::Audio).is_some());
    assert_eq!(graph_rects(&h)[0], rect, "the tab did not scroll");
    wheel(&mut h, plot.center(), -1.0);
    assert_eq!(
        graph_rects(&h)[0],
        rect,
        "a zoom out while zoomed does not scroll"
    );
    // A scroll that carries the graph under the pointer goes on scrolling and does not zoom.
    wheel(&mut h, plot.center(), -40.0);
    let rect = graph_rects(&h)[0];
    wheel(
        &mut h,
        Pos2::new(rect.center().x, rect.bottom() + 10.0),
        3.0,
    );
    assert!(
        graph_rects(&h)[0].top() > rect.top() + 20.0,
        "the tab scrolled"
    );
    assert_eq!(
        window(&h, Tab::Audio),
        None,
        "the graph that moved in did not zoom"
    );
    let rect = graph_rects(&h)[0];
    let plot = plot_of(rect);
    // At the whole file a zoom out cannot zoom: the tab scrolls, so the graphs are no trap.
    wheel(&mut h, plot.center(), -40.0);
    assert_eq!(window(&h, Tab::Audio), None);
    wheel(&mut h, plot.center(), -2.0);
    assert!(graph_rects(&h)[0].top() < rect.top(), "the tab scrolled");
}

#[test]
fn graph_zoom_stops_where_thinned_points_are_4_px_wide() {
    // A long file thinned to 4000 values of 0.9 s.
    let step = 0.9;
    let line = graph::Line {
        name: "CH 1".into(),
        start_s: 0.0,
        step_s: step,
        values: &[],
        thinned: true,
    };
    let min = graph::min_span(&[line], 1000.0);
    assert!((min - step * 1000.0 / 4.0).abs() < 1e-9, "{min}");
    let plain = graph::Line {
        name: "CH 1".into(),
        start_s: 0.0,
        step_s: 0.1,
        values: &[],
        thinned: false,
    };
    assert_eq!(graph::min_span(&[plain], 1000.0), 2.0);
}

#[test]
fn graph_pinch_zooms_like_the_wheel() {
    let mut wheeled = panel(audio_vm(), Tab::Audio);
    let plot = plot_of(graph_rects(&wheeled)[0]);
    let at = Pos2::new(x_at(plot, (0.0, DURATION), 80.0), plot.center().y);
    wheel(&mut wheeled, at, 4.0);
    let by_wheel = window(&wheeled, Tab::Audio).unwrap();

    let mut pinched = panel(audio_vm(), Tab::Audio);
    pinch(&mut pinched, at, 1.1_f32.powi(4));
    let by_pinch = window(&pinched, Tab::Audio).unwrap();
    assert!(
        (by_wheel.0 - by_pinch.0).abs() < 0.05 && (by_wheel.1 - by_pinch.1).abs() < 0.05,
        "{by_wheel:?} vs {by_pinch:?}"
    );
    // A pinch out goes back to the whole file.
    pinch(&mut pinched, at, 0.25);
    assert_eq!(window(&pinched, Tab::Audio), None);
    // A pinch outside the plot does nothing.
    pinch(
        &mut pinched,
        Pos2::new(plot.left() - 20.0, plot.center().y),
        2.0,
    );
    assert_eq!(window(&pinched, Tab::Audio), None);
}

#[test]
fn graph_drag_pans_and_stops_at_the_file_ends() {
    let mut h = panel(audio_vm(), Tab::Audio);
    let plot = plot_of(graph_rects(&h)[0]);
    // A drag on the whole file changes nothing.
    drag(&mut h, plot.center(), plot.center() + vec2(200.0, 0.0));
    assert_eq!(window(&h, Tab::Audio), None);

    set_window(&mut h, Tab::Audio, Some((40.0, 60.0)));
    // A quarter of the plot to the left shows 5 s later.
    drag(
        &mut h,
        plot.center(),
        plot.center() - vec2(plot.width() / 4.0, 0.0),
    );
    let (a, b) = window(&h, Tab::Audio).unwrap();
    assert!((a - 45.0).abs() < 0.1 && (b - 65.0).abs() < 0.1, "{a}..{b}");
    // Far to the right stops at the start of the file, and keeps the span.
    drag(
        &mut h,
        plot.left_center() + vec2(5.0, 0.0),
        plot.right_center() + vec2(400.0, 0.0),
    );
    drag(
        &mut h,
        plot.left_center() + vec2(5.0, 0.0),
        plot.right_center() + vec2(400.0, 0.0),
    );
    let (a, b) = window(&h, Tab::Audio).unwrap();
    assert!(a.abs() < 1e-9 && (b - 20.0).abs() < 1e-6, "{a}..{b}");
    // Far to the left stops at the end.
    for _ in 0..4 {
        drag(
            &mut h,
            plot.right_center() - vec2(5.0, 0.0),
            plot.left_center() - vec2(400.0, 0.0),
        );
    }
    let (a, b) = window(&h, Tab::Audio).unwrap();
    assert!(
        (a - 100.0).abs() < 1e-6 && (b - DURATION).abs() < 1e-6,
        "{a}..{b}"
    );
    // The pure helper agrees.
    assert_eq!(graph::pan_by((10.0, 30.0), -50.0, DURATION), (0.0, 20.0));
    assert_eq!(graph::pan_by((10.0, 30.0), 500.0, DURATION), (100.0, 120.0));
}

#[test]
fn graph_double_click_shows_the_whole_file() {
    let mut h = panel(audio_vm(), Tab::Audio);
    let rect = graph_rects(&h)[0];
    set_window(&mut h, Tab::Audio, Some((70.0, 100.0)));
    assert_eq!(time_labels(&h, rect).first().copied(), Some(70.0));
    double_click(&mut h, plot_of(rect).center());
    assert_eq!(window(&h, Tab::Audio), None);
    let l = time_labels(&h, rect);
    assert_eq!((l[0], l[l.len() - 1]), (0.0, DURATION), "{l:?}");
    assert!(corner_text(&h, rect).is_none());
}

#[test]
fn graphs_in_one_tab_share_the_time_window() {
    let mut h = panel(audio_vm(), Tab::Audio);
    let rects = graph_rects(&h);
    assert_eq!(rects.len(), 2, "sample peak and momentary loudness");
    // Zoom on the lower graph: the upper one follows.
    let plot = plot_of(rects[1]);
    wheel(
        &mut h,
        Pos2::new(x_at(plot, (0.0, DURATION), 90.0), plot.center().y),
        5.0,
    );
    let upper = time_labels(&h, rects[0]);
    let lower = time_labels(&h, rects[1]);
    assert_eq!(upper, lower);
    assert!(upper[upper.len() - 1] - upper[0] < DURATION, "{upper:?}");
    // The play crosshair and the data sit at the same x in both.
    let (upper_lines, _) = paths(&h, plot_of(rects[0]));
    let (lower_lines, _) = paths(&h, plot_of(rects[1]));
    let first_x = |l: &Vec<Vec<Pos2>>| l.iter().flatten().map(|p| p.x).fold(f32::MAX, f32::min);
    assert!((first_x(&upper_lines) - first_x(&lower_lines)).abs() < 0.01);
    // A pan on the upper graph moves the lower one too.
    let before = window(&h, Tab::Audio).unwrap();
    let p = plot_of(rects[0]);
    drag(&mut h, p.center(), p.center() + vec2(100.0, 0.0));
    let after = window(&h, Tab::Audio).unwrap();
    assert!(after.0 < before.0);
    assert_eq!(time_labels(&h, rects[0]), time_labels(&h, rects[1]));
    // The FILE tab keeps its own window.
    assert_eq!(window(&h, Tab::File), None);
}

#[test]
fn zoomed_graph_shows_its_time_range() {
    let mut h = panel(audio_vm(), Tab::Audio);
    let rect = graph_rects(&h)[0];
    assert!(corner_text(&h, rect).is_none(), "nothing at the whole file");
    set_window(&mut h, Tab::Audio, Some((70.0, 100.0)));
    let (text, color, pos) = corner_text(&h, rect).expect("the range");
    assert_eq!(text, labels::time_range("00:01:10:00", "00:01:40:00"));
    assert_eq!(text, "00:01:10:00 \u{2013} 00:01:40:00");
    assert_eq!(color, theme::TEXT_MUTED);
    // Top right, above the plot.
    assert!(
        pos.y < plot_of(rect).top() && pos.x > rect.center().x,
        "{pos:?}"
    );
    // A short window shows whole frames: 70.25 s and 72.75 s snap to frames 1756 and 1819.
    set_window(&mut h, Tab::Audio, Some((70.25, 72.75)));
    let (text, ..) = corner_text(&h, rect).unwrap();
    assert_eq!(text, "00:01:10:06 \u{2013} 00:01:12:19");
    // Another file starts at the whole file, and so does the same file opened again.
    h.state_mut().vm.top_bar.path = "/synthetic/other.mov".into();
    h.run();
    assert_eq!(window(&h, Tab::Audio), None);
    assert!(corner_text(&h, rect).is_none());
    set_window(&mut h, Tab::Audio, Some((70.0, 100.0)));
    h.state_mut().vm.tabs.audio = AudioTab::default();
    h.run();
    h.state_mut().vm.tabs.audio = audio_vm().tabs.audio;
    h.run();
    assert_eq!(
        window(&h, Tab::Audio),
        None,
        "a new scan starts at the whole file"
    );
}

#[test]
fn graph_zoom_resets_while_another_tab_shows() {
    // Close and open the same file again from the FILE tab.
    let mut h = panel(audio_vm(), Tab::Audio);
    set_window(&mut h, Tab::Audio, Some((70.0, 100.0)));
    h.state_mut().view.tab = Tab::File;
    h.run();
    let full = h.state().vm.clone();
    h.state_mut().vm = ViewModel::default();
    h.run();
    h.state_mut().vm = full.clone();
    h.state_mut().view.tab = Tab::Audio;
    h.run();
    assert_eq!(window(&h, Tab::Audio), None, "close and open");

    // ANALYZE FILE again from the FILE tab: the old results go before the new ones come.
    set_window(&mut h, Tab::Audio, Some((70.0, 100.0)));
    h.state_mut().view.tab = Tab::File;
    h.run();
    h.state_mut().vm.tabs.audio = AudioTab::default();
    h.run();
    h.state_mut().vm = full;
    h.state_mut().view.tab = Tab::Audio;
    h.run();
    assert_eq!(window(&h, Tab::Audio), None, "a new scan");

    // The FILE tab's zoom too, while AUDIO shows.
    let mut vm = audio_vm();
    vm.tabs.file.measured = Some(Measured {
        bit_rate_graph: vec![vec![50.0; 120]],
        rows: Vec::new(),
    });
    let mut h = panel(vm, Tab::Audio);
    set_window(&mut h, Tab::File, Some((10.0, 40.0)));
    let full = h.state().vm.clone();
    h.state_mut().vm.tabs.file.measured = None;
    h.run();
    h.state_mut().vm = full;
    h.run();
    assert_eq!(window(&h, Tab::File), None);
}

/// A 25 fps file whose frame 0 is 00:00:00:00.
fn zero_based() -> Transport {
    let mut t = testing::normal_file().transport;
    t.timecode = "00:00:00:00".into();
    t.frame_number = Some(0);
    t.position = 0.0;
    t
}

/// One graph alone, `width` points wide, zoomed to `window`.
fn lone_graph<'a>(width: f32, window: (f64, f64)) -> Harness<'a, ()> {
    let values: Vec<f32> = (0..POINTS).map(|i| -20.0 - (i % 10) as f32).collect();
    Harness::builder()
        .with_size([width, 400.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            anyplay_ui::fonts::install(ctx);
        })
        .build_ui(move |ui| {
            let frames = Frames::of(&zero_based());
            // A window on frame starts already, so the graph does not move it and repaint.
            let mut zoom = GraphZoom {
                window: frames.map(|f| graph::snap_window(window, &f, DURATION)),
            };
            graph::show(
                ui,
                &graph::Graph {
                    lines: vec![graph::Line {
                        name: "CH 1".into(),
                        start_s: 0.0,
                        step_s: 0.1,
                        values: &values,
                        thinned: false,
                    }],
                    axis: graph::Axis {
                        unit: labels::DBFS,
                        min: -60.0,
                        max: 0.0,
                    },
                    duration: DURATION,
                    position: None,
                    playing: false,
                    smoothing: Smoothing::Low,
                    frames,
                },
                &mut zoom,
            );
        })
}

#[test]
fn graph_time_labels_never_overlap() {
    for width in [300.0, 380.0, 460.0, 560.0, 900.0] {
        let mut h = lone_graph(width, (70.25, 72.75));
        h.run();
        let rect = graph_rects(&h)[0];
        let plot = plot_of(rect);
        let mut boxes: Vec<(Rect, String)> = shapes(&h)
            .into_iter()
            .filter_map(|s| match s {
                Shape::Text(t) if t.pos.y >= plot.bottom() => {
                    Some((t.visual_bounding_rect(), t.galley.text().to_owned()))
                }
                _ => None,
            })
            .collect();
        boxes.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
        // The two ends always show.
        assert_eq!(boxes.first().unwrap().1, "00:01:10:06", "{width}");
        assert_eq!(boxes.last().unwrap().1, "00:01:12:19", "{width}");
        for w in boxes.windows(2) {
            assert!(w[0].0.right() < w[1].0.left(), "{width}: {:?}", w);
        }
        if width >= 900.0 {
            assert_eq!(boxes.len(), 5, "all five fit");
        }
    }
}

#[test]
fn smoothing_defaults_to_low() {
    assert_eq!(Smoothing::default(), Smoothing::Low);
    assert_eq!(Settings::default().smoothing, Smoothing::Low);
    assert_eq!(Smoothing::Low.window_s(), 1.0);
    assert_eq!(Smoothing::High.window_s(), 5.0);
    assert_eq!(graph::smoothing_points(0.1, 1.0), 11);
    assert_eq!(graph::smoothing_points(0.1, 5.0), 51);
    assert_eq!(
        graph::smoothing_points(1.0, 1.0),
        1,
        "LOW leaves 1 s bit rate values as they are"
    );
    assert_eq!(graph::smoothing_points(0.1, 0.0), 1);
    assert_eq!(graph::smoothing_points(0.0, 1.0), 1);

    // The row shows OFF, LOW and HIGH with LOW latched, and a press asks for the setting.
    let mut h = panel(audio_vm(), Tab::Audio);
    let t = texts(&h);
    for l in [labels::SMOOTH, labels::OFF, labels::LOW, labels::HIGH] {
        assert!(t.iter().any(|x| x == l), "{l}: {t:?}");
    }
    h.get_by_label(labels::HIGH).click();
    h.run();
    assert!(
        h.state()
            .actions
            .contains(&Action::SetSetting(Setting::Smoothing(Smoothing::High))),
        "{:?}",
        h.state().actions
    );
    assert_eq!(text_color(&h, labels::LOW), Some(theme::TEXT_ON_LATCH));
}

#[test]
fn smoothing_never_crosses_a_gap() {
    let nan = f32::NAN;
    let v = [0.0, 0.0, 0.0, nan, 10.0, 10.0, 10.0, 10.0];
    let s = graph::smoothed(&v, 5);
    assert_eq!(&s[..3], &[0.0, 0.0, 0.0]);
    assert!(s[3].is_nan(), "the gap stays a gap");
    assert_eq!(&s[4..], &[10.0, 10.0, 10.0, 10.0]);
    // A ramp stays a ramp to its ends: the window narrows there and stays centered.
    let ramp: Vec<f32> = (0..9).map(|i| i as f32).collect();
    assert_eq!(graph::smoothed(&ramp, 5), ramp);
    // A gap at either end, and one point alone.
    let s = graph::smoothed(&[nan, 4.0, nan, 1.0, 3.0, nan], 3);
    assert!(s[0].is_nan() && s[2].is_nan() && s[5].is_nan());
    assert_eq!((s[1], s[3], s[4]), (4.0, 1.0, 3.0));
    assert_eq!(graph::smoothed(&[], 11), Vec::<f32>::new());
    // One point is no smoothing.
    assert_eq!(graph::smoothed(&[1.0, 5.0, 2.0], 1), vec![1.0, 5.0, 2.0]);

    // Drawn: no line, smoothed or raw, reaches over a gap from 30 s to 40 s.
    let mut vm = audio_vm();
    for s in &mut vm.tabs.audio.peak_series {
        for v in &mut s.values[300..400] {
            *v = f32::NAN;
        }
    }
    for smoothing in Smoothing::ALL {
        vm.settings.smoothing = smoothing;
        let h = panel(vm.clone(), Tab::Audio);
        let plot = plot_of(graph_rects(&h)[0]);
        let (lines, raw) = paths(&h, plot);
        let (g0, g1) = (
            x_at(plot, (0.0, DURATION), 30.05) + 0.5,
            x_at(plot, (0.0, DURATION), 39.95) - 0.5,
        );
        for path in lines.iter().chain(&raw) {
            assert!(
                path.iter().all(|p| p.x < g0 || p.x > g1),
                "{smoothing:?}: a point in the gap"
            );
            assert!(
                path.windows(2).all(|w| !(w[0].x < g0 && w[1].x > g1)),
                "{smoothing:?}: a segment over the gap"
            );
        }
        // Two runs for each channel line.
        assert!(lines.len() >= 4, "{smoothing:?}: {}", lines.len());
    }
}

#[test]
fn smoothing_leaves_stats_and_peaks_raw() {
    let spike_at = 600;
    let mut vm = audio_vm();
    vm.tabs.audio.peak_series = vec![GraphSeries {
        name: "CH 1".into(),
        start_s: 0.0,
        step_s: 0.1,
        values: (0..POINTS)
            .map(|i| if i == spike_at { -2.0 } else { -40.0 })
            .collect(),
    }];
    vm.tabs.audio.channel_peaks = vec![(1, -2.0, true)];
    let y_of = |plot: Rect, v: f32| plot.bottom() - (v + 60.0) / 60.0 * plot.height();

    for smoothing in Smoothing::ALL {
        vm.settings.smoothing = smoothing;
        let mut h = panel(vm.clone(), Tab::Audio);
        let rect = graph_rects(&h)[0];
        let plot = plot_of(rect);
        let (lines, raw) = paths(&h, plot);
        let top =
            |paths: &[Vec<Pos2>]| paths.iter().flatten().map(|p| p.y).fold(f32::MAX, f32::min);
        let spike_y = y_of(plot, -2.0);
        if smoothing == Smoothing::Off {
            assert!(raw.is_empty(), "no raw line without smoothing");
            assert!((top(&lines) - spike_y).abs() < 0.5);
        } else {
            // The smoothed line flattens the spike; the raw maxima under it still reach it.
            assert!(top(&lines) > spike_y + 10.0, "{smoothing:?}");
            assert!((top(&raw) - spike_y).abs() < 0.5, "{smoothing:?}");
        }
        // The stats at the spike give the raw value.
        let x = x_at(plot, (0.0, DURATION), 60.05);
        h.hover_at(Pos2::new(x, spike_y));
        h.run();
        let t = texts(&h);
        assert!(
            t.iter()
                .any(|x| x.starts_with("00:01:00:0") && x.ends_with("\u{2212}2.0 dBFS")),
            "{smoothing:?}: {t:?}"
        );
        // The whole-file sample peak row is the scan's value.
        assert!(t.iter().any(|x| x == "\u{2212}2.0 dBFS"), "{t:?}");
    }
}

/// The texts under the plot of a graph: its time labels.
fn axis_texts(h: &Harness<'_, Panel>, rect: Rect) -> Vec<String> {
    let plot = plot_of(rect);
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) if rect.contains(t.pos) && t.pos.y >= plot.bottom() => {
                Some(t.galley.text().to_owned())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn graph_axis_shows_no_decimal_seconds() {
    let mut h = panel(audio_vm(), Tab::Audio);
    let rect = graph_rects(&h)[0];
    for w in [
        None,
        Some((70.0, 100.0)),
        Some((70.25, 72.75)),
        Some((0.0, 2.0)),
    ] {
        set_window(&mut h, Tab::Audio, w);
        let axis = axis_texts(&h, rect);
        assert!(axis.len() >= 2, "{w:?}: {axis:?}");
        for t in &axis {
            assert!(!t.contains('.'), "{w:?}: {t}");
            assert_eq!(t.matches(':').count(), 3, "{w:?}: timecode {t}");
        }
        if let Some((text, ..)) = corner_text(&h, rect) {
            assert!(!text.contains('.'), "{text}");
        }
    }
    // The stats under the pointer give a timecode too.
    let plot = plot_of(rect);
    h.hover_at(Pos2::new(plot.center().x, plot.center().y));
    h.run();
    let stats = texts(&h)
        .into_iter()
        .find(|t| t.contains('\n'))
        .expect("the stats box");
    let time = stats.lines().next().unwrap();
    assert!(
        !time.contains('.') && time.matches(':').count() == 3,
        "{stats}"
    );

    // Audio only: whole seconds, and a short window never repeats a label.
    let mut vm = audio_vm();
    vm.transport.frame_rate = None;
    vm.transport.frame_number = None;
    vm.transport.timecode.clear();
    let mut h = panel(vm, Tab::Audio);
    set_window(&mut h, Tab::Audio, Some((70.25, 72.75)));
    let axis = axis_texts(&h, rect);
    assert_eq!(axis, ["00:01:11", "00:01:12"], "{axis:?}");
    let (text, ..) = corner_text(&h, rect).unwrap();
    assert_eq!(text, "00:01:10 \u{2013} 00:01:12");
}

#[test]
fn graph_zoom_snaps_to_whole_frames() {
    let on_frames = |w: (f64, f64)| {
        for end in [w.0, w.1] {
            let f = end * 25.0;
            assert!(
                (f - f.round()).abs() < 1e-6,
                "{w:?} is not on 25 fps frames"
            );
        }
    };
    let mut h = panel(audio_vm(), Tab::Audio);
    let plot = plot_of(graph_rects(&h)[0]);
    let at = Pos2::new(x_at(plot, (0.0, DURATION), 33.3), plot.center().y);
    wheel(&mut h, at, 3.0);
    let w = window(&h, Tab::Audio).expect("zoomed");
    on_frames(w);
    pinch(&mut h, at, 1.37);
    on_frames(window(&h, Tab::Audio).unwrap());
    drag(&mut h, plot.center(), plot.center() + vec2(37.3, 0.0));
    on_frames(window(&h, Tab::Audio).unwrap());
    // A window from outside snaps on the next frame.
    set_window(&mut h, Tab::Audio, Some((10.013, 13.019)));
    h.run();
    assert_eq!(window(&h, Tab::Audio), Some((10.0, 13.0)));
    // The helper: at least one frame, inside the file.
    let f = Frames::of(&zero_based()).unwrap();
    assert_eq!(
        graph::snap_window((5.001, 5.002), &f, DURATION),
        (5.0, 5.04)
    );
    assert_eq!(
        graph::snap_window((119.99, 120.0), &f, DURATION),
        (119.96, 120.0)
    );
    // Audio only: no frames to snap to.
    let mut vm = audio_vm();
    vm.transport.frame_rate = None;
    let mut h = panel(vm, Tab::Audio);
    set_window(&mut h, Tab::Audio, Some((10.013, 13.019)));
    h.run();
    assert_eq!(window(&h, Tab::Audio), Some((10.013, 13.019)));
}

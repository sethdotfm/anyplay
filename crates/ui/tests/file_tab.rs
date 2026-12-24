mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{file_tab, tabs};
use anyplay_ui::widgets::{graph, readout_table};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape, epaint::ColorMode};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn panel<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r| r.tabs, tabs::show)
}

/// A window tall enough that every row shows without a scroll.
fn tall<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, [1440.0, 2000.0], |r| r.tabs, tabs::show)
}

fn is_state_color(c: Color32) -> bool {
    [theme::STATUS_WARN, theme::STATUS_ERROR, theme::ACCENT].contains(&c)
}

fn is_grey(c: Color32) -> bool {
    // Belay neutrals lean a little blue, so "grey" means a hue spread of 24 or less.
    c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b()) <= 24
}

fn field(name: &'static str, value: &str) -> Row {
    Row::new(name, Field::Header(value.into()))
}

fn full_file() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.file.rows = vec![
        field(labels::CONTAINER, "MOV"),
        field(labels::FILE_SIZE, "1.2 GB"),
        field(labels::DURATION, "00:02:00"),
        field(labels::BIT_RATE, "81.3 Mb/s"),
        field(labels::START_TIMECODE, "10:00:00:00"),
        Row::new(labels::REEL_NAME, Field::NotInHeader),
        field(labels::CREATION_TIME, "2026-01-02 03:04:05"),
        field(labels::ENCODER, "Lavf61.7.100"),
    ];
    vm
}

fn measured(buckets: usize) -> Measured {
    Measured {
        bit_rate_graph: vec![
            (0..buckets).map(|i| 70.0 + (i % 7) as f32).collect(),
            (0..buckets).map(|i| 1.5 + (i % 3) as f32 * 0.1).collect(),
        ],
        rows: vec![
            Row::new(labels::MIN, Field::Measured("60.1 Mb/s".into())),
            Row::new(labels::MEAN, Field::Measured("80.9 Mb/s".into())),
            Row::new(labels::MAX, Field::Measured("99.9 Mb/s".into())),
            Row::new(
                labels::KEYFRAME_INTERVAL,
                Field::Measured("12 / 30 / 60 frames".into()),
            ),
            Row::new(labels::FRAME_COUNT, Field::Measured("3600".into())),
        ],
    }
}

fn press_tab(h: &mut Harness<'_, Panel>, label: &str) {
    h.get_by_label(label).click();
    h.run();
}

#[test]
fn range_results_caption_names_in_and_out() {
    let mut vm = full_file();
    vm.job = Job::Done;
    vm.tabs.file.measured = Some(measured(120));
    vm.analyzed_range = Some((70.0, 80.5));
    // The times print as file timecode, like the timeline marks.
    let at = |s| anyplay_ui::panels::timeline::timecode_at(&vm.transport, s);
    let caption = format!("ANALYZED  \u{2009}  IN {} TO OUT {}", at(70.0), at(80.5));
    let mut h = tall(vm);
    h.run();
    assert!(texts(&h).contains(&caption), "{:?}", texts(&h));
    assert!(!texts(&h).iter().any(|t| t == labels::ANALYZED));
}

#[test]
fn tabs_switch() {
    let mut h = panel(full_file());
    h.run();
    assert_eq!(h.state().view.tab, Tab::File);
    for tab in [Tab::Video, Tab::Audio, Tab::Color, Tab::Metadata, Tab::File] {
        press_tab(&mut h, tab.label());
        assert_eq!(h.state().view.tab, tab);
        assert_eq!(h.state().actions.last(), Some(&Action::ShowTab(tab)));
    }
    // A tab that another panel asks for.
    let mut view = anyplay_ui::shell::ViewState::default();
    tabs::apply(&mut view, &Action::ShowTab(Tab::Color));
    assert_eq!(view.tab, Tab::Color);
    tabs::apply(&mut view, &Action::AnalyzeFile);
    assert_eq!(view.tab, Tab::Color);
}

#[test]
fn selected_tab_has_current_line() {
    let mut h = panel(full_file());
    h.state_mut().view.tab = Tab::Audio;
    h.run();
    assert_eq!(text_color(&h, labels::TAB_AUDIO), Some(theme::CURRENT));
    assert_eq!(text_color(&h, labels::FILE), Some(theme::TEXT));
    let tab = h.get_by_label(labels::TAB_AUDIO).rect();
    assert!(!strokes_at(&h, tab).contains(&theme::ACCENT));
    assert!(!fill_colors_in(&h, tab).contains(&theme::ACCENT));
    // A 2 px line in `current` marks the location.
    let line = shapes(&h).into_iter().any(|s| {
        matches!(s, Shape::Rect(r)
            if r.fill == theme::CURRENT && r.rect.height() == 2.0 && tab.contains_rect(r.rect))
    });
    assert!(line, "no 2 px current line under the selected tab");
    // The line sits on the bottom edge of the tab.
    let on_edge = shapes(&h).into_iter().any(|s| {
        matches!(s, Shape::Rect(r)
            if r.fill == theme::CURRENT && r.rect.height() == 2.0 && r.rect.bottom() == tab.bottom())
    });
    assert!(on_edge, "the line is not on the bottom edge");
    assert_eq!(tab.height(), theme::TAB_H);
}

#[test]
fn tab_labels_fit_at_min_column() {
    let mut h = harness(
        full_file(),
        [theme::RIGHT_COLUMN_MIN_WIDTH, 400.0],
        |_| Rect::from_min_size(Pos2::ZERO, egui::vec2(theme::RIGHT_COLUMN_MIN_WIDTH, 400.0)),
        tabs::show,
    );
    h.run();
    let bar = tabs::bar(Rect::from_min_size(
        Pos2::ZERO,
        egui::vec2(theme::RIGHT_COLUMN_MIN_WIDTH, 400.0),
    ));
    let painted = text_rects(&h);
    let mut last_right = bar.left();
    for tab in Tab::ALL {
        let button = h.get_by_label(tab.label()).rect();
        let drawn = painted
            .iter()
            .find(|(t, r)| t == tab.label() && button.contains_rect(*r))
            .unwrap_or_else(|| panic!("{} is not drawn whole inside {button:?}", tab.label()));
        // At the narrowest column the padding shrinks, but labels keep a gap between them.
        assert!(button.width() >= drawn.1.width() + 2.0 * theme::SPACE_2 - 1.0);
        assert!(bar.contains_rect(button), "{button:?} leaves {bar:?}");
        assert!(button.left() >= last_right - 0.5, "tabs overlap");
        last_right = button.right();
    }
}

#[test]
fn file_tab_is_disabled_in_live_mode() {
    let mut h = panel(testing::live());
    h.run();
    assert_eq!(text_color(&h, labels::FILE), Some(theme::TEXT_DISABLED));
    h.get_by_label(labels::FILE).click();
    h.run();
    assert!(h.state().actions.is_empty());
    // The disabled tab never shows its body.
    assert_ne!(h.state().view.tab, Tab::File);
    assert_eq!(text_color(&h, labels::TAB_VIDEO), Some(theme::CURRENT));
}

#[test]
fn file_tab_shows_full_name() {
    let name = "A_very_long_camera_original_file_name_with_reel_and_take_numbers_0001_C003_220101_R2D2.mov";
    let mut vm = full_file();
    vm.top_bar.name = name.into();
    let mut h = panel(vm);
    h.run();
    assert!(texts(&h).iter().any(|t| t == labels::NAME));
    let content = tabs::content(
        anyplay_ui::shell::Regions::of(Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(SIZE[0], SIZE[1]),
        ))
        .tabs,
    );
    let shown = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == name)
        .expect("the full name is drawn");
    assert!(
        content.contains_rect(shown.1),
        "{:?} vs {content:?}",
        shown.1
    );
    // It wraps to a second line and stays right-aligned.
    assert!(shown.1.height() > 20.0);
    // The tab scrolls here, so the value stops at the solid scroll bar's left edge.
    let bar = theme::SCROLL_BAR_ROOM;
    assert!(
        (shown.1.right() - (content.right() - bar)).abs() < 1.0,
        "{:?} {content:?}",
        shown.1
    );
}

#[test]
fn file_tab_fields() {
    let mut h = tall(full_file());
    h.run();
    let shown = texts(&h);
    for name in [
        labels::CONTAINER,
        labels::FILE_SIZE,
        labels::DURATION,
        labels::BIT_RATE,
        labels::START_TIMECODE,
        labels::REEL_NAME,
        labels::CREATION_TIME,
        labels::ENCODER,
    ] {
        assert!(shown.iter().any(|t| t == name), "{name} missing");
    }
    for unit in ["1.2 GB", "81.3 Mb/s", "00:02:00"] {
        assert!(shown.iter().any(|t| t == unit), "{unit} missing");
    }
    // The ANALYZE menu is closed, so its rows are not painted.
    assert!(h.query_by_label(labels::ANALYZE_FILE).is_none());
    assert!(!shown.iter().any(|t| t == labels::HELP_ANALYZE));
}

#[test]
fn file_tab_not_in_header() {
    let mut vm = full_file();
    vm.tabs.file.rows[3] = Row::new(labels::BIT_RATE, Field::NotInHeader);
    let mut h = panel(vm);
    h.run();
    let rects = text_rects(&h);
    let name = rects.iter().find(|(t, _)| t == labels::BIT_RATE).unwrap().1;
    let value = rects
        .iter()
        .find(|(t, r)| t == labels::NOT_IN_HEADER && (r.center().y - name.center().y).abs() < 3.0)
        .expect("NOT IN HEADER on the bit rate row")
        .1;
    assert!(value.left() > name.right());
    assert!(!texts(&h).iter().any(|t| t == "0" || t.is_empty()));
}

#[test]
fn measure_results_labelled() {
    let mut vm = full_file();
    vm.job = Job::Done;
    vm.tabs.file.measured = Some(measured(120));
    let mut h = tall(vm);
    h.run();
    let rects = text_rects(&h);
    let caption = rects
        .iter()
        .find(|(t, _)| t == labels::ANALYZED)
        .expect("ANALYZED")
        .1;
    for unit in ["60.1 Mb/s", "80.9 Mb/s", "99.9 Mb/s"] {
        let r = rects.iter().find(|(t, _)| t == unit).expect(unit).1;
        assert!(r.top() > caption.bottom(), "{unit} sits above the caption");
    }
    for name in [
        labels::MIN,
        labels::MEAN,
        labels::MAX,
        labels::KEYFRAME_INTERVAL,
        labels::FRAME_COUNT,
    ] {
        let r = rects.iter().find(|(t, _)| t == name).expect(name).1;
        assert!(r.top() > caption.bottom());
    }
    // The header fields stay above. ANALYZE stays for a new run, and its menu is closed.
    assert!(h.query_by_label(labels::ANALYZE_FILE).is_none());
    assert_eq!(
        rects.iter().filter(|(t, _)| t == labels::ANALYZED).count(),
        1
    );
}

#[test]
fn measure_failed() {
    let mut vm = full_file();
    vm.job = Job::Failed {
        reason: "ffprobe stopped with code 1".into(),
    };
    let mut h = tall(vm);
    h.run();
    assert_eq!(
        text_color(&h, labels::ANALYSIS_FAILED),
        Some(theme::STATUS_ERROR)
    );
    assert_eq!(
        text_color(&h, "ffprobe stopped with code 1"),
        Some(theme::STATUS_ERROR)
    );
}

#[test]
fn measure_hidden_in_live() {
    let mut h = tall(testing::live());
    h.run();
    assert!(h.query_by_label(labels::ANALYZE_FILE).is_none());
    assert!(!texts(&h).iter().any(|t| t == labels::HELP_ANALYZE));
}

fn graph_lines(h: &Harness<'_, Panel>) -> Vec<(Vec<Pos2>, Color32)> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            // The spinner is an open arc in the text color. It is not a graph line.
            Shape::Path(p) if !p.closed => match &p.stroke.color {
                ColorMode::Solid(c) if *c != theme::TEXT => Some((p.points.clone(), *c)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn graph_draws_partial_results() {
    // 60 of 120 seconds are in, at 50 percent.
    let mut vm = full_file();
    vm.job = Job::Running { percent: 50.0 };
    vm.tabs.file.measured = Some(measured(60));
    let mut h = tall(vm);
    h.run();
    let lines = graph_lines(&h);
    assert_eq!(lines.len(), 2, "one line for each track");
    let all: Vec<Pos2> = lines.iter().flat_map(|(p, _)| p.clone()).collect();
    assert_eq!(all.len(), 120);
    let left = all.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    let right = all.iter().map(|p| p.x).fold(f32::MIN, f32::max);
    // The data stops at the middle of the plot, not at its right edge.
    let tabs_rect = anyplay_ui::shell::Regions::of(Rect::from_min_size(
        Pos2::ZERO,
        egui::vec2(SIZE[0], SIZE[1]),
    ))
    .tabs;
    let content = tabs::content(tabs_rect);
    // The plot sits between the value labels and the right padding of the graph.
    let mid = (content.left() + theme::GRAPH_AXIS_Y_WIDTH + content.right() - theme::SPACE_5) / 2.0;
    assert!(
        left < content.left() + 100.0,
        "starts at the left edge of the plot"
    );
    assert!(
        (right - mid).abs() < 20.0,
        "ends near the middle: {right} vs {mid}"
    );
    for (_, color) in &lines {
        assert!(is_grey(*color) && !is_state_color(*color), "{color:?}");
    }
    // Every color painted by the graph is grey.
    for c in fill_colors_in(&h, content) {
        assert!(is_grey(c) || c == theme::SURFACE_BASE, "{c:?}");
    }
}

/// The box and the plot of the bit rate graph.
fn graph_plot(h: &Harness<'_, Panel>) -> Rect {
    let area = shapes(h)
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
        .expect("a graph");
    Rect::from_min_max(
        area.min + egui::vec2(theme::GRAPH_AXIS_Y_WIDTH, theme::SPACE_5),
        area.max - egui::vec2(theme::SPACE_5, theme::GRAPH_AXIS_X_HEIGHT),
    )
}

#[test]
fn range_graph_sits_at_its_place_in_the_file() {
    // 30 s to 60 s of a 120 s file, whole and half done. The playhead is at 45 s.
    for (job, buckets) in [(Job::Done, 30), (Job::Running { percent: 50.0 }, 15)] {
        let mut vm = full_file();
        vm.job = job;
        vm.tabs.file.measured = Some(measured(buckets));
        vm.analyzed_range = Some((30.0, 60.0));
        vm.transport.position = 45.0;
        assert_eq!(vm.transport.duration, 120.0);
        let mut h = tall(vm);
        h.run();
        let plot = graph_plot(&h);
        let x = |s: f32| plot.left() + plot.width() * s / 120.0;
        for (points, _) in graph_lines(&h) {
            let first = points.first().unwrap().x;
            let last = points.last().unwrap().x;
            // A point is in the middle of its second.
            assert!((first - x(30.5)).abs() < 1.0, "{first} vs {}", x(30.5));
            let end = x(30.0 + buckets as f32 - 0.5);
            assert!((last - end).abs() < 1.0, "{last} vs {end}");
        }
        let playhead = shapes(&h).into_iter().any(|s| {
            matches!(s, Shape::LineSegment { points, stroke }
                if stroke.color == theme::TEXT_MUTED
                    && (points[0].x - x(45.0)).abs() < 1.0
                    && (points[1].x - x(45.0)).abs() < 1.0
                    && (points[0].y - points[1].y).abs() > plot.height() - 1.0)
        });
        assert!(playhead, "no playhead line at 45 s");
    }
}

#[test]
fn graph_axis_helpers() {
    assert_eq!(graph::axis_max(&[]), 1.0);
    assert_eq!(graph::axis_max(&[vec![0.0, f32::NAN]]), 1.0);
    assert_eq!(graph::axis_max(&[vec![81.3], vec![3.0]]), 90.0);
    assert_eq!(graph::axis_max(&[vec![100.0]]), 100.0);
    assert_eq!(graph::axis_seconds(&[vec![1.0; 10]], 60.0), 60);
    assert_eq!(graph::axis_seconds(&[vec![1.0; 70]], 60.0), 70);
    assert_eq!(graph::axis_seconds(&[], 0.0), 1);
}

#[test]
fn readout_table_layout() {
    let mut h = panel(full_file());
    h.run();
    let shapes = shapes(&h);
    let mut checked = 0;
    let content = tabs::content(
        anyplay_ui::shell::Regions::of(Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(SIZE[0], SIZE[1]),
        ))
        .tabs,
    );
    for (name, value) in [
        (labels::CONTAINER, "MOV"),
        (labels::FILE_SIZE, "1.2 GB"),
        (labels::BIT_RATE, "81.3 Mb/s"),
    ] {
        let find = |text: &str| {
            shapes.iter().find_map(|s| match s {
                Shape::Text(t) if t.galley.text() == text => Some(t),
                _ => None,
            })
        };
        let n = find(name).unwrap();
        let v = find(value).unwrap();
        let nf = &n.galley.job.sections[0].format;
        let vf = &v.galley.job.sections[0].format;
        assert_eq!(nf.color, theme::TEXT_MUTED);
        assert_eq!(nf.font_id, anyplay_ui::widgets::font(&theme::BODY));
        assert_eq!(
            vf.font_id.family,
            fonts::family(theme::DATA.face, theme::DATA.weight)
        );
        assert_eq!(vf.color, theme::TEXT);
        // Values end at the same right edge, the scroll bar's left edge, as the tab scrolls.
        let bar = theme::SCROLL_BAR_ROOM;
        assert!((v.visual_bounding_rect().right() - (content.right() - bar)).abs() < 1.5);
        assert!((n.visual_bounding_rect().left() - content.left()).abs() < 1.5);
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[test]
fn readout_table_cells() {
    let assumed = Row {
        assumed: Some("BT.709".into()),
        ..Row::new(labels::PRIMARIES, Field::NotSet)
    };
    let line = readout_table::Line::from_row(&assumed);
    assert_eq!(line.cells[0].text, "BT.709");
    assert_eq!(line.cells[0].tag, Some(labels::ASSUMED));
    assert_eq!(line.cells[0].tone, readout_table::Tone::Caution);
    let not_set = readout_table::Line::from_row(&Row::new(labels::RANGE, Field::NotSet));
    assert_eq!(not_set.cells[0].text, labels::NOT_SET);
    let none = readout_table::Line::from_row(&Row::new(labels::MAX_CLL, Field::None));
    assert_eq!(none.cells[0].text, labels::NONE);
    let _ = file_tab::show;
}

#[test]
fn file_tab_missing_metadata_is_amber() {
    // NOT SET stands in place of a value, so it is a caution value. Real values stay unchanged.
    let mut vm = testing::normal_file();
    vm.tabs.file.rows = vec![
        field(labels::CONTAINER, "MP4"),
        Row::new(labels::START_TIMECODE, Field::NotSet),
        Row::new(labels::REEL_NAME, Field::NotSet),
        Row::new(labels::CREATION_TIME, Field::NotSet),
        field(labels::ENCODER, "Lavf61.7.100"),
    ];
    let h = tall(vm);
    assert_eq!(count_text(&h, labels::NOT_SET), 3);
    assert_eq!(text_color(&h, labels::NOT_SET), Some(theme::STATUS_WARN));
    assert_eq!(text_color(&h, "MP4"), Some(theme::TEXT));
}

fn count_text<S>(h: &Harness<'_, S>, text: &str) -> usize {
    texts(h).iter().filter(|t| *t == text).count()
}

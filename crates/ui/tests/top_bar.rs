mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::top_bar;
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];
const W1920: [f32; 2] = [1920.0, 1080.0];

fn bar<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.top_bar, top_bar::show)
}

fn is_state_color(c: egui::Color32) -> bool {
    [theme::STATUS_WARN, theme::STATUS_ERROR, theme::ACCENT].contains(&c)
}

#[test]
fn top_bar_has_no_fault_strip() {
    let mut vm = testing::faulty_file();
    vm.faults.push(Fault::new(FaultKind::ColorAssumed));
    let alarms: Vec<String> = vm.faults.iter().map(|f| f.label()).collect();
    for (vm, size) in [
        (vm.clone(), W1440),
        (vm, W1280),
        (testing::normal_file(), W1440),
    ] {
        let mut h = bar(vm, size);
        h.run();
        let painted = texts(&h);
        for label in alarms.iter().map(String::as_str).chain(["NO FAULTS"]) {
            assert!(
                !painted.iter().any(|t| t == label),
                "{label} in the top bar: {painted:?}"
            );
            assert!(h.query_by_label(label).is_none(), "{label} in the top bar");
        }
        assert!(!painted.iter().any(|t| t.contains("MORE")), "{painted:?}");
        let bar_rect = anyplay_ui::shell::Regions::of(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size[0], size[1]),
        ))
        .top_bar;
        assert!(
            !fill_colors_in(&h, bar_rect).into_iter().any(is_state_color),
            "state color in the top bar"
        );
    }
}

#[test]
fn top_bar_open_menu() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert!(
        h.query_by_label(labels::OPEN_CAMERA).is_none(),
        "menu is open at start"
    );
    h.get_by_label(labels::OPEN).click();
    h.run();
    h.get_by_label(labels::OPEN_FILE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::OpenFileDialog]);
    assert!(
        h.query_by_label(labels::OPEN_CAMERA).is_none(),
        "menu stays open after a choice"
    );

    h.get_by_label(labels::OPEN).click();
    h.run();
    h.get_by_label(labels::OPEN_CAMERA).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::OpenFileDialog, Action::OpenCamera]
    );

    // A press elsewhere closes the menu with no action.
    h.get_by_label(labels::OPEN).click();
    h.run();
    h.hover_at(egui::pos2(700.0, 400.0));
    h.drag_at(egui::pos2(700.0, 400.0));
    h.run();
    h.drop_at(egui::pos2(700.0, 400.0));
    h.run();
    assert!(h.query_by_label(labels::OPEN_CAMERA).is_none());
    assert_eq!(h.state().actions.len(), 2);
}

#[test]
fn top_bar_summary_waits_for_probe() {
    let mut vm = testing::normal_file();
    vm.top_bar.summary = None;
    let mut h = bar(vm, W1440);
    h.run();
    let mut painted = texts(&h);
    painted.sort();
    let mut expected = vec![
        labels::OPEN.to_string(),
        "sample.mov".into(),
        labels::SETTINGS.into(),
        labels::CLOSE.into(),
    ];
    expected.sort();
    assert_eq!(
        painted, expected,
        "text in the bar before the header probe returns"
    );

    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert!(texts(&h).contains(&"MOV, 00:02:00, 1.2 GB".to_string()));
}

#[test]
fn top_bar_long_name_does_not_cover_settings() {
    let mut vm = testing::faulty_file();
    vm.top_bar.name = "a-very-long-file-name-".repeat(12) + ".mov";
    let mut h = bar(vm, W1280);
    h.run();
    let settings = h.get_by_label(labels::SETTINGS).rect();
    let name = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text().contains("a-very-long") => {
                Some(t.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("name not painted");
    assert!(
        name.right() <= settings.left(),
        "name {name:?} runs under {settings:?}"
    );
}

#[test]
fn top_bar_hover_name_shows_path() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    let r = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "sample.mov" => {
                Some(t.visual_bounding_rect())
            }
            _ => None,
        })
        .unwrap();
    h.hover_at(r.center());
    h.run_steps(15);
    assert!(h.query_by_label("/synthetic/sample.mov").is_some());
}

#[test]
fn bundled_fonts_have_the_ellipsis_that_cut_text_uses() {
    let ctx = egui::Context::default();
    fonts::install(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .textures_delta
        .clear();
    for weight in [fonts::REGULAR, fonts::SEMIBOLD] {
        let id = egui::FontId::new(14.0, fonts::family(theme::Face::Next, weight));
        assert!(
            ctx.fonts_mut(|f| f.has_glyph(&id, '\u{2026}')),
            "no ellipsis at weight {weight}"
        );
    }
}

fn painted_rect(h: &Harness<'_, Panel>, text: &str) -> egui::Rect {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text} not painted: {:?}", texts(h)))
        .1
}

#[test]
fn top_bar_name_and_summary_use_the_free_width() {
    // A long name and summary with an alarm: both show whole, the alarm is not in the bar.
    let mut vm = testing::faulty_file();
    vm.faults = vec![Fault::new(FaultKind::ColorAssumed)];
    vm.top_bar.name = "h264_untagged_long_name.mp4".into();
    vm.top_bar.summary = Some("QuickTime / MOV  \u{2009}  00:00:05  \u{2009}  209.2 KB".into());
    let mut h = bar(vm.clone(), W1920);
    h.run();
    let shown = texts(&h);
    assert!(shown.contains(&vm.top_bar.name), "{shown:?}");
    assert!(
        shown.contains(vm.top_bar.summary.as_ref().unwrap()),
        "{shown:?}"
    );
    let summary = painted_rect(&h, vm.top_bar.summary.as_ref().unwrap());
    let settings = h.get_by_label(labels::SETTINGS).rect();
    assert!(summary.right() <= settings.left());
}

#[test]
fn top_bar_elides_the_middle_of_a_name_that_does_not_fit() {
    let mut vm = testing::faulty_file();
    vm.top_bar.name = "a-very-long-file-name-".repeat(12) + "final.mov";
    let mut h = bar(vm, W1280);
    h.run();
    let name = texts(&h)
        .into_iter()
        .find(|t| t.contains("a-very-long"))
        .expect("name painted");
    assert!(name.contains('\u{2026}'), "{name}");
    // The extension stays visible.
    assert!(name.ends_with(".mov"), "{name}");
}

#[test]
fn open_has_a_caret_and_its_rows_read_open_file_and_open_camera() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    let open = h.get_by_label(labels::OPEN).rect();
    assert_eq!(
        polygon_fills_in(&h, open).len(),
        1,
        "OPEN draws one caret inside its button"
    );
    h.get_by_label(labels::OPEN).click();
    h.run();
    for row in [labels::OPEN_FILE, labels::OPEN_CAMERA] {
        assert!(h.query_by_label(row).is_some(), "{row}");
    }
}

fn rect_of(h: &Harness<'_, Panel>, label: &str) -> egui::Rect {
    h.get_by_label(label).rect()
}

#[test]
fn close_sits_next_to_open() {
    for size in [W1280, W1440, W1920] {
        let mut h = bar(testing::normal_file(), size);
        h.run();
        let (open, close) = (rect_of(&h, labels::OPEN), rect_of(&h, labels::CLOSE));
        let gap = close.left() - open.right();
        assert!(gap > 0.0 && gap <= theme::SPACE_5, "gap {gap} at {size:?}");
        let settings = rect_of(&h, labels::SETTINGS);
        assert!(close.right() < settings.left(), "CLOSE is left of SETTINGS");
        // The name starts after CLOSE.
        let name = painted_rect(&h, "sample.mov");
        assert!(name.left() > close.right());
    }
}

#[test]
fn close_reads_close_with_a_file_open() {
    for vm in [testing::normal_file(), testing::live()] {
        let mut h = bar(vm, W1440);
        h.run();
        h.get_by_label(labels::CLOSE);
        assert!(h.query_by_label(labels::EXIT).is_none());
    }
}

#[test]
fn close_hover_is_warn_with_a_file_open() {
    let mut h = bar(testing::normal_file(), W1440);
    h.run();
    assert_eq!(text_color(&h, labels::CLOSE), Some(theme::TEXT));
    h.get_by_label(labels::CLOSE).hover();
    h.run();
    assert_eq!(text_color(&h, labels::CLOSE), Some(theme::STATUS_WARN));
    // The word stays: the color is never the only sign.
    assert!(texts(&h).contains(&labels::CLOSE.to_owned()));
}

#[test]
fn close_closes_the_file() {
    let mut h = bar(testing::normal_file(), W1440);
    h.get_by_label(labels::CLOSE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::Close]);
}

#[test]
fn close_reads_exit_with_nothing_open() {
    let mut h = bar(testing::empty(), W1440);
    h.run();
    h.get_by_label(labels::EXIT);
    assert!(h.query_by_label(labels::CLOSE).is_none());
    // EXIT is enabled and sits next to OPEN like CLOSE does.
    assert_eq!(text_color(&h, labels::EXIT), Some(theme::TEXT));
    let (open, exit) = (rect_of(&h, labels::OPEN), rect_of(&h, labels::EXIT));
    assert!(exit.left() > open.right());
}

#[test]
fn exit_hover_is_error_red() {
    let mut h = bar(testing::empty(), W1440);
    h.run();
    h.get_by_label(labels::EXIT).hover();
    h.run();
    assert_eq!(text_color(&h, labels::EXIT), Some(theme::STATUS_ERROR));
    assert!(texts(&h).contains(&labels::EXIT.to_owned()));
}

#[test]
fn exit_closes_the_window() {
    let mut h = bar(testing::empty(), W1440);
    h.get_by_label(labels::EXIT).click();
    h.run();
    assert_eq!(h.state().actions, [Action::Exit]);
}

#[test]
fn analyze_is_not_in_the_top_bar() {
    for vm in [testing::normal_file(), testing::live(), testing::empty()] {
        let mut h = bar(vm, W1440);
        h.run();
        for label in [labels::ANALYZE, labels::ANALYZE_FILE, labels::CANCEL] {
            assert!(h.query_by_label(label).is_none(), "{label}");
            assert!(!texts(&h).contains(&label.to_owned()), "{label}");
        }
    }
    let mut vm = testing::normal_file();
    vm.job = Job::Running { percent: 42.0 };
    let mut h = bar(vm, W1440);
    h.run();
    assert!(h.query_by_label(labels::CANCEL).is_none());
    assert!(!texts(&h).contains(&"42 %".to_owned()));
}

#[test]
fn top_bar_fits_at_1280_with_the_alpha_switch() {
    let mut vm = testing::normal_file();
    vm.picture.alpha = true;
    vm.top_bar.name = "a-very-long-file-name-".repeat(6) + "final.mov";
    vm.top_bar.summary =
        Some("QuickTime / MOV  \u{2009}  ProRes 4444  \u{2009}  01:02:03  \u{2009}  1.2 GB".into());
    let mut h = bar(vm.clone(), W1280);
    h.run();
    let words = [labels::FILL, labels::KEY, labels::SPLIT];
    let switch = words
        .iter()
        .map(|w| painted_rect(&h, w))
        .reduce(|a, b| a.union(b))
        .unwrap();
    let bar_rect = anyplay_ui::shell::Regions::of(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(W1280[0], W1280[1]),
    ))
    .top_bar;
    assert!(bar_rect.contains_rect(switch), "{switch:?} in {bar_rect:?}");
    // The name and summary give up the width: they shorten and stop before the switch.
    let name = texts(&h)
        .into_iter()
        .find(|t| t.contains("a-very-long"))
        .expect("name painted");
    assert!(name.contains('\u{2026}'), "{name}");
    let name_rect = painted_rect(&h, &name);
    assert!(
        name_rect.right() < switch.left(),
        "{name_rect:?} {switch:?}"
    );
    let summary = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with("QuickTime"))
        .map(|(_, r)| r);
    if let Some(s) = summary {
        assert!(s.right() < switch.left(), "summary {s:?} under {switch:?}");
    }
    // Every control keeps its place, in order, with no overlap.
    let open = rect_of(&h, labels::OPEN);
    let close = rect_of(&h, labels::CLOSE);
    let fullscreen = rect_of(&h, labels::FULLSCREEN);
    let settings = rect_of(&h, labels::SETTINGS);
    assert!(open.right() < close.left());
    assert!(close.right() < name_rect.left());
    assert!(switch.right() < settings.left());
    assert!(settings.right() < fullscreen.left());
    // FULLSCREEN is in the corner.
    assert_eq!(fullscreen.right(), bar_rect.right() - theme::SPACE_5);

    // Without alpha the same name has more room.
    vm.picture.alpha = false;
    let mut h = bar(vm, W1280);
    h.run();
    let wider = texts(&h)
        .into_iter()
        .find(|t| t.contains("a-very-long"))
        .unwrap();
    assert!(
        wider.chars().count() > name.chars().count(),
        "{wider} vs {name}"
    );
}

#[test]
fn open_menu_lists_recent_files_and_streams() {
    let mut vm = testing::empty();
    vm.recent_files = (1..=10)
        .map(|i| std::path::PathBuf::from(format!("/media/clip{i}.mov")))
        .collect();
    vm.recent_streams = vec!["srt://10.0.0.2:9000".into()];
    let mut h = bar(vm, W1440);
    h.run();
    h.get_by_label(labels::OPEN).click();
    h.run();
    // Eight files by name, newest first, then the streams.
    for i in 1..=8 {
        h.get_by_label_contains(&format!("clip{i}.mov"));
    }
    assert!(h.query_by_label_contains("clip9.mov").is_none());
    h.get_by_label_contains("clip2.mov").click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::OpenFile("/media/clip2.mov".into())]
    );

    // A recent stream opens the panel with its URL, so the operator can add a passphrase.
    h.get_by_label(labels::OPEN).click();
    h.run();
    h.get_by_label_contains("srt://10.0.0.2:9000").click();
    h.run();
    assert!(h.state().view.stream_form.open);
    assert_eq!(h.state().actions.len(), 1, "no stream opens by itself");
}

/// The y of each horizontal rule in the open OPEN menu.
fn menu_rules(h: &Harness<Panel>) -> Vec<f32> {
    let menu = anyplay_ui::widgets::menu::shown(&h.ctx)[0];
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::LineSegment { points, stroke }
                if points[0].y == points[1].y
                    && stroke.color == theme::EDGE_SOFT
                    && menu.contains(points[0]) =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect()
}

fn open_menu_with(files: &[&str], streams: &[&str]) -> Harness<'static, Panel> {
    let mut vm = testing::empty();
    vm.recent_files = files.iter().map(std::path::PathBuf::from).collect();
    vm.recent_streams = streams.iter().map(|s| s.to_string()).collect();
    let mut h = bar(vm, W1440);
    h.run();
    h.get_by_label(labels::OPEN).click();
    h.run();
    h
}

#[test]
fn open_menu_rule_is_above_the_first_recent_row() {
    let file = ["/media/clip.mov"];
    let stream = ["srt://10.0.0.2:9000"];
    for (files, streams, first) in [
        (&file[..], &stream[..], "clip.mov"),
        (&file[..], &[][..], "clip.mov"),
        (&[][..], &stream[..], stream[0]),
    ] {
        let h = open_menu_with(files, streams);
        let rules = menu_rules(&h);
        assert_eq!(rules.len(), 1, "{first}: {rules:?}");
        assert!(rules[0] > rect_of(&h, labels::OPEN_STREAM).bottom());
        assert!(rules[0] < rect_of(&h, first).top());
    }
    assert!(menu_rules(&open_menu_with(&[], &[])).is_empty());
}

#[test]
fn open_menu_recent_rows_are_link_text() {
    let mut h = open_menu_with(&["/media/clip.mov"], &["srt://10.0.0.2:9000"]);
    for hover in [false, true] {
        let row = rect_of(&h, "clip.mov");
        if hover {
            h.hover_at(row.center());
            h.run();
        }
        let boxed = |r: egui::Rect| {
            shapes(&h).into_iter().any(|s| {
                matches!(s, egui::Shape::Rect(q) if q.rect == r
                    && (q.fill.a() > 0 || (q.stroke.width > 0.0 && q.stroke.color.a() > 0)))
            })
        };
        assert!(boxed(rect_of(&h, labels::OPEN_FILE)), "a button has a box");
        assert!(!boxed(row), "a link has no box, hover {hover}");
        let underlined = shapes(&h).into_iter().any(|s| {
            matches!(s, egui::Shape::LineSegment { points, stroke }
                if stroke.color == theme::TEXT && row.contains(points[0]) && points[0].y == points[1].y)
        });
        assert_eq!(underlined, hover);
    }
}

#[test]
fn open_menu_holds_every_row() {
    let long = format!("/media/{}.mov", "a_long_camera_original_name_".repeat(4));
    let h = open_menu_with(&[&long, "/media/b.mov"], &["srt://10.0.0.2:9000"]);
    let menu = anyplay_ui::widgets::menu::shown(&h.ctx)[0];
    let last = rect_of(&h, "srt://10.0.0.2:9000");
    let pad = theme::MENU_PAD + theme::STROKE;
    assert!(
        (menu.bottom() - pad - last.bottom()).abs() < 1.0,
        "{menu:?} {last:?}"
    );

    // A name wider than the menu wraps, clear of FILE and inside its own row.
    let name = long.trim_start_matches("/media/");
    let row = rect_of(&h, name);
    let text = painted_rect(&h, name);
    assert!(row.height() > theme::CONTROL_H);
    assert!(row.contains_rect(text), "{text:?} in {row:?}");
    let file = text_rects(&h)
        .into_iter()
        .find(|(t, r)| t == labels::FILE && row.contains_rect(*r))
        .unwrap()
        .1;
    assert!(text.right() < file.left(), "{text:?} under {file:?}");
}

#[test]
fn open_menu_fits_its_widest_row_on_one_line() {
    let pad = theme::MENU_PAD + theme::STROKE;
    // Wider than OPEN CAMERA, narrower than the menu limit, so the recent row sets the width.
    for n in 14..32 {
        let name = format!("{}.mov", "a".repeat(n));
        let url = format!("srt://{}:9000", "a".repeat(n));
        for (files, streams, label) in [
            (vec![name.as_str()], vec![], &name),
            (vec![], vec![url.as_str()], &url),
        ] {
            let h = open_menu_with(&files, &streams);
            let menu = anyplay_ui::widgets::menu::shown(&h.ctx)[0];
            let row = rect_of(&h, label);
            assert!(menu.width() < theme::MENU_MAX_WIDTH, "{label}: {menu:?}");
            assert_eq!(row.height(), theme::CONTROL_H, "{label}");
            assert!(
                (menu.bottom() - pad - row.bottom()).abs() < 1.0,
                "{label}: {menu:?} {row:?}"
            );
        }
    }
}

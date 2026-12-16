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
fn top_bar_close() {
    let mut h = bar(testing::normal_file(), W1440);
    h.get_by_label(labels::CLOSE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::Close]);

    // Empty state: CLOSE is disabled.
    let mut h = bar(testing::empty(), W1440);
    h.get_by_label(labels::CLOSE).click();
    h.run();
    assert!(
        h.state().actions.is_empty(),
        "CLOSE fired in the Empty state"
    );
    assert_eq!(text_color(&h, labels::CLOSE), Some(theme::TEXT_DISABLED));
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
        labels::ANALYZE.into(),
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
    vm.top_bar.summary = Some("QuickTime / MOV \u{b7} 00:00:05 \u{b7} 209.2 KB".into());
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

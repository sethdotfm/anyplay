//! The shortcuts panel draws one row for each bound key that the model gives it.

use anyplay_ui::model::*;
use anyplay_ui::shell::{Output, Shell};
use anyplay_ui::{fonts, labels, testing, theme};
use egui_kittest::Harness;

struct App {
    shell: Shell,
    vm: ViewModel,
}

fn rows() -> Vec<ShortcutRow> {
    (1..=26)
        .map(|n| ShortcutRow {
            what: format!("ACTION {n}"),
            keys: format!("Cmd+{n}"),
        })
        .collect()
}

fn app<'a>(open: bool) -> Harness<'a, App> {
    let mut vm = testing::normal_file();
    vm.shortcuts = rows();
    let mut app = App {
        shell: Shell::default(),
        vm,
    };
    app.shell.view.shortcuts_open = open;
    let mut h = Harness::builder()
        .with_size([1280.0, 720.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app| {
                let _: Output = app.shell.show(ui, &app.vm);
            },
            app,
        );
    h.run();
    h
}

fn painted(h: &Harness<App>) -> Vec<(String, egui::Rect)> {
    let mut out = Vec::new();
    fn walk(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => {
                out.push((t.galley.text().to_string(), t.visual_bounding_rect()))
            }
            _ => {}
        }
    }
    for c in &h.output().shapes {
        walk(&c.shape, &mut out);
    }
    out
}

#[test]
fn shortcuts_panel_shows_each_row_inside_the_window() {
    let h = app(true);
    let shown = painted(&h);
    assert!(shown.iter().any(|(t, _)| t == labels::SHORTCUTS));
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    for row in rows() {
        for text in [&row.what, &row.keys] {
            let (_, r) = shown
                .iter()
                .find(|(t, _)| t == text)
                .unwrap_or_else(|| panic!("{text} not painted"));
            assert!(window.contains_rect(*r), "{text} at {r:?}");
        }
    }
}

#[test]
fn shortcuts_panel_is_hidden_until_asked_for() {
    let h = app(false);
    assert!(!painted(&h).iter().any(|(t, _)| t == labels::SHORTCUTS));
}

#[test]
fn a_press_outside_closes_the_shortcuts_panel() {
    let mut h = app(true);
    h.hover_at(egui::pos2(20.0, 400.0));
    h.run();
    h.drag_at(egui::pos2(20.0, 400.0));
    h.run();
    h.drop_at(egui::pos2(20.0, 400.0));
    h.run();
    assert!(!h.state().shell.view.shortcuts_open);
}

#[test]
fn the_safe_frames_are_under_the_shortcuts_panel() {
    let mut h = app(true);
    h.state_mut().vm.picture.guides = true;
    h.run();
    let texts: Vec<String> = painted(&h).into_iter().map(|(t, _)| t).collect();
    let at = |word: &str| texts.iter().position(|t| t == word).expect(word);
    assert!(at(labels::TITLE_SAFE) < at(labels::SHORTCUTS));
}

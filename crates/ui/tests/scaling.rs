//! The main window at four display scales (ticket 119). A label that the layout cuts, or a
//! control that lies outside the window, fails the test. Sizes are in points, as winit gives
//! them: the window minimum is 1280 x 720 points at every scale.

use anyplay_ui::model::ViewModel;
use anyplay_ui::panels::tabs;
use anyplay_ui::shell::{Output, Regions, Shell};
use anyplay_ui::{fonts, labels, testing, theme};
use egui::{Rect, Role, Shape, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
const SIZES: [[f32; 2]; 2] = [[1280.0, 720.0], [1920.0, 1080.0]];
/// Rounding of a text rect to the pixel grid, in points.
const SLACK: f32 = 0.5;
const ELLIPSIS: char = '\u{2026}';

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
}

fn run<'a>(vm: ViewModel, size: [f32; 2], scale: f32) -> Harness<'a, App> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| app.last = Some(app.shell.show(ui, &app.vm)),
            App {
                shell: Shell::default(),
                vm,
                last: None,
            },
        );
    h.run();
    h
}

fn states() -> Vec<(&'static str, ViewModel)> {
    vec![
        ("empty", testing::empty()),
        ("file", testing::normal_file()),
        ("faulty file", testing::faulty_file()),
        ("live", testing::live()),
        ("file with sheet", {
            let mut vm = testing::normal_file();
            vm.settings_open = true;
            vm
        }),
    ]
}

fn flatten<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| flatten(s, out)),
        other => out.push(other),
    }
}

fn window(size: [f32; 2]) -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(size[0], size[1])).expand(SLACK)
}

/// Every text that the shell paints, with its bounds and the clip rect that cuts it.
fn texts(h: &Harness<App>) -> Vec<(String, Rect, Rect)> {
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        let mut flat = Vec::new();
        flatten(&clipped.shape, &mut flat);
        for s in flat {
            if let Shape::Text(t) = s {
                out.push((
                    t.galley.text().to_string(),
                    t.visual_bounding_rect(),
                    clipped.clip_rect,
                ));
            }
        }
    }
    out
}

fn clipped_labels(vm: ViewModel, size: [f32; 2], scale: f32) -> Vec<String> {
    let h = run(vm, size, scale);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(size[0], size[1]));
    let tab_body = tabs::content(Regions::of(screen).tabs);
    let mut bad = Vec::new();
    for (text, bounds, clip) in texts(&h) {
        if text.trim().is_empty() || bounds.width() <= 0.0 {
            continue;
        }
        let mut clip = clip;
        // A row at the scroll edge of the tab body is not cut by the layout: it scrolls into view.
        // Its sides still count.
        if clip.y_range() == tab_body.y_range() && tab_body.expand(SLACK).contains_rect(clip) {
            clip.min.y = bounds.min.y;
            clip.max.y = bounds.max.y;
        }
        let whole = clip.expand(SLACK).contains_rect(bounds);
        let cut = text.contains(ELLIPSIS) && !labels::all().any(|(_, l)| l == text);
        if !whole || cut {
            bad.push(format!("{text:?} {bounds:?} in {clip:?}"));
        }
    }
    bad
}

fn outside(vm: ViewModel, size: [f32; 2], scale: f32) -> Vec<String> {
    let h = run(vm, size, scale);
    let win = window(size);
    let mut bad = Vec::new();
    for clipped in &h.output().shapes {
        let mut flat = Vec::new();
        flatten(&clipped.shape, &mut flat);
        for s in flat {
            let r = s.visual_bounding_rect();
            if r.is_positive() && !win.contains_rect(r) {
                bad.push(format!("painted {r:?}"));
            }
        }
    }
    // The controls that name themselves to the accessibility tree.
    for role in [
        Role::Button,
        Role::Tab,
        Role::Slider,
        Role::CheckBox,
        Role::MenuItem,
        Role::TextInput,
    ] {
        for node in h.query_all_by_role(role) {
            let r = node.rect();
            if r.is_positive() && !win.contains_rect(r) {
                bad.push(format!("{role:?} {r:?}"));
            }
        }
    }
    bad
}

/// Runs `check` for every state of the window at every size, and fails with the full list.
fn every_state(
    scales: &[f32],
    sizes: &[[f32; 2]],
    names: &[&str],
    check: fn(ViewModel, [f32; 2], f32) -> Vec<String>,
) {
    let mut failures = Vec::new();
    for &scale in scales {
        for &size in sizes {
            for (name, vm) in states() {
                if !names.contains(&name) {
                    continue;
                }
                for f in check(vm, size, scale) {
                    failures.push(format!("scale {scale} {size:?} {name}: {f}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const ALL: [&str; 5] = ["empty", "file", "faulty file", "live", "file with sheet"];

#[test]
fn main_window_has_no_clipped_label_at_scale_1_0() {
    every_state(&[1.0], &SIZES, &ALL, clipped_labels);
}

#[test]
fn main_window_has_no_clipped_label_at_scale_1_25() {
    every_state(&[1.25], &SIZES, &ALL, clipped_labels);
}

#[test]
fn main_window_has_no_clipped_label_at_scale_1_5() {
    every_state(&[1.5], &SIZES, &ALL, clipped_labels);
}

#[test]
fn main_window_has_no_clipped_label_at_scale_2_0() {
    every_state(&[2.0], &SIZES, &ALL, clipped_labels);
}

#[test]
fn no_control_is_off_screen_at_1280x720_for_every_scale() {
    every_state(&SCALES, &SIZES[..1], &ALL, outside);
}

#[test]
fn no_control_is_off_screen_at_1920x1080_for_every_scale() {
    every_state(&SCALES, &SIZES[1..], &ALL, outside);
}

#[test]
fn live_and_empty_states_fit_at_every_scale() {
    let both = |vm: ViewModel, size: [f32; 2], scale: f32| {
        let mut bad = clipped_labels(vm.clone(), size, scale);
        bad.extend(outside(vm, size, scale));
        bad
    };
    every_state(&SCALES, &SIZES, &["empty", "live"], both);
}

#[test]
fn scale_is_applied_and_the_shell_paints_text() {
    for scale in SCALES {
        let h = run(testing::normal_file(), SIZES[0], scale);
        assert_eq!(h.ctx.pixels_per_point(), scale);
        assert!(texts(&h).len() > 40, "the shell painted too little text");
        // The accessibility tree names the controls, so the off-screen check has something to read.
        assert!(h.query_all_by_role(Role::Button).count() > 10);
    }
}

#[test]
fn the_checks_catch_a_cut_label_and_a_control_off_screen() {
    // A label wider than its clip rect, and a button beyond the right edge.
    let mut h = Harness::builder()
        .with_size([300.0, 100.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui(|ui| {
            let mut clipped = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 20.0))),
            );
            clipped.set_clip_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 20.0)));
            clipped.label("A LONG LABEL");
            ui.put(
                Rect::from_min_size(pos2(280.0, 50.0), vec2(80.0, 20.0)),
                egui::Button::new("OFF"),
            );
        });
    h.run();
    let win = window([300.0, 100.0]);
    let cut = h
        .output()
        .shapes
        .iter()
        .any(|c| {
            let mut flat = Vec::new();
            flatten(&c.shape, &mut flat);
            flat.into_iter().any(|s| matches!(s, Shape::Text(t) if !c.clip_rect.expand(SLACK).contains_rect(t.visual_bounding_rect())))
        });
    let off = h.output().shapes.iter().any(|c| {
        let mut flat = Vec::new();
        flatten(&c.shape, &mut flat);
        flat.into_iter()
            .any(|s| !win.contains_rect(s.visual_bounding_rect()))
    });
    assert!(cut && off);
}

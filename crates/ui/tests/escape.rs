//! One Escape rule in the shell: each press closes the topmost open layer and no other.

use anyplay_ui::model::*;
use anyplay_ui::shell::{Output, Shell};
use anyplay_ui::{fonts, testing, theme};
use egui_kittest::Harness;

struct App {
    shell: Shell,
    vm: ViewModel,
}

fn app<'a>() -> Harness<'a, App> {
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app| {
                let _: Output = app.shell.show(ui, &app.vm);
            },
            App {
                shell: Shell::default(),
                vm: testing::normal_file(),
            },
        );
    h.run();
    h
}

fn escape(h: &mut Harness<App>) {
    h.key_press(egui::Key::Escape);
    h.run();
}

#[test]
fn escape_closes_the_settings_panel() {
    let mut h = app();
    h.state_mut().shell.view.settings_open = true;
    h.run();
    escape(&mut h);
    assert!(!h.state().shell.view.settings_open);
}

#[test]
fn escape_closes_an_open_menu() {
    let mut h = app();
    h.state_mut().shell.view.open_menu = true;
    h.run();
    escape(&mut h);
    assert!(!h.state().shell.view.open_menu);
}

#[test]
fn escape_closes_the_analyze_menu() {
    let mut h = app();
    h.state_mut().shell.view.analyze_menu = true;
    h.run();
    escape(&mut h);
    assert!(!h.state().shell.view.analyze_menu);
}

#[test]
fn escape_closes_the_speed_dial() {
    let mut h = app();
    h.state_mut().shell.view.speed_menu = true;
    h.run();
    escape(&mut h);
    assert!(!h.state().shell.view.speed_menu);
}

#[test]
fn escape_closes_the_shortcuts_panel() {
    let mut h = app();
    h.state_mut().shell.view.shortcuts_open = true;
    h.run();
    escape(&mut h);
    assert!(!h.state().shell.view.shortcuts_open);
}

#[test]
fn escape_closes_only_the_topmost() {
    let mut h = app();
    {
        let v = &mut h.state_mut().shell.view;
        v.settings_open = true;
        v.open_menu = true;
        v.speed_menu = true;
        v.shortcuts_open = true;
    }
    h.run();
    let open = |h: &Harness<App>| {
        let v = &h.state().shell.view;
        [v.shortcuts_open, v.speed_menu, v.open_menu, v.settings_open]
    };
    assert_eq!(open(&h), [true, true, true, true]);
    escape(&mut h);
    assert_eq!(open(&h), [false, true, true, true]);
    escape(&mut h);
    assert_eq!(open(&h), [false, false, true, true]);
    escape(&mut h);
    assert_eq!(open(&h), [false, false, false, true]);
    escape(&mut h);
    assert_eq!(open(&h), [false, false, false, false]);
    // The list inside the settings panel closes before the panel does.
    {
        let v = &mut h.state_mut().shell.view;
        v.settings_open = true;
        v.audio_output_open = true;
    }
    h.run();
    escape(&mut h);
    assert!(h.state().shell.view.settings_open);
    assert!(!h.state().shell.view.audio_output_open);
}

//! One Escape rule in the shell: each press closes the topmost open layer and no other.

use anyplay_ui::model::*;
use anyplay_ui::shell::{Output, Shell, ViewState, close_topmost};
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
fn escape_closes_the_shortcuts_panel() {
    let mut h = app();
    h.state_mut().shell.view.shortcuts_open = true;
    h.run();
    escape(&mut h);
    assert!(!h.state().shell.view.shortcuts_open);
}

#[test]
fn escape_closes_a_menu_of_the_color_tab_first() {
    let mut h = app();
    h.state_mut().shell.view.color_menu = Some(ColorTag::Matrix);
    h.state_mut().shell.view.settings_open = true;
    h.run();
    escape(&mut h);
    assert_eq!(h.state().shell.view.color_menu, None);
    assert!(h.state().shell.view.settings_open);
}

#[test]
fn escape_closes_only_the_topmost() {
    let mut h = app();
    {
        let v = &mut h.state_mut().shell.view;
        v.settings_open = true;
        v.open_menu = true;
        v.analyze_menu = true;
        v.shortcuts_open = true;
    }
    h.run();
    let open = |h: &Harness<App>| {
        let v = &h.state().shell.view;
        [
            v.shortcuts_open,
            v.analyze_menu,
            v.open_menu,
            v.settings_open,
        ]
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

#[test]
fn escape_closes_the_field_without_a_change() {
    use anyplay_ui::panels::timeline::{CapField, Point};
    let mut h = app();
    let vm = h.state().vm.clone();
    h.state_mut().shell.view.cap_field = Some(CapField::new(
        &vm.transport,
        &vm.range,
        vm.transport.duration,
        Point::In,
    ));
    h.state_mut().shell.view.settings_open = true;
    h.run();
    h.run();
    escape(&mut h);
    // The field is the topmost layer: the settings panel stays.
    assert!(h.state().shell.view.cap_field.is_none());
    assert!(h.state().shell.view.settings_open);
    escape(&mut h);
    assert!(!h.state().shell.view.settings_open);
}

#[test]
fn each_layer_closes_in_the_order_of_the_spec() {
    let mut view = ViewState {
        shortcuts_open: true,
        analyze_menu: true,
        open_menu: true,
        caption_menu: true,
        audio_output_open: true,
        output_open: true,
        loudness_target_open: true,
        lut_menu_open: true,
        lut_replace_open: true,
        settings_open: true,
        ..ViewState::default()
    };
    let open = |v: &ViewState| {
        [
            v.shortcuts_open,
            v.analyze_menu,
            v.open_menu,
            v.caption_menu,
            v.audio_output_open,
            v.output_open,
            v.loudness_target_open,
            v.lut_menu_open,
            v.lut_replace_open,
            v.settings_open,
        ]
    };
    let layers = open(&view).len();
    for closed in 0..layers {
        let want: Vec<bool> = (0..layers).map(|i| i >= closed).collect();
        assert_eq!(open(&view).to_vec(), want, "after {closed} presses");
        assert!(close_topmost(&mut view));
    }
    assert_eq!(open(&view), [false; 10]);
    assert!(!close_topmost(&mut view), "nothing is left to close");
}

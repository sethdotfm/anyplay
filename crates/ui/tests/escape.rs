//! One Escape rule in the shell: each press closes the topmost open layer and no other.

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::shell::{Output, Shell, ViewState, close_topmost};
use anyplay_ui::workspace::{Place, Unit};
use anyplay_ui::{fonts, labels, testing, theme};
use egui_kittest::{Harness, kittest::Queryable};

struct App {
    shell: Shell,
    vm: ViewModel,
    actions: Vec<Action>,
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
                let out: Output = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions);
            },
            App {
                shell: Shell::default(),
                vm: testing::normal_file(),
                actions: Vec::new(),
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
        audio_track_open: true,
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
            v.audio_track_open,
        ]
    };
    let layers = open(&view).len();
    for closed in 0..layers {
        let want: Vec<bool> = (0..layers).map(|i| i >= closed).collect();
        assert_eq!(open(&view).to_vec(), want, "after {closed} presses");
        assert!(close_topmost(&mut view));
    }
    assert_eq!(open(&view), [false; 11]);
    assert!(!close_topmost(&mut view), "nothing is left to close");
}

/// The AUDIO tab in front with its list open.
fn audio_list<'a>() -> Harness<'a, App> {
    let mut h = app();
    let audio = &mut h.state_mut().vm.audio;
    audio.active_track = Some(ActiveTrack::Track(1));
    audio.track_choices = [
        ActiveTrack::Track(1),
        ActiveTrack::Track(2),
        ActiveTrack::All,
    ]
    .map(|pick| TrackChoice {
        pick,
        text: pick.name(),
    })
    .to_vec();
    h.state_mut().shell.view.tab = Tab::Audio;
    h.run();
    h
}

#[test]
fn escape_closes_the_audio_track_list() {
    let mut h = audio_list();
    h.get_by_label("TRACK 1").click();
    h.run();
    assert!(h.query_by_label(labels::ALL_TRACKS).is_some());
    h.state_mut().actions.clear();
    escape(&mut h);
    assert!(h.query_by_label(labels::ALL_TRACKS).is_none());
    assert!(h.state().actions.is_empty());
    // A list that does not show takes no key from the layers that do.
    h.state_mut().shell.view.audio_track_open = true;
    h.state_mut().shell.view.tab = Tab::File;
    h.run();
    assert!(!h.state().shell.view.audio_track_open);
}

#[test]
fn escape_closes_the_list_of_a_floating_tab_and_keeps_fullscreen() {
    let mut h = audio_list();
    let view = &mut h.state_mut().shell.view;
    view.workspace
        .send_away(Unit::Tab(Tab::Audio), Place::Floating(None));
    h.state_mut().vm.fullscreen = true;
    h.run_steps(8);
    h.state_mut().shell.view.audio_track_open = true;
    h.run_steps(2);
    h.state_mut().actions.clear();
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let left = |h: &Harness<App>| {
        let out = Action::SetFullscreen(false);
        h.state().actions.contains(&out)
    };
    assert!(!h.state().shell.view.audio_track_open);
    assert!(!left(&h), "{:?}", h.state().actions);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(left(&h));
}

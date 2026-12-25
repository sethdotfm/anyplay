//! The demo as an operator uses it, on the desktop and with no browser.

use anyplay_demo::demo::Demo;
use anyplay_demo::picture;
use anyplay_demo::transport::{Cmd, DURATION, Transport};
use anyplay_demo::view::aided;
use anyplay_scopes::{Aids, Band, Matrix};
use anyplay_ui::action::{Action, Setting};
use anyplay_ui::model::{EventKind, FaultKind, Job, LutStatus, Session, Tab};
use anyplay_ui::theme::ThemeSetting;
use anyplay_ui::workspace::{Place, Unit};
use eframe::egui::{Context, Key, Theme};
use egui_kittest::Harness;

/// Seconds of one step of the test clock.
const STEP: f32 = 0.05;

fn demo() -> Harness<'static, Option<Demo>> {
    let mut h = Harness::builder()
        .with_size([1600.0, 900.0])
        .with_step_dt(STEP)
        .build_ui_state(
            |ui, demo: &mut Option<Demo>| {
                demo.get_or_insert_with(|| Demo::new(ui.ctx())).ui(ui);
            },
            None,
        );
    h.step();
    h
}

fn state<'a>(h: &'a mut Harness<'_, Option<Demo>>) -> &'a mut Demo {
    h.state_mut().as_mut().expect("the first frame made it")
}

fn act(h: &mut Harness<'_, Option<Demo>>, action: Action) {
    let ctx: Context = h.ctx.clone();
    state(h).act(&ctx, action);
    h.step();
}

fn run(h: &mut Harness<'_, Option<Demo>>, seconds: f32) {
    for _ in 0..(seconds / STEP).ceil() as usize {
        h.step();
    }
}

#[test]
fn space_plays_and_the_meters_move() {
    let mut h = demo();
    let quiet = state(&mut h).view_model();
    assert!(!quiet.transport.playing);
    assert_eq!(quiet.audio.channels[0].peak_dbfs, f32::NEG_INFINITY);
    h.key_press(Key::Space);
    run(&mut h, 4.0);
    let vm = state(&mut h).view_model();
    assert!(vm.transport.playing);
    assert!((3.5..4.5).contains(&vm.transport.position));
    assert!(vm.audio.channels[0].peak_dbfs > -30.0);
    assert!(vm.loudness.short_term_lufs.is_some());
    h.key_press(Key::Space);
    h.step();
    assert!(!state(&mut h).view_model().transport.playing);
}

#[test]
fn each_clip_is_one_event_with_an_end() {
    let mut h = demo();
    for start in [5.9, 43.3, 5.9] {
        act(&mut h, Action::SeekTo(start));
        act(&mut h, Action::ShuttleForward);
        run(&mut h, 1.0);
        act(&mut h, Action::Pause);
    }
    let vm = state(&mut h).view_model();
    let clips: Vec<_> = vm
        .events
        .iter()
        .filter(|e| e.kind == EventKind::Clip)
        .collect();
    assert_eq!(clips.len(), 2, "{clips:?}");
    assert!(clips.iter().all(|e| e.data.channels == [2]));
    assert!(
        clips
            .iter()
            .all(|e| e.end.is_some_and(|t| t - e.start < 0.3))
    );
    assert!(vm.faults.iter().any(|f| f.kind == FaultKind::ChClip(2)));
    act(&mut h, Action::ResetMeters);
    assert!(state(&mut h).view_model().events.is_empty());
}

#[test]
fn channel_5_has_no_signal_in_its_silent_stretch() {
    let mut h = demo();
    act(&mut h, Action::SeekTo(12.0));
    act(&mut h, Action::PlayPause);
    run(&mut h, 4.0);
    let vm = state(&mut h).view_model();
    let silent: Vec<_> = vm.audio.channels.iter().filter(|c| c.silent).collect();
    assert_eq!(silent.len(), 1);
    assert_eq!(silent[0].number, 5);
}

#[test]
fn analyze_fills_the_tabs_and_finds_both_clips() {
    let mut h = demo();
    act(&mut h, Action::AnalyzeFile);
    assert!(matches!(
        state(&mut h).view_model().job,
        Job::Running { .. }
    ));
    run(&mut h, 4.0);
    let vm = state(&mut h).view_model();
    assert_eq!(vm.job, Job::Done);
    assert!(vm.tabs.file.measured.is_some());
    assert_eq!(vm.tabs.audio.peak_series.len(), 6);
    let clips = vm.events.iter().filter(|e| e.kind == EventKind::Clip);
    assert_eq!(clips.count(), 2);
    let loudness = vm.tabs.audio.sources[0].integrated_lufs.unwrap();
    assert!((-26.0..-18.0).contains(&loudness), "{loudness}");
}

#[test]
fn every_tab_draws_in_both_themes() {
    let mut h = demo();
    for (setting, theme) in [
        (ThemeSetting::Light, Theme::Light),
        (ThemeSetting::Dark, Theme::Dark),
    ] {
        act(&mut h, Action::SetSetting(Setting::Theme(setting)));
        assert_eq!(h.ctx.theme(), theme);
        for tab in Tab::ALL {
            state(&mut h).shell.view.tab = tab;
            run(&mut h, 0.2);
        }
    }
}

#[test]
fn close_shows_the_empty_window_and_open_brings_the_file_back() {
    let mut h = demo();
    act(&mut h, Action::Close);
    assert_eq!(state(&mut h).view_model().session, Session::Empty);
    act(&mut h, Action::OpenFileDialog);
    assert_eq!(state(&mut h).view_model().session, Session::File);
}

#[test]
fn an_action_that_the_demo_cannot_do_says_so() {
    let mut h = demo();
    for action in [
        Action::NewWindow,
        Action::LoadLut,
        Action::Exit,
        Action::OpenHelp,
    ] {
        act(&mut h, action.clone());
        assert!(state(&mut h).notice.is_some(), "{action:?}");
    }
    act(&mut h, Action::PlayPause);
    assert_eq!(state(&mut h).notice, None);
}

#[test]
fn shuttle_steps_the_speed_and_the_file_end_stops() {
    let mut t = Transport::default();
    for speed in [1.0, 2.0, 4.0, 8.0, 8.0] {
        t.command(Cmd::ShuttleForward);
        assert_eq!(t.speed(), speed);
    }
    assert!(!t.audio_on());
    t.command(Cmd::PlayBackward);
    assert_eq!(t.speed(), 4.0);
    t.advance(DURATION);
    assert!(!t.playing());
    assert_eq!(t.frame(), 1499);
    // PLAY at the end starts again.
    t.command(Cmd::Toggle);
    assert_eq!(t.frame(), 0);
}

#[test]
fn a_loop_goes_back_to_in() {
    let mut t = Transport::default();
    t.set_loop(Some((10.0, 12.0)));
    t.command(Cmd::Toggle);
    assert_eq!(t.position(), 10.0);
    t.advance(1.0);
    t.advance(1.5);
    assert!(t.playing());
    assert_eq!(t.position(), 10.0);
}

#[test]
fn the_camera_panel_opens_a_made_up_device_and_close_ends_it() {
    let mut h = demo();
    act(&mut h, Action::OpenCamera);
    assert!(state(&mut h).shell.view.source.open);
    run(&mut h, 0.2);
    h.key_press(Key::Enter);
    run(&mut h, 2.0);
    let vm = state(&mut h).view_model();
    assert_eq!(vm.session, Session::Live);
    let in_use = vm.sources.in_use.as_ref().unwrap();
    assert_eq!(in_use.name, "Studio Camera");
    assert_eq!(vm.audio.channels.len(), 2);
    assert!(vm.audio.channels[0].peak_dbfs > -30.0);
    assert!(vm.loudness.momentary_lufs.is_some());
    // The keys of a file do nothing here.
    let at = state(&mut h).transport.position();
    h.key_press(Key::Space);
    run(&mut h, 0.5);
    assert_eq!(state(&mut h).transport.position(), at);
    act(&mut h, Action::Close);
    let vm = state(&mut h).view_model();
    assert_eq!(vm.session, Session::Empty);
    assert_eq!(vm.sources.in_use, None);
}

#[test]
fn e_and_p_turn_the_picture_aids_on() {
    let mut h = demo();
    h.key_press(Key::E);
    h.step();
    h.key_press(Key::P);
    h.step();
    let aids = state(&mut h).view_model().picture.aids;
    assert!(aids.false_color && aids.peaking);

    // The gray steps under the bars go from black to white, so all the picture is a band or gray.
    let rgb = picture::frame(0);
    let look = Aids {
        false_color: true,
        ..Aids::default()
    };
    let out = aided(&rgb, look, Matrix::Bt709);
    let first = picture::WIDTH * (picture::HEIGHT - 1) * 3;
    let color = anyplay_ui::panels::view_aids::false_color(Band::Crushed);
    assert_eq!(out[first..first + 3], [color.r(), color.g(), color.b()]);
}

#[test]
fn a_factory_lut_changes_the_picture_and_says_applied() {
    let mut h = demo();
    act(&mut h, Action::SetLutSlot(0));
    let vm = state(&mut h).view_model();
    assert_eq!(vm.settings.lut.slot, Some(0));
    assert_eq!(vm.tabs.color.lut_status, Some(LutStatus::Applied));
    act(&mut h, Action::LoadFactoryLut(2));
    act(&mut h, Action::ReplaceLutSlot(0));
    let lut = state(&mut h).view_model().settings.lut;
    assert_eq!(
        (lut.slot, lut.slots[0].as_deref()),
        (Some(0), Some("V-LOG"))
    );
    act(&mut h, Action::ResetLutSlots);
    let lut = state(&mut h).view_model().settings.lut;
    assert_eq!((lut.slot, lut.slots[0].as_deref()), (Some(2), None));
    act(&mut h, Action::ClearLut);
    assert_eq!(state(&mut h).view_model().settings.lut.status, None);
}

#[test]
fn a_panel_in_its_own_window_draws_and_docks_again() {
    let mut h = demo();
    let meters = Unit::Meters;
    let workspace = |h: &mut Harness<'_, Option<Demo>>| state(h).shell.view.workspace.clone();
    state(&mut h)
        .shell
        .view
        .workspace
        .send_away(meters, Place::Floating(None));
    run(&mut h, 0.3);
    assert!(workspace(&mut h).is_floating(meters));
    state(&mut h).shell.view.workspace.dock(meters);
    run(&mut h, 0.3);
    assert!(workspace(&mut h).is_default());
}

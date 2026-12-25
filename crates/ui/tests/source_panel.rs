mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::ViewModel;
use anyplay_ui::panels::source_panel::Picker;
use anyplay_ui::shell::{Regions, Shell};
use anyplay_ui::source::*;
use anyplay_ui::{fonts, labels, testing, theme};
use common::{text_rects, texts};
use egui::{Key, Modifiers, Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

struct State {
    shell: Shell,
    vm: ViewModel,
    actions: Vec<Action>,
}

fn mode(width: u32, height: u32, fps: f64, color: Color) -> SourceMode {
    SourceMode {
        width,
        height,
        fps,
        color: Some(color),
    }
}

fn input(id: &str, name: &str) -> AudioChoice {
    AudioChoice {
        id: id.into(),
        name: name.into(),
    }
}

fn source(id: &str, kind: SourceKind, name: &str, modes: Vec<SourceMode>) -> Source {
    Source {
        id: id.into(),
        kind,
        name: name.into(),
        formats: Formats::Modes(modes),
        audio: vec![input("mic", "Desk Mic"), input("line", "Line In")],
        last_mode: None,
        default_audio: Some("mic".into()),
        missing_audio: None,
        busy: false,
        playable: true,
    }
}

fn studio() -> Source {
    let modes = vec![
        mode(1920, 1080, 60.0, Color::Uyvy),
        mode(1920, 1080, 59.94, Color::Uyvy),
        mode(1920, 1080, 29.97, Color::Uyvy),
        mode(1920, 1080, 29.97, Color::Nv12),
        mode(1280, 720, 60.0, Color::Uyvy),
        mode(640, 480, 30.0, Color::Yuyv),
    ];
    source("studio", SourceKind::Camera, "Studio Camera", modes)
}

fn single() -> Source {
    let mut s = source(
        "single",
        SourceKind::Camera,
        "Desk Webcam",
        vec![mode(1280, 720, 30.0, Color::Nv12)],
    );
    s.audio.clear();
    s.default_audio = None;
    s
}

fn ndi(n: u32) -> Source {
    let id = format!("ndi:{n}");
    let mut s = source(
        &id,
        SourceKind::Ndi,
        &format!("GALLERY-PC (Feed {n})"),
        vec![],
    );
    s.formats = Formats::FromSource;
    s.audio = vec![input(&id, "Feed audio")];
    s.default_audio = Some(id);
    s
}

fn with(list: Vec<Source>) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.sources = Sources {
        list,
        ..Sources::default()
    };
    vm
}

fn window<'a>(vm: ViewModel) -> Harness<'a, State> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, s: &mut State| {
                let out = s.shell.show(ui, &s.vm);
                s.actions.extend(out.actions);
            },
            State {
                shell: Shell::default(),
                vm,
                actions: Vec::new(),
            },
        );
    h.run();
    h
}

/// As `app` does for OPEN CAMERA.
fn open<'a>(vm: ViewModel) -> Harness<'a, State> {
    let mut h = window(vm);
    h.state_mut().shell.view.source.show();
    h.run();
    h.run();
    h
}

fn key(h: &mut Harness<'_, State>, key: Key) {
    h.key_press(key);
    h.run();
    h.run();
}

/// The lowest one: the panel is under the top bar, which has an OPEN of its own.
fn click(h: &mut Harness<'_, State>, label: &str) {
    h.query_all_by_label(label)
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap_or_else(|| panic!("no {label}"))
        .click();
    h.run();
    h.run();
}

/// The panel has a list for this row. The fact strip has captions of the same names.
fn has_list(h: &Harness<'_, State>, name: &str) -> bool {
    // Every panel field ends at one x, which nothing else in the window does.
    h.query_all_by_label(name)
        .any(|n| n.rect().left() > 100.0 && n.rect().right() == 557.0)
}

fn shows(h: &Harness<'_, State>, text: &str) -> bool {
    texts(h).iter().any(|t| t == text)
}

fn opened(h: &Harness<'_, State>) -> Option<(String, Option<SourceMode>, Option<String>)> {
    h.state().actions.iter().rev().find_map(|a| match a {
        Action::OpenSource { id, mode, audio } => Some((id.clone(), *mode, audio.clone())),
        _ => None,
    })
}

fn is_open(h: &Harness<'_, State>) -> bool {
    h.state().shell.view.source.open
}

#[test]
fn enter_opens_the_default_with_no_other_work() {
    let mut h = open(with(vec![studio()]));
    key(&mut h, Key::Enter);
    let best = mode(1920, 1080, 60.0, Color::Uyvy);
    assert_eq!(
        opened(&h),
        Some(("studio".into(), Some(best), Some("mic".into())))
    );
    assert!(!is_open(&h));
}

#[test]
fn the_keyboard_picks_from_a_list_and_opens() {
    let mut h = open(with(vec![studio()]));
    // Tab from OPEN wraps to DEVICE, then SIZE.
    key(&mut h, Key::Tab);
    key(&mut h, Key::Tab);
    key(&mut h, Key::Enter);
    assert_eq!(h.state().shell.view.source.open_list(), Some(Picker::Size));
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Enter);
    assert_eq!(h.state().shell.view.source.open_list(), None);
    assert!(opened(&h).is_none(), "picking a row opened the device");
    // The focus is back on SIZE: Enter opens its list again, Esc closes only that.
    key(&mut h, Key::Enter);
    assert_eq!(h.state().shell.view.source.open_list(), Some(Picker::Size));
    key(&mut h, Key::Escape);
    assert_eq!(h.state().shell.view.source.open_list(), None);
    assert!(is_open(&h));
    // At 1280x720 the rate and the color are text, so Tab goes to AUDIO IN, then OPEN.
    key(&mut h, Key::Tab);
    key(&mut h, Key::Tab);
    key(&mut h, Key::Enter);
    let (_, m, _) = opened(&h).expect("opened");
    assert_eq!(m, Some(mode(1280, 720, 60.0, Color::Uyvy)));
}

#[test]
fn a_paired_input_that_is_away_is_named() {
    let mut s = studio();
    s.default_audio = None;
    s.missing_audio = Some("Boom Mic".into());
    let mut h = open(with(vec![s]));
    assert!(shows(&h, "WAS Boom Mic"));
    // A choice of the operator answers it.
    click(&mut h, labels::AUDIO_IN);
    click(&mut h, "Desk Mic");
    assert!(!shows(&h, "WAS Boom Mic"));
}

#[test]
fn esc_closes_the_panel_with_no_open() {
    let mut h = open(with(vec![studio()]));
    key(&mut h, Key::Escape);
    assert!(!is_open(&h));
    assert!(opened(&h).is_none());
}

#[test]
fn esc_closes_the_panel_before_it_leaves_fullscreen() {
    let mut vm = with(vec![studio()]);
    vm.fullscreen = true;
    let mut h = open(vm);
    key(&mut h, Key::Escape);
    assert!(!is_open(&h));
    assert!(!h.state().actions.contains(&Action::SetFullscreen(false)));
}

#[test]
fn tab_stays_in_the_panel() {
    let mut h = open(with(vec![studio()]));
    for _ in 0..12 {
        key(&mut h, Key::Tab);
    }
    key(&mut h, Key::Enter);
    // Whatever has the focus is in the panel: a list opened, or the panel opened the device.
    let in_panel = h.state().shell.view.source.open_list().is_some() || opened(&h).is_some();
    assert!(in_panel, "{:?}", h.state().actions);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run();
}

#[test]
fn the_device_list_is_grouped_by_kind() {
    let mut card = studio();
    (card.id, card.kind, card.name) = ("card".into(), SourceKind::Card, "Capture Card IN 1".into());
    card.playable = false;
    let mut h = open(with(vec![ndi(1), card, studio(), ndi(2)]));
    // The panel starts on the first source that opens.
    assert!(shows(&h, "GALLERY-PC (Feed 1)"));
    click(&mut h, labels::DEVICE);
    let rows = text_rects(&h);
    let y = |name: &str| {
        rows.iter()
            .filter(|(t, _)| t == name)
            .map(|(_, r)| r.top())
            .fold(0.0, f32::max)
    };
    let order = [
        "Studio Camera",
        "Capture Card IN 1",
        "GALLERY-PC (Feed 1)",
        "GALLERY-PC (Feed 2)",
    ];
    assert!(order.windows(2).all(|w| y(w[0]) < y(w[1])), "{rows:?}");
    assert!(shows(&h, labels::CARD) && shows(&h, labels::NDI));
}

#[test]
fn an_ndi_source_shows_facts_and_opens_with_no_mode() {
    let mut h = open(with(vec![ndi(1)]));
    assert_eq!(
        texts(&h)
            .iter()
            .filter(|t| *t == labels::SET_BY_SOURCE)
            .count(),
        2
    );
    assert!(!has_list(&h, labels::SIZE), "SIZE is a fact");
    assert!(!has_list(&h, labels::SCOPE_COLOR));
    key(&mut h, Key::Enter);
    assert_eq!(
        opened(&h),
        Some(("ndi:1".into(), None, Some("ndi:1".into())))
    );
}

#[test]
fn one_choice_is_text_and_not_a_list() {
    let h = open(with(vec![single()]));
    for text in ["1280x720", "30 fps", labels::COLOR_NV12, labels::NO_AUDIO] {
        assert!(shows(&h, text), "{text}: {:?}", texts(&h));
    }
    for name in [labels::SIZE, labels::FRAME_RATE, labels::AUDIO_IN] {
        assert!(!has_list(&h, name), "{name} has a list");
    }
    assert!(has_list(&h, labels::DEVICE));
}

#[test]
fn a_change_that_moves_another_value_says_so() {
    let mut h = open(with(vec![studio()]));
    click(&mut h, labels::SIZE);
    click(&mut h, "640x480");
    assert!(shows(&h, "640x480") && shows(&h, "30 fps"));
    assert!(shows(&h, &labels::was("60 fps")), "{:?}", texts(&h));
    assert!(shows(&h, &labels::was(labels::COLOR_UYVY)));
    // Only the rates of this size are offered.
    assert!(!has_list(&h, labels::FRAME_RATE));
    click(&mut h, labels::OPEN);
    assert_eq!(
        opened(&h).unwrap().1,
        Some(mode(640, 480, 30.0, Color::Yuyv))
    );
}

#[test]
fn a_last_mode_that_the_device_lost_shows_what_it_was() {
    let mut s = studio();
    s.last_mode = Some(mode(1280, 720, 50.0, Color::Uyvy));
    let h = open(with(vec![s]));
    assert!(shows(&h, "60 fps"));
    assert!(shows(&h, &labels::was("50 fps")), "{:?}", texts(&h));
}

/// A session open on the studio camera at 1080p 29.97 NV12 with Line In.
fn live() -> ViewModel {
    let mut vm = testing::live();
    let m = mode(1920, 1080, 29.97, Color::Nv12);
    vm.sources = Sources {
        list: vec![studio()],
        in_use: Some(InUse {
            id: "studio".into(),
            name: "Studio Camera".into(),
            mode: Some(m),
            audio: Some(input("line", "Line In")),
            size: None,
            rate: None,
            running: true,
        }),
        ..Sources::default()
    };
    vm
}

#[test]
fn an_open_source_shows_what_is_in_use_and_applies_on_a_press() {
    let mut h = window(live());
    // The band says what is in use.
    for text in ["Studio Camera", "1920x1080 29.97 fps NV12", "Line In"] {
        assert!(shows(&h, text), "{text}: {:?}", texts(&h));
    }
    click(&mut h, labels::MODE);
    assert!(is_open(&h));
    assert_eq!(h.state().actions, [Action::RefreshDevices]);
    assert!(shows(&h, "29.97 fps") && shows(&h, labels::COLOR_NV12));
    let band = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).timeline;
    let apply = h.get_by_label(labels::APPLY).rect();
    assert!(apply.bottom() < band.top(), "the panel covers the band");
    // Nothing differs, so APPLY does nothing.
    click(&mut h, labels::APPLY);
    assert!(opened(&h).is_none() && is_open(&h));
    // A choice alone does not reopen the camera.
    click(&mut h, labels::FRAME_RATE);
    click(&mut h, "59.94 fps");
    assert!(opened(&h).is_none());
    click(&mut h, labels::APPLY);
    assert_eq!(
        opened(&h),
        Some((
            "studio".into(),
            Some(mode(1920, 1080, 59.94, Color::Uyvy)),
            Some("line".into())
        ))
    );
}

#[test]
fn a_failed_source_opens_again_with_the_same_choice() {
    let mut vm = live();
    vm.sources.in_use.as_mut().unwrap().running = false;
    let mut h = open(vm);
    key(&mut h, Key::Enter);
    assert_eq!(opened(&h).unwrap().1.unwrap().fps, 29.97);
}

#[test]
fn a_device_that_leaves_while_the_panel_is_open_is_named() {
    let mut h = open(with(vec![studio(), single()]));
    h.state_mut().vm.sources.list.remove(0);
    h.run();
    h.run();
    assert!(shows(&h, labels::DEVICE_DISCONNECTED));
    assert!(shows(&h, "Studio Camera"));
    click(&mut h, labels::OPEN);
    assert!(opened(&h).is_none(), "it opened another device");
    // It comes back, and the choice holds.
    h.state_mut().vm.sources.list.insert(0, studio());
    h.run();
    assert!(!shows(&h, labels::DEVICE_DISCONNECTED));
    click(&mut h, labels::OPEN);
    assert_eq!(opened(&h).unwrap().0, "studio");
}

#[test]
fn no_sources_and_a_failed_list_say_so() {
    let mut vm = with(Vec::new());
    let h = open(vm.clone());
    assert!(shows(&h, labels::NO_SOURCE_FOUND));
    assert!(!shows(&h, labels::DEVICE_LIST_FAILED));
    vm.sources.list_failed = true;
    let h = open(vm);
    assert!(shows(&h, labels::DEVICE_LIST_FAILED));
}

#[test]
fn a_denied_permission_stops_open_and_says_where_to_allow_it() {
    let mut vm = with(vec![studio()]);
    vm.sources.camera_denied = true;
    let mut h = open(vm.clone());
    assert!(shows(&h, labels::NO_CAMERA_PERMISSION));
    click(&mut h, labels::OPEN);
    assert!(opened(&h).is_none());

    vm.sources.camera_denied = false;
    vm.sources.audio_denied = true;
    let mut h = open(vm);
    assert!(shows(&h, labels::NO_AUDIO_INPUT_PERMISSION));
    click(&mut h, labels::OPEN);
    assert!(opened(&h).is_none());
    // Without sound it opens.
    click(&mut h, labels::AUDIO_IN);
    click(&mut h, labels::NO_AUDIO);
    click(&mut h, labels::OPEN);
    assert_eq!(opened(&h).unwrap().2, None);
}

#[test]
fn a_busy_device_and_a_card_say_why() {
    let mut s = studio();
    s.busy = true;
    let h = open(with(vec![s]));
    assert!(shows(&h, labels::IN_USE));
    let mut s = studio();
    (s.kind, s.playable) = (SourceKind::Card, false);
    let mut h = open(with(vec![s]));
    assert!(shows(&h, labels::CARD_CANNOT_PLAY));
    click(&mut h, labels::OPEN);
    assert!(opened(&h).is_none());
}

#[test]
fn a_press_outside_closes_the_panel_and_a_press_in_a_list_does_not() {
    let many: Vec<SourceMode> = (1..=20)
        .map(|i| mode(64 * i, 36 * i, 30.0, Color::Nv12))
        .collect();
    let mut h = open(with(vec![source("m", SourceKind::Camera, "Many", many)]));
    click(&mut h, labels::SIZE);
    click(&mut h, "1216x684");
    assert!(is_open(&h));
    let away = Pos2::new(1300.0, 500.0);
    h.hover_at(away);
    h.run();
    h.drag_at(away);
    h.run();
    h.drop_at(away);
    h.run();
    assert!(!is_open(&h));
}

#[test]
fn the_system_prompt_closes_the_panel() {
    let mut h = open(live());
    h.state_mut().vm.live_wait = Some(anyplay_ui::model::AccessWait::Camera);
    h.run();
    assert!(!is_open(&h));
}

#[test]
fn an_ndi_source_needs_no_camera_or_audio_permission() {
    let mut vm = with(vec![ndi(1)]);
    vm.sources.camera_denied = true;
    vm.sources.audio_denied = true;
    let mut h = open(vm);
    assert!(!shows(&h, labels::NO_CAMERA_PERMISSION));
    assert!(!shows(&h, labels::NO_AUDIO_INPUT_PERMISSION));
    key(&mut h, Key::Enter);
    assert_eq!(opened(&h).unwrap().0, "ndi:1");
}

#[test]
fn an_open_ndi_source_has_nothing_to_apply_until_a_choice_differs() {
    let mut vm = testing::live();
    vm.sources = Sources {
        list: vec![ndi(1)],
        in_use: Some(InUse {
            id: "ndi:1".into(),
            name: "GALLERY-PC (Feed 1)".into(),
            // The sender's format, once it is known.
            mode: Some(mode(1920, 1080, 59.94, Color::Uyvy)),
            audio: Some(input("ndi:1", "Feed audio")),
            size: Some("1920x1080".into()),
            rate: None,
            running: true,
        }),
        ..Sources::default()
    };
    let mut h = open(vm);
    click(&mut h, labels::APPLY);
    assert!(opened(&h).is_none() && is_open(&h));
}

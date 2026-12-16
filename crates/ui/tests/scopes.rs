mod common;

use anyplay_scopes::*;
use anyplay_ui::action::Action;
use anyplay_ui::model::{ScopesView, Session, Tab, ViewModel};
use anyplay_ui::panels::{scope_overlay, tabs};
use anyplay_ui::shell::{Regions, Shell, scopes_wanted};
use anyplay_ui::{labels, testing};
use common::*;
use egui::{Key, Modifiers, Rect};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

/// A frame with a ramp, so every scope has data.
fn data(kind: ScopeKind) -> ScopeData {
    let rgb: Vec<u8> = (0..64 * 8)
        .flat_map(|i| {
            let v = ((i % 64) * 4) as u8;
            [v, v / 2, 255 - v]
        })
        .collect();
    let f = Frame::new(64, 8, &rgb).unwrap();
    match kind {
        ScopeKind::Waveform => ScopeData::Waveform(waveform_luma(&f, Matrix::Bt709, 64)),
        ScopeKind::Parade => ScopeData::Parade(waveform_parade(&f, 64)),
        ScopeKind::Vectorscope => ScopeData::Vectorscope(vectorscope(&f, Matrix::Bt709)),
        ScopeKind::Histogram => ScopeData::Histogram(Box::new(histogram(&f, Matrix::Bt709))),
    }
}

fn model_with(kind: ScopeKind, range: SignalRange) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.scopes = ScopesView {
        kind,
        range,
        data: Some(data(kind)),
        ..ScopesView::default()
    };
    vm
}

fn tab_panel<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Scopes;
    h.run();
    h
}

fn drawn(h: &Harness<Panel>) -> Vec<String> {
    texts(h)
}

#[test]
fn scopes_axes_have_labels_and_units() {
    let wf = tab_panel(model_with(ScopeKind::Waveform, SignalRange::Limited));
    let t = drawn(&wf);
    // IRE on one side and code values on the other, with the unit named once for each axis.
    for want in [labels::IRE, labels::CODE, "0", "100", "16", "235"] {
        assert!(t.iter().any(|s| s == want), "waveform lacks {want}: {t:?}");
    }
    let full = tab_panel(model_with(ScopeKind::Waveform, SignalRange::Full));
    let t = drawn(&full);
    assert!(
        t.iter().any(|s| s == "255"),
        "full range ends at 255: {t:?}"
    );
    assert!(!t.iter().any(|s| s == "235"), "{t:?}");

    let vs = tab_panel(model_with(ScopeKind::Vectorscope, SignalRange::Limited));
    let t = drawn(&vs);
    for want in [
        labels::SCOPE_RED,
        labels::SCOPE_YELLOW,
        labels::SCOPE_BLUE,
        labels::SKIN,
    ] {
        assert!(
            t.iter().any(|s| s == want),
            "vectorscope lacks {want}: {t:?}"
        );
    }
    let hist = tab_panel(model_with(ScopeKind::Histogram, SignalRange::Limited));
    let t = drawn(&hist);
    for want in [labels::CODE, "16", "235"] {
        assert!(t.iter().any(|s| s == want), "histogram lacks {want}: {t:?}");
    }
    let parade = tab_panel(model_with(ScopeKind::Parade, SignalRange::Limited));
    let t = drawn(&parade);
    for want in [
        labels::IRE,
        labels::SCOPE_RED,
        labels::SCOPE_GREEN,
        labels::SCOPE_BLUE,
    ] {
        assert!(t.iter().any(|s| s == want), "parade lacks {want}: {t:?}");
    }
}

#[test]
fn vectorscope_graticule_is_labeled_with_both_targets() {
    let h = tab_panel(model_with(ScopeKind::Vectorscope, SignalRange::Limited));
    let t = drawn(&h);
    for want in [labels::PERCENT_75, labels::PERCENT_100] {
        assert!(t.iter().any(|s| s == want), "{want}: {t:?}");
    }
}

#[test]
fn scopes_use_limited_range_scale_for_limited_input() {
    let limited = tab_panel(model_with(ScopeKind::Histogram, SignalRange::Limited));
    let full = tab_panel(model_with(ScopeKind::Histogram, SignalRange::Full));
    assert!(drawn(&limited).iter().any(|s| s == "235"));
    assert!(drawn(&full).iter().any(|s| s == "255"));
    assert!(!drawn(&full).iter().any(|s| s == "235"));
}

#[test]
fn scopes_tab_is_a_drawer_tab_not_a_new_panel() {
    assert!(Tab::ALL.contains(&Tab::Scopes));
    assert_eq!(Tab::Scopes.label(), labels::TAB_SCOPES);
    // The regions are the same as before: the tab lives in the existing tabs region.
    let window = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0], SIZE[1]));
    let r = Regions::of(window);
    let before = [
        r.top_bar,
        r.fact_strip,
        r.alarms,
        r.picture,
        r.timeline,
        r.transport,
        r.right,
    ];
    assert!(before.iter().all(|b| window.contains_rect(*b)));
    assert!(r.right.contains_rect(r.tabs));
    // The tab bar draws the SCOPES label, uncut, inside the tabs region.
    let h = tab_panel(model_with(ScopeKind::Waveform, SignalRange::Limited));
    let (_, at) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::TAB_SCOPES)
        .expect("SCOPES tab drawn");
    assert!(r.tabs.contains_rect(at));
}

#[test]
fn scopes_tab_picks_the_kind_and_the_overlay() {
    let mut h = tab_panel(model_with(ScopeKind::Waveform, SignalRange::Limited));
    let at = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::PARADE)
        .expect("PARADE segment")
        .1
        .center();
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    assert!(
        h.state()
            .actions
            .contains(&Action::SetScopeKind(ScopeKind::Parade)),
        "{:?}",
        h.state().actions
    );
    let at = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::OVERLAY)
        .expect("OVERLAY button")
        .1
        .center();
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    assert!(h.state().actions.contains(&Action::SetScopeOverlay(true)));
}

#[test]
fn scope_overlay_toggles_on_the_picture() {
    let on = {
        let mut vm = model_with(ScopeKind::Waveform, SignalRange::Limited);
        vm.scopes.overlay = true;
        vm
    };
    let mut h = harness(on, SIZE, |r| r.picture, scope_overlay::show);
    h.run();
    let area = Regions::of(Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(SIZE[0], SIZE[1]),
    ))
    .picture;
    let t = text_rects(&h);
    assert!(
        t.iter()
            .any(|(s, r)| s == labels::IRE && area.contains_rect(*r)),
        "{t:?}"
    );
    // The key S asks for the other state, and only when no text field has the keyboard.
    h.key_press(Key::S);
    h.run();
    assert!(h.state().actions.contains(&Action::SetScopeOverlay(false)));

    let mut off = harness(
        model_with(ScopeKind::Waveform, SignalRange::Limited),
        SIZE,
        |r| r.picture,
        scope_overlay::show,
    );
    off.run();
    assert!(texts(&off).is_empty(), "{:?}", texts(&off));
    off.key_press(Key::S);
    off.run();
    assert!(off.state().actions.contains(&Action::SetScopeOverlay(true)));

    // A key with a modifier is another command.
    let mut ctrl = harness(
        model_with(ScopeKind::Waveform, SignalRange::Limited),
        SIZE,
        |r| r.picture,
        scope_overlay::show,
    );
    ctrl.run();
    ctrl.key_press_modifiers(Modifiers::COMMAND, Key::S);
    ctrl.run();
    assert!(ctrl.state().actions.is_empty());
}

#[test]
fn scope_overlay_stays_off_in_the_empty_state_and_over_an_error() {
    let mut vm = model_with(ScopeKind::Waveform, SignalRange::Limited);
    vm.scopes.overlay = true;
    vm.session = Session::Empty;
    let mut h = harness(vm, SIZE, |r| r.picture, scope_overlay::show);
    h.run();
    assert!(texts(&h).is_empty());
}

#[test]
fn scopes_do_no_work_while_hidden() {
    let mut shell = Shell::default();
    let vm = model_with(ScopeKind::Waveform, SignalRange::Limited);
    assert!(!scopes_wanted(&vm, &shell.view), "hidden by default");
    shell.view.tab = Tab::Scopes;
    assert!(scopes_wanted(&vm, &shell.view), "the tab shows it");
    shell.view.tab = Tab::Video;
    assert!(!scopes_wanted(&vm, &shell.view));
    let mut vm = vm;
    vm.scopes.overlay = true;
    assert!(scopes_wanted(&vm, &shell.view), "the overlay shows it");
    // A covered overlay is hidden, so it reads no frame.
    vm.settings_open = true;
    assert!(!scopes_wanted(&vm, &shell.view), "under the settings panel");
    vm.settings_open = false;
    vm.picture.error = Some((
        anyplay_ui::model::Fault::new(anyplay_ui::model::FaultKind::CannotPlayThisFile),
        String::new(),
    ));
    assert!(!scopes_wanted(&vm, &shell.view), "over an error");
    shell.view.tab = Tab::Scopes;
    assert!(
        !scopes_wanted(&vm, &shell.view),
        "no picture for the tab either"
    );
    vm.picture.error = None;
    // The empty state has no picture, so no scope.
    vm.session = Session::Empty;
    assert!(!scopes_wanted(&vm, &shell.view));
}

#[test]
fn six_tab_labels_fit_at_the_narrowest_column() {
    let mut h = harness(
        model_with(ScopeKind::Waveform, SignalRange::Limited),
        SIZE,
        |_| {
            Regions::layout(
                Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0], SIZE[1])),
                anyplay_ui::theme::RIGHT_COLUMN_MIN_WIDTH,
            )
            .tabs
        },
        tabs::show,
    );
    h.state_mut().view.tab = Tab::Scopes;
    h.run();
    let strip = tabs::bar(
        Regions::layout(
            Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0], SIZE[1])),
            anyplay_ui::theme::RIGHT_COLUMN_MIN_WIDTH,
        )
        .tabs,
    );
    for tab in Tab::ALL {
        let (_, at) = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == tab.label())
            .unwrap_or_else(|| panic!("{} not drawn", tab.label()));
        assert!(
            strip.contains_rect(at),
            "{}: {at:?} outside {strip:?}",
            tab.label()
        );
    }
}

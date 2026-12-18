mod common;

use anyplay_scopes::*;
use anyplay_ui::action::Action;
use anyplay_ui::model::{ScopesView, Session, Tab, ViewModel};
use anyplay_ui::panels::{scope_overlay, scopes_tab, tabs};
use anyplay_ui::shell::{Regions, Shell, scopes_wanted};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Key, Modifiers, Rect};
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
    model_of(&[kind], range)
}

fn model_of(kinds: &[ScopeKind], range: SignalRange) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.scopes = ScopesView {
        kinds: kinds.to_vec(),
        range,
        data: kinds.iter().map(|k| data(*k)).collect(),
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
            .contains(&Action::ToggleScopeKind(ScopeKind::Parade)),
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

fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The opaque color of a trace pixel drawn over the well.
fn over_well(c: Color32) -> Color32 {
    let a = f32::from(c.a()) / 255.0;
    let w = theme::AP_SCOPE_WELL;
    let mix = |t: u8, b: u8| (f32::from(t) / a * a + f32::from(b) * (1.0 - a)).round() as u8;
    let u = c.to_srgba_unmultiplied();
    Color32::from_rgb(mix(u[0], w.r()), mix(u[1], w.g()), mix(u[2], w.b()))
}

fn tab_in(vm: ViewModel, showing: egui::Theme) -> Harness<'static, Panel> {
    theme::set_showing(showing);
    let mut h = harness(vm, SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Scopes;
    h.run();
    h
}

#[test]
fn scope_well_is_dark_in_light_mode() {
    for showing in [egui::Theme::Light, egui::Theme::Dark] {
        for kind in scopes_tab::KINDS {
            for mode in scopes_tab::MODES {
                let mut vm = model_with(kind, SignalRange::Limited);
                vm.scopes.mode = mode;
                let h = tab_in(vm, showing);
                // The scope runs below the fold of the drawer, so the whole window counts.
                let fills = fill_colors_in(&h, Rect::EVERYTHING);
                assert!(
                    fills.contains(&theme::AP_SCOPE_WELL),
                    "{showing:?} {kind:?} {mode:?} has no well: {fills:?}"
                );
                // The frame around the well follows the theme.
                assert!(fills.contains(&theme::now().surface_base), "{showing:?}");
            }
        }
        // Every trace at its brightest, every grid, mark and caption color, on the well.
        let well = theme::AP_SCOPE_WELL;
        assert!(luminance(well) < 0.01, "the well is near black");
        let mut traces = vec![
            over_well(theme::scope_trace(1, 1)),
            over_well(theme::scope_trace_mean([0, 0, 0], 1, 1)),
            over_well(theme::scope_trace_mean([20, 0, 0], 1, 1)),
            over_well(theme::scope_trace_mean([0, 0, 30], 1, 1)),
        ];
        for c in scopes_tab::part_colors(anyplay_scopes::TraceMode::Color) {
            traces.push(over_well(theme::scope_trace_in(c, 1, 1)));
        }
        for t in anyplay_scopes::Target::ALL {
            let (x, y) = target_bin(Matrix::Bt709, t, 100);
            let at = |i: usize| i as f32 / 255.0 - 0.5;
            traces.push(theme::scope_hue(at(x), at(y)));
        }
        for c in traces.iter().chain([&theme::AP_SCOPE_TEXT]) {
            assert!(
                contrast(*c, well) >= 4.5,
                "{c:?} on the well: {}",
                contrast(*c, well)
            );
        }
        assert!(contrast(theme::AP_SCOPE_MARK, well) >= 3.0);
        assert!(contrast(theme::AP_SCOPE_GRID, well) > 1.3);
    }
    // The light frame and the old light grey trace were the problem: that pair stays below 2:1.
    assert!(contrast(theme::AP_METER_HOLD, theme::LIGHT.surface_base) < 2.0);
    theme::set_showing(egui::Theme::Dark);
}

/// A frame of one column: `pixels` from top to bottom.
fn column_frame(pixels: &[[u8; 3]]) -> Vec<u8> {
    pixels.iter().flatten().copied().collect()
}

#[test]
fn mono_trace_is_the_present_grey() {
    let rgb = column_frame(&[[200, 0, 0], [200, 0, 0], [0, 0, 200]]);
    let f = Frame::new(1, 3, &rgb).unwrap();
    let w = waveform_luma_color(&f, Matrix::Bt709, 1);
    let mono = scopes_tab::waveform_image(&w, scopes_tab::Tint::Mono);
    // Row 0 is level 255. Red lands at 43 (2 pixels), blue at 14 (1 pixel).
    let px = |img: &egui::ColorImage, level: usize| img.pixels()[(255 - level) * img.width()];
    assert_eq!(px(&mono, 43), theme::scope_trace(2, 2));
    assert_eq!(px(&mono, 14), theme::scope_trace(1, 2));
    assert_eq!(px(&mono, 0), Color32::TRANSPARENT);
    let grey = px(&mono, 43).to_srgba_unmultiplied();
    let hold = theme::AP_METER_HOLD;
    assert_eq!([grey[0], grey[1], grey[2]], [hold.r(), hold.g(), hold.b()]);
    // MONO paints every scope grey: the parade parts, the histogram and the vectorscope.
    assert_eq!(
        scopes_tab::part_colors(TraceMode::Mono),
        [theme::AP_METER_RMS; 3]
    );
    let v = vectorscope(&f, Matrix::Bt709);
    let img = scopes_tab::vector_image(&v, TraceMode::Mono);
    for p in img.pixels().iter().filter(|p| p.a() > 0) {
        let u = p.to_srgba_unmultiplied();
        assert_eq!([u[0], u[1], u[2]], [hold.r(), hold.g(), hold.b()]);
    }
    // A new session is in MONO.
    assert_eq!(ScopesView::default().mode, TraceMode::Mono);
}

#[test]
fn color_parade_traces_red_green_blue() {
    let [r, g, b] = scopes_tab::part_colors(TraceMode::Color);
    assert_eq!(
        [r, g, b],
        [
            theme::AP_SCOPE_RED,
            theme::AP_SCOPE_GREEN,
            theme::AP_SCOPE_BLUE
        ]
    );
    // Each part is mostly its own primary.
    assert!(r.r() > r.g() && r.r() > r.b());
    assert!(g.g() > g.r() && g.g() > g.b());
    assert!(b.b() > b.r() && b.b() > b.g());
    // The trace colors are not the status colors, so they do not read as a warning.
    for c in [r, g, b] {
        for p in [theme::DARK, theme::LIGHT] {
            for status in [
                p.status_warn,
                p.status_error,
                p.lamp_warn,
                p.lamp_error,
                p.confirm,
            ] {
                assert_ne!(c, status);
            }
        }
    }
    let rgb = column_frame(&[[255, 0, 0]]);
    let f = Frame::new(1, 1, &rgb).unwrap();
    let p = waveform_parade(&f, 1);
    let img = scopes_tab::waveform_image(&p.r, scopes_tab::Tint::Fixed(r));
    let u = img.pixels()[0].to_srgba_unmultiplied();
    assert_eq!(
        [u[0], u[1], u[2]],
        [r.r(), r.g(), r.b()],
        "level 255 is row 0"
    );
    // The histogram R, G and B strips fill in the same colors; the tab paints them.
    let mut vm = model_with(ScopeKind::Histogram, SignalRange::Limited);
    vm.scopes.mode = TraceMode::Color;
    let h = tab_in(vm, egui::Theme::Dark);
    let fills = fill_colors_in(&h, Rect::EVERYTHING);
    for c in [r, g, b, theme::AP_METER_HOLD] {
        assert!(fills.contains(&c), "{c:?} not in {fills:?}");
    }
    let mut vm = model_with(ScopeKind::Histogram, SignalRange::Limited);
    vm.scopes.mode = TraceMode::Mono;
    let h = tab_in(vm, egui::Theme::Dark);
    let fills = fill_colors_in(&h, Rect::EVERYTHING);
    assert!(!fills.contains(&r) && !fills.contains(&g) && !fills.contains(&b));
}

#[test]
fn color_waveform_bin_takes_the_mean_pixel_color() {
    // Two colors with the same BT.709 luma (79) share one bin: the mean is (17, 100, 50).
    let rgb = column_frame(&[[0, 100, 100], [34, 100, 0], [200, 0, 0]]);
    let f = Frame::new(1, 3, &rgb).unwrap();
    let w = waveform_luma_color(&f, Matrix::Bt709, 1);
    assert_eq!(w.mean_rgb(0, 79), Some([17, 100, 50]));
    let img = scopes_tab::waveform_image(&w, scopes_tab::Tint::Mean);
    let px = |level: usize| img.pixels()[(255 - level) * img.width()];
    assert_eq!(px(79), theme::scope_trace_mean([17, 100, 50], 2, 2));
    assert_eq!(px(43), theme::scope_trace_mean([200, 0, 0], 1, 2));
    assert_eq!(px(0), Color32::TRANSPARENT);
    // The color keeps the hue of the mean and is lifted to the trace brightness.
    let u = theme::scope_trace_mean([17, 100, 50], 2, 2).to_srgba_unmultiplied();
    assert_eq!(
        u[1],
        theme::AP_METER_HOLD.g(),
        "the brightest part is lifted"
    );
    assert!(
        u[1] > u[2] && u[2] > u[0],
        "green, then blue, then red: {u:?}"
    );
    // A dark primary mixes toward the grey only as far as the well needs, and stays its hue.
    let red = theme::scope_trace_mean([200, 0, 0], 1, 1).to_srgba_unmultiplied();
    assert!(red[0] > red[1] + 100 && red[1] == red[2], "{red:?}");
    // Alpha comes from the bin count, as in MONO.
    assert_eq!(px(79).a(), theme::scope_trace(2, 2).a());
    assert_eq!(px(43).a(), theme::scope_trace(1, 2).a());
}

#[test]
fn color_vector_point_takes_its_hue() {
    let at = |i: usize| i as f32 / 255.0 - 0.5;
    let hue = |t: Target| {
        let (x, y) = target_bin(Matrix::Bt709, t, 100);
        theme::scope_hue(at(x), at(y))
    };
    let r = hue(Target::Red);
    assert!(r.r() > r.g() && r.r() > r.b(), "{r:?}");
    let g = hue(Target::Green);
    assert!(g.g() > g.r() && g.g() > g.b(), "{g:?}");
    let b = hue(Target::Blue);
    assert!(b.b() > b.r() && b.b() > b.g(), "{b:?}");
    let y = hue(Target::Yellow);
    assert!(y.r() > y.b() && y.g() > y.b(), "{y:?}");
    // The center has no hue.
    let c = theme::scope_hue(0.0, 0.0);
    assert_eq!(c, theme::AP_METER_HOLD);
    // The texture paints each landed point in the hue of its position.
    let rgb = column_frame(&[[255, 0, 0], [0, 0, 255]]);
    let f = Frame::new(1, 2, &rgb).unwrap();
    let v = vectorscope(&f, Matrix::Bt709);
    let img = scopes_tab::vector_image(&v, TraceMode::Color);
    let (rx, ry) = target_bin(Matrix::Bt709, Target::Red, 100);
    let p = img.pixels()[(255 - ry) * 256 + rx].to_srgba_unmultiplied();
    let want = theme::scope_hue(at(rx), at(ry));
    assert_eq!([p[0], p[1], p[2]], [want.r(), want.g(), want.b()]);
    assert!(p[3] > 0);
    // Points that no pixel reached stay clear.
    assert_eq!(img.pixels()[0], Color32::TRANSPARENT);
}

#[test]
fn scope_mode_segment_picks_color_and_mono() {
    let mut h = tab_panel(model_with(ScopeKind::Waveform, SignalRange::Limited));
    // The COLOR tab name is in the tab bar above; the segment is the lower one.
    let at = text_rects(&h)
        .into_iter()
        .filter(|(t, _)| t == labels::SCOPE_COLOR)
        .max_by(|a, b| a.1.top().total_cmp(&b.1.top()))
        .expect("COLOR segment")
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
            .contains(&Action::SetScopeMode(TraceMode::Color)),
        "{:?}",
        h.state().actions
    );
    assert!(texts(&h).iter().any(|t| t == labels::SCOPE_MONO));
}

/// The wells painted, top to bottom then left to right.
fn wells<S>(h: &Harness<S>) -> Vec<Rect> {
    let mut w: Vec<Rect> = shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r) if r.fill == theme::AP_SCOPE_WELL => Some(r.rect),
            _ => None,
        })
        .collect();
    w.sort_by(|a, b| {
        a.top()
            .total_cmp(&b.top())
            .then(a.left().total_cmp(&b.left()))
    });
    w
}

/// The frame of each scope: the theme's base fill around a well, top to bottom then left to right.
fn frames<S>(h: &Harness<S>) -> Vec<Rect> {
    let w = wells(h);
    let mut f: Vec<Rect> = shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r)
                if r.fill == theme::now().surface_base
                    && w.iter().any(|well| r.rect.contains_rect(*well)) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    f.sort_by(|a, b| {
        a.top()
            .total_cmp(&b.top())
            .then(a.left().total_cmp(&b.left()))
    });
    f.dedup();
    f
}

fn press<S>(h: &mut Harness<S>, at: egui::Pos2) {
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
}

#[test]
fn scope_names_toggle_and_keep_one_on() {
    // The model: a name turns its scope on or off, the set keeps the row order, and the last one
    // on stays on.
    let mut s = ScopesView::default();
    assert_eq!(s.kinds, [ScopeKind::Waveform]);
    s.kinds = s.toggled(ScopeKind::Histogram);
    assert_eq!(s.kinds, [ScopeKind::Waveform, ScopeKind::Histogram]);
    s.kinds = s.toggled(ScopeKind::Vectorscope);
    assert_eq!(
        s.kinds,
        [
            ScopeKind::Waveform,
            ScopeKind::Vectorscope,
            ScopeKind::Histogram
        ]
    );
    s.kinds = s.toggled(ScopeKind::Waveform);
    s.kinds = s.toggled(ScopeKind::Histogram);
    assert_eq!(s.kinds, [ScopeKind::Vectorscope]);
    assert_eq!(s.toggled(ScopeKind::Vectorscope), [ScopeKind::Vectorscope]);
    // Data follows the kind, not the place in the list.
    let vm = model_of(
        &[ScopeKind::Parade, ScopeKind::Histogram],
        SignalRange::Limited,
    );
    assert!(matches!(
        vm.scopes.data_of(ScopeKind::Histogram),
        Some(ScopeData::Histogram(_))
    ));
    assert!(vm.scopes.data_of(ScopeKind::Waveform).is_none());

    // The tab: a press on a name that is off asks for it, and on one that is on asks to turn it
    // off, while another is on.
    let mut h = tab_panel(model_of(
        &[ScopeKind::Waveform, ScopeKind::Parade],
        SignalRange::Limited,
    ));
    for (name, kind) in [
        (labels::VECTOR, ScopeKind::Vectorscope),
        (labels::PARADE, ScopeKind::Parade),
    ] {
        let at = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == name)
            .unwrap_or_else(|| panic!("{name}"))
            .1
            .center();
        press(&mut h, at);
        assert!(
            h.state().actions.contains(&Action::ToggleScopeKind(kind)),
            "{name}: {:?}",
            h.state().actions
        );
    }
    // The last one on cannot be turned off: its press asks for nothing.
    let mut one = tab_panel(model_with(ScopeKind::Histogram, SignalRange::Limited));
    let at = text_rects(&one)
        .into_iter()
        .filter(|(t, _)| t == labels::HISTOGRAM)
        .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
        .expect("HISTOGRAM")
        .1
        .center();
    press(&mut one, at);
    assert!(
        !one.state()
            .actions
            .iter()
            .any(|a| matches!(a, Action::ToggleScopeKind(_))),
        "{:?}",
        one.state().actions
    );
}

#[test]
fn two_scopes_stack_in_the_tab() {
    let area = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(400.0, 500.0));
    let c = scopes_tab::cells(area, 2);
    assert_eq!(c.len(), 2);
    assert_eq!(c[0].left(), c[1].left());
    assert_eq!(c[0].width(), area.width());
    assert!(c[0].bottom() < c[1].top(), "a gap between them");
    assert_eq!(c[0].top(), area.top());
    assert_eq!(c[1].bottom(), area.bottom());
    assert_eq!(c[0].height(), c[1].height());
    // One fills the area.
    assert_eq!(scopes_tab::cells(area, 1), vec![area]);

    let h = tab_panel(model_of(
        &[ScopeKind::Waveform, ScopeKind::Vectorscope],
        SignalRange::Limited,
    ));
    let w = wells(&h);
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(w[0].bottom() < w[1].top(), "stacked: {w:?}");
    // WAVEFORM on top, with its IRE scale; VECTOR under it, its square plot in the middle.
    let t = text_rects(&h);
    let ire = t.iter().find(|(s, _)| s == labels::IRE).expect("IRE").1;
    let skin = t.iter().find(|(s, _)| s == labels::SKIN).expect("SKIN").1;
    assert!(ire.bottom() <= w[1].top() && skin.top() >= w[1].top());
    assert!(w[0].height() >= scopes_tab::CELL_MIN_HEIGHT - 2.0 * theme::SPACE_3 - 40.0);
}

#[test]
fn four_scopes_make_a_grid() {
    let area = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let c = scopes_tab::cells(area, 4);
    assert_eq!(c.len(), 4);
    // Row order: WAVEFORM, PARADE on top; VECTOR, HISTOGRAM below.
    assert_eq!(c[0].top(), c[1].top());
    assert_eq!(c[2].top(), c[3].top());
    assert_eq!(c[0].left(), c[2].left());
    assert_eq!(c[1].left(), c[3].left());
    assert!(c[0].right() < c[1].left() && c[0].bottom() < c[2].top());
    assert!(c.iter().all(|r| area.contains_rect(*r)));
    // Three use the same grid and leave the last cell empty.
    assert_eq!(scopes_tab::cells(area, 3), c[..3].to_vec());
    assert!(scopes_tab::cells(area, 0).is_empty());

    let h = tab_panel(model_of(&ScopeKind::ALL, SignalRange::Limited));
    assert_eq!(wells(&h).len(), 4);
    let f = frames(&h);
    assert_eq!(f.len(), 4, "{f:?}");
    assert_eq!(f[0].top(), f[1].top());
    assert_eq!(f[2].top(), f[3].top());
    assert_eq!(f[0].left(), f[2].left());
    assert_eq!(f[1].left(), f[3].left());
    assert!(f[0].right() < f[1].left() && f[0].bottom() < f[2].top());
    // VECTOR, the third, keeps a square plot centered in its cell: SKIN is drawn inside it.
    let skin = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::SKIN)
        .expect("SKIN")
        .1;
    assert!(f[2].contains_rect(skin), "{skin:?} not in {:?}", f[2]);
}

#[test]
fn overlay_shows_every_scope_that_is_on() {
    let picture = Regions::of(Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(SIZE[0], SIZE[1]),
    ))
    .picture;
    for kinds in [
        vec![ScopeKind::Waveform],
        vec![ScopeKind::Waveform, ScopeKind::Vectorscope],
        ScopeKind::ALL.to_vec(),
    ] {
        let mut vm = model_of(&kinds, SignalRange::Limited);
        vm.scopes.overlay = true;
        let mut h = harness(vm, SIZE, |r| r.picture, scope_overlay::show);
        h.run();
        assert_eq!(wells(&h).len(), kinds.len(), "{kinds:?}");
        let w = frames(&h);
        assert_eq!(w.len(), kinds.len(), "{kinds:?}: {w:?}");
        // One strip: the same top and height, side by side, inside the picture.
        assert!(
            w.iter()
                .all(|r| r.top() == w[0].top() && r.height() == w[0].height())
        );
        for pair in w.windows(2) {
            assert!(pair[0].right() <= pair[1].left(), "{w:?}");
        }
        let rect = scope_overlay::overlay_rect(picture, kinds.len());
        assert!(picture.contains_rect(rect));
        assert!(w.iter().all(|r| rect.contains_rect(*r)), "{rect:?} {w:?}");
    }
    // The default width grows with the count, and never leaves the picture.
    let one = scope_overlay::overlay_rect(picture, 1).width();
    let two = scope_overlay::overlay_rect(picture, 2).width();
    let four = scope_overlay::overlay_rect(picture, 4).width();
    assert_eq!(one, scope_overlay::OVERLAY_WIDTH);
    assert!(two > one && four > two, "{one} {two} {four}");
    let small = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 300.0));
    assert!(scope_overlay::overlay_rect(small, 4).width() < small.width());
    // In fullscreen the smallest size is per scope.
    assert_eq!(
        anyplay_ui::shell::scope_overlay_min(3).x,
        3.0 * anyplay_ui::shell::SCOPE_OVERLAY_MIN.x
    );
    assert_eq!(
        anyplay_ui::shell::scope_overlay_min(3).y,
        anyplay_ui::shell::SCOPE_OVERLAY_MIN.y
    );
}

#[test]
fn no_frame_read_with_no_scope_on_screen() {
    let mut shell = Shell::default();
    let mut vm = model_of(&ScopeKind::ALL, SignalRange::Limited);
    // Four scopes on, but none on screen: no frame.
    assert!(!scopes_wanted(&vm, &shell.view));
    shell.view.tab = Tab::Scopes;
    assert!(scopes_wanted(&vm, &shell.view));
    shell.view.tab = Tab::Audio;
    vm.scopes.overlay = true;
    assert!(scopes_wanted(&vm, &shell.view));
    vm.settings_open = true;
    assert!(!scopes_wanted(&vm, &shell.view));
}

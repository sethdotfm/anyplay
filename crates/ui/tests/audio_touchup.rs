//! The audio section's finish: the meter height handle, the 440 px column, and the pointer
//! states of the meters, the fader and the loudness cells.

mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::{loudness, meters};
use anyplay_ui::shell::{
    self, METER_SNAP, Output, Regions, Shell, clamp_meter_height, default_meter_height,
    snap_meter_height,
};
use anyplay_ui::{fonts, testing, theme};
use common::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::Harness;

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
}

const WINDOW: [f32; 2] = [1440.0, 900.0];

fn app<'a>(size: [f32; 2], right_width: Option<f32>) -> Harness<'a, App> {
    let mut shell = Shell::default();
    shell.view.right_width = right_width;
    Harness::builder()
        .with_size(size)
        .with_step_dt(0.25)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app| app.last = Some(app.shell.show(ui, &app.vm)),
            App {
                shell,
                vm: testing::normal_file(),
                last: None,
            },
        )
}

fn regions(h: &Harness<App>) -> Regions {
    h.state().last.as_ref().unwrap().regions
}

fn handle_at(h: &Harness<App>) -> Pos2 {
    let r = regions(h);
    Pos2::new(r.right.center().x, r.meters.bottom())
}

fn press(h: &mut Harness<App>, at: Pos2) {
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
}

#[test]
fn meter_height_handle_follows_the_pointer() {
    let mut h = app(WINDOW, None);
    h.run();
    let top = regions(&h).meters.top();
    // Grab the handle 3 px below the divider: the divider keeps that 3 px under the pointer.
    let start = handle_at(&h) + vec2(0.0, 3.0);
    press(&mut h, start);
    for dy in [60.0, 25.0, 90.0, 40.0] {
        let to = start + vec2(0.0, dy);
        h.hover_at(to);
        h.run();
        assert_eq!(regions(&h).meters.bottom(), to.y - 3.0, "dy {dy}");
    }
    h.drop_at(start + vec2(0.0, 40.0));
    h.run();
    assert_eq!(regions(&h).meters.height(), start.y - 3.0 - top + 40.0);

    // A pull past the limit and back leaves no drift: the divider is where the pointer is.
    let at = handle_at(&h) + vec2(0.0, 3.0);
    press(&mut h, at);
    h.hover_at(Pos2::new(at.x, 5000.0));
    h.run();
    let far = regions(&h).meters.height();
    assert!(far < 5000.0 - top);
    let back = at + vec2(0.0, 20.0);
    h.hover_at(back);
    h.run();
    assert_eq!(regions(&h).meters.bottom(), back.y - 3.0);
}

#[test]
fn meter_height_handle_snaps_to_the_equal_share() {
    let mut h = app(WINDOW, None);
    h.run();
    let share = regions(&h).meters.height();
    let right_height = regions(&h).right.height();
    assert_eq!(share, default_meter_height(right_height));
    let start = handle_at(&h);
    // Pull away, then back to within the snap distance.
    press(&mut h, start);
    h.hover_at(start + vec2(0.0, 80.0));
    h.run();
    assert_eq!(regions(&h).meters.height(), share + 80.0);
    h.hover_at(start + vec2(0.0, METER_SNAP - 1.0));
    h.run();
    assert_eq!(regions(&h).meters.height(), share, "inside the snap");
    h.hover_at(start + vec2(0.0, METER_SNAP + 2.0));
    h.run();
    assert_eq!(
        regions(&h).meters.height(),
        share + METER_SNAP + 2.0,
        "outside the snap the height is the pointer's"
    );
    h.hover_at(start - vec2(0.0, METER_SNAP - 1.0));
    h.run();
    h.drop_at(start - vec2(0.0, METER_SNAP - 1.0));
    h.run();
    // A drag that ends on the snap saves "no height", so the share follows the window.
    assert_eq!(h.state().shell.view.meter_height, None);
    assert_eq!(regions(&h).meters.height(), share);
}

#[test]
fn snap_meter_height_edges() {
    let right = 700.0;
    let share = clamp_meter_height(default_meter_height(right), right);
    assert_eq!(snap_meter_height(share + METER_SNAP, right), None);
    assert_eq!(snap_meter_height(share - METER_SNAP, right), None);
    assert_eq!(
        snap_meter_height(share + METER_SNAP + 0.5, right),
        Some(share + METER_SNAP + 0.5)
    );
    // The limits still hold, and a bad value is the minimum, not a snap.
    let min = meters::section_height(theme::METER_BAR_MIN_HEIGHT);
    assert_eq!(snap_meter_height(f32::NAN, right), Some(min));
    // A column too short for the share to differ from the minimum snaps near the minimum.
    assert_eq!(snap_meter_height(min, 200.0), None);
}

#[test]
fn meters_panel_fits_at_440_px_in_both_themes() {
    use egui::ThemePreference::{Dark, Light};
    for pref in [Dark, Light] {
        for n in [2, 6, 16, 32] {
            let mut h = app(WINDOW, Some(theme::RIGHT_COLUMN_MIN_WIDTH));
            h.state_mut().vm.audio = testing::mono_audio(n);
            h.ctx.set_theme(pref);
            h.run();
            let r = regions(&h);
            assert_eq!(r.right.width(), theme::RIGHT_COLUMN_MIN_WIDTH);
            let l = meters::layout(r.meters, n);
            let inner = r.meters.shrink2(vec2(theme::SPACE_5, 0.0));
            // The mode row is three parts that stay in the column and apart from each other.
            assert!(l.modes.left() >= inner.left() - 0.01);
            assert!(l.modes.right() <= l.volume.left(), "{pref:?} {n}");
            assert!(l.volume.right() <= l.reset.left(), "{pref:?} {n}");
            assert!(l.reset.right() <= inner.right() + 0.01);
            assert!(l.volume.width() >= 80.0, "the fader keeps a usable length");
            let last = l.channels.last().unwrap().column;
            assert!(last.right() <= inner.right() + 0.01, "{n} channels at 440");
            for c in &l.channels {
                assert!(c.bar.width() >= 4.0, "a bar stays visible at {n}");
                assert!(c.column.contains_rect(c.bar));
            }
            assert!(l.brackets.bottom() <= r.meters.bottom());
            // The loudness cells keep their caption clear of their value at the minimum column.
            let cells = loudness::cells(r.loudness);
            assert!(cells[0].right() <= cells[1].left());
            assert!(cells[1].right() <= r.loudness.right() - theme::SPACE_5 + 0.01);
        }
    }
}

#[test]
fn mode_control_fits_its_reserve() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness(
        ViewModel {
            audio: testing::mono_audio(2),
            ..testing::normal_file()
        },
        WINDOW,
        |r| r.meters,
        meters::show,
    );
    h.run();
    let section = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))).meters;
    let l = meters::layout(section, 2);
    let (solo, monitor) = (
        h.get_by_label("SOLO").rect(),
        h.get_by_label("MONITOR").rect(),
    );
    assert!(solo.left() >= l.modes.left() - 0.01);
    assert!(
        monitor.right() <= l.modes.right(),
        "the control outgrew its reserve"
    );
}

#[test]
fn volume_handle_answers_the_pointer() {
    let rest = meters::volume_handle_width(true, false, false);
    let hover = meters::volume_handle_width(true, true, false);
    let held = meters::volume_handle_width(true, true, true);
    assert!(rest < hover && hover < held);
    assert_eq!(
        meters::volume_handle_width(false, true, true),
        rest,
        "a disabled fader stays at rest"
    );
}

#[test]
fn channel_bar_answers_the_pointer() {
    assert_eq!(meters::channel_wash(true, false, false), None);
    let hover = meters::channel_wash(true, true, false).unwrap();
    let held = meters::channel_wash(true, true, true).unwrap();
    assert!(hover < held);
    assert_eq!(meters::channel_wash(false, true, true), None);
    // Light enough that the level under it stays readable.
    assert!(held <= 48);
}

#[test]
fn channel_bar_washes_under_the_pointer_and_not_at_rest() {
    let mut h = harness(
        ViewModel {
            audio: testing::mono_audio(6),
            ..testing::normal_file()
        },
        WINDOW,
        |r| r.meters,
        meters::show,
    );
    h.run();
    let l = meters::layout(
        Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))).meters,
        6,
    );
    let column = l.channels[2].column;
    let washed = |h: &Harness<Panel>| {
        shapes(h).into_iter().any(|s| {
            matches!(s, egui::Shape::Rect(r) if r.rect == column && r.fill.a() > 0 && r.fill.a() < 64)
        })
    };
    assert!(!washed(&h), "no wash at rest");
    h.hover_at(column.center());
    h.run();
    assert!(washed(&h), "wash under the pointer");
}

fn text_top_and_ascent<S>(h: &Harness<S>, text: &str) -> Option<f32> {
    shapes(h).into_iter().find_map(|s| match s {
        egui::Shape::Text(t) if t.galley.text() == text => {
            Some(t.pos.y + loudness::baseline_offset(&t.galley))
        }
        _ => None,
    })
}

#[test]
fn loudness_caption_value_and_unit_share_a_baseline() {
    let mut vm = testing::normal_file();
    vm.loudness.momentary_lufs = Some(-23.0);
    let mut h = harness(vm, WINDOW, |r| r.loudness, loudness::show);
    h.run();
    let caption = text_top_and_ascent(&h, "MOMENTARY").expect("caption");
    let value = text_top_and_ascent(&h, "\u{2212}23.0").expect("value");
    let unit = text_top_and_ascent(&h, "LUFS").expect("unit");
    assert!(
        (caption - value).abs() < 0.6,
        "caption {caption} value {value}"
    );
    assert!((unit - value).abs() < 0.6, "unit {unit} value {value}");
}

#[test]
fn volume_caption_and_value_share_a_baseline() {
    let mut h = harness(
        ViewModel {
            audio: testing::mono_audio(2),
            ..testing::normal_file()
        },
        WINDOW,
        |r| r.meters,
        meters::show,
    );
    h.run();
    let caption = text_top_and_ascent(&h, "VOLUME").expect("caption");
    let value = text_top_and_ascent(&h, "0 dB").expect("value");
    assert!(
        (caption - value).abs() < 0.6,
        "caption {caption} value {value}"
    );
}

fn fullscreen_app<'a>(channels: usize) -> Harness<'a, App> {
    let mut h = app(WINDOW, None);
    h.state_mut().vm.fullscreen = true;
    h.state_mut().vm.audio = testing::mono_audio(channels);
    h.run_steps(8);
    h
}

fn overlay_of(h: &Harness<App>) -> Rect {
    h.state()
        .last
        .as_ref()
        .and_then(|o| o.overlay)
        .expect("the overlay shows in fullscreen")
}

#[test]
fn overlay_hide_keeps_the_inset() {
    for n in [2, 6, 16] {
        let h = fullscreen_app(n);
        let r = overlay_of(&h);
        let hide = shell::overlay_hide(r);
        // HIDE is smaller than a button and centered in the strip's slot under the inset.
        assert!(
            hide.height() < theme::CONTROL_H && hide.width() <= 56.0,
            "{n}"
        );
        let slot = shell::OVERLAY_INSET + theme::CONTROL_H / 2.0;
        assert_eq!(hide.center().y - r.top(), slot, "{n}");
        assert_eq!(r.right() - hide.right(), theme::SPACE_5, "{n}");
        // The same inset as the mode row's buttons: HIDE lines up with RESET.
        let l = meters::layout(shell::overlay_body(r), n);
        assert_eq!(hide.right(), l.reset.right(), "{n}");
        // The mode row clears HIDE.
        assert!(
            l.modes.top() >= hide.bottom() + theme::SPACE_2 - 0.01,
            "{n}"
        );
    }
}

#[test]
fn overlay_width_follows_channel_count() {
    let widths: Vec<f32> = [2, 6, 16, 32]
        .into_iter()
        .map(|n| overlay_of(&fullscreen_app(n)).width())
        .collect();
    assert!(widths[0] < 260.0, "a stereo overlay is narrow: {widths:?}");
    assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
    assert_eq!(widths[3], theme::RIGHT_COLUMN_WIDTH, "capped at the column");
    // Below the cap the width is the bars' width plus the insets, or the mode control's if wider.
    for n in [6, 16] {
        let r = overlay_of(&fullscreen_app(n));
        let l = meters::layout(shell::overlay_body(r), n);
        let last = l.channels.last().unwrap().column;
        assert_eq!(r.right() - last.right(), theme::SPACE_5, "{n}");
    }
    // A narrow overlay stacks the fader and RESET under the modes, and every part stays inside.
    let r = overlay_of(&fullscreen_app(2));
    let body = shell::overlay_body(r);
    let l = meters::layout(body, 2);
    assert!(l.volume.top() >= l.modes.bottom());
    assert!(l.reset.top() >= l.modes.bottom());
    assert!(l.volume.right() <= l.reset.left());
    assert!(l.volume.width() >= 80.0);
    for part in [l.modes, l.volume, l.reset] {
        assert!(body.contains_rect(part), "{part:?} in {body:?}");
    }
    assert!(l.brackets.bottom() <= body.bottom());
}

#[test]
fn overlay_bottom_inset_matches_the_top() {
    for n in [2, 6, 16] {
        let r = overlay_of(&fullscreen_app(n));
        let l = meters::layout(shell::overlay_body(r), n);
        assert_eq!(
            r.bottom() - l.brackets.bottom(),
            shell::OVERLAY_INSET,
            "{n}: the track bracket keeps the top's inset"
        );
        assert!(shell::overlay_hide(r).top() - r.top() >= shell::OVERLAY_INSET);
    }
}

//! The SETTINGS panel of SPEC 7.12: one row for each setting, name at the left, state at the right.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::{AlphaBackground, CustomTarget, LoudnessTargetKind};
use crate::panels::loudness::value_text;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Size, look};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::segment::Segments;
use crate::widgets::{at, font};
use egui::{
    Align2, Area, CornerRadius, CursorIcon, Frame, Key, Margin, Modifiers, Order, PointerButton,
    Pos2, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};

/// ALPHA BACKGROUND: CHECKERBOARD is wider than the other three, which share the rest.
const ALPHA_WIDTHS: [f32; 4] = [128.0, 64.0, 64.0, 64.0];

struct Switch {
    name: &'static str,
    line: Option<&'static str>,
    on: bool,
    /// The setting that a press on OFF or ON sends.
    set: fn(bool) -> Setting,
}

fn switches(cx: &Cx) -> [Switch; 3] {
    let s = &cx.vm.settings;
    [
        Switch {
            name: labels::PLAY_ON_OPEN,
            line: None,
            on: s.play_on_open,
            set: Setting::PlayOnOpen,
        },
        Switch {
            name: labels::HARDWARE_DECODE,
            line: Some(labels::HWDEC_NOTE),
            on: s.hardware_decode,
            set: Setting::HardwareDecode,
        },
        Switch {
            name: labels::COLOR_CORRECTION,
            line: Some(labels::COLOR_NOTE),
            on: s.display_color_correction,
            set: Setting::DisplayColorCorrection,
        },
    ]
}

/// Draws the panel under `button` when it is open, and closes it on Esc or a press outside.
pub fn show(ui: &mut Ui, cx: &mut Cx, button: Rect) {
    if !cx.view.settings_open {
        cx.view.audio_output_open = false;
        cx.view.loudness_target_open = false;
        return;
    }
    let ctx = ui.ctx().clone();
    // Esc closes the open list first, then the panel. The press is taken so no other panel acts on it.
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        if cx.view.audio_output_open {
            cx.view.audio_output_open = false;
        } else if cx.view.loudness_target_open {
            cx.view.loudness_target_open = false;
        } else {
            cx.view.settings_open = false;
            return;
        }
    }

    let mut keep = vec![button];
    let area = Area::new(ui.scope_id().with("settings_panel"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(button.right(), button.bottom() + theme::SPACE_2))
        .pivot(Align2::RIGHT_TOP)
        .constrain(false)
        .show(&ctx, |ui| {
            Frame::new()
                .fill(theme::SURFACE_OVERLAY)
                .stroke(Stroke::new(theme::STROKE, theme::EDGE_HARD))
                .shadow(theme::OVERLAY_SHADOW)
                .corner_radius(CornerRadius::same(theme::RADIUS_PANEL as u8))
                .inner_margin(Margin::symmetric(
                    theme::SPACE_6 as i8,
                    theme::SPACE_4 as i8,
                ))
                .show(ui, |ui| {
                    let inner =
                        theme::SETTINGS_PANEL_WIDTH - 2.0 * (theme::SPACE_6 + theme::STROKE);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.set_width(inner);
                    rows(ui, cx, inner, &mut keep);
                })
                .response
                .rect
        });
    keep.push(area.inner);

    let pressed_outside = ctx.input(|i| {
        i.pointer.button_pressed(PointerButton::Primary)
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !keep.iter().any(|r| r.contains(p)))
    });
    if pressed_outside {
        cx.view.settings_open = false;
        cx.view.audio_output_open = false;
        cx.view.loudness_target_open = false;
    }
}

fn rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    for sw in switches(cx) {
        row(ui, width, sw.name, sw.line, theme::CONTROL_H, |ui| {
            let pressed = Segments::new(ui.scope_id().with(sw.name), &[labels::OFF, labels::ON])
                .chosen(Some(sw.on as usize))
                .widths(&[theme::SETTINGS_SWITCH_SEGMENT_WIDTH; 2])
                .show(ui);
            if let Some(i) = pressed {
                cx.actions.push(Action::SetSetting((sw.set)(i == 1)));
            }
        });
    }
    audio_output_row(ui, cx, width, keep);
    let current = cx.vm.settings.alpha_background;
    row(
        ui,
        width,
        labels::ALPHA_BACKGROUND,
        None,
        theme::CONTROL_H,
        |ui| {
            let names = AlphaBackground::ALL.map(AlphaBackground::label);
            let pressed = Segments::new(ui.scope_id().with(labels::ALPHA_BACKGROUND), &names)
                .chosen(AlphaBackground::ALL.iter().position(|a| *a == current))
                .widths(&ALPHA_WIDTHS)
                .show(ui);
            if let Some(i) = pressed {
                let choice = AlphaBackground::ALL[i];
                cx.actions
                    .push(Action::SetSetting(Setting::AlphaBackground(choice)));
            }
        },
    );
    loudness_target_rows(ui, cx, width, keep);
    // The build is the last line, so a report can name it.
    let top_bar = &cx.vm.top_bar;
    if !top_bar.version.is_empty() {
        let build = top_bar
            .build
            .as_ref()
            .map(|b| (b.commit.as_str(), b.date.as_str()));
        let text = labels::build(&top_bar.version, build);
        let galley = ui
            .painter()
            .layout_no_wrap(text, font(&theme::BODY), theme::TEXT_MUTED);
        let (rect, _) = ui.allocate_exact_size(
            vec2(width, galley.size().y + theme::SPACE_3 + theme::SPACE_2),
            Sense::hover(),
        );
        ui.painter().galley(
            pos2(rect.left(), rect.top() + theme::SPACE_3),
            galley,
            theme::TEXT_MUTED,
        );
    }
}

/// One row: the name (and its line) at the left, `control` in the 320 px column at the right, a divider under.
fn row(
    ui: &mut Ui,
    width: f32,
    name: &str,
    line: Option<&str>,
    control_height: f32,
    control: impl FnOnce(&mut Ui),
) {
    let height = theme::SETTINGS_ROW_MIN_HEIGHT.max(control_height + 2.0 * theme::SPACE_4);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_name(ui, rect, name, line);
    let column = control_column(rect);
    at(ui, column, control);
    divider(ui, rect);
}

fn control_column(row: Rect) -> Rect {
    Rect::from_min_max(
        pos2(row.right() - theme::SETTINGS_CONTROL_WIDTH, row.top()),
        row.max,
    )
}

fn divider(ui: &Ui, row: Rect) {
    ui.painter().hline(
        row.x_range(),
        row.bottom() - 0.5,
        Stroke::new(theme::STROKE, theme::EDGE_SOFT),
    );
}

fn paint_name(ui: &Ui, row: Rect, name: &str, line: Option<&str>) {
    let name = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font(&theme::SEGMENT), theme::TEXT);
    let line = line.map(|l| {
        ui.painter()
            .layout_no_wrap(l.to_owned(), font(&theme::BODY), theme::TEXT_MUTED)
    });
    let block = name.size().y + line.as_ref().map_or(0.0, |l| l.size().y);
    let top = row.center().y - block / 2.0;
    let name_h = name.size().y;
    ui.painter()
        .galley(pos2(row.left(), top), name, theme::TEXT);
    if let Some(line) = line {
        ui.painter()
            .galley(pos2(row.left(), top + name_h), line, theme::TEXT_MUTED);
    }
}

/// The device rows: the model's list, or SYSTEM DEVICE alone when it has none, so the list never opens empty.
fn devices(cx: &Cx) -> Vec<String> {
    let options = &cx.vm.settings.audio_output.options;
    if options.is_empty() {
        vec![labels::SYSTEM_DEVICE.to_owned()]
    } else {
        options.clone()
    }
}

fn audio_output_row(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    let rows = devices(cx);
    let chosen = cx
        .vm
        .settings
        .audio_output
        .selected
        .filter(|i| *i < rows.len());
    let name = rows[chosen.unwrap_or(0)].clone();
    let pad = theme::SPACE_5;
    let text_width = theme::SETTINGS_CONTROL_WIDTH - 3.0 * pad - theme::CARET_WIDTH;
    let galley = ui
        .painter()
        .layout(name.clone(), font(&theme::SEGMENT), theme::TEXT, text_width);
    let button_h = theme::CONTROL_H.max(galley.size().y + 2.0 * theme::SPACE_3);
    let open = cx.view.audio_output_open;
    let mut button = Rect::NOTHING;
    let mut pressed = false;
    row(ui, width, labels::AUDIO_OUTPUT, None, button_h, |ui| {
        let (rect, response) = ui.allocate_exact_size(
            vec2(theme::SETTINGS_CONTROL_WIDTH, button_h),
            Sense::click(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let hovered = response.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        }
        let look = look(open, true, hovered, response.is_pointer_button_down_on());
        let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
        let painter = ui.painter();
        painter.rect_filled(rect, radius, look.fill);
        crate::widgets::border(painter, rect, radius, look.border);
        let galley = painter.layout(name.clone(), font(&theme::SEGMENT), look.text, text_width);
        painter.galley(
            pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0),
            galley,
            look.text,
        );
        let c = pos2(
            rect.right() - pad - theme::CARET_WIDTH / 2.0,
            rect.center().y,
        );
        crate::widgets::caret(painter, c, look.text);
        if response.has_focus() {
            crate::widgets::focus_ring(ui, rect);
        }
        button = rect;
    });
    if pressed {
        cx.view.audio_output_open = !open;
        if !open {
            cx.actions.push(Action::RefreshAudioOutputs);
        }
    }
    if cx.view.audio_output_open {
        let out = Menu::new(ui.scope_id().with("audio_output_menu"), button)
            .size(Size::Compact)
            .items(devices(cx).iter().map(|d| Item::new(d)).collect())
            .selected(chosen)
            .show(ui);
        keep.push(out.rect);
        if let Some(i) = out.chosen {
            cx.actions.push(Action::SetSetting(Setting::AudioOutput(i)));
        }
        if out.chosen.is_some() || out.dismissed {
            cx.view.audio_output_open = false;
        }
    }
}

/// LOUDNESS TARGET: a list like AUDIO OUTPUT. CUSTOM adds a row for each of its three values, each
/// with - and + around the value, so the setting needs no text field.
fn loudness_target_rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    let current = cx.vm.settings.loudness_target;
    let open = cx.view.loudness_target_open;
    let mut button = Rect::NOTHING;
    let mut pressed = false;
    let pad = theme::SPACE_5;
    row(
        ui,
        width,
        labels::LOUDNESS_TARGET,
        None,
        theme::CONTROL_H,
        |ui| {
            let (rect, response) = ui.allocate_exact_size(
                vec2(theme::SETTINGS_CONTROL_WIDTH, theme::CONTROL_H),
                Sense::click(),
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, current.label()));
            let hovered = response.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
            }
            let look = look(open, true, hovered, response.is_pointer_button_down_on());
            let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
            let painter = ui.painter();
            painter.rect_filled(rect, radius, look.fill);
            crate::widgets::border(painter, rect, radius, look.border);
            let galley = painter.layout_no_wrap(
                current.label().to_owned(),
                font(&theme::SEGMENT),
                look.text,
            );
            painter.galley(
                pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0),
                galley,
                look.text,
            );
            let c = pos2(
                rect.right() - pad - theme::CARET_WIDTH / 2.0,
                rect.center().y,
            );
            crate::widgets::caret(painter, c, look.text);
            if response.has_focus() {
                crate::widgets::focus_ring(ui, rect);
            }
            button = rect;
        },
    );
    if pressed {
        cx.view.loudness_target_open = !open;
    }
    if cx.view.loudness_target_open {
        let out = Menu::new(ui.scope_id().with("loudness_target_menu"), button)
            .size(Size::Compact)
            .items(
                LoudnessTargetKind::ALL
                    .iter()
                    .map(|k| Item::new(k.label()))
                    .collect(),
            )
            .selected(LoudnessTargetKind::ALL.iter().position(|k| *k == current))
            .show(ui);
        keep.push(out.rect);
        if let Some(i) = out.chosen {
            cx.actions.push(Action::SetSetting(Setting::LoudnessTarget(
                LoudnessTargetKind::ALL[i],
            )));
        }
        if out.chosen.is_some() || out.dismissed {
            cx.view.loudness_target_open = false;
        }
    }
    if current != LoudnessTargetKind::Custom {
        return;
    }
    let c = cx.vm.settings.custom_target;
    type Step = fn(CustomTarget, i32) -> CustomTarget;
    let rows: [(&str, String, Step); 3] = [
        (
            labels::INTEGRATED,
            format!(
                "{} {}",
                value_text(c.integrated_tenths as f32 / 10.0, false),
                labels::LUFS
            ),
            CustomTarget::step_integrated,
        ),
        (
            labels::TOLERANCE,
            format!(
                "{} {}",
                value_text(c.tolerance_tenths as f32 / 10.0, false),
                labels::LU
            ),
            CustomTarget::step_tolerance,
        ),
        (
            labels::TRUE_PEAK_LIMIT,
            format!(
                "{} {}",
                value_text(c.true_peak_tenths as f32 / 10.0, false),
                labels::DBTP
            ),
            CustomTarget::step_true_peak,
        ),
    ];
    for (name, value, step) in rows {
        row(ui, width, name, None, theme::CONTROL_H, |ui| {
            let names = [labels::DECREASE, value.as_str(), labels::INCREASE];
            let pressed = Segments::new(ui.scope_id().with(("custom", name)), &names)
                .widths(&[56.0, theme::SETTINGS_CONTROL_WIDTH - 112.0, 56.0])
                .show(ui);
            let direction = match pressed {
                Some(0) => -1,
                Some(2) => 1,
                _ => return,
            };
            cx.actions
                .push(Action::SetSetting(Setting::CustomTarget(step(
                    c, direction,
                ))));
        });
    }
}

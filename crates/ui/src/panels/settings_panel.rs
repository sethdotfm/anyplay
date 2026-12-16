//! The SETTINGS panel of SPEC 7.12: one row for each setting, name at the left, state at the right.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::{AlphaBackground, Ballistics, ScrubMode};
use crate::shell::Cx;
use crate::theme;
use crate::theme::ThemeSetting;
use crate::widgets::button::{Button, Size, look};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::segment::Segments;
use crate::widgets::{at, font};
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Margin, Order, PointerButton, Pos2,
    Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};

/// ALPHA BACKGROUND: CHECKERBOARD is wider than the other three, which share the rest.
const ALPHA_WIDTHS: [f32; 4] = [128.0, 64.0, 64.0, 64.0];
/// BALLISTICS: DIGITAL PEAK is the widest word. The four add up to the control width.
const BALLISTICS_WIDTHS: [f32; 4] = [128.0, 48.0, 72.0, 72.0];
const THEME_WIDTHS: [f32; 3] = [96.0, 80.0, 80.0];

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

/// Draws the panel under `button` when it is open, and closes it on a press outside (Esc is in `shell::close_topmost`).
pub fn show(ui: &mut Ui, cx: &mut Cx, button: Rect) {
    if !cx.view.settings_open {
        cx.view.audio_output_open = false;
        return;
    }
    let ctx = ui.ctx().clone();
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
    let current = cx.vm.settings.ballistics;
    row(
        ui,
        width,
        labels::BALLISTICS,
        None,
        theme::CONTROL_H,
        |ui| {
            let names = Ballistics::ALL.map(Ballistics::label);
            let pressed = Segments::new(ui.scope_id().with(labels::BALLISTICS), &names)
                .chosen(Ballistics::ALL.iter().position(|b| *b == current))
                .widths(&BALLISTICS_WIDTHS)
                .show(ui);
            if let Some(i) = pressed {
                cx.actions
                    .push(Action::SetSetting(Setting::Ballistics(Ballistics::ALL[i])));
            }
        },
    );
    let scrub = cx.vm.settings.scrub;
    row(ui, width, labels::SCRUB, None, theme::CONTROL_H, |ui| {
        let names = ScrubMode::ALL.map(ScrubMode::label);
        let pressed = Segments::new(ui.scope_id().with(labels::SCRUB), &names)
            .chosen(ScrubMode::ALL.iter().position(|m| *m == scrub))
            .widths(&[theme::SETTINGS_SWITCH_SEGMENT_WIDTH; 2])
            .show(ui);
        if let Some(i) = pressed {
            cx.actions
                .push(Action::SetSetting(Setting::Scrub(ScrubMode::ALL[i])));
        }
    });
    lut_rows(ui, cx, width);
    let current = cx.vm.settings.theme;
    row(ui, width, labels::THEME, None, theme::CONTROL_H, |ui| {
        let names = ThemeSetting::ALL.map(ThemeSetting::label);
        let pressed = Segments::new(ui.scope_id().with(labels::THEME), &names)
            .chosen(ThemeSetting::ALL.iter().position(|t| *t == current))
            .widths(&THEME_WIDTHS)
            .show(ui);
        if let Some(i) = pressed {
            cx.actions
                .push(Action::SetSetting(Setting::Theme(ThemeSetting::ALL[i])));
        }
    });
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
    let lines: Vec<_> = line.map(|l| (l, theme::TEXT_MUTED)).into_iter().collect();
    row_colored(ui, width, name, &lines, control_height, control);
}

/// As `row`, with the color of the line under the name.
fn row_colored(
    ui: &mut Ui,
    width: f32,
    name: &str,
    lines: &[(&str, Color32)],
    control_height: f32,
    control: impl FnOnce(&mut Ui),
) {
    let height = theme::SETTINGS_ROW_MIN_HEIGHT
        .max(control_height + 2.0 * theme::SPACE_4)
        .max(block_height(ui, lines.len()) + 2.0 * theme::SPACE_4);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_name(ui, rect, name, lines);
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

/// The name and the lines under it, centered on the row. Returns the block height.
fn paint_name(ui: &Ui, row: Rect, name: &str, lines: &[(&str, Color32)]) {
    let name = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font(&theme::SEGMENT), theme::TEXT);
    let lines: Vec<_> = lines
        .iter()
        .map(|(l, color)| {
            (
                ui.painter()
                    .layout_no_wrap((*l).to_owned(), font(&theme::BODY), *color),
                *color,
            )
        })
        .collect();
    let block = name.size().y + lines.iter().map(|(l, _)| l.size().y).sum::<f32>();
    let mut y = row.center().y - block / 2.0;
    let name_h = name.size().y;
    ui.painter().galley(pos2(row.left(), y), name, theme::TEXT);
    y += name_h;
    for (line, color) in lines {
        let h = line.size().y;
        ui.painter().galley(pos2(row.left(), y), line, color);
        y += h;
    }
}

/// The height of a name and `lines` lines of body text.
fn block_height(ui: &Ui, lines: usize) -> f32 {
    let h = |t: &theme::TextToken| {
        ui.painter()
            .layout_no_wrap(labels::LUT.to_owned(), font(t), theme::TEXT)
            .size()
            .y
    };
    h(&theme::SEGMENT) + lines as f32 * h(&theme::BODY)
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

/// The two buttons of the LUT row.
const LUT_BUTTON_WIDTH: f32 = 96.0;
/// Four built-in transforms share the control column.
const TRANSFORM_WIDTH: f32 = theme::SETTINGS_CONTROL_WIDTH / 4.0;

/// LUT with LOAD and CLEAR, and the built-in transforms. A failed load names its reason in the
/// warning color under the name, and the old LUT stays in use.
fn lut_rows(ui: &mut Ui, cx: &mut Cx, width: f32) {
    let lut = cx.vm.settings.lut.clone();
    let fault = lut
        .fault
        .as_ref()
        .map(|reason| format!("{}. {reason}", labels::BAD_LUT_FILE));
    // The active name stays, and a fault goes under it.
    let mut lines: Vec<(&str, Color32)> = Vec::new();
    if let Some(name) = &lut.name {
        lines.push((name.as_str(), theme::TEXT_MUTED));
    }
    if let Some(f) = &fault {
        lines.push((f.as_str(), theme::STATUS_WARN));
    }
    row_colored(ui, width, labels::LUT, &lines, theme::CONTROL_H, |ui| {
        let has = lut.name.is_some();
        let load = Button::new(labels::LOAD)
            .size(Size::Compact)
            .width(LUT_BUTTON_WIDTH);
        let clear = Button::new(labels::CLEAR)
            .size(Size::Compact)
            .width(LUT_BUTTON_WIDTH)
            .enabled(has);
        ui.spacing_mut().item_spacing.x = theme::SPACE_4;
        if load.show(ui).pressed {
            cx.actions.push(Action::LoadLut);
        }
        if clear.show(ui).pressed {
            cx.actions.push(Action::ClearLut);
        }
    });
    row(
        ui,
        width,
        labels::LOG_TO_709,
        None,
        theme::CONTROL_H,
        |ui| {
            let pressed =
                Segments::new(ui.scope_id().with(labels::LOG_TO_709), &labels::TRANSFORMS)
                    .chosen(lut.builtin)
                    .widths(&[TRANSFORM_WIDTH; 4])
                    .show(ui);
            if let Some(i) = pressed {
                cx.actions.push(Action::SetTransform(i));
            }
        },
    );
}

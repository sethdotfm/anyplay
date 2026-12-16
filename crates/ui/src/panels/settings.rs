//! The settings sheet of SPEC 7.12: a modal panel with the five settings.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::AlphaBackground;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{Elide, at, text};
use egui::{
    Align2, Area, CornerRadius, Key, Order, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

const SHEET_WIDTH: f32 = 560.0;
const TOGGLE_WIDTH: f32 = 96.0;
const SELECT_WIDTH: f32 = 288.0;
const NOTE_HEIGHT: f32 = 20.0;

#[derive(Clone, Copy, Debug)]
pub struct SheetLayout {
    pub sheet: Rect,
    pub close: Rect,
    /// Rows for PLAY ON OPEN, HARDWARE DECODE, DISPLAY COLOR CORRECTION, AUDIO OUTPUT and
    /// ALPHA BACKGROUND.
    pub rows: [Rect; 5],
    /// The controls at the right end of each row.
    pub controls: [Rect; 5],
    pub note: Rect,
}

pub fn layout(window: Rect) -> SheetLayout {
    let pad = theme::S5;
    let row_h = theme::BUTTON_HEIGHT;
    let height = pad + row_h + theme::S3 + 5.0 * row_h + 4.0 * theme::S3 + NOTE_HEIGHT + pad;
    let sheet = Rect::from_center_size(window.center(), vec2(SHEET_WIDTH, height));
    let close = Rect::from_min_size(
        pos2(sheet.right() - pad - 112.0, sheet.top() + pad),
        vec2(112.0, theme::BUTTON_COMPACT_HEIGHT),
    );
    let mut y = sheet.top() + pad + row_h + theme::S3;
    let mut rows = [Rect::NOTHING; 5];
    let mut controls = [Rect::NOTHING; 5];
    let mut note = Rect::NOTHING;
    for i in 0..5 {
        rows[i] = Rect::from_min_size(
            pos2(sheet.left() + pad, y),
            vec2(sheet.width() - 2.0 * pad, row_h),
        );
        let w = if i >= 3 { SELECT_WIDTH } else { TOGGLE_WIDTH };
        controls[i] = Rect::from_min_size(pos2(rows[i].right() - w, y), vec2(w, row_h));
        y += row_h;
        if i == 1 {
            note = Rect::from_min_size(
                pos2(rows[i].left(), y + 2.0),
                vec2(rows[i].width(), NOTE_HEIGHT),
            );
            y += NOTE_HEIGHT;
        }
        y += theme::S3;
    }
    SheetLayout {
        sheet,
        close,
        rows,
        controls,
        note,
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, window: Rect) {
    if !cx.vm.settings_open {
        cx.view.settings_audio_open = false;
        cx.view.settings_alpha_open = false;
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        cx.view.settings_audio_open = false;
        cx.view.settings_alpha_open = false;
        cx.actions.push(Action::HideSettings);
        return;
    }
    let l = layout(window);
    let s = cx.vm.settings.clone();
    Area::new(ui.scope_id().with("settings_sheet"))
        .order(Order::Foreground)
        .fixed_pos(window.min)
        .pivot(Align2::LEFT_TOP)
        .show(ui.ctx(), |ui| {
            // Takes every press outside the sheet, so the window behind it stays still.
            ui.allocate_rect(window, Sense::click_and_drag());
            let radius = CornerRadius::same(theme::RADIUS_MD as u8);
            ui.painter().rect_filled(l.sheet, radius, theme::PANEL);
            ui.painter().rect_stroke(
                l.sheet,
                radius,
                Stroke::new(1.0, theme::DIVIDER),
                StrokeKind::Inside,
            );
            text(
                ui,
                pos2(
                    l.sheet.left() + theme::S5,
                    l.close.center().y - theme::BUTTON.size / 2.0 - 2.0,
                ),
                labels::SETTINGS,
                &theme::BUTTON,
                theme::TEXT_PRIMARY,
            );
            let key = labels::KEY_ESCAPE;
            if at(ui, l.close, |ui| {
                Button::new(labels::CLOSE)
                    .size(Size::Compact)
                    .width(l.close.width())
                    .key_hint(key)
                    .show(ui)
                    .pressed
            }) {
                cx.view.settings_audio_open = false;
                cx.view.settings_alpha_open = false;
                cx.actions.push(Action::HideSettings);
            }

            let names = [
                labels::PLAY_ON_OPEN,
                labels::HARDWARE_DECODE,
                labels::DISPLAY_COLOR_CORRECTION,
                labels::AUDIO_OUTPUT,
                labels::ALPHA_BACKGROUND,
            ];
            for (row, name) in l.rows.iter().zip(names) {
                text(
                    ui,
                    pos2(row.left(), row.center().y - theme::BODY.size / 2.0 - 2.0),
                    name,
                    &theme::BODY,
                    theme::TEXT_PRIMARY,
                );
            }
            let toggles = [
                (s.play_on_open, Setting::PlayOnOpen(!s.play_on_open)),
                (
                    s.hardware_decode,
                    Setting::HardwareDecode(!s.hardware_decode),
                ),
                (
                    s.display_color_correction,
                    Setting::DisplayColorCorrection(!s.display_color_correction),
                ),
            ];
            for (i, (on, change)) in toggles.into_iter().enumerate() {
                let label = if on { labels::ON } else { labels::OFF };
                let pressed = at(ui, l.controls[i], |ui| {
                    Button::new(label)
                        .width(TOGGLE_WIDTH)
                        .selected(on)
                        .show(ui)
                        .pressed
                });
                if pressed {
                    cx.actions.push(Action::SetSetting(change));
                }
            }
            text(
                ui,
                l.note.min,
                labels::HWDEC_NOTE,
                &theme::BODY,
                theme::TEXT_SECONDARY,
            );

            let current = s
                .audio_output
                .selected
                .and_then(|i| s.audio_output.options.get(i));
            let value = current.map_or(labels::SYSTEM_DEVICE, String::as_str);
            let open = cx.view.settings_audio_open;
            if at(ui, l.controls[3], |ui| {
                Button::new(value)
                    .width(SELECT_WIDTH)
                    .elide(Elide::Middle)
                    .selected(open)
                    .show(ui)
                    .pressed
            }) {
                cx.view.settings_audio_open = !open;
                cx.view.settings_alpha_open = false;
            }

            let open = cx.view.settings_alpha_open;
            if at(ui, l.controls[4], |ui| {
                Button::new(s.alpha_background.label())
                    .width(SELECT_WIDTH)
                    .selected(open)
                    .show(ui)
                    .pressed
            }) {
                cx.view.settings_alpha_open = !open;
                cx.view.settings_audio_open = false;
            }
            // Drawn last, so an open list covers the rows under it.
            if cx.view.settings_audio_open {
                audio_list(ui, cx, l.controls[3]);
            }
            if cx.view.settings_alpha_open {
                alpha_list(ui, cx, l.controls[4]);
            }
        });
}

fn audio_list(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let s = &cx.vm.settings.audio_output;
    let out = Menu::new(ui.scope_id().with("audio_output_list"), anchor)
        .items(s.options.iter().map(|name| Item::new(name)).collect())
        .selected(s.selected)
        .elide(Elide::Middle)
        .show(ui);
    if let Some(i) = out.chosen {
        cx.actions.push(Action::SetSetting(Setting::AudioOutput(i)));
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.settings_audio_open = false;
    }
}

fn alpha_list(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let current = cx.vm.settings.alpha_background;
    let out = Menu::new(ui.scope_id().with("alpha_background_list"), anchor)
        .items(
            AlphaBackground::ALL
                .iter()
                .map(|a| Item::new(a.label()))
                .collect(),
        )
        .selected(AlphaBackground::ALL.iter().position(|a| *a == current))
        .show(ui);
    if let Some(i) = out.chosen {
        let choice = AlphaBackground::ALL[i];
        cx.actions
            .push(Action::SetSetting(Setting::AlphaBackground(choice)));
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.settings_alpha_open = false;
    }
}

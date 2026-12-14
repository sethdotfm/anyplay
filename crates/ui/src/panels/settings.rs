//! The settings sheet of SPEC 7.12: a modal panel with the four settings.

use crate::action::{Action, Setting};
use crate::labels;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, text};
use egui::{
    Align2, Area, CornerRadius, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

const SHEET_WIDTH: f32 = 560.0;
const TOGGLE_WIDTH: f32 = 96.0;
const SELECT_WIDTH: f32 = 288.0;
const NOTE_HEIGHT: f32 = 20.0;

#[derive(Clone, Copy, Debug)]
pub struct SheetLayout {
    pub sheet: Rect,
    pub close: Rect,
    /// Rows for PLAY ON OPEN, HARDWARE DECODE, DISPLAY COLOR CORRECTION and AUDIO OUTPUT.
    pub rows: [Rect; 4],
    /// The controls at the right end of each row.
    pub controls: [Rect; 4],
    pub note: Rect,
}

pub fn layout(window: Rect) -> SheetLayout {
    let pad = theme::S5;
    let row_h = theme::BUTTON_HEIGHT;
    let height = pad + row_h + theme::S3 + 4.0 * row_h + 3.0 * theme::S3 + NOTE_HEIGHT + pad;
    let sheet = Rect::from_center_size(window.center(), vec2(SHEET_WIDTH, height));
    let close = Rect::from_min_size(
        pos2(sheet.right() - pad - 112.0, sheet.top() + pad),
        vec2(112.0, theme::BUTTON_COMPACT_HEIGHT),
    );
    let mut y = sheet.top() + pad + row_h + theme::S3;
    let mut rows = [Rect::NOTHING; 4];
    let mut controls = [Rect::NOTHING; 4];
    let mut note = Rect::NOTHING;
    for i in 0..4 {
        rows[i] = Rect::from_min_size(
            pos2(sheet.left() + pad, y),
            vec2(sheet.width() - 2.0 * pad, row_h),
        );
        let w = if i == 3 { SELECT_WIDTH } else { TOGGLE_WIDTH };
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
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        cx.view.settings_audio_open = false;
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
                cx.actions.push(Action::HideSettings);
            }

            let names = [
                labels::PLAY_ON_OPEN,
                labels::HARDWARE_DECODE,
                labels::DISPLAY_COLOR_CORRECTION,
                labels::AUDIO_OUTPUT,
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
                    .selected(open)
                    .show(ui)
                    .pressed
            }) {
                cx.view.settings_audio_open = !open;
            }
            if cx.view.settings_audio_open {
                audio_list(ui, cx, l.controls[3]);
            }
        });
}

fn audio_list(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let s = &cx.vm.settings.audio_output;
    let mut chosen = None;
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::DIVIDER))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD as u8))
        .inner_margin(theme::S2 as i8)
        .show(
            &mut ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                Pos2::new(anchor.left() - theme::S2, anchor.bottom() + theme::S1),
                vec2(anchor.width() + 2.0 * theme::S2, 600.0),
            ))),
            |ui| {
                ui.spacing_mut().item_spacing = vec2(theme::S2, theme::S2);
                for (i, name) in s.options.iter().enumerate() {
                    if Button::new(name)
                        .width(anchor.width())
                        .selected(s.selected == Some(i))
                        .show(ui)
                        .pressed
                    {
                        chosen = Some(i);
                    }
                }
            },
        );
    if let Some(i) = chosen {
        cx.view.settings_audio_open = false;
        cx.actions.push(Action::SetSetting(Setting::AudioOutput(i)));
    }
}

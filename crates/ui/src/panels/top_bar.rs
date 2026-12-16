//! The top bar of SPEC 7.3: OPEN, name, summary, fault strip, the settings, CLOSE.
//! The settings fold into one OPTIONS menu when the window is too narrow for them.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::Session;
use crate::panels::fault_strip;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};

/// Marks the cut in an elided name. A character, not a word.
const ELLIPSIS: char = '\u{2026}';

/// The name and summary need at least this much room before the fault strip takes the rest.
const NAME_MIN_WIDTH: f32 = 240.0;
/// Room kept for the fault strip: one annunciator or "+n MORE".
const STRIP_MIN_WIDTH: f32 = 160.0;

fn compact_width(ui: &Ui, label: &str) -> f32 {
    let g =
        ui.painter()
            .layout_no_wrap(label.to_owned(), font(&theme::BUTTON), theme::TEXT_PRIMARY);
    g.size().x + 2.0 * theme::BUTTON_COMPACT_PAD_X
}

/// One line of text cut with an ellipsis at `width`.
fn line(
    ui: &Ui,
    text: &str,
    token: &theme::TextToken,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        LayoutJob::single_section(text.to_owned(), TextFormat::simple(font(token), color));
    job.wrap.max_width = width.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let h = theme::BUTTON_COMPACT_HEIGHT;
    let cy = rect.center().y;
    let pad = theme::S3;
    let row = |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, cy - h / 2.0), Vec2::new(w, h));
    let empty = cx.vm.session == Session::Empty;

    // Right end, from the edge inwards: CLOSE, then the settings or OPTIONS.
    let close_w = compact_width(ui, labels::CLOSE);
    let close = row(rect.right() - pad - close_w, close_w);
    let key_close = labels::shortcut(&[labels::modifier(), labels::KEY_W]);
    if at(ui, close, |ui| {
        Button::new(labels::CLOSE)
            .size(Size::Compact)
            .enabled(!empty)
            .key_hint(&key_close)
            .show(ui)
            .pressed
    }) {
        cx.actions.push(Action::Close);
    }

    // Left end: OPEN.
    let open_w = compact_width(ui, labels::OPEN);
    let open = row(rect.left() + pad, open_w);
    let open_pressed = at(ui, open, |ui| {
        Button::new(labels::OPEN)
            .size(Size::Compact)
            .selected(cx.view.open_menu)
            .show(ui)
            .pressed
    });
    if open_pressed {
        cx.view.open_menu = !cx.view.open_menu;
    }
    if cx.view.open_menu {
        open_menu(ui, cx, open);
    }

    let toggles = toggles(cx);
    let widths = toggles.map(|t| compact_width(ui, t.label));
    let group_w = widths.iter().sum::<f32>() + 3.0 * theme::S2 + theme::BUTTON_AUDIO_OUTPUT_WIDTH;
    // Fold when the settings leave less than the minimum to the name and the fault strip.
    let fixed = open.right() + pad + NAME_MIN_WIDTH + pad + STRIP_MIN_WIDTH + pad;
    let inline = fixed + group_w + theme::S2 <= close.left();
    let settings_left = if inline {
        cx.view.options_open = false;
        let mut x = close.left() - theme::S2 - theme::BUTTON_AUDIO_OUTPUT_WIDTH;
        let audio = row(x, theme::BUTTON_AUDIO_OUTPUT_WIDTH);
        let mut rects = [Rect::NOTHING; 3];
        for i in (0..3).rev() {
            x -= theme::S2 + widths[i];
            rects[i] = row(x, widths[i]);
        }
        for (t, r) in toggles.iter().zip(rects) {
            at(ui, r, |ui| toggle(ui, cx, t, r.width()));
        }
        at(ui, audio, |ui| audio_button(ui, cx, audio.width()));
        if cx.view.audio_output_open {
            let list = audio_menu(ui, cx, audio);
            dismiss(ui, cx, &[audio, list]);
        }
        x
    } else {
        let options_w = compact_width(ui, labels::OPTIONS);
        let options = row(close.left() - theme::S2 - options_w, options_w);
        let open = cx.view.options_open;
        if at(ui, options, |ui| {
            Button::new(labels::OPTIONS)
                .size(Size::Compact)
                .selected(open)
                .show(ui)
                .pressed
        }) {
            cx.view.options_open = !open;
            cx.view.audio_output_open = false;
        }
        if cx.view.options_open {
            let (menu, audio) = options_menu(ui, cx, options, &toggles, &widths);
            let mut keep = vec![options, menu];
            if cx.view.audio_output_open {
                // Under the OPTIONS menu, so it covers none of it.
                let anchor = Rect::from_x_y_ranges(audio.x_range(), audio.top()..=menu.bottom());
                keep.push(audio_menu(ui, cx, anchor));
            }
            dismiss(ui, cx, &keep);
        } else {
            cx.view.audio_output_open = false;
        }
        options.left()
    };

    // The name and summary take what the fault strip does not need, but never less than the minimum.
    let text_left = open.right() + pad;
    let strip_right = settings_left - pad;
    let strip_left_limit = text_left + NAME_MIN_WIDTH + pad;
    // The strip takes the width its annunciators need, and the name and summary take the rest.
    let needed = fault_strip::needed_width(ui, &cx.vm.faults);
    let strip_left = (strip_right - needed)
        .max(strip_left_limit)
        .min(strip_right);
    let strip = Rect::from_min_max(
        Pos2::new(strip_left, rect.top()),
        Pos2::new(strip_right, rect.bottom()),
    );
    if !empty {
        fault_strip::show(ui, cx, strip);
    }
    let text_right = if empty {
        strip_right
    } else {
        strip.left() - pad
    };
    name_and_summary(ui, cx, text_left, text_right, cy);
}

/// `text` cut to `width` with the middle replaced by an ellipsis, so that an extension stays visible.
fn middle_elide(
    ui: &Ui,
    text: &str,
    token: &theme::TextToken,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let fitted = middle_elide_text(ui, text, token, width);
    ui.painter().layout_no_wrap(fitted, font(token), color)
}

/// The text that `middle_elide` draws.
fn middle_elide_text(ui: &Ui, text: &str, token: &theme::TextToken, width: f32) -> String {
    let fits = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font(token), theme::TEXT_PRIMARY)
            .size()
            .x
            <= width
    };
    if fits(text) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    // Keep the end (extension) and as much of the start as fits, one character at a time.
    let tail = 6.min(chars.len() / 2);
    let mut head = chars.len() - tail;
    while head > 0 {
        let candidate: String = chars[..head]
            .iter()
            .chain(std::iter::once(&ELLIPSIS))
            .chain(chars[chars.len() - tail..].iter())
            .collect();
        if fits(&candidate) {
            return candidate;
        }
        head -= 1;
    }
    ELLIPSIS.to_string()
}

fn name_and_summary(ui: &mut Ui, cx: &mut Cx, left: f32, right: f32, cy: f32) {
    let top_bar = &cx.vm.top_bar;
    if top_bar.name.is_empty() {
        return;
    }
    let avail = (right - left).max(0.0);
    let natural_name = ui
        .painter()
        .layout_no_wrap(
            top_bar.name.clone(),
            font(&theme::BUTTON),
            theme::TEXT_PRIMARY,
        )
        .size()
        .x;
    let natural_summary = top_bar.summary.as_ref().map_or(0.0, |s| {
        ui.painter()
            .layout_no_wrap(s.clone(), font(&theme::BODY), theme::TEXT_SECONDARY)
            .size()
            .x
    });
    // Both at full width when they fit. Otherwise the name keeps up to 60 % and the summary the rest.
    let gap = if top_bar.summary.is_some() {
        theme::S3
    } else {
        0.0
    };
    let name_cap = if natural_name + gap + natural_summary <= avail {
        natural_name
    } else if top_bar.summary.is_some() {
        natural_name.min(avail * 0.6)
    } else {
        avail
    };
    let name = middle_elide(
        ui,
        &top_bar.name,
        &theme::BUTTON,
        theme::TEXT_PRIMARY,
        name_cap,
    );
    let name_pos = Pos2::new(left, cy - name.size().y / 2.0);
    let name_rect = Rect::from_min_size(name_pos, name.size());
    ui.painter()
        .galley(name_pos, name.clone(), theme::TEXT_PRIMARY);
    if !top_bar.path.is_empty() {
        let id = ui.scope_id().with("name");
        ui.interact(name_rect, id, Sense::hover())
            .on_hover_text(&top_bar.path);
    }
    if let Some(summary) = &top_bar.summary {
        let x = name_rect.right() + theme::S3;
        let g = line(ui, summary, &theme::BODY, theme::TEXT_SECONDARY, right - x);
        ui.painter().galley(
            Pos2::new(x, cy - g.size().y / 2.0),
            g,
            theme::TEXT_SECONDARY,
        );
    }
}

/// FILE and CAMERA under OPEN (SPEC 7.3).
fn open_menu(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let mut menu_rect = None;
    Area::new(ui.scope_id().with("open_menu"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.left(), anchor.bottom() + theme::S1))
        .pivot(Align2::LEFT_TOP)
        .show(ui.ctx(), |ui| {
            let inner = Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::DIVIDER))
                .corner_radius(CornerRadius::same(theme::RADIUS_MD as u8))
                .inner_margin(theme::S2 as i8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(theme::S2);
                    if Button::new(labels::FILE)
                        .size(Size::Compact)
                        .key_hint(&cx.key_open_file)
                        .show(ui)
                        .pressed
                    {
                        cx.actions.push(Action::OpenFileDialog);
                        cx.view.open_menu = false;
                    }
                    if Button::new(labels::CAMERA)
                        .size(Size::Compact)
                        .key_hint(&cx.key_open_camera)
                        .show(ui)
                        .pressed
                    {
                        cx.actions.push(Action::OpenCamera);
                        cx.view.open_menu = false;
                    }
                });
            menu_rect = Some(inner.response.rect);
        });
    if let (Some(menu), Some(pos)) = (menu_rect, ui.input(|i| i.pointer.interact_pos()))
        && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && !menu.contains(pos)
        && !anchor.contains(pos)
    {
        cx.view.open_menu = false;
    }
}

/// One on/off setting of SPEC 7.12.
#[derive(Clone, Copy)]
struct Toggle {
    label: &'static str,
    on: bool,
    /// The setting that a press sends: the other state.
    flip: Setting,
    hover: Option<&'static str>,
}

fn toggles(cx: &Cx) -> [Toggle; 3] {
    let s = &cx.vm.settings;
    [
        Toggle {
            label: labels::PLAY_ON_OPEN,
            on: s.play_on_open,
            flip: Setting::PlayOnOpen(!s.play_on_open),
            hover: None,
        },
        Toggle {
            label: labels::HARDWARE_DECODE,
            on: s.hardware_decode,
            flip: Setting::HardwareDecode(!s.hardware_decode),
            hover: Some(labels::HWDEC_NOTE),
        },
        Toggle {
            label: labels::COLOR_CORRECTION,
            on: s.display_color_correction,
            flip: Setting::DisplayColorCorrection(!s.display_color_correction),
            hover: None,
        },
    ]
}

/// A toggle button: selected (cyan) while the setting is on.
fn toggle(ui: &mut Ui, cx: &mut Cx, t: &Toggle, width: f32) {
    let mut b = Button::new(t.label)
        .size(Size::Compact)
        .width(width)
        .selected(t.on);
    if let Some(hover) = t.hover {
        b = b.key_hint(hover);
    }
    if b.show(ui).pressed {
        cx.actions.push(Action::SetSetting(t.flip));
    }
}

/// The current output device, cut in the middle to fit the button. Returns its rect.
fn audio_button(ui: &mut Ui, cx: &mut Cx, width: f32) -> Rect {
    let s = &cx.vm.settings.audio_output;
    let name = s
        .selected
        .and_then(|i| s.options.get(i))
        .map_or(labels::SYSTEM_DEVICE, String::as_str);
    let shown = middle_elide_text(
        ui,
        name,
        &theme::BUTTON,
        width - 2.0 * theme::BUTTON_COMPACT_PAD_X,
    );
    let open = cx.view.audio_output_open;
    let out = Button::new(&shown)
        .size(Size::Compact)
        .width(width)
        .selected(open)
        .key_hint(labels::AUDIO_OUTPUT)
        .show(ui);
    if out.pressed {
        cx.view.audio_output_open = !open;
        if !open {
            cx.actions.push(Action::RefreshAudioOutputs);
        }
    }
    out.response.rect
}

/// A box of rows under `anchor`, right-aligned with it so that it stays in the window.
fn menu(ui: &Ui, id: egui::Id, anchor: Rect, add: impl FnOnce(&mut Ui)) -> Rect {
    Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.right(), anchor.bottom() + theme::S1))
        .pivot(Align2::RIGHT_TOP)
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::DIVIDER))
                .corner_radius(CornerRadius::same(theme::RADIUS_MD as u8))
                .inner_margin(theme::S2 as i8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(theme::S2);
                    add(ui);
                })
                .response
                .rect
        })
        .inner
}

/// The settings in one column under OPTIONS. Returns the menu and its AUDIO OUTPUT button.
fn options_menu(
    ui: &Ui,
    cx: &mut Cx,
    anchor: Rect,
    toggles: &[Toggle; 3],
    widths: &[f32; 3],
) -> (Rect, Rect) {
    let width = widths
        .iter()
        .copied()
        .fold(theme::BUTTON_AUDIO_OUTPUT_WIDTH, f32::max);
    let mut audio = Rect::NOTHING;
    let rect = menu(ui, ui.scope_id().with("options_menu"), anchor, |ui| {
        for t in toggles {
            toggle(ui, cx, t, width);
        }
        audio = audio_button(ui, cx, width);
    });
    (rect, audio)
}

/// The output devices under `anchor`. A choice sends the setting and closes the menu.
fn audio_menu(ui: &Ui, cx: &mut Cx, anchor: Rect) -> Rect {
    let s = &cx.vm.settings.audio_output;
    let width = anchor.width();
    let mut chosen = None;
    let rect = menu(ui, ui.scope_id().with("audio_output_menu"), anchor, |ui| {
        for (i, name) in s.options.iter().enumerate() {
            let shown = middle_elide_text(
                ui,
                name,
                &theme::BUTTON,
                width - 2.0 * theme::BUTTON_COMPACT_PAD_X,
            );
            if Button::new(&shown)
                .size(Size::Compact)
                .width(width)
                .selected(s.selected == Some(i))
                .show(ui)
                .pressed
            {
                chosen = Some(i);
            }
        }
    });
    if let Some(i) = chosen {
        cx.view.audio_output_open = false;
        cx.actions.push(Action::SetSetting(Setting::AudioOutput(i)));
    }
    rect
}

/// A press outside `keep` closes the settings menus.
fn dismiss(ui: &Ui, cx: &mut Cx, keep: &[Rect]) {
    if let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && !keep.iter().any(|r| r.contains(pos))
    {
        cx.view.options_open = false;
        cx.view.audio_output_open = false;
    }
}

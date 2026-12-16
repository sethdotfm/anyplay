//! The top bar of SPEC 7.3: OPEN, name, summary, version, the settings, CLOSE.
//! The settings fold into one OPTIONS menu when the window is too narrow for them.

use crate::action::{Action, Setting};
use crate::labels;
use crate::model::{AlphaBackground, Session};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{Elide, at, elide, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};

/// The name and summary keep at least this much room before the settings fold into OPTIONS.
const NAME_MIN_WIDTH: f32 = 240.0;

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

    // Right end: CLOSE, then the settings or OPTIONS.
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
    let alpha_w = alpha_width(ui);
    let group_w =
        widths.iter().sum::<f32>() + 4.0 * theme::S2 + theme::BUTTON_AUDIO_OUTPUT_WIDTH + alpha_w;
    // Fold when the settings leave the name less than its minimum.
    let version_w = version_width(ui, cx);
    let fixed = open.right() + pad + NAME_MIN_WIDTH + pad + version_w + pad;
    let inline = fixed + group_w + theme::S2 <= close.left();
    let settings_left = if inline {
        cx.view.options_open = false;
        let alpha = row(close.left() - theme::S2 - alpha_w, alpha_w);
        let audio_w = theme::BUTTON_AUDIO_OUTPUT_WIDTH;
        let audio = row(alpha.left() - theme::S2 - audio_w, audio_w);
        let mut x = audio.left();
        let mut rects = [Rect::NOTHING; 3];
        for i in (0..3).rev() {
            x -= theme::S2 + widths[i];
            rects[i] = row(x, widths[i]);
        }
        for (t, r) in toggles.iter().zip(rects) {
            at(ui, r, |ui| toggle(ui, cx, t, r.width()));
        }
        at(ui, audio, |ui| audio_button(ui, cx, audio.width()));
        at(ui, alpha, |ui| alpha_button(ui, cx, alpha.width()));
        lists(ui, cx, audio, alpha);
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
            cx.view.alpha_background_open = false;
        }
        if cx.view.options_open {
            options_menu(ui, cx, options, &toggles, &widths, alpha_w);
        } else {
            cx.view.audio_output_open = false;
            cx.view.alpha_background_open = false;
        }
        options.left()
    };

    // The version sits left of the settings, so a report can name the build.
    let version = version(ui, cx, settings_left - pad, cy);

    // The name and summary take the width between OPEN and the version.
    let text_left = open.right() + pad;
    let text_right = version.map_or(settings_left, |v| v.left()) - pad;
    name_and_summary(ui, cx, text_left, text_right, cy);
}

fn version_width(ui: &Ui, cx: &Cx) -> f32 {
    let v = &cx.vm.top_bar.version;
    if v.is_empty() {
        return 0.0;
    }
    ui.painter()
        .layout_no_wrap(v.clone(), font(&theme::BODY), theme::TEXT_SECONDARY)
        .size()
        .x
}

/// Paints the version with its right edge at `right` and returns where it went. The hover shows the build.
fn version(ui: &mut Ui, cx: &Cx, right: f32, cy: f32) -> Option<Rect> {
    let top_bar = &cx.vm.top_bar;
    if top_bar.version.is_empty() {
        return None;
    }
    let g = ui.painter().layout_no_wrap(
        top_bar.version.clone(),
        font(&theme::BODY),
        theme::TEXT_SECONDARY,
    );
    let pos = Pos2::new(right - g.size().x, cy - g.size().y / 2.0);
    let rect = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, theme::TEXT_SECONDARY);
    let build = top_bar
        .build
        .as_ref()
        .map(|b| (b.commit.as_str(), b.date.as_str()));
    ui.interact(rect, ui.scope_id().with("version"), Sense::hover())
        .on_hover_text(labels::build(&top_bar.version, build));
    Some(rect)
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
    let name = elide(
        ui,
        &top_bar.name,
        &theme::BUTTON,
        theme::TEXT_PRIMARY,
        name_cap,
        Elide::Middle,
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
    let out = Menu::new(ui.scope_id().with("open_menu"), anchor)
        .size(Size::Compact)
        .items(vec![
            Item::new(labels::FILE).key_hint(&cx.key_open_file),
            Item::new(labels::CAMERA).key_hint(&cx.key_open_camera),
        ])
        .show(ui);
    match out.chosen {
        Some(0) => cx.actions.push(Action::OpenFileDialog),
        Some(_) => cx.actions.push(Action::OpenCamera),
        None => {}
    }
    if out.chosen.is_some() || out.dismissed {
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

/// Wide enough for the longest ALPHA BACKGROUND choice, so the button keeps its size.
fn alpha_width(ui: &Ui) -> f32 {
    AlphaBackground::ALL
        .iter()
        .map(|a| compact_width(ui, a.label()))
        .fold(0.0, f32::max)
}

/// The current output device, cut in the middle to fit. Returns its rect.
fn audio_button(ui: &mut Ui, cx: &mut Cx, width: f32) -> Rect {
    let s = &cx.vm.settings.audio_output;
    let name = s
        .selected
        .and_then(|i| s.options.get(i))
        .map_or(labels::SYSTEM_DEVICE, String::as_str);
    let open = cx.view.audio_output_open;
    let out = Button::new(name)
        .size(Size::Compact)
        .width(width)
        .elide(Elide::Middle)
        .selected(open)
        .key_hint(labels::AUDIO_OUTPUT)
        .show(ui);
    if out.pressed {
        cx.view.audio_output_open = !open;
        cx.view.alpha_background_open = false;
        if !open {
            cx.actions.push(Action::RefreshAudioOutputs);
        }
    }
    out.response.rect
}

/// The current ALPHA BACKGROUND choice. Returns its rect.
fn alpha_button(ui: &mut Ui, cx: &mut Cx, width: f32) -> Rect {
    let open = cx.view.alpha_background_open;
    let out = Button::new(cx.vm.settings.alpha_background.label())
        .size(Size::Compact)
        .width(width)
        .selected(open)
        .key_hint(labels::ALPHA_BACKGROUND)
        .show(ui);
    if out.pressed {
        cx.view.alpha_background_open = !open;
        cx.view.audio_output_open = false;
    }
    out.response.rect
}

/// The open device or ALPHA BACKGROUND list under its button. Returns the list's rect.
fn lists(ui: &mut Ui, cx: &mut Cx, audio: Rect, alpha: Rect) -> Option<Rect> {
    if cx.view.audio_output_open {
        let s = &cx.vm.settings.audio_output;
        let out = Menu::new(ui.scope_id().with("audio_output_menu"), audio)
            .size(Size::Compact)
            .items(s.options.iter().map(|name| Item::new(name)).collect())
            .selected(s.selected)
            .elide(Elide::Middle)
            .show(ui);
        if let Some(i) = out.chosen {
            cx.actions.push(Action::SetSetting(Setting::AudioOutput(i)));
        }
        if out.chosen.is_some() || out.dismissed {
            cx.view.audio_output_open = false;
        }
        return Some(out.rect);
    }
    if cx.view.alpha_background_open {
        let current = cx.vm.settings.alpha_background;
        let out = Menu::new(ui.scope_id().with("alpha_background_menu"), alpha)
            .size(Size::Compact)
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
            cx.view.alpha_background_open = false;
        }
        return Some(out.rect);
    }
    None
}

/// The settings in one column under OPTIONS. It holds toggles as well as lists, so it is a panel
/// with the menu's look, and its two lists are the shared menu.
fn options_menu(
    ui: &mut Ui,
    cx: &mut Cx,
    anchor: Rect,
    toggles: &[Toggle; 3],
    widths: &[f32; 3],
    alpha_w: f32,
) {
    let width = widths
        .iter()
        .copied()
        .fold(theme::BUTTON_AUDIO_OUTPUT_WIDTH.max(alpha_w), f32::max);
    let mut keep = vec![anchor];
    Area::new(ui.scope_id().with("options_menu"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.right(), anchor.bottom() + theme::S1))
        .pivot(Align2::RIGHT_TOP)
        .show(ui.ctx(), |ui| {
            let mut audio = Rect::NOTHING;
            let mut alpha = Rect::NOTHING;
            let panel = Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::DIVIDER))
                .corner_radius(CornerRadius::same(theme::RADIUS_MD as u8))
                .inner_margin(theme::MENU_PAD as i8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(theme::S2);
                    for t in toggles {
                        toggle(ui, cx, t, width);
                    }
                    audio = audio_button(ui, cx, width);
                    alpha = alpha_button(ui, cx, width);
                })
                .response
                .rect;
            keep.push(panel);
            // A list opens under the panel, so it covers none of the panel.
            let below = |r: Rect| Rect::from_x_y_ranges(r.x_range(), r.top()..=panel.bottom());
            keep.extend(lists(ui, cx, below(audio), below(alpha)));
        });
    let pressed_outside = ui.input(|i| {
        i.pointer.button_pressed(egui::PointerButton::Primary)
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !keep.iter().any(|r| r.contains(p)))
    });
    if pressed_outside {
        cx.view.options_open = false;
        cx.view.audio_output_open = false;
        cx.view.alpha_background_open = false;
    }
}

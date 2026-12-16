//! The top bar of SPEC 7.3: OPEN, name, summary, fault strip, version, SETTINGS, CLOSE.

use crate::action::Action;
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

    // Right end, from the edge inwards: CLOSE, SETTINGS.
    let close_w = compact_width(ui, labels::CLOSE);
    let settings_w = compact_width(ui, labels::SETTINGS);
    let close = row(rect.right() - pad - close_w, close_w);
    let settings = row(close.left() - theme::S2 - settings_w, settings_w);
    let key_close = labels::shortcut(&[labels::modifier(), labels::KEY_W]);
    let key_settings = labels::shortcut(&[labels::modifier(), labels::KEY_COMMA]);
    if at(ui, settings, |ui| {
        Button::new(labels::SETTINGS)
            .size(Size::Compact)
            .key_hint(&key_settings)
            .show(ui)
            .pressed
    }) {
        cx.actions.push(Action::ShowSettings);
    }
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

    // The version sits left of SETTINGS, so a report can name the build.
    let version = version(ui, cx, settings.left() - pad, cy);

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

    // The name and summary take what the fault strip does not need, but never less than the minimum.
    let text_left = open.right() + pad;
    let strip_right = version.map_or(settings.left(), |v| v.left()) - pad;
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

/// `text` cut to `width` with the middle replaced by an ellipsis, so that an extension stays visible.
fn middle_elide(
    ui: &Ui,
    text: &str,
    token: &theme::TextToken,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let full = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(token), color);
    if full.size().x <= width {
        return full;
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
        let g = ui.painter().layout_no_wrap(candidate, font(token), color);
        if g.size().x <= width {
            return g;
        }
        head -= 1;
    }
    ui.painter()
        .layout_no_wrap(ELLIPSIS.to_string(), font(token), color)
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

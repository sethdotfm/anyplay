//! The top bar of SPEC 7.3: OPEN, name, summary, version, SETTINGS, CLOSE.

use crate::action::Action;
use crate::labels;
use crate::model::Session;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{Elide, at, elide, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};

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

    // The name and summary take the width between OPEN and the version.
    let text_left = open.right() + pad;
    let text_right = version.map_or(settings.left(), |v| v.left()) - pad;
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

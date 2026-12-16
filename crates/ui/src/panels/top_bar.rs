//! The top bar of SPEC 7.3: OPEN, name, summary, the analyze slot, SETTINGS, CLOSE. The settings are in their own panel.

use crate::action::Action;
use crate::labels;
use crate::model::{Job, Session};
use crate::panels::{settings_panel, stream_panel};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{Elide, at, caret, elide, font, spinner};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};

/// A compact button with a caret at the right end, for a control that opens a menu.
fn caret_button(ui: &mut Ui, rect: Rect, label: &str, open: bool) -> bool {
    let pressed = at(ui, rect, |ui| {
        Button::new(label)
            .size(Size::Compact)
            .width(rect.width())
            .selected(open)
            .show(ui)
            .pressed
    });
    let color = if open {
        theme::TEXT_ON_LATCH
    } else {
        theme::TEXT
    };
    let c = Pos2::new(
        rect.right() - theme::SPACE_4 - theme::CARET_WIDTH / 2.0,
        rect.center().y,
    );
    caret(ui.painter(), c, color);
    pressed
}

fn caret_width(ui: &Ui, label: &str) -> f32 {
    compact_width(ui, label) + theme::CARET_WIDTH + theme::SPACE_3
}

fn compact_width(ui: &Ui, label: &str) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(&theme::BUTTON), theme::TEXT);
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
    let h = theme::CONTROL_H;
    let cy = rect.center().y;
    let pad = theme::SPACE_5;
    let row = |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, cy - h / 2.0), Vec2::new(w, h));
    let empty = cx.vm.session == Session::Empty;

    // Right end: CLOSE.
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
    let open_w = caret_width(ui, labels::OPEN);
    let open = row(rect.left() + pad, open_w);
    if caret_button(ui, open, labels::OPEN, cx.view.open_menu) {
        cx.view.open_menu = !cx.view.open_menu;
    }
    // Before the menu, so the press that chooses OPEN STREAM is not a press outside the panel.
    stream_panel::show(ui, cx, open);
    if cx.view.open_menu {
        open_menu(ui, cx, open);
    }

    // SETTINGS sits left of CLOSE. Its panel opens under it.
    let settings_w = compact_width(ui, labels::SETTINGS);
    let settings = row(close.left() - theme::SPACE_4 - settings_w, settings_w);
    let settings_open = cx.view.settings_open;
    if at(ui, settings, |ui| {
        Button::new(labels::SETTINGS)
            .size(Size::Compact)
            .selected(settings_open)
            .show(ui)
            .pressed
    }) {
        cx.view.settings_open = !settings_open;
        cx.view.audio_output_open = false;
    }
    settings_panel::show(ui, cx, settings);

    // The analyze slot sits left of SETTINGS. It is empty in live mode and in the empty state.
    let slot_on = cx.vm.session == Session::File;
    let slot = row(
        settings.left() - theme::SPACE_5 - theme::ANALYZE_SLOT_WIDTH,
        theme::ANALYZE_SLOT_WIDTH,
    );
    if slot_on {
        analyze_slot(ui, cx, slot);
    } else {
        cx.view.analyze_menu = false;
    }

    // The name, summary and notice take the width between OPEN and the slot or SETTINGS.
    let right = if slot_on {
        slot.left()
    } else {
        settings.left()
    } - pad;
    let notice = cx.vm.top_bar.notice.clone();
    let notice_w = notice.as_ref().map_or(0.0, |n| {
        ui.painter()
            .layout_no_wrap(n.clone(), font(&theme::LABEL), theme::STATUS_WARN)
            .size()
            .x
            + pad
    });
    let end = name_and_summary(ui, cx, open.right() + pad, right - notice_w, cy);
    if let Some(n) = notice {
        let g = ui
            .painter()
            .layout_no_wrap(n, font(&theme::LABEL), theme::STATUS_WARN);
        let x = end.unwrap_or(open.right() - pad) + pad;
        ui.painter()
            .galley(Pos2::new(x, cy - g.size().y / 2.0), g, theme::STATUS_WARN);
    }
}

/// ANALYZE with its menu, or the job name, percentage and CANCEL while the jobs run. The content
/// is right-aligned inside the fixed slot, so the slot never changes the bar's layout.
fn analyze_slot(ui: &mut Ui, cx: &mut Cx, slot: Rect) {
    let running = match &cx.vm.job {
        Job::Running { percent } => Some(*percent),
        _ => None,
    };
    if let Some(percent) = running {
        cx.view.analyze_menu = false;
        let cancel_w = compact_width(ui, labels::CANCEL);
        let cancel = Rect::from_min_size(
            Pos2::new(slot.right() - cancel_w, slot.top()),
            Vec2::new(cancel_w, slot.height()),
        );
        if at(ui, cancel, |ui| {
            Button::new(labels::CANCEL)
                .size(Size::Compact)
                .show(ui)
                .pressed
        }) {
            cx.actions.push(Action::CancelJob);
        }
        let shown = format!("{:.0} %", percent.clamp(0.0, 100.0));
        let pct = ui
            .painter()
            .layout_no_wrap(shown, font(&theme::DATA), theme::TEXT);
        let x = cancel.left() - theme::SPACE_4 - pct.size().x;
        ui.painter().galley(
            Pos2::new(x, slot.center().y - pct.size().y / 2.0),
            pct,
            theme::TEXT,
        );
        let job_name = if cx.vm.analyzed_range.is_some() {
            labels::ANALYZE_RANGE
        } else {
            labels::ANALYZE_FILE
        };
        let name = line(
            ui,
            job_name,
            &theme::BODY,
            theme::TEXT,
            (x - theme::SPACE_4 - slot.left()).max(0.0),
        );
        let nx = (x - theme::SPACE_4 - name.size().x).max(slot.left());
        ui.painter().galley(
            Pos2::new(nx, slot.center().y - name.size().y / 2.0),
            name,
            theme::TEXT,
        );
        let spin = Pos2::new(
            nx - theme::SPACE_4 - theme::SPINNER_SIZE / 2.0,
            slot.center().y,
        );
        spinner(ui, spin, theme::TEXT);
        return;
    }
    let w = caret_width(ui, labels::ANALYZE);
    let button = Rect::from_min_size(
        Pos2::new(slot.right() - w, slot.top()),
        Vec2::new(w, slot.height()),
    );
    let open = cx.view.analyze_menu;
    let pressed = caret_button(ui, button, labels::ANALYZE, open);
    if pressed {
        cx.view.analyze_menu = !open;
    }
    if cx.view.analyze_menu {
        analyze_menu(ui, cx, button);
    }
}

/// ANALYZE FILE and ANALYZE RANGE, each with the length of its work. The range row stays off
/// until a range exists.
fn analyze_menu(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let length = cx.vm.top_bar.file_length.clone();
    let range_length = cx.vm.top_bar.range_length.clone();
    let mut file = Item::new(labels::ANALYZE_FILE).key_hint(labels::HELP_ANALYZE);
    if let Some(l) = &length {
        file = file.detail(l);
    }
    let mut range = Item::new(labels::ANALYZE_RANGE)
        .key_hint(labels::HELP_ANALYZE_RANGE)
        .enabled(range_length.is_some());
    if let Some(l) = &range_length {
        range = range.detail(l);
    }
    let out = Menu::new(ui.scope_id().with("analyze_menu"), anchor)
        .size(Size::Compact)
        .items(vec![file, range])
        .show(ui);
    match out.chosen {
        Some(0) => cx.actions.push(Action::AnalyzeFile),
        Some(1) => cx.actions.push(Action::AnalyzeRange),
        _ => {}
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.analyze_menu = false;
    }
}

/// Returns the right edge of what it drew, or `None` with no name.
fn name_and_summary(ui: &mut Ui, cx: &mut Cx, left: f32, right: f32, cy: f32) -> Option<f32> {
    let top_bar = &cx.vm.top_bar;
    if top_bar.name.is_empty() {
        return None;
    }
    let avail = (right - left).max(0.0);
    let natural_name = ui
        .painter()
        .layout_no_wrap(top_bar.name.clone(), font(&theme::BUTTON), theme::TEXT)
        .size()
        .x;
    let natural_summary = top_bar.summary.as_ref().map_or(0.0, |s| {
        ui.painter()
            .layout_no_wrap(s.clone(), font(&theme::BODY), theme::TEXT_MUTED)
            .size()
            .x
    });
    // Both at full width when they fit. Otherwise the name keeps up to 60 % and the summary the rest.
    let gap = if top_bar.summary.is_some() {
        theme::SPACE_5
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
        theme::TEXT,
        name_cap,
        Elide::Middle,
    );
    let name_pos = Pos2::new(left, cy - name.size().y / 2.0);
    let name_rect = Rect::from_min_size(name_pos, name.size());
    ui.painter().galley(name_pos, name.clone(), theme::TEXT);
    if !top_bar.path.is_empty() {
        let id = ui.scope_id().with("name");
        ui.interact(name_rect, id, Sense::hover())
            .on_hover_text(&top_bar.path);
    }
    let mut end = name_rect.right();
    if let Some(summary) = &top_bar.summary {
        let x = name_rect.right() + theme::SPACE_5;
        let g = line(ui, summary, &theme::BODY, theme::TEXT_MUTED, right - x);
        end = x + g.size().x;
        ui.painter()
            .galley(Pos2::new(x, cy - g.size().y / 2.0), g, theme::TEXT_MUTED);
    }
    Some(end)
}

/// OPEN FILE, OPEN CAMERA and OPEN STREAM under OPEN (SPEC 5.5, 7.3).
fn open_menu(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let out = Menu::new(ui.scope_id().with("open_menu"), anchor)
        .size(Size::Compact)
        .items(vec![
            Item::new(labels::OPEN_FILE).key_hint(&cx.key_open_file),
            Item::new(labels::OPEN_CAMERA).key_hint(&cx.key_open_camera),
            Item::new(labels::OPEN_STREAM),
        ])
        .show(ui);
    match out.chosen {
        Some(0) => cx.actions.push(Action::OpenFileDialog),
        Some(1) => cx.actions.push(Action::OpenCamera),
        Some(_) => cx.view.stream_form.open = true,
        None => {}
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.open_menu = false;
    }
}

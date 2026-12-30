//! The live input bar of SPEC 7.11: the LIVE tag, then DEVICE, MODE and AUDIO IN as they are in
//! use. A press opens the CAMERA panel.

use crate::action::Action;
use crate::labels;
use crate::model::{StreamStatus, StreamView, ViewModel};
use crate::panels::source_panel::Picker;
use crate::shell::Cx;
use crate::source;
use crate::theme;
use crate::widgets::{caret, focus_ring, font, text};
use egui::text::{LayoutJob, TextFormat};
use egui::{CornerRadius, Key, PointerButton, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

#[derive(Clone, Copy, Debug)]
pub struct BarLayout {
    pub tag: Rect,
    /// DEVICE, MODE, AUDIO IN.
    pub selectors: [Rect; 3],
}

/// The selectors have the default button height, centered in the 56 px band.
pub fn layout(band: Rect, tag_width: f32) -> BarLayout {
    let left = band.left() + theme::SPACE_5;
    let cy = band.center().y;
    let tag = Rect::from_min_size(
        pos2(left, cy - theme::LIVE_TAG_HEIGHT / 2.0),
        vec2(tag_width, theme::LIVE_TAG_HEIGHT),
    );
    let first = tag.right() + theme::SPACE_5;
    let width = (band.right() - theme::SPACE_5 - first - 2.0 * theme::SPACE_4) / 3.0;
    let selectors = std::array::from_fn(|i| {
        Rect::from_min_size(
            pos2(
                first + i as f32 * (width + theme::SPACE_4),
                cy - theme::BUTTON_HEIGHT / 2.0,
            ),
            vec2(width, theme::BUTTON_HEIGHT),
        )
    });
    BarLayout { tag, selectors }
}

/// DEVICE, MODE and AUDIO IN as the session uses them.
fn values(vm: &ViewModel) -> [(Picker, &'static str, String); 3] {
    let sources = &vm.sources;
    let in_use = sources.in_use.as_ref();
    let device = match in_use {
        Some(u) => u.name.clone(),
        None if sources.list.is_empty() => labels::NO_SOURCE_FOUND.to_owned(),
        None => String::new(),
    };
    let mode = in_use.map_or_else(String::new, |u| match u.mode {
        Some(m) => {
            let size = source::size_label((m.width, m.height));
            let mut text = format!("{size} {}", source::rate_label(m.fps));
            if let Some(c) = m.color {
                text.push(' ');
                text.push_str(c.short());
            }
            text
        }
        None => [u.size.as_deref(), u.rate.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
    });
    let audio = in_use.map_or_else(String::new, |u| {
        u.audio
            .as_ref()
            .map_or_else(|| labels::NO_AUDIO.to_owned(), |a| a.name.clone())
    });
    [
        (Picker::Device, labels::DEVICE, device),
        (Picker::Size, labels::MODE, mode),
        (Picker::Audio, labels::AUDIO_IN, audio),
    ]
}

fn selector_row(ui: &mut Ui, rect: Rect, caption: &str, value: &str, open: bool) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("live", caption)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, caption));
    let hovered = response.hovered();
    let fill = if hovered || open {
        theme::now().surface_hover
    } else {
        theme::now().surface_control
    };
    let border = if open {
        theme::now().latch
    } else {
        theme::now().edge_soft
    };
    let p = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    p.rect_filled(rect, radius, fill);
    crate::widgets::border(p, rect, radius, border);
    let value_color = theme::now().text;
    // A device name from outside wraps (SPEC 7.11). The row keeps its height, so a name that
    // does not fit under its caption moves the caption to the left and takes two lines.
    let room = rect.width() - 2.0 * theme::SPACE_5 - theme::SPACE_6;
    let one = ui
        .painter()
        .layout_no_wrap(value.to_owned(), font(&theme::BODY), value_color);
    let cap = ui.painter().layout_no_wrap(
        caption.to_owned(),
        font(&theme::LABEL),
        theme::now().text_muted,
    );
    if one.size().x <= room {
        let x = rect.left() + theme::SPACE_5;
        ui.painter()
            .galley(pos2(x, rect.top() + 6.0), cap, theme::now().text_muted);
        ui.painter()
            .galley(pos2(x, rect.top() + 24.0), one, value_color);
    } else {
        let x = rect.left() + theme::SPACE_5;
        let value_x = x + cap.size().x + theme::SPACE_4;
        let mut job = LayoutJob::single_section(
            value.to_owned(),
            TextFormat::simple(font(&theme::BODY), value_color),
        );
        job.wrap.max_width = rect.right() - theme::SPACE_5 - theme::SPACE_6 - value_x;
        job.wrap.break_anywhere = true;
        job.wrap.max_rows = 2;
        let galley = ui.painter().layout_job(job);
        let cap_y = rect.center().y - cap.size().y / 2.0;
        ui.painter()
            .galley(pos2(x, cap_y), cap, theme::now().text_muted);
        let y = rect.center().y - galley.size().y / 2.0;
        ui.painter().galley(pos2(value_x, y), galley, value_color);
    }
    let c = pos2(
        rect.right() - theme::SPACE_5 - theme::CARET_WIDTH / 2.0,
        rect.center().y,
    );
    caret(ui.painter(), c, theme::now().text_muted);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
        || response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space))
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tag_font = &theme::LABEL;
    let tag_width = ui
        .painter()
        .layout_no_wrap(labels::LIVE.to_owned(), font(tag_font), theme::now().text)
        .size()
        .x
        + 2.0 * theme::SPACE_4;
    let l = layout(rect, tag_width);
    ui.painter().rect_filled(
        l.tag,
        CornerRadius::same(theme::RADIUS_MARK as u8),
        theme::now().surface_base,
    );
    crate::widgets::border(
        ui.painter(),
        l.tag,
        CornerRadius::same(theme::RADIUS_MARK as u8),
        theme::now().edge_soft,
    );
    let g = ui
        .painter()
        .layout_no_wrap(labels::LIVE.to_owned(), font(tag_font), theme::now().text);
    ui.painter()
        .galley(l.tag.center() - g.size() / 2.0, g, theme::now().text);

    let vm = cx.vm;
    if let Some(wait) = vm.live_wait {
        let pos = pos2(l.tag.right() + theme::SPACE_5, l.tag.center().y - 8.0);
        text(
            ui,
            pos,
            wait.label(),
            &theme::BODY,
            theme::now().status_warn,
        );
        return;
    }
    if let Some(stream) = &vm.stream {
        stream_status(ui, l.tag, rect, stream);
        return;
    }
    for (rect, (picker, caption, value)) in l.selectors.iter().zip(values(vm)) {
        let open = cx.view.source.open && cx.view.source.from_bar();
        if selector_row(ui, *rect, caption, &value, open) && ui.is_enabled() {
            cx.view.source.show_at(picker);
            cx.actions.push(Action::RefreshDevices);
        }
    }
}

/// A stream has no selectors: the URL, then where the stream is. NO SIGNAL is red and says so.
fn stream_status(ui: &mut Ui, tag: Rect, band: Rect, stream: &StreamView) {
    let (word, color) = match stream.status {
        StreamStatus::Connecting => (labels::CONNECTING.to_owned(), theme::now().text_muted),
        StreamStatus::WaitingForSender => (
            labels::WAITING_FOR_SENDER.to_owned(),
            theme::now().text_muted,
        ),
        StreamStatus::Playing => (String::new(), theme::now().text_muted),
        StreamStatus::NoSignal { next_try_s } => {
            (labels::next_try_in(next_try_s), theme::now().status_error)
        }
    };
    let right = band.right() - theme::SPACE_5;
    let status = ui
        .painter()
        .layout_no_wrap(word, font(&theme::LABEL), color);
    let status_x = right - status.size().x;
    ui.painter().galley(
        pos2(status_x, band.center().y - status.size().y / 2.0),
        status,
        color,
    );
    let left = tag.right() + theme::SPACE_5;
    let mut job = LayoutJob::single_section(
        stream.url.clone(),
        TextFormat::simple(font(&theme::DATA), theme::now().text),
    );
    job.wrap.max_width = (status_x - theme::SPACE_5 - left).max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let url = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(left, band.center().y - url.size().y / 2.0),
        url,
        theme::now().text,
    );
}

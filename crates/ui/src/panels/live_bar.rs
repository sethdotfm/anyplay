//! The live input bar of SPEC 7.11: the LIVE tag and the VIDEO IN, MODE and AUDIO IN selectors.

use crate::action::Action;
use crate::labels;
use crate::model::{Selector, StreamStatus, StreamView};
use crate::shell::{Cx, LiveSelector};
use crate::theme;
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{caret, focus_ring, font, text};
use egui::text::{LayoutJob, TextFormat};
use egui::{CornerRadius, PointerButton, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

#[derive(Clone, Copy, Debug)]
pub struct BarLayout {
    pub tag: Rect,
    /// VIDEO IN, MODE, AUDIO IN.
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

fn current(selector: &Selector) -> Option<usize> {
    selector.selected.filter(|i| *i < selector.options.len())
}

/// What the selector row shows as its value.
fn value(which: LiveSelector, selector: &Selector) -> &str {
    match (which, current(selector)) {
        (LiveSelector::Audio, None) => labels::NO_AUDIO,
        (LiveSelector::Video, None) if selector.options.is_empty() => labels::NO_CAMERA_FOUND,
        (_, Some(i)) => &selector.options[i],
        (_, None) => "",
    }
}

fn selector_row(
    ui: &mut Ui,
    rect: Rect,
    caption: &str,
    value: &str,
    open: bool,
    enabled: bool,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("live", caption)), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, caption));
    let hovered = enabled && response.hovered();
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
    let value_color = if enabled {
        theme::now().text
    } else {
        theme::now().text_disabled
    };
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
    if enabled && response.has_focus() {
        focus_ring(ui, rect);
    }
    enabled && hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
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
        // No selector works while the prompt is open: a choice would restart the request.
        cx.view.live_open = None;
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
        cx.view.live_open = None;
        stream_status(ui, l.tag, rect, stream);
        return;
    }
    let rows = [
        (LiveSelector::Video, labels::VIDEO_IN, &vm.video_in, true),
        (
            LiveSelector::Mode,
            labels::MODE,
            &vm.mode,
            !vm.mode.options.is_empty(),
        ),
        (LiveSelector::Audio, labels::AUDIO_IN, &vm.audio_in, true),
    ];
    for (rect, (which, caption, selector, enabled)) in l.selectors.iter().zip(rows) {
        let open = cx.view.live_open == Some(which);
        if selector_row(
            ui,
            *rect,
            caption,
            value(which, selector),
            open,
            enabled && ui.is_enabled(),
        ) {
            if open {
                cx.view.live_open = None;
            } else {
                cx.view.live_open = Some(which);
                // The lists are read when a selector opens (SPEC 7.11).
                cx.actions.push(Action::RefreshDevices);
            }
        }
    }
    if let Some(which) = cx.view.live_open {
        let index = match which {
            LiveSelector::Video => 0,
            LiveSelector::Mode => 1,
            LiveSelector::Audio => 2,
        };
        // Anchored on the band, not the selector, so the list never covers the band.
        let anchor = Rect::from_x_y_ranges(l.selectors[index].x_range(), rect.y_range());
        list(ui, cx, which, anchor);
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

/// The choices for one selector, in the shared menu. Rows have the default button height.
fn list(ui: &mut Ui, cx: &mut Cx, which: LiveSelector, anchor: Rect) {
    let vm = cx.vm;
    let (camera, mode, audio) = (
        current(&vm.video_in),
        current(&vm.mode),
        current(&vm.audio_in),
    );
    let selector = match which {
        LiveSelector::Video => &vm.video_in,
        LiveSelector::Mode => &vm.mode,
        LiveSelector::Audio => &vm.audio_in,
    };
    let no_camera = which == LiveSelector::Video && selector.options.is_empty();
    let mut items: Vec<Item> = Vec::new();
    if no_camera {
        items.push(Item::new(labels::NO_CAMERA_FOUND).enabled(false));
    }
    items.extend(selector.options.iter().map(|name| Item::new(name)));
    let n = selector.options.len();
    let mut selected = current(selector);
    if which == LiveSelector::Audio {
        items.push(Item::new(labels::NO_AUDIO));
        selected = selected.or(Some(n));
    }
    // One id per selector, so each list keeps its own scroll position.
    let out = Menu::new(ui.scope_id().with(("live_list", which as u8)), anchor)
        .items(items)
        .selected(selected)
        .show(ui);
    // The disabled row never returns a choice, so an index is always a device or NO AUDIO.
    let choice: Option<Option<usize>> = out.chosen.map(|i| (i < n).then_some(i));
    if let Some(choice) = choice {
        cx.view.live_open = None;
        let action = match which {
            LiveSelector::Video => choice.map(|camera| Action::OpenCameraWith {
                camera,
                mode: mode.unwrap_or(0),
                audio,
            }),
            LiveSelector::Mode => choice.map(|mode| Action::OpenCameraWith {
                camera: camera.unwrap_or(0),
                mode,
                audio,
            }),
            LiveSelector::Audio => Some(Action::OpenCameraWith {
                camera: camera.unwrap_or(0),
                mode: mode.unwrap_or(0),
                audio: choice,
            }),
        };
        cx.actions.extend(action);
        return;
    }
    if out.dismissed {
        cx.view.live_open = None;
    }
}

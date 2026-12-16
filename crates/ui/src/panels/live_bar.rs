//! The live input bar of SPEC 7.11: the LIVE tag and the VIDEO IN, MODE and AUDIO IN selectors.

use crate::action::Action;
use crate::labels;
use crate::model::Selector;
use crate::shell::{Cx, LiveSelector};
use crate::theme;
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{Elide, elide, focus_ring, font, text};
use egui::{
    CornerRadius, PointerButton, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo,
    pos2, vec2,
};

const TAG_HEIGHT: f32 = 24.0;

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
        pos2(left, cy - TAG_HEIGHT / 2.0),
        vec2(tag_width, TAG_HEIGHT),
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
        theme::SURFACE_HOVER
    } else {
        theme::SURFACE_CONTROL
    };
    let border = if open { theme::LATCH } else { theme::EDGE_SOFT };
    let p = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    p.rect_filled(rect, radius, fill);
    p.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    let value_color = if enabled {
        theme::TEXT
    } else {
        theme::TEXT_DISABLED
    };
    text(
        ui,
        rect.min + vec2(theme::SPACE_5, 6.0),
        caption,
        &theme::LABEL,
        theme::TEXT_MUTED,
    );
    // The value is cut in the middle so that it stays clear of the arrow and the end of a device
    // name, which often tells two devices apart, stays visible.
    let room = rect.width() - 2.0 * theme::SPACE_5 - theme::SPACE_6;
    let galley = elide(ui, value, &theme::BODY, value_color, room, Elide::Middle);
    let cut = galley.text() != value;
    ui.painter()
        .galley(rect.min + vec2(theme::SPACE_5, 24.0), galley, value_color);
    let c = pos2(rect.right() - theme::SPACE_5 - 4.0, rect.center().y);
    ui.painter().add(Shape::convex_polygon(
        vec![
            c + vec2(-5.0, -3.0),
            c + vec2(5.0, -3.0),
            c + vec2(0.0, 4.0),
        ],
        theme::TEXT_MUTED,
        Stroke::NONE,
    ));
    if enabled && response.has_focus() {
        focus_ring(ui, rect);
    }
    let pressed =
        enabled && hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    if cut {
        response.on_hover_text(value);
    }
    pressed
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tag_font = &theme::LABEL;
    let tag_width = ui
        .painter()
        .layout_no_wrap(labels::LIVE.to_owned(), font(tag_font), theme::TEXT)
        .size()
        .x
        + 2.0 * theme::SPACE_4;
    let l = layout(rect, tag_width);
    ui.painter().rect_filled(
        l.tag,
        CornerRadius::same(theme::RADIUS_MARK as u8),
        theme::SURFACE_BASE,
    );
    ui.painter().rect_stroke(
        l.tag,
        CornerRadius::same(theme::RADIUS_MARK as u8),
        Stroke::new(1.0, theme::EDGE_SOFT),
        StrokeKind::Inside,
    );
    let g = ui
        .painter()
        .layout_no_wrap(labels::LIVE.to_owned(), font(tag_font), theme::TEXT);
    ui.painter()
        .galley(l.tag.center() - g.size() / 2.0, g, theme::TEXT);

    let vm = cx.vm;
    if let Some(wait) = vm.live_wait {
        // No selector works while the prompt is open: a choice would restart the request.
        cx.view.live_open = None;
        let pos = pos2(l.tag.right() + theme::SPACE_5, l.tag.center().y - 8.0);
        text(ui, pos, wait.label(), &theme::BODY, theme::STATUS_WARN);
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

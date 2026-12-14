//! The live input bar of SPEC 7.11: the LIVE tag and the VIDEO IN, MODE and AUDIO IN selectors.

use crate::action::Action;
use crate::labels;
use crate::model::Selector;
use crate::shell::{Cx, LiveSelector};
use crate::theme;
use crate::widgets::button::Button;
use crate::widgets::{focus_ring, font, text};
use egui::{
    Align2, Area, CornerRadius, Frame, Order, PointerButton, Pos2, Rect, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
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
    let left = band.left() + theme::S3;
    let cy = band.center().y;
    let tag = Rect::from_min_size(
        pos2(left, cy - TAG_HEIGHT / 2.0),
        vec2(tag_width, TAG_HEIGHT),
    );
    let first = tag.right() + theme::S3;
    let width = (band.right() - theme::S3 - first - 2.0 * theme::S2) / 3.0;
    let selectors = std::array::from_fn(|i| {
        Rect::from_min_size(
            pos2(
                first + i as f32 * (width + theme::S2),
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
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL
    };
    let border = if open {
        theme::SELECT_CYAN
    } else {
        theme::DIVIDER
    };
    let p = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_MD as u8);
    p.rect_filled(rect, radius, fill);
    p.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    let value_color = if enabled {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_DISABLED
    };
    text(
        ui,
        rect.min + vec2(theme::S3, 6.0),
        caption,
        &theme::LABEL,
        theme::TEXT_SECONDARY,
    );
    // The value is cut so that it stays clear of the arrow.
    let room = rect.width() - 2.0 * theme::S3 - theme::S4;
    let mut job = egui::text::LayoutJob::single_section(
        value.to_owned(),
        egui::text::TextFormat::simple(font(&theme::BODY), value_color),
    );
    job.wrap.max_width = room.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(rect.min + vec2(theme::S3, 24.0), galley, value_color);
    let c = pos2(rect.right() - theme::S3 - 4.0, rect.center().y);
    ui.painter().add(Shape::convex_polygon(
        vec![
            c + vec2(-5.0, -3.0),
            c + vec2(5.0, -3.0),
            c + vec2(0.0, 4.0),
        ],
        theme::TEXT_SECONDARY,
        Stroke::NONE,
    ));
    if enabled && response.has_focus() {
        focus_ring(ui, rect);
    }
    enabled && hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tag_font = &theme::LABEL;
    let tag_width = ui
        .painter()
        .layout_no_wrap(labels::LIVE.to_owned(), font(tag_font), theme::TEXT_PRIMARY)
        .size()
        .x
        + 2.0 * theme::S2;
    let l = layout(rect, tag_width);
    ui.painter().rect_filled(
        l.tag,
        CornerRadius::same(theme::RADIUS_SM as u8),
        theme::WINDOW,
    );
    ui.painter().rect_stroke(
        l.tag,
        CornerRadius::same(theme::RADIUS_SM as u8),
        Stroke::new(1.0, theme::DIVIDER),
        StrokeKind::Inside,
    );
    let g =
        ui.painter()
            .layout_no_wrap(labels::LIVE.to_owned(), font(tag_font), theme::TEXT_PRIMARY);
    ui.painter()
        .galley(l.tag.center() - g.size() / 2.0, g, theme::TEXT_PRIMARY);

    let vm = cx.vm;
    if let Some(wait) = vm.live_wait {
        // No selector works while the prompt is open: a choice would restart the request.
        cx.view.live_open = None;
        let pos = pos2(l.tag.right() + theme::S3, l.tag.center().y - 8.0);
        text(ui, pos, wait.label(), &theme::BODY, theme::CAUTION_AMBER);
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
        list(ui, cx, which, l.selectors[index]);
    }
}

/// The choices above the selector. Rows have the default button height.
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
    let mut choice: Option<Option<usize>> = None;
    let mut list_rect = None;
    Area::new(ui.scope_id().with("live_list"))
        .order(Order::Foreground)
        // Above the selector: the band sits at the bottom of the left column, with no room below.
        .fixed_pos(Pos2::new(anchor.left(), anchor.top() - theme::S1))
        .pivot(Align2::LEFT_BOTTOM)
        .show(ui.ctx(), |ui| {
            let inner = Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::DIVIDER))
                .corner_radius(CornerRadius::same(theme::RADIUS_MD as u8))
                .inner_margin(theme::S2 as i8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(theme::S2);
                    if which == LiveSelector::Video && selector.options.is_empty() {
                        Button::new(labels::NO_CAMERA_FOUND)
                            .width(anchor.width())
                            .enabled(false)
                            .show(ui);
                    }
                    for (i, name) in selector.options.iter().enumerate() {
                        let selected = current(selector) == Some(i);
                        if Button::new(name)
                            .width(anchor.width())
                            .selected(selected)
                            .show(ui)
                            .pressed
                        {
                            choice = Some(Some(i));
                        }
                    }
                    if which == LiveSelector::Audio {
                        let none = current(selector).is_none();
                        if Button::new(labels::NO_AUDIO)
                            .width(anchor.width())
                            .selected(none)
                            .show(ui)
                            .pressed
                        {
                            choice = Some(None);
                        }
                    }
                });
            list_rect = Some(inner.response.rect);
        });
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
    if let (Some(area), Some(pos)) = (list_rect, ui.input(|i| i.pointer.interact_pos()))
        && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
        && !area.contains(pos)
        && !anchor.contains(pos)
    {
        cx.view.live_open = None;
    }
}

//! Input on the picture: click to pause, wheel and pinch to zoom, drag to pan, and the minimap (SPEC 7.1).

use crate::action::Action;
use crate::labels;
use crate::model::{AlphaView, Session};
use crate::panels::alpha_view;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::{border, font};
use egui::{
    Area, CursorIcon, Key, Modifiers, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2,
};

/// Zoom limits and steps. Zoom 1 is fit.
pub const ZOOM_MAX: f32 = 16.0;
/// One wheel notch.
pub const WHEEL_STEP: f32 = 1.1;
/// Points of wheel travel in one notch. egui turns one line of a mouse wheel into this many.
pub const WHEEL_NOTCH_POINTS: f32 = 40.0;
/// A press that moves less than this many points is a click.
pub const DRAG_THRESHOLD: f32 = 8.0;

/// Which part of the picture shows. `center` is in video units, 0 to 1 on each axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub zoom: f32,
    pub center: Vec2,
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            center: Vec2::splat(0.5),
        }
    }
}

impl Framing {
    pub fn is_fit(&self) -> bool {
        self.zoom <= 1.0
    }

    /// Zoom inside the limits, and a center that keeps the view inside the video.
    fn clamped(zoom: f32, center: Vec2) -> Self {
        // Float error from many wheel notches must not leave a 1.0000001x zoom.
        let zoom = if zoom < 1.0 + 1e-3 {
            1.0
        } else {
            zoom.min(ZOOM_MAX)
        };
        let half = 0.5 / zoom;
        Self {
            zoom,
            center: vec2(
                center.x.clamp(half, 1.0 - half),
                center.y.clamp(half, 1.0 - half),
            ),
        }
    }

    /// The part of the video that shows, in video units.
    pub fn visible(&self) -> Rect {
        Rect::from_center_size(self.center.to_pos2(), Vec2::splat(1.0 / self.zoom))
    }

    /// The video point under `anchor`, which is 0 to 1 across the picture.
    pub fn point_at(&self, anchor: Vec2) -> Vec2 {
        self.center + (anchor - Vec2::splat(0.5)) / self.zoom
    }

    /// Zooms by `factor` and keeps the video point under `anchor` where it is.
    pub fn zoom_at(self, anchor: Vec2, factor: f32) -> Self {
        let point = self.point_at(anchor);
        let zoom = Self::clamped(self.zoom * factor, self.center).zoom;
        Self::clamped(zoom, point - (anchor - Vec2::splat(0.5)) / zoom)
    }

    /// Moves the picture with the pointer: `delta` points over a picture `size` points across.
    pub fn pan_by(self, delta: Vec2, size: Vec2) -> Self {
        let step = vec2(delta.x / size.x.max(1.0), delta.y / size.y.max(1.0)) / self.zoom;
        Self::clamped(self.zoom, self.center - step)
    }

    /// Puts the view center at `center`, as far as the video allows.
    pub fn centered_on(self, center: Vec2) -> Self {
        Self::clamped(self.zoom, center)
    }
}

/// A press on the picture. It is a click until it moves `DRAG_THRESHOLD` points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub origin: Pos2,
    pub last: Pos2,
    pub dragging: bool,
}

fn minimap_size(alarms: Rect, aspect: f32) -> Vec2 {
    let aspect = if aspect > 0.0 { aspect } else { 16.0 / 9.0 };
    let width =
        theme::MINIMAP_WIDTH.min((alarms.width() - 2.0 * theme::ALARM_SIDEBAR_PAD).max(1.0));
    // A tall picture is limited by height, so the map never outgrows its slot.
    if aspect >= 1.0 {
        vec2(width, width / aspect)
    } else {
        vec2(width * aspect, width)
    }
}

/// The slot under the alarm list, only when the column keeps a list's height of room above it.
fn column_slot(alarms: Rect, aspect: f32) -> Option<Rect> {
    let pad = theme::ALARM_SIDEBAR_PAD;
    let size = minimap_size(alarms, aspect);
    (alarms.height() >= size.y + 2.0 * pad + theme::MINIMAP_WIDTH).then(|| {
        Rect::from_min_size(
            pos2(alarms.left() + pad, alarms.bottom() - pad - size.y),
            size,
        )
    })
}

/// The minimap. It is under the alarm list in the left column, off the picture. With no column
/// (fullscreen) or no room in it, it takes the lower right corner of the picture area instead.
pub fn minimap_rect(alarms: Rect, picture: Rect, aspect: f32, column: bool) -> Rect {
    let slot = if column {
        column_slot(alarms, aspect)
    } else {
        None
    };
    slot.unwrap_or_else(|| {
        let size = minimap_size(alarms, aspect);
        Rect::from_min_size(
            picture.right_bottom() - size - Vec2::splat(theme::SPACE_5),
            size,
        )
    })
}

/// Height at the bottom of the alarm list that the minimap covers.
pub fn minimap_reserved(cx: &Cx, alarms: Rect) -> f32 {
    if cx.vm.fullscreen || cx.vm.session == Session::Empty {
        return 0.0;
    }
    column_slot(alarms, cx.vm.picture.aspect).map_or(0.0, |map| alarms.bottom() - map.top())
}

/// The visible part as a rect inside `minimap`.
pub fn minimap_view(framing: &Framing, minimap: Rect) -> Rect {
    let v = framing.visible();
    Rect::from_min_max(
        minimap.min + v.min.to_vec2() * minimap.size(),
        minimap.min + v.max.to_vec2() * minimap.size(),
    )
}

fn anchor_in(video: Rect, p: Pos2) -> Vec2 {
    vec2(
        (p.x - video.left()) / video.width().max(1.0),
        (p.y - video.top()) / video.height().max(1.0),
    )
}

/// Reads the wheel, the drag, the click and the key. The minimap is its own foreground area, so
/// it takes a press before the picture does, as the alpha control does.
pub fn show(ui: &mut Ui, cx: &mut Cx, picture: Rect) {
    let key = (cx.vm.session, cx.vm.top_bar.path.clone());
    if cx.view.framing_for.as_ref() != Some(&key) {
        cx.view.framing = Framing::default();
        cx.view.picture_press = None;
        cx.view.framing_for = Some(key);
    }
    let p = &cx.vm.picture;
    // The sheet and the drop overlay cover the picture.
    let covered = cx.vm.settings_open || cx.vm.drop.is_some();
    if cx.vm.session == Session::Empty || p.error.is_some() || covered {
        cx.view.picture_press = None;
        return;
    }
    // SPLIT puts the picture twice. Each half is a video rect that zooms by itself.
    let videos = alpha_view::video_rects(
        picture,
        p.aspect,
        if p.alpha {
            p.alpha_view
        } else {
            AlphaView::Fill
        },
    );
    let video_at = |pos: Pos2| {
        videos
            .iter()
            .copied()
            .find(|v| v.contains(pos))
            .unwrap_or(videos[0])
    };
    let pause_works = cx.vm.session == Session::File;
    if p.alpha {
        badge(ui, picture);
    }

    let response = ui.interact(
        picture,
        ui.scope_id().with("picture"),
        Sense::click_and_drag(),
    );
    let pointer = ui.input(|i| i.pointer.latest_pos());

    if let Some(pos) = pointer.filter(|pos| videos.iter().any(|v| v.contains(*pos))) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 && response.hovered() {
            let factor = WHEEL_STEP.powf(scroll / WHEEL_NOTCH_POINTS);
            let anchor = anchor_in(video_at(pos), pos);
            cx.view.framing = cx.view.framing.zoom_at(anchor, factor);
        }
        // A trackpad pinch is a zoom event, not a scroll, so it cannot also move the wheel zoom.
        let pinch = ui.input(|i| i.zoom_delta());
        if pinch != 1.0 && response.hovered() {
            let anchor = anchor_in(video_at(pos), pos);
            cx.view.framing = cx.view.framing.zoom_at(anchor, pinch);
        }
        if !cx.view.framing.is_fit() && response.hovered() {
            ui.ctx().set_cursor_icon(if response.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
    }

    // 0 resets the zoom while it is zoomed, and is taken before the meters read it as channel 10.
    if !cx.view.framing.is_fit()
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Num0))
    {
        cx.view.framing = Framing::default();
    }
    if response.double_clicked() {
        cx.view.framing = Framing::default();
    }

    let mut click = false;
    if response.is_pointer_button_down_on() {
        let origin = ui.input(|i| i.pointer.press_origin());
        if let (Some(now), Some(origin)) = (pointer, origin) {
            let press = cx.view.picture_press.get_or_insert(Press {
                origin,
                last: origin,
                dragging: false,
            });
            if !press.dragging && (now - press.origin).length() >= DRAG_THRESHOLD {
                press.dragging = true;
            }
            if press.dragging {
                let video = video_at(press.origin);
                cx.view.framing = cx.view.framing.pan_by(now - press.last, video.size());
                press.last = now;
            }
        }
    } else if let Some(press) = cx.view.picture_press.take() {
        click = !press.dragging && videos.iter().any(|v| v.contains(press.origin));
    } else if response.clicked() {
        // A press and its release inside one frame.
        click = response
            .interact_pointer_pos()
            .is_some_and(|pos| videos.iter().any(|v| v.contains(pos)));
    }
    if click && pause_works {
        cx.actions.push(Action::Pause);
    }

    // The alarm column is the strip left of the picture, as `Regions` lays it out.
    let alarms = Rect::from_min_max(
        pos2(picture.left() - theme::ALARM_SIDEBAR_WIDTH, picture.top()),
        picture.left_bottom(),
    );
    let column = !cx.vm.fullscreen && picture.left() >= theme::ALARM_SIDEBAR_WIDTH - 0.5;
    // At fit the map shows only in its column slot: over the picture it would hide pixels.
    let in_slot = column && column_slot(alarms, p.aspect).is_some();
    if !cx.view.framing.is_fit() || in_slot {
        let map = minimap_rect(alarms, picture, p.aspect, column);
        minimap(ui, cx, map);
    }
}

/// The zoom factor as the minimap shows it, such as `4.0×`.
pub fn zoom_text(zoom: f32) -> String {
    format!("{zoom:.1}{}", labels::TIMES)
}

fn minimap(ui: &mut Ui, cx: &mut Cx, map: Rect) {
    let framing = cx.view.framing;
    let response = Area::new(ui.scope_id().with("minimap"))
        .order(Order::Foreground)
        .fixed_pos(map.min)
        .show(ui.ctx(), |ui| {
            // Painted at `map` itself: the area snaps its own origin to whole pixels.
            let response = ui.interact(map, ui.scope_id().with("map"), Sense::click_and_drag());
            ui.painter()
                .rect_filled(map, 0.0, theme::now().surface_overlay);
            border(ui.painter(), map, 0.0, theme::now().edge);
            let view = minimap_view(&framing, map);
            ui.painter().rect_stroke(
                view,
                0.0,
                Stroke::new(theme::STROKE_THICK, theme::now().text),
                egui::StrokeKind::Inside,
            );
            // A zoomed picture is not 1:1 with the file, so the factor is a caution.
            let ink = if framing.is_fit() {
                theme::now().text_muted
            } else {
                theme::now().status_warn
            };
            let galley =
                ui.painter()
                    .layout_no_wrap(zoom_text(framing.zoom), font(&theme::DATA), ink);
            // Rides on the reticle's top left corner, inside the map, over the reticle's stroke.
            let pad = Vec2::splat(theme::SPACE_1);
            let size = galley.size() + 2.0 * pad;
            let min = (view.left_top() + Vec2::splat(theme::STROKE_THICK))
                .min(map.right_bottom() - size)
                .max(map.left_top());
            let chip = Rect::from_min_size(min, size);
            ui.painter()
                .rect_filled(chip, 0.0, theme::now().surface_overlay);
            ui.painter().galley(chip.min + pad, galley, ink);
            response
        })
        .inner;
    if response.double_clicked() {
        cx.view.framing = Framing::default();
        return;
    }
    if response.hovered() {
        // Zoom about the video point under the pointer, as a point of the picture.
        let (scroll, pinch, pos) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.zoom_delta(),
                i.pointer.latest_pos(),
            )
        });
        let factor = WHEEL_STEP.powf(scroll / WHEEL_NOTCH_POINTS) * pinch;
        if let (true, Some(pos)) = (factor != 1.0, pos) {
            let point = anchor_in(map, pos).clamp(Vec2::ZERO, Vec2::splat(1.0));
            let anchor = Vec2::splat(0.5) + (point - framing.center) * framing.zoom;
            cx.view.framing = framing.zoom_at(anchor, factor);
            return;
        }
    }
    if let Some(pos) = response.interact_pointer_pos() {
        cx.view.framing =
            framing.centered_on(anchor_in(map, pos).clamp(Vec2::ZERO, Vec2::splat(1.0)));
    }
}

/// The ALPHA badge, inset from the top left corner of the picture area. The word is the BUTTON
/// token (16 px), larger than the 11 px tag of the fact strip.
pub fn badge_rect(picture: Rect) -> Rect {
    Rect::from_min_size(
        picture.left_top() + Vec2::splat(theme::SPACE_5),
        vec2(theme::ALPHA_BADGE_WIDTH, theme::ALPHA_BADGE_HEIGHT),
    )
}

/// The one badge on the picture. It has its own foreground area because the picture is painted in
/// a layer over the shell, and it takes no input.
fn badge(ui: &mut Ui, picture: Rect) {
    let rect = badge_rect(picture);
    Area::new(ui.scope_id().with("alpha_badge"))
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            // Painted at `rect` itself: the area snaps its own origin to whole pixels.
            let painter = ui.painter();
            painter.rect_filled(rect, theme::RADIUS_CONTROL, theme::now().surface_overlay);
            border(
                painter,
                rect,
                theme::RADIUS_CONTROL as u8,
                theme::now().edge,
            );
            let galley = painter.layout_no_wrap(
                labels::ALPHA.to_owned(),
                font(&theme::BUTTON),
                theme::now().text,
            );
            painter.galley(
                rect.center() - galley.size() / 2.0,
                galley,
                theme::now().text,
            );
        });
}

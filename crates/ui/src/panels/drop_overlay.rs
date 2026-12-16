//! The drop overlay of SPEC 7.10, and the action that a drop returns.

use crate::action::Action;
use crate::labels;
use crate::model::{FaultKind, Session};
use crate::shell::Cx;
use crate::theme::{self, Face, TextToken};
use crate::widgets::font;
use egui::{CornerRadius, LayerId, Order, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, vec2};
use std::path::PathBuf;

const TITLE: TextToken = TextToken {
    face: Face::Next,
    size: 28.0,
    weight: 600,
    letter_spacing: 0.0,
    line_height: None,
};
const LINE: TextToken = TextToken {
    face: Face::Next,
    size: 16.0,
    weight: 400,
    letter_spacing: 0.0,
    line_height: None,
};
const DASH: f32 = 10.0;
const DASH_GAP: f32 = 6.0;

/// One zone when the window is Empty, two equal zones when it has a session.
pub fn zones(window: Rect, two: bool) -> Vec<Rect> {
    let inner = window.shrink(theme::SPACE_8);
    if !two {
        return vec![inner];
    }
    let width = (inner.width() - theme::SPACE_5) / 2.0;
    let size = vec2(width, inner.height());
    vec![
        Rect::from_min_size(inner.min, size),
        Rect::from_min_size(
            Pos2::new(inner.left() + width + theme::SPACE_5, inner.top()),
            size,
        ),
    ]
}

/// The action for a drop of `paths` with the pointer at `pointer`. `None` when nothing can open.
pub fn drop_actions(
    paths: &[PathBuf],
    session: Session,
    window: Rect,
    pointer: Option<Pos2>,
) -> Vec<Action> {
    let Some(first) = paths.first() else {
        return Vec::new();
    };
    let here = match session {
        Session::Empty => true,
        // With no known pointer the safe choice is the zone that keeps the current file.
        _ => pointer.is_some_and(|p| zones(window, true)[0].contains(p)),
    };
    let mut actions = vec![if here {
        Action::OpenFile(first.clone())
    } else {
        Action::OpenInNewWindow(first.clone())
    }];
    if paths.len() > 1 {
        actions.push(Action::Fault(FaultKind::OneFileOnly));
    }
    actions
}

fn dashed_border(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let points = vec![
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    painter.extend(Shape::dashed_line(&points, stroke, DASH, DASH_GAP));
}

fn draw_zone(painter: &egui::Painter, rect: Rect, title: &str, line: Option<&str>, hovered: bool) {
    let radius = CornerRadius::same(theme::RADIUS_PANEL as u8);
    let title_color = if hovered {
        theme::now().accent
    } else {
        theme::now().text
    };
    if hovered {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(theme::DROP_BORDER_WIDTH, theme::now().accent),
            StrokeKind::Inside,
        );
    } else {
        dashed_border(
            painter,
            rect,
            Stroke::new(theme::STROKE_THICK, theme::now().text_disabled),
        );
    }
    let t = painter.layout_no_wrap(title.to_owned(), font(&TITLE), title_color);
    let l =
        line.map(|l| painter.layout_no_wrap(l.to_owned(), font(&LINE), theme::now().text_muted));
    let total = t.size().y + l.as_ref().map_or(0.0, |l| theme::SPACE_4 + l.size().y);
    let top = rect.center().y - total / 2.0;
    painter.galley(
        Pos2::new(rect.center().x - t.size().x / 2.0, top),
        t.clone(),
        title_color,
    );
    if let Some(l) = l {
        painter.galley(
            Pos2::new(
                rect.center().x - l.size().x / 2.0,
                top + t.size().y + theme::SPACE_4,
            ),
            l,
            theme::now().text_muted,
        );
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, window: Rect) {
    let session = cx.vm.session;

    // A drop can arrive in a frame where the hover has already ended, so the last pointer is kept.
    if let Some(pointer) = cx.vm.drop.and_then(|d| d.pointer) {
        cx.view.drop_pointer = Some(pointer);
    }
    let dropped: Vec<PathBuf> = ui.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect()
    });
    if !dropped.is_empty() {
        let pointer = cx.vm.drop.and_then(|d| d.pointer).or(cx.view.drop_pointer);
        cx.actions
            .extend(drop_actions(&dropped, session, window, pointer));
        cx.view.drop_pointer = None;
    }

    let Some(hover) = cx.vm.drop else {
        // A drop clears the hover in the same frame, so a frame with neither is a cancelled drag:
        // its pointer must not steer the next drop.
        cx.view.drop_pointer = None;
        return;
    };
    // Its own layer above everything, so no widget shows through.
    let layer = LayerId::new(Order::Foreground, ui.scope_id().with("drop_overlay"));
    let painter = ui.ctx().layer_painter(layer);
    // The opaque dim: DESIGN.md has no token for it, so it is the window color at full alpha.
    painter.rect_filled(window, 0.0, theme::now().surface_base);
    if session == Session::Empty {
        draw_zone(
            &painter,
            zones(window, false)[0],
            labels::PLAY_IN_THIS_WINDOW,
            None,
            true,
        );
        return;
    }
    let z = zones(window, true);
    let over = |r: Rect| hover.pointer.is_some_and(|p| r.contains(p));
    draw_zone(
        &painter,
        z[0],
        labels::PLAY_IN_THIS_WINDOW,
        Some(labels::ZONE_CLOSES_FILE),
        over(z[0]),
    );
    draw_zone(
        &painter,
        z[1],
        labels::OPEN_NEW_WINDOW,
        Some(labels::ZONE_KEEPS_FILE),
        over(z[1]),
    );
}

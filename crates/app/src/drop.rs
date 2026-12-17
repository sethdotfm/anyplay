//! A file drag over the window: the overlay needs the pointer, and winit gives none during a drag.

use crate::pointer;
use anyplay_ui::model::DropHover;
use eframe::egui::{Context, Pos2};
use std::time::Duration;

/// While files hover the zone under the pointer changes with no other event, so frames keep coming.
pub const HOVER_FRAME: Duration = Duration::from_millis(16);

/// The hover state for this frame. `pointer` gives the pointer in window points, or `None` when
/// the OS cannot say. Asks for another frame while files hover, and for none after.
pub fn hover(ctx: &Context, pointer: impl FnOnce() -> Option<Pos2>) -> Option<DropHover> {
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    if !hovering {
        return None;
    }
    ctx.request_repaint_after(HOVER_FRAME);
    Some(DropHover { pointer: pointer() })
}

/// The pointer in window points from the OS, for `hover`.
pub fn native_pointer(ctx: &Context) -> Option<Pos2> {
    let cursor = pointer::cursor_native()?;
    let (inner, ppp) = ctx.input(|i| (i.viewport().inner_rect, i.pixels_per_point));
    Some(pointer::in_window(
        cursor,
        inner?,
        pointer::native_units_per_point(ppp),
    ))
}

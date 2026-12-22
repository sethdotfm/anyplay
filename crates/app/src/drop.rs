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

/// While files hover, a frame comes every `HOVER_FRAME`. A gap this long means the event loop
/// did not run: a modal loop (move, resize, a dialog) or a stall.
pub const STALL: Duration = Duration::from_millis(500);
/// A hover with no end or drop for this long is logged once, as a stuck hover state.
pub const HOVER_STUCK: Duration = Duration::from_secs(10);

/// What one frame says about a file drag, for `DropTrace`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DropFrame {
    /// Time since the window started.
    pub at: Duration,
    /// Files egui says hover now (`raw.hovered_files`).
    pub hovered: usize,
    /// Files dropped in this frame (`raw.dropped_files`).
    pub dropped: usize,
    pub focused: bool,
    /// An OPEN or LUT dialog waits for the operator.
    pub dialog: bool,
}

/// Lines for the trace log about file drags, so a log from Windows shows which side fails when
/// drops stop: winit's events, or the frames that should see them. Counts only, no file names.
#[derive(Debug, Default)]
pub struct DropTrace {
    last: Option<DropFrame>,
    hover_since: Option<Duration>,
    stuck_logged: bool,
    drops: u64,
    hovers: u64,
}

impl DropTrace {
    /// The lines for this frame, each starting with `anyplay-drop`.
    pub fn observe(&mut self, f: DropFrame) -> Vec<String> {
        let ms = f.at.as_millis();
        let mut out = Vec::new();
        let prev = self.last.unwrap_or(DropFrame {
            focused: !f.focused,
            ..DropFrame::default()
        });
        let idle = self
            .last
            .map_or(0, |p| f.at.saturating_sub(p.at).as_millis());
        if f.focused != prev.focused {
            out.push(format!("anyplay-drop at-ms={ms} focused={}", f.focused));
        }
        if f.dialog != prev.dialog {
            let state = if f.dialog { "open" } else { "closed" };
            out.push(format!("anyplay-drop at-ms={ms} dialog={state}"));
        }
        if prev.hovered > 0 && f.at.saturating_sub(prev.at) >= STALL {
            // The hover asks for a frame every 16 ms; nothing ran for this long.
            out.push(format!("anyplay-drop at-ms={ms} stall-ms={idle} hovering"));
        }
        if f.hovered > 0 && prev.hovered == 0 {
            self.hovers += 1;
            self.hover_since = Some(f.at);
            self.stuck_logged = false;
            out.push(format!(
                "anyplay-drop at-ms={ms} hover-start files={} idle-ms={idle} hover-count={}",
                f.hovered, self.hovers
            ));
        } else if f.hovered != prev.hovered && f.hovered > 0 {
            out.push(format!("anyplay-drop at-ms={ms} hover-files={}", f.hovered));
        }
        if f.dropped > 0 {
            self.drops += 1;
            out.push(format!(
                "anyplay-drop at-ms={ms} dropped files={} hovered={} drop-count={}",
                f.dropped, f.hovered, self.drops
            ));
        }
        if f.hovered == 0 && prev.hovered > 0 {
            let held = self
                .hover_since
                .map_or(0, |s| f.at.saturating_sub(s).as_millis());
            let how = if f.dropped > 0 { "drop" } else { "cancel" };
            out.push(format!(
                "anyplay-drop at-ms={ms} hover-end by={how} held-ms={held}"
            ));
            self.hover_since = None;
        }
        if let Some(s) = self.hover_since
            && !self.stuck_logged
            && f.at.saturating_sub(s) >= HOVER_STUCK
        {
            self.stuck_logged = true;
            out.push(format!(
                "anyplay-drop at-ms={ms} hover-stuck held-ms={}",
                f.at.saturating_sub(s).as_millis()
            ));
        }
        self.last = Some(f);
        out
    }
}

//! The pointer position during a file drag. winit reports none while files hover, so the
//! position comes from the OS (ADR 0003). Native units: points on macOS, pixels on Windows.

use eframe::egui::{Pos2, Rect};
#[cfg(any(target_os = "macos", windows))]
use eframe::egui::{pos2, vec2};

/// Pointer in screen coordinates with the origin at the top left of the primary display.
pub fn cursor_native() -> Option<Pos2> {
    imp::cursor()
}

/// Every active display, in the same units and origin as `cursor_native`.
pub fn screens_native() -> Vec<Rect> {
    imp::screens()
}

/// Native units in one egui point: pixels per point on Windows, 1 on macOS, which reports points.
pub fn native_units_per_point(pixels_per_point: f32) -> f32 {
    if cfg!(windows) {
        pixels_per_point.max(0.1)
    } else {
        1.0
    }
}

/// The pointer in points from the top left of the window's inner area. `inner` is the window's
/// inner rectangle in screen points, as egui reports it: native units / `units_per_point`, so a
/// negative origin or a display with another scale than the primary maps the same way.
pub fn in_window(cursor: Pos2, inner: Rect, units_per_point: f32) -> Pos2 {
    cursor / units_per_point - inner.min.to_vec2()
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreate(source: *const c_void) -> *mut c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
        fn CGGetActiveDisplayList(max: u32, list: *mut u32, count: *mut u32) -> i32;
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(display: u32) -> CGRect;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const c_void);
    }

    pub fn cursor() -> Option<Pos2> {
        // SAFETY: a null source asks for an event at the current state. The event is released here.
        unsafe {
            let event = CGEventCreate(std::ptr::null());
            if event.is_null() {
                return None;
            }
            let p = CGEventGetLocation(event);
            CFRelease(event);
            Some(pos2(p.x as f32, p.y as f32))
        }
    }

    pub fn screens() -> Vec<Rect> {
        let mut ids = [0u32; 16];
        let mut count = 0u32;
        // SAFETY: the list has room for the 16 entries that are asked for.
        let status = unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
        if status != 0 {
            return Vec::new();
        }
        if count == 0 {
            // No active list, as in a session without a window server: the main display still exists.
            // SAFETY: no arguments.
            ids[0] = unsafe { CGMainDisplayID() };
            count = 1;
        }
        ids[..count as usize]
            .iter()
            .map(|&id| {
                // SAFETY: an id that the call above returned.
                let b = unsafe { CGDisplayBounds(id) };
                Rect::from_min_size(
                    pos2(b.origin.x as f32, b.origin.y as f32),
                    vec2(b.size.width as f32, b.size.height as f32),
                )
            })
            .collect()
    }
}

#[cfg(windows)]
mod imp {
    use super::*;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(point: *mut Point) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
    }

    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;

    pub fn cursor() -> Option<Pos2> {
        let mut p = Point { x: 0, y: 0 };
        // SAFETY: p is a valid out pointer.
        let ok = unsafe { GetCursorPos(&mut p) };
        (ok != 0).then(|| pos2(p.x as f32, p.y as f32))
    }

    /// The virtual screen: the box around all displays.
    pub fn screens() -> Vec<Rect> {
        // SAFETY: plain queries with constant indexes.
        let (x, y, w, h) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        if w <= 0 || h <= 0 {
            return Vec::new();
        }
        vec![Rect::from_min_size(
            pos2(x as f32, y as f32),
            vec2(w as f32, h as f32),
        )]
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::*;

    pub fn cursor() -> Option<Pos2> {
        None
    }

    pub fn screens() -> Vec<Rect> {
        Vec::new()
    }
}

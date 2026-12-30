//! The operating system's color picker, for the caption HEX color. macOS has the shared color
//! panel, which the app follows live. Windows has the modal ChooseColor dialog, on a thread of its
//! own so the window keeps drawing. Linux has none.

use eframe::egui;
use std::sync::Mutex;

pub const AVAILABLE: bool = cfg!(any(target_os = "macos", windows));

/// The newest color from the picker that no frame has taken.
static PICKED: Mutex<Option<[u8; 3]>> = Mutex::new(None);

fn push(ctx: &egui::Context, rgb: [u8; 3]) {
    *PICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(rgb);
    // A paused window draws no frame by itself.
    ctx.request_repaint();
}

/// The color that the operator picked since the last call.
pub fn take() -> Option<[u8; 3]> {
    PICKED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Opens the picker at `current`. Call on the main thread.
pub fn open(ctx: &egui::Context, current: [u8; 3]) {
    #[cfg(target_os = "macos")]
    mac::open(ctx, current);
    #[cfg(windows)]
    win::open(ctx, current);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = (ctx, current, push);
}

/// On Windows the dialog's thread ends with the process.
pub fn close() {
    #[cfg(target_os = "macos")]
    mac::close();
}

/// A Windows COLORREF is `0x00BBGGRR`.
#[cfg(any(windows, test))]
fn colorref([r, g, b]: [u8; 3]) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}

#[cfg(any(windows, test))]
fn from_colorref(c: u32) -> [u8; 3] {
    let [r, g, b, _] = c.to_le_bytes();
    [r, g, b]
}

#[cfg(windows)]
mod win {
    use super::{colorref, from_colorref};
    use eframe::egui;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
    };

    static OPEN: AtomicBool = AtomicBool::new(false);

    pub fn open(ctx: &egui::Context, current: [u8; 3]) {
        if OPEN.swap(true, Ordering::SeqCst) {
            return;
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // The sixteen custom colors of the dialog, which it asks for.
            let mut custom = [0x00ff_ffff_u32; 16];
            let mut choose = CHOOSECOLORW {
                lStructSize: size_of::<CHOOSECOLORW>() as u32,
                rgbResult: colorref(current),
                lpCustColors: custom.as_mut_ptr(),
                Flags: CC_RGBINIT | CC_FULLOPEN,
                // No owner window: an owner is disabled while the dialog is open.
                ..Default::default()
            };
            // SAFETY: the struct and the array it points to live for the whole call.
            if unsafe { ChooseColorW(&mut choose) } != 0 {
                super::push(&ctx, from_colorref(choose.rgbResult));
            }
            OPEN.store(false, Ordering::SeqCst);
        });
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use eframe::egui;
    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{AllocAnyThread, define_class, msg_send, sel};
    use objc2_app_kit::{NSColor, NSColorPanel, NSColorSpace};
    use objc2_foundation::MainThreadMarker;
    use std::cell::RefCell;
    use std::sync::{Mutex, OnceLock};

    static WAKE: OnceLock<egui::Context> = OnceLock::new();
    /// The color that the panel showed last. The panel also reports a color that did not change,
    /// and that must not select HEX.
    static LAST: Mutex<[u8; 3]> = Mutex::new([0; 3]);

    thread_local! {
        // The panel does not retain its target.
        static HANDLER: RefCell<Option<Retained<Handler>>> = const { RefCell::new(None) };
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "AnyPlayColorPicker"]
        struct Handler;

        impl Handler {
            #[unsafe(method(colorChanged:))]
            fn color_changed(&self, panel: &NSColorPanel) {
                let Some(rgb) = srgb(&panel.color()) else {
                    return;
                };
                let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
                if *last != rgb
                    && let Some(ctx) = WAKE.get()
                {
                    *last = rgb;
                    super::push(ctx, rgb);
                }
            }
        }
    );

    /// `None` for a color with no RGB form, such as a pattern.
    fn srgb(color: &NSColor) -> Option<[u8; 3]> {
        let c = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        // A wide gamut color goes past 0 to 1.
        Some(
            [c.redComponent(), c.greenComponent(), c.blueComponent()]
                .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8),
        )
    }

    pub fn open(ctx: &egui::Context, current: [u8; 3]) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let _ = WAKE.set(ctx.clone());
        let handler = HANDLER.with_borrow_mut(|h| {
            h.get_or_insert_with(|| unsafe { msg_send![Handler::alloc(), init] })
                .clone()
        });
        let panel = NSColorPanel::sharedColorPanel(mtm);
        // SAFETY: no target, so setting the start color reports nothing.
        unsafe { panel.setTarget(None) };
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = current;
        panel.setShowsAlpha(false);
        let [r, g, b] = current.map(|v| f64::from(v) / 255.0);
        panel.setColor(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0));
        // SAFETY: the handler answers the selector with the panel as its one argument, and
        // `HANDLER` keeps it alive until `close` detaches it.
        unsafe {
            panel.setTarget(Some(&handler));
            panel.setAction(Some(sel!(colorChanged:)));
        }
        panel.makeKeyAndOrderFront(None);
    }

    pub fn close() {
        let (Some(mtm), Some(_handler)) = (
            MainThreadMarker::new(),
            HANDLER.with_borrow_mut(Option::take),
        ) else {
            return;
        };
        let panel = NSColorPanel::sharedColorPanel(mtm);
        // SAFETY: nothing to type check with no target.
        unsafe { panel.setTarget(None) };
        panel.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The picker itself is a window, so no test opens it.
    #[test]
    fn a_colorref_has_red_in_the_low_byte() {
        assert_eq!(colorref([0x11, 0x22, 0x33]), 0x0033_2211);
        assert_eq!(from_colorref(0x0033_2211), [0x11, 0x22, 0x33]);
    }

    #[test]
    fn take_gives_the_newest_color_once() {
        let ctx = egui::Context::default();
        push(&ctx, [1, 2, 3]);
        push(&ctx, [4, 5, 6]);
        assert_eq!(take(), Some([4, 5, 6]));
        assert_eq!(take(), None);
    }
}

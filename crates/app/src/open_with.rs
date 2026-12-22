//! Open With from Finder and Explorer (ADR 0014). The packaging lists `extensions()` as an
//! Alternate handler on macOS and under `OpenWithProgids` in the MSI, so AnyPlay is offered and
//! never becomes the default app.
//!
//! Explorer starts `AnyPlay.exe "<path>"`, which the command line already opens. Finder sends an
//! Apple Event instead, to a cold start and to a running window alike, and winit 0.30 drops it,
//! so on macOS this module takes the event from AppKit.

use crate::session::State;
use anyplay_ui::action::Action;
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// Extensions that the open dialog takes but Open With leaves out. `ps` is PostScript to the OS,
/// and an MPEG-PS file with that name is rare.
pub const NOT_OFFERED: &[&str] = &["ps"];

/// Every extension the packaging registers: the "All supported files" filter of the open dialog
/// without `NOT_OFFERED`. `packaging/open-with.txt` must list exactly these (a test checks it).
pub fn extensions() -> Vec<&'static str> {
    crate::open_dialog::filters()
        .into_iter()
        .next()
        .map(|all| all.extensions)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !NOT_OFFERED.contains(e))
        .collect()
}

/// What files from the OS do in a window. An Empty window opens the first in place; anything
/// else goes to a new window, so a file never replaces what the operator has open.
pub fn route(state: &State, paths: Vec<PathBuf>) -> Vec<Action> {
    let mut in_place = matches!(state, State::Empty);
    paths
        .into_iter()
        .map(|p| {
            if std::mem::take(&mut in_place) {
                Action::OpenFile(p)
            } else {
                Action::OpenInNewWindow(p)
            }
        })
        .collect()
}

static PENDING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WAKE: OnceLock<egui::Context> = OnceLock::new();

/// Queues files from the OS. Safe before the window exists: the first frame takes them.
pub fn push(paths: impl IntoIterator<Item = PathBuf>) {
    PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .extend(paths);
    // A paused window draws no frame by itself.
    if let Some(ctx) = WAKE.get() {
        ctx.request_repaint();
    }
}

/// The actions for files that arrived since the last frame. Call once a frame.
pub fn take(ctx: &egui::Context, state: &State) -> Vec<Action> {
    let _ = WAKE.set(ctx.clone());
    let paths = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    if paths.is_empty() {
        return Vec::new();
    }
    route(state, paths)
}

/// Takes the open-documents Apple Event from AppKit. Call before `eframe::run_native`.
#[cfg(target_os = "macos")]
pub fn install() {
    mac::install();
}

#[cfg(not(target_os = "macos"))]
pub fn install() {}

#[cfg(target_os = "macos")]
mod mac {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AllocAnyThread, define_class, msg_send, sel};
    use objc2_foundation::{
        NSAppleEventDescriptor, NSAppleEventManager, NSInteger, NSNotification,
        NSNotificationCenter, NSString,
    };
    use std::path::PathBuf;
    use std::ptr::NonNull;

    const fn four(c: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*c)
    }
    const CORE_EVENT_CLASS: u32 = four(b"aevt");
    const OPEN_DOCUMENTS: u32 = four(b"odoc");
    const DIRECT_OBJECT: u32 = four(b"----");

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "AnyPlayOpenWith"]
        struct Handler;

        impl Handler {
            #[unsafe(method(handleOpen:withReply:))]
            fn handle_open(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
                super::push(paths_of(event));
            }
        }
    );

    fn paths_of(event: &NSAppleEventDescriptor) -> Vec<PathBuf> {
        // SAFETY: `paramDescriptorForKeyword:` takes an AEKeyword (FourCharCode, a u32).
        let list: Option<Retained<NSAppleEventDescriptor>> =
            unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
        let Some(list) = list else {
            return Vec::new();
        };
        let count: NSInteger = list.numberOfItems();
        // Apple Event lists count from 1; a lone file is a list of one.
        (1..=count)
            .filter_map(|i| list.descriptorAtIndex(i))
            .filter_map(|d| d.fileURLValue())
            .filter_map(|url| url.path())
            .map(|p| PathBuf::from(p.to_string()))
            .collect()
    }

    /// AppKit installs its own odoc handler during launch and sends the cold-start event right
    /// after `applicationWillFinishLaunching`. Ours goes in at that point, so it replaces
    /// AppKit's and still gets the first event. winit owns the app delegate, so this uses the
    /// notification instead.
    pub fn install() {
        let block = RcBlock::new(|_: NonNull<NSNotification>| {
            let handler: Retained<Handler> = unsafe { msg_send![Handler::alloc(), init] };
            let manager = NSAppleEventManager::sharedAppleEventManager();
            // SAFETY: the handler answers the selector with the signature AppKit calls, and
            // AEEventClass and AEEventID are FourCharCodes (u32).
            unsafe {
                let _: () = msg_send![
                    &manager,
                    setEventHandler: &*handler as &AnyObject,
                    andSelector: sel!(handleOpen:withReply:),
                    forEventClass: CORE_EVENT_CLASS,
                    andEventID: OPEN_DOCUMENTS
                ];
            }
            // The manager does not retain its handler, and it serves the whole process.
            std::mem::forget(handler);
        });
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the block takes the notification by pointer and outlives the observer.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
        };
        // The launch happens once; the observer stays for the life of the process.
        std::mem::forget(observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn empty_window_opens_first_file_in_place() {
        let actions = route(&State::Empty, vec![p("/a.mov"), p("/b.mxf")]);
        assert_eq!(
            actions,
            vec![
                Action::OpenFile(p("/a.mov")),
                Action::OpenInNewWindow(p("/b.mxf"))
            ]
        );
    }

    #[test]
    fn window_with_a_file_sends_every_file_to_a_new_window() {
        let state = State::Ready {
            path: p("/open.mov"),
        };
        assert_eq!(
            route(&state, vec![p("/a.mov")]),
            vec![Action::OpenInNewWindow(p("/a.mov"))]
        );
    }

    #[test]
    fn queued_files_reach_the_first_frame_once() {
        let ctx = egui::Context::default();
        push([p("/queued.mov")]);
        let first = take(&ctx, &State::Empty);
        assert_eq!(first, vec![Action::OpenFile(p("/queued.mov"))]);
        assert!(take(&ctx, &State::Empty).is_empty());
    }

    #[test]
    fn offered_extensions_skip_postscript_and_keep_the_media() {
        let exts = extensions();
        assert!(!exts.contains(&"ps"));
        for e in [
            "mov", "mp4", "mxf", "mkv", "wav", "mpg", "ts", "dng", "heic",
        ] {
            assert!(exts.contains(&e), "{e}");
        }
    }
}

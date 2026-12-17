//! The OPEN FILE dialog, run without blocking the event loop.
//!
//! A blocking dialog spins a nested AppKit run loop inside winit's event handler. A file drag in
//! that loop runs a queued winit closure that re-enters the handler, and winit 0.30 aborts.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

use eframe::egui;

type Pick = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

struct Repaint(egui::Context);

impl Wake for Repaint {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

/// The filters of the dialog: the format table of `anyplay-probe`, then the photos of
/// `anyplay-photo` (camera RAW, HEIC, AVIF), which open without ffprobe.
pub fn filters() -> Vec<anyplay_probe::DialogFilter> {
    let mut filters = anyplay_probe::dialog_filters();
    let photos = anyplay_photo::extensions();
    if let Some(all) = filters.first_mut() {
        for ext in &photos {
            if !all.extensions.contains(ext) {
                all.extensions.push(ext);
            }
        }
    }
    filters.push(anyplay_probe::DialogFilter {
        name: "Photos",
        extensions: photos,
    });
    filters
}

#[derive(Default)]
pub struct OpenDialog {
    pick: Option<Pick>,
}

impl OpenDialog {
    pub fn open(&mut self) {
        self.open_with(|| async {
            let mut dialog = rfd::AsyncFileDialog::new();
            for f in filters() {
                dialog = dialog.add_filter(f.name, f.extensions.as_slice());
            }
            let file = dialog.pick_file().await?;
            Some(file.path().to_path_buf())
        });
    }

    /// `start` runs only when no pick is pending: macOS allows one sheet for each window.
    pub fn open_with<F, S>(&mut self, start: S)
    where
        S: FnOnce() -> F,
        F: Future<Output = Option<PathBuf>> + 'static,
    {
        if self.pick.is_none() {
            self.pick = Some(Box::pin(start()));
        }
    }

    pub fn is_pending(&self) -> bool {
        self.pick.is_some()
    }

    /// The chosen file, on one call only. A pending pick wakes `ctx` when it completes.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        let pick = self.pick.as_mut()?;
        let waker = Waker::from(Arc::new(Repaint(ctx.clone())));
        match pick.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(path) => {
                self.pick = None;
                path
            }
            Poll::Pending => None,
        }
    }
}

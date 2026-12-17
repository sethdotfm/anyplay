use anyplay_app::open_dialog::OpenDialog;
use eframe::egui::Context;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

/// A pick that the test completes by hand, standing in for the system dialog.
/// The result once set (`Some(None)` is a cancel), and the waker of the last poll.
type FakeState = (Option<Option<PathBuf>>, Option<Waker>);

#[derive(Clone, Default)]
struct FakePick(Arc<Mutex<FakeState>>);

impl FakePick {
    fn finish(&self, path: Option<&str>) {
        let mut s = self.0.lock().unwrap();
        s.0 = Some(path.map(PathBuf::from));
        if let Some(w) = s.1.take() {
            w.wake();
        }
    }
}

impl Future for FakePick {
    type Output = Option<PathBuf>;
    fn poll(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let mut s = self.0.lock().unwrap();
        match s.0.take() {
            Some(path) => Poll::Ready(path),
            None => {
                s.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

#[test]
fn open_dialog_returns_at_once() {
    let ctx = Context::default();
    let mut dialog = OpenDialog::default();
    let pick = FakePick::default();
    dialog.open_with(|| pick.clone());
    assert!(dialog.is_pending());
    assert_eq!(dialog.poll(&ctx), None);
    assert!(dialog.is_pending());
}

#[test]
fn open_dialog_gives_path_once() {
    let ctx = Context::default();
    let mut dialog = OpenDialog::default();
    let pick = FakePick::default();
    dialog.open_with(|| pick.clone());
    assert_eq!(dialog.poll(&ctx), None);
    pick.finish(Some("/media/a.mov"));
    assert_eq!(
        dialog.poll(&ctx).as_deref(),
        Some(Path::new("/media/a.mov"))
    );
    assert_eq!(dialog.poll(&ctx), None);
    assert!(!dialog.is_pending());
}

#[test]
fn open_dialog_cancel_gives_nothing() {
    let ctx = Context::default();
    let mut dialog = OpenDialog::default();
    let pick = FakePick::default();
    dialog.open_with(|| pick.clone());
    pick.finish(None);
    assert_eq!(dialog.poll(&ctx), None);
    assert!(!dialog.is_pending());

    let next = FakePick::default();
    dialog.open_with(|| next.clone());
    assert!(dialog.is_pending());
    next.finish(Some("/media/b.mxf"));
    assert_eq!(
        dialog.poll(&ctx).as_deref(),
        Some(Path::new("/media/b.mxf"))
    );
}

#[test]
fn open_dialog_ignores_second_open() {
    let ctx = Context::default();
    let mut dialog = OpenDialog::default();
    let first = FakePick::default();
    dialog.open_with(|| first.clone());
    let mut started = false;
    dialog.open_with(|| {
        started = true;
        FakePick::default()
    });
    assert!(!started);
    first.finish(Some("/media/a.mov"));
    assert_eq!(
        dialog.poll(&ctx).as_deref(),
        Some(Path::new("/media/a.mov"))
    );
}

#[test]
fn open_dialog_wakes_ui() {
    let ctx = Context::default();
    // A pass clears the repaint that a new context asks for on its own.
    for _ in 0..3 {
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
    }
    let mut dialog = OpenDialog::default();
    let pick = FakePick::default();
    dialog.open_with(|| pick.clone());
    assert_eq!(dialog.poll(&ctx), None);
    assert!(!ctx.has_requested_repaint());
    pick.finish(Some("/media/a.mov"));
    assert!(ctx.has_requested_repaint());
}

#[test]
fn app_uses_no_blocking_file_dialog() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                !text.contains("rfd::FileDialog"),
                "{} calls the blocking rfd::FileDialog",
                path.display()
            );
        }
    }
}

#[test]
fn open_dialog_filter_follows_format_table() {
    use anyplay_app::open_dialog::filters;
    use anyplay_probe::{FORMATS, Family};

    let filters = filters();
    assert_eq!(filters[0].name, "All supported files");
    for f in FORMATS.iter().filter(|f| !f.extensions.is_empty()) {
        let family = filters.iter().find(|x| x.name == f.family.name());
        for ext in f.extensions {
            assert!(filters[0].extensions.contains(ext), "{ext} not in all");
            assert!(family.is_some_and(|x| x.extensions.contains(ext)), "{ext}");
        }
    }
    // Nothing the table lacks, and no family filter without a row. Photos open without
    // ffprobe, so their list is `anyplay-photo`'s.
    let listed: Vec<&str> = FORMATS
        .iter()
        .flat_map(|f| f.extensions.iter().copied())
        .chain(anyplay_photo::extensions())
        .collect();
    for f in &filters {
        assert!(!f.extensions.is_empty(), "{} is empty", f.name);
        for ext in &f.extensions {
            assert!(listed.contains(ext), "{ext} is not in the table");
        }
    }
    for f in filters[1..].iter().filter(|f| f.name != "Photos") {
        assert!(Family::ALL.iter().any(|x| x.name() == f.name), "{}", f.name);
    }
    // A built codec such as WebM and TS opens from the dialog.
    for ext in ["webm", "ts", "ivf", "mpg"] {
        assert!(filters[0].extensions.contains(&ext), "{ext}");
    }
}

#[test]
fn open_dialog_lists_photo_extensions() {
    let filters = anyplay_app::open_dialog::filters();
    let all = &filters[0];
    let photos = filters
        .iter()
        .find(|f| f.name == "Photos")
        .expect("a Photos filter");
    for ext in [
        "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "dng", "pef", "srw", "heic", "heif",
        "avif",
    ] {
        assert!(photos.extensions.contains(&ext), "{ext} not in Photos");
        assert_eq!(
            all.extensions.iter().filter(|e| **e == ext).count(),
            1,
            "{ext} in all files"
        );
    }
    // The still image filter keeps its own formats.
    assert!(all.extensions.contains(&"png"));
}

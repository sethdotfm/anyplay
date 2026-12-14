//! Core lifecycle. Long tests need libmpv and generated media (`cargo xtask gen-media`).

mod common;

use anyplay_player::{Core, Error, Event, LIBMPV_LINKED, Options, TrackKind};
use common::*;
use std::time::{Duration, Instant};

fn load_and_wait(core: &Core, name: &str) -> Event {
    core.load(&media(name)).unwrap();
    core.wait_for(Duration::from_secs(10), |e| match e {
        Event::FileLoaded | Event::LoadFailed { .. } => Some(e.clone()),
        _ => None,
    })
    .expect("no load result within 10 s")
}

#[test]
fn core_unavailable_without_libmpv() {
    if LIBMPV_LINKED {
        return;
    }
    assert_eq!(
        Core::create(&Options::null()).err(),
        Some(Error::Unavailable)
    );
}

#[test]
#[ignore = "long"]
fn core_create_destroy() {
    let _g = serial();
    // The first core starts one-time system threads (audio, logging) that stay for good.
    Core::create(&Options::null()).unwrap().destroy().unwrap();
    let threads = settled(thread_count);
    let handles = settled(handle_count);
    for _ in 0..100 {
        let core = Core::create(&Options::null()).unwrap();
        core.destroy().unwrap();
    }
    assert_eq!(settled(thread_count), threads, "thread count");
    assert_eq!(settled(handle_count), handles, "handle count");
}

#[test]
#[ignore = "long"]
fn core_load_reports_tracks() {
    let _g = serial();
    let core = Core::create(&Options::null()).unwrap();
    assert_eq!(
        load_and_wait(&core, "mono16_one_silent.mxf"),
        Event::FileLoaded
    );
    let tracks = core.tracks();
    let count = |k| tracks.iter().filter(|t| t.kind == k).count();
    assert_eq!(count(TrackKind::Video), 1, "{tracks:?}");
    assert_eq!(count(TrackKind::Audio), 16, "{tracks:?}");
    assert!(
        tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio)
            .all(|t| t.channels == 1)
    );
    // Loaded, and stopped on its first frame.
    assert_eq!(core.property_bool("pause"), Some(true));
}

#[test]
#[ignore = "long"]
fn core_load_fail_event() {
    let _g = serial();
    let core = Core::create(&Options::null()).unwrap();
    let t = Instant::now();
    match load_and_wait(&core, "not_media.txt") {
        Event::LoadFailed { code, reason } => {
            assert!(code < 0);
            assert!(!reason.is_empty());
        }
        e => panic!("expected LoadFailed, got {e:?}"),
    }
    assert!(t.elapsed() < Duration::from_secs(5));
    assert!(!core.is_loaded());
    // The core still works after a failure.
    assert_eq!(load_and_wait(&core, "h264_709.mp4"), Event::FileLoaded);
}

#[test]
#[ignore = "long"]
fn core_cache_limits_readback() {
    let _g = serial();
    let core = Core::create(&Options::null()).unwrap();
    assert_eq!(
        core.property_i64("demuxer-max-bytes"),
        Some(64 * 1024 * 1024)
    );
    assert_eq!(
        core.property_i64("demuxer-max-back-bytes"),
        Some(16 * 1024 * 1024)
    );
    assert_eq!(
        core.property_string("icc-profile-auto").as_deref(),
        Some("no")
    );
    assert_eq!(core.property_string("osd-level").as_deref(), Some("0"));
}

#[test]
#[ignore = "long"]
fn core_destroy_releases_file() {
    let _g = serial();
    let dir = std::env::temp_dir().join(format!("anyplay-core-release-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("copy.mp4");
    std::fs::copy(media("h264_709.mp4"), &file).unwrap();

    let core = Core::create(&Options::null()).unwrap();
    core.load(&file).unwrap();
    core.wait_for(Duration::from_secs(10), |e| {
        matches!(e, Event::FileLoaded).then_some(())
    })
    .expect("loaded");
    core.destroy().unwrap();

    assert!(
        !has_open_descriptor(&file),
        "descriptor still open after destroy"
    );
    // Windows refuses to rename a file that is open.
    let moved = dir.join("moved.mp4");
    std::fs::rename(&file, &moved).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "long"]
fn core_destroy_under_500ms() {
    let _g = serial();
    let core = Core::create(&Options::null()).unwrap();
    assert_eq!(
        load_and_wait(&core, "multichannel_16.mov"),
        Event::FileLoaded
    );
    core.set_property("pause", "no").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(core.property_bool("pause"), Some(false));
    let took = core.destroy().unwrap();
    assert!(took < Duration::from_millis(500), "destroy took {took:?}");
}

#[test]
#[ignore = "long"]
fn core_waker_is_called_on_events() {
    let _g = serial();
    let core = Core::create(&Options::null()).unwrap();
    let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let n2 = n.clone();
    core.set_waker(Some(std::sync::Arc::new(move || {
        n2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    })));
    assert_eq!(load_and_wait(&core, "h264_709.mp4"), Event::FileLoaded);
    assert!(n.load(std::sync::atomic::Ordering::SeqCst) > 0);
    core.set_waker(None);
    core.destroy().unwrap();
}

//! Photos from the `photos` gen-media set, developed and drawn by the real mpv core into a
//! software target. A photo opens paused on its one frame, like a still.

mod common;

use anyplay_player::photo::PhotoLoad;
use anyplay_player::{Core, Event, Options, RenderContext, SwFormat, lut};
use common::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Open {
    // Release order: the photo, then the render context, then the core.
    photo: PhotoLoad,
    rc: RenderContext,
    core: Arc<Core>,
}

fn open(name: &str) -> Open {
    open_with(name, &Options::headless())
}

fn open_with(name: &str, options: &Options) -> Open {
    let core = Arc::new(Core::create(options).unwrap());
    let rc = RenderContext::new_sw(&core, Arc::new(|| {})).unwrap();
    let photo = PhotoLoad::start(&core, &media(name)).unwrap();
    core.wait_for(Duration::from_secs(20), |e| match e {
        Event::FileLoaded => Some(()),
        Event::LoadFailed { reason, .. } => panic!("{name}: load failed: {reason}"),
        _ => None,
    })
    .expect("file loaded");
    Open { photo, rc, core }
}

/// Renders until the target holds more than one pixel value. Returns the picture.
fn draws_a_frame(o: &mut Open, name: &str) -> Vec<u8> {
    let (w, h) = (320, 180);
    let mut buf = vec![0u8; w * h * 4];
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        while let Some(ev) = o.core.next_event(Duration::ZERO) {
            if let Event::LoadFailed { reason, .. } = ev {
                panic!("{name}: load failed: {reason}");
            }
        }
        if o.rc.update() {
            o.rc.render_sw(&mut buf, w, h, w * 4, SwFormat::Rgb0)
                .unwrap();
            let first = &buf[..4];
            if buf.chunks(4).any(|px| px != first) {
                return buf;
            }
        }
        assert!(Instant::now() < end, "{name}: no picture in 10 s");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn opens_and_draws(name: &str) -> (Open, Vec<u8>) {
    let mut o = open(name);
    assert_eq!(o.core.property_i64("width"), Some(320), "{name}");
    assert_eq!(o.core.property_i64("height"), Some(180), "{name}");
    let pic = draws_a_frame(&mut o, name);
    assert_eq!(
        o.core.property_string("pause").as_deref(),
        Some("yes"),
        "{name}"
    );
    assert_eq!(
        o.core.property_string("current-tracks/audio/id"),
        None,
        "{name}"
    );
    // One frame, and it stays: no end of file closes the picture.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        o.core.property_string("idle-active").as_deref(),
        Some("no"),
        "{name}"
    );
    assert!(o.photo.error().is_none(), "{name}");
    (o, pic)
}

#[test]
#[ignore = "long"]
fn heic_opens_and_draws_a_frame() {
    let _g = serial();
    let (o, _) = opens_and_draws("photo.heic");
    assert_eq!(
        o.core
            .property_string("current-tracks/video/codec")
            .as_deref(),
        Some("ppm")
    );
}

#[test]
#[ignore = "long"]
fn avif_opens_and_draws_a_frame() {
    let _g = serial();
    opens_and_draws("photo.avif");
}

#[test]
#[ignore = "long"]
fn dng_opens_as_a_still_and_draws_a_frame() {
    let _g = serial();
    let (o, pic) = opens_and_draws("photo.dng");
    // The grey ramp: neutral, and brighter to the right.
    let px = |x: usize| {
        let i = (90 * 320 + x) * 4;
        [pic[i] as i32, pic[i + 1] as i32, pic[i + 2] as i32]
    };
    let (l, r) = (px(60), px(260));
    for p in [l, r] {
        assert!(
            (p[0] - p[1]).abs() <= 6 && (p[2] - p[1]).abs() <= 6,
            "not grey: {p:?}"
        );
    }
    assert!(r[1] > l[1] + 40, "no ramp: {l:?} {r:?}");
    assert_eq!(
        o.core.property_string("video-params/primaries").as_deref(),
        Some("bt.709")
    );
    assert_eq!(
        o.core.property_string("video-params/gamma").as_deref(),
        Some("srgb")
    );
}

/// The color tags of the photo go before the LUT, which stays in the chain.
#[test]
#[ignore = "long"]
fn photo_keeps_the_lut() {
    let _g = serial();
    let path = identity_cube("photo");
    let mut options = Options::headless();
    options.extra = lut::options(Some(&path))
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    let mut o = open_with("photo.dng", &options);
    draws_a_frame(&mut o, "photo.dng");
    let vf = o.core.property_string("vf").unwrap_or_default();
    let (format, lut) = (vf.find("format"), vf.find("@lut:"));
    assert!(format.is_some() && lut.is_some() && format < lut, "{vf}");
    assert_eq!(
        o.core.property_string("video-params/gamma").as_deref(),
        Some("srgb")
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
#[ignore = "long"]
fn photo_close_frees_everything() {
    let _g = serial();
    // The first core starts one-time system threads that stay for good.
    drop(open("photo.dng"));
    let threads = settled(thread_count);
    let handles = settled(handle_count);
    for name in ["photo.dng", "photo.heic", "photo.avif"] {
        for _ in 0..10 {
            let mut o = open(name);
            draws_a_frame(&mut o, name);
        }
        // Closed before the develop ends: the read stops and the thread is joined.
        drop(
            PhotoLoad::start(
                &Arc::new(Core::create(&Options::headless()).unwrap()),
                &media(name),
            )
            .unwrap(),
        );
    }
    // Not more: an idle system worker that was up at the first count can end during the run.
    let (t1, t0) = (settled(thread_count), threads);
    assert!(
        matches!((t0, t1), (Some(a), Some(b)) if b <= a) || t1.is_none(),
        "thread count {t0:?} -> {t1:?}"
    );
    assert_eq!(settled(handle_count), handles, "handle count");
}

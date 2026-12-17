//! The photos set of gen-media, read by the linked LibRaw and libheif.

use anyplay_photo::{PhotoKind, PictureColor};
use std::path::PathBuf;

fn media(name: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(
        p.exists(),
        "{} is missing: run `cargo xtask gen-media --set photos`",
        p.display()
    );
    p
}

#[test]
#[ignore = "long"]
fn dng_develops_with_as_shot_white_balance() {
    let pic = anyplay_photo::develop(&media("photo.dng")).expect("develop");
    assert_eq!((pic.width, pic.height), (320, 180));
    assert_eq!(pic.rgb.len(), 320 * 180 * 3);
    assert_eq!(pic.color, PictureColor::SRGB);
    // The mosaic is a grey ramp with red at half and blue at 0.8 of green: only the as-shot
    // white balance gives grey back. Away from the edges, where the demosaic has neighbours.
    let mut last = 0;
    for x in [40, 120, 200, 280] {
        let [r, g, b] = pic.pixel(x, 90);
        let (r, g, b) = (r as f64, g as f64, b as f64);
        assert!(g > 1000.0, "x={x}: too dark {g}");
        for (name, c) in [("red", r), ("blue", b)] {
            let off = (c - g).abs() / g;
            assert!(
                off < 0.03,
                "x={x}: {name} {c} against green {g} ({:.1} %)",
                off * 100.0
            );
        }
        // The ramp grows left to right, and no automatic brightness flattens it.
        assert!(g as u32 > last, "x={x}: {g} not above {last}");
        last = g as u32;
    }
    // The sRGB curve: 1000/16383 of white is about 6 % linear, about 27 % after the curve.
    let g = pic.pixel(8, 90)[1] as f64 / 65535.0;
    assert!((0.2..0.4).contains(&g), "left edge {g}");
}

#[test]
#[ignore = "long"]
fn dng_facts_read_make_model_iso_and_bit_depth() {
    let f = anyplay_photo::header(&media("photo.dng")).expect("header");
    assert!(matches!(f.kind, PhotoKind::Raw(r) if r.name == "DNG"));
    assert_eq!(f.make.as_deref(), Some("AnyPlay"));
    assert_eq!(f.model.as_deref(), Some("Test DNG"));
    assert_eq!(f.lens.as_deref(), Some("Test Lens 35mm"));
    assert_eq!(f.iso, Some(200));
    assert_eq!(
        f.shutter_s.map(anyplay_photo::shutter_text).as_deref(),
        Some("1/125 s")
    );
    assert_eq!(
        f.aperture.map(anyplay_photo::aperture_text).as_deref(),
        Some("f/4")
    );
    assert_eq!(
        f.focal_mm.map(anyplay_photo::focal_text).as_deref(),
        Some("35 mm")
    );
    assert_eq!(f.capture_time.as_deref(), Some("2026-12-16 10:30:05"));
    assert_eq!(f.raw_size, Some((320, 180)));
    assert_eq!(f.bit_depth, Some(14));
    assert_eq!(f.size, (320, 180));
}

#[test]
#[ignore = "long"]
fn heic_and_avif_facts_read_the_header() {
    let f = anyplay_photo::header(&media("photo.heic")).expect("heic header");
    assert_eq!(f.kind, PhotoKind::Heif);
    assert_eq!(f.make.as_deref(), Some("AnyPlay"));
    assert_eq!(f.model.as_deref(), Some("Test HEIC"));
    assert_eq!(f.iso, Some(200));
    assert_eq!(f.capture_time.as_deref(), Some("2026-12-16 10:30:05"));
    assert_eq!((f.size, f.bit_depth), ((320, 180), Some(8)));
    let a = anyplay_photo::header(&media("photo.avif")).expect("avif header");
    assert_eq!(a.kind, PhotoKind::Avif);
    assert_eq!((a.size, a.make), ((320, 180), None));
    for name in ["photo.heic", "photo.avif"] {
        let p = anyplay_photo::develop(&media(name)).expect(name);
        assert_eq!((p.width, p.height), (320, 180), "{name}");
        let first = p.pixel(0, 0);
        assert!(
            (0..320).any(|x| p.pixel(x, 90) != first),
            "{name}: one color"
        );
    }
}

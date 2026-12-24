use anyplay_probe::{
    CropRect, FieldOrder, Rational, aspect_conflict, bars, display_aspect, field_order_conflict,
    geometry, parse_bbox, parse_cropdetect, parse_ffprobe,
};

fn video(name: &str) -> anyplay_probe::VideoInfo {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let info = parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap();
    info.video_tracks().next().unwrap().video().unwrap().clone()
}

#[test]
fn probe_reads_sar_and_dar() {
    let g = geometry(&video("anamorphic_hdv")).unwrap();
    assert_eq!(g.sar, Some(Rational { num: 4, den: 3 }));
    assert_eq!(g.dar, Some(Rational { num: 16, den: 9 }));
    assert_eq!(g.field_order, FieldOrder::TopFirst);
    assert_eq!(
        geometry(&video("bad_dar")).unwrap().field_order,
        FieldOrder::BottomFirst
    );
}

#[test]
fn anamorphic_file_displays_with_the_dar_aspect() {
    let g = geometry(&video("anamorphic_hdv")).unwrap();
    // 1440 x 1080 with a 4:3 pixel is a 16:9 picture.
    assert!((g.display_aspect - 16.0 / 9.0).abs() < 1e-6);
    assert!(!aspect_conflict(&video("anamorphic_hdv")));
}

#[test]
fn square_pixel_file_displays_unchanged() {
    let g = geometry(&video("square_hd")).unwrap();
    assert!((g.display_aspect - 1920.0 / 1080.0).abs() < 1e-6);
    assert_eq!(display_aspect(640, 480, None), Some(640.0 / 480.0));
}

#[test]
fn field_order_shows_progressive_tff_or_bff() {
    assert_eq!(
        FieldOrder::from_tag(Some("progressive")),
        FieldOrder::Progressive
    );
    assert_eq!(FieldOrder::from_tag(None), FieldOrder::Progressive);
    assert_eq!(FieldOrder::from_tag(Some("tt")), FieldOrder::TopFirst);
    assert_eq!(FieldOrder::from_tag(Some("bb")), FieldOrder::BottomFirst);
    assert_eq!(FieldOrder::from_tag(Some("unknown")), FieldOrder::Unknown);
}

#[test]
fn container_and_stream_aspect_mismatch_is_a_caution() {
    // The header says 4:3, the frame size with a square pixel says 16:9.
    assert!(aspect_conflict(&video("bad_dar")));
    assert!(!aspect_conflict(&video("square_hd")));
}

#[test]
fn container_and_stream_field_order_mismatch_is_a_caution() {
    assert!(field_order_conflict(
        FieldOrder::TopFirst,
        FieldOrder::BottomFirst
    ));
    assert!(field_order_conflict(
        FieldOrder::Progressive,
        FieldOrder::TopFirst
    ));
    assert!(!field_order_conflict(
        FieldOrder::TopFirst,
        FieldOrder::TopFirst
    ));
    // A value that one side does not give is no conflict.
    assert!(!field_order_conflict(
        FieldOrder::Unknown,
        FieldOrder::TopFirst
    ));
}

#[test]
fn cropdetect_output_parses_to_a_rectangle() {
    let metadata = "frame:0    pts:0       pts_time:0\n\
        lavfi.cropdetect.x1=0\nlavfi.cropdetect.x2=1919\nlavfi.cropdetect.y1=140\n\
        lavfi.cropdetect.y2=939\nlavfi.cropdetect.w=1920\nlavfi.cropdetect.h=800\n\
        lavfi.cropdetect.x=0\nlavfi.cropdetect.y=140\n";
    let r = parse_cropdetect(metadata).unwrap();
    assert_eq!(
        r,
        CropRect {
            width: 1920,
            height: 800,
            x: 0,
            y: 140
        }
    );
    let b = bars(1920, 1080, r);
    assert_eq!((b.left, b.right, b.top, b.bottom), (0, 0, 140, 140));
    // The classic log line gives the same rectangle, and the last one wins.
    let log = "[Parsed_cropdetect_0 @ 0x1] x1:0 crop=1920:808:0:136\n[Parsed_cropdetect_0 @ 0x1] crop=1920:800:0:140\n";
    assert_eq!(parse_cropdetect(log), Some(r));
    assert_eq!(parse_cropdetect("no crop here"), None);
}

#[test]
fn bbox_output_unions_to_the_active_picture() {
    // Two frames: the second has a bright pixel lower down, so the union grows to it.
    let text = "frame:0    pts:0       pts_time:0\n\
        lavfi.bbox.x1=0\nlavfi.bbox.x2=1919\nlavfi.bbox.y1=140\nlavfi.bbox.y2=930\n\
        lavfi.bbox.w=1920\nlavfi.bbox.h=791\n\
        frame:1    pts:1       pts_time:0.04\n\
        lavfi.bbox.x1=4\nlavfi.bbox.x2=1900\nlavfi.bbox.y1=150\nlavfi.bbox.y2=939\n\
        lavfi.bbox.w=1897\nlavfi.bbox.h=790\n";
    let r = parse_bbox(text).unwrap();
    assert_eq!(
        r,
        CropRect {
            width: 1920,
            height: 800,
            x: 0,
            y: 140
        }
    );
    let b = bars(1920, 1080, r);
    assert_eq!((b.left, b.right, b.top, b.bottom), (0, 0, 140, 140));
    // A black frame gives no bbox keys, and all black gives no rectangle.
    assert_eq!(parse_bbox("frame:0    pts:0       pts_time:0\n"), None);
}

#[test]
fn aspect_conflict_starts_past_one_percent() {
    let mut v = video("square_hd");
    v.sample_aspect_ratio = None;
    v.display_aspect_ratio = Some(Rational { num: 16, den: 9 });
    // 853 x 480 is 16:9 to the nearest pixel.
    (v.width, v.height) = (Some(853), Some(480));
    assert!(!aspect_conflict(&v));
    // 1.85:1 is 4% wider than 16:9.
    (v.width, v.height) = (Some(1998), Some(1080));
    assert!(aspect_conflict(&v));
}

#[test]
fn zero_sample_aspect_means_square_pixels() {
    let zero = Some(Rational { num: 0, den: 1 });
    assert_eq!(display_aspect(640, 480, zero), Some(640.0 / 480.0));
    assert_eq!(display_aspect(0, 480, None), None);
    assert_eq!(display_aspect(640, 0, None), None);
}

#[test]
fn pillar_bars_keep_left_and_right_apart() {
    let picture = CropRect {
        width: 1400,
        height: 1080,
        x: 240,
        y: 0,
    };
    let b = bars(1920, 1080, picture);
    assert_eq!((b.left, b.right, b.top, b.bottom), (240, 280, 0, 0));
    assert!(!b.is_none());
    let full = CropRect {
        width: 1920,
        height: 1080,
        x: 0,
        y: 0,
    };
    assert!(bars(1920, 1080, full).is_none());
}

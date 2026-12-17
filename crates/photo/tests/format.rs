use anyplay_photo::{
    aperture_text, bit_depth_text, capture_time_text, focal_text, shutter_text, size_text,
};

#[test]
fn shutter_aperture_and_focal_length_format() {
    assert_eq!(shutter_text(1.0 / 250.0), "1/250 s");
    assert_eq!(shutter_text(0.004), "1/250 s");
    assert_eq!(shutter_text(1.0 / 8000.0), "1/8000 s");
    assert_eq!(shutter_text(1.0 / 3.0), "0.3 s");
    assert_eq!(shutter_text(0.5), "0.5 s");
    assert_eq!(shutter_text(2.0), "2 s");
    assert_eq!(shutter_text(30.0), "30 s");
    assert_eq!(shutter_text(1.3), "1.3 s");
    assert_eq!(aperture_text(2.8), "f/2.8");
    assert_eq!(aperture_text(8.0), "f/8");
    assert_eq!(aperture_text(1.4), "f/1.4");
    assert_eq!(aperture_text(5.6000004), "f/5.6");
    assert_eq!(focal_text(50.0), "50 mm");
    assert_eq!(focal_text(18.5), "18.5 mm");
    assert_eq!(focal_text(4.26), "4.3 mm");
    assert_eq!(size_text(6000, 4000), "6000\u{d7}4000");
    assert_eq!(bit_depth_text(14), "14 bit");
    assert_eq!(
        capture_time_text("2026:12:16 10:30:05").as_deref(),
        Some("2026-12-16 10:30:05")
    );
    assert_eq!(
        capture_time_text("    :  :     :  :  "),
        None,
        "blank EXIF date"
    );
    assert_eq!(capture_time_text("garbage"), None);
}

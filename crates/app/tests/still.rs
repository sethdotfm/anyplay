//! The fact strip of a still image, from the committed probe fixtures.

use anyplay_app::info::{self, Facts};
use anyplay_probe::{MediaInfo, parse_ffprobe};
use anyplay_ui::labels;
use anyplay_ui::model::{FactId, FactStrip, FactValue};

fn fixture(name: &str) -> MediaInfo {
    let path = format!(
        "{}/../probe/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn strip(media: &MediaInfo) -> FactStrip {
    info::fact_strip(&Facts {
        media: Some(media),
        ..Facts::default()
    })
}

fn text(strip: &FactStrip, id: FactId) -> String {
    match &strip.cell(id).value {
        FactValue::Text(t) => t.clone(),
        other => format!("{other:?}"),
    }
}

#[test]
fn fact_strip_shows_size_and_format_for_a_still() {
    let png = strip(&fixture("still_png"));
    assert_eq!(text(&png, FactId::Codec), "PNG");
    assert_eq!(text(&png, FactId::FrameSize), "160\u{d7}90");
    assert_eq!(text(&png, FactId::Duration), labels::STILL);
    assert_eq!(text(&png, FactId::Audio), labels::NO_AUDIO);
    // The color cell has a value, so the strip shows the color tags of the file.
    assert!(matches!(png.cell(FactId::Color).value, FactValue::Text(_)));
    // A still has no rate, scan or bit rate: grey dashes, not the amber of a missing header.
    for id in [FactId::FrameRate, FactId::Scan, FactId::BitRate] {
        assert_eq!(png.cell(id).value, FactValue::NoHeader, "{id:?}");
    }

    let jpeg = strip(&fixture("still_jpeg"));
    assert_eq!(text(&jpeg, FactId::Codec), "Motion JPEG");
    assert_eq!(text(&jpeg, FactId::Duration), labels::STILL);
}

#[test]
fn a_movie_keeps_its_duration_in_the_strip() {
    let movie = strip(&fixture("mkv_basic"));
    assert_ne!(text(&movie, FactId::Duration), labels::STILL);
}

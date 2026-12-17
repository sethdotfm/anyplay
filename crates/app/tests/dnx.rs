//! The VIDEO tab for DNx headers, from the committed probe fixtures.

use anyplay_app::info::{self, Facts};
use anyplay_probe::{MediaInfo, parse_ffprobe};
use anyplay_ui::labels;
use anyplay_ui::model::Field;

fn fixture(name: &str) -> MediaInfo {
    let path = format!(
        "{}/../probe/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    parse_ffprobe(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn video_row(media: &MediaInfo, name: &str) -> Field {
    let tabs = info::tabs(&Facts {
        media: Some(media),
        ..Facts::default()
    });
    assert_eq!(tabs.video.tracks.len(), 1);
    tabs.video.tracks[0]
        .rows
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no {name} row"))
        .value
        .clone()
}

#[test]
fn video_tab_shows_dnx_codec_and_profile() {
    let hr = fixture("dnxhr_hq_uhd");
    assert_eq!(
        video_row(&hr, labels::CODEC),
        Field::Header("VC3/DNxHD".into())
    );
    assert_eq!(
        video_row(&hr, labels::PROFILE),
        Field::Header("DNXHR HQ".into())
    );
    // ffprobe's -99 is "no level", not a value to show.
    assert_eq!(video_row(&hr, labels::LEVEL), Field::NotInHeader);
    assert!(matches!(
        video_row(&hr, labels::FRAME_RATE),
        Field::Header(_)
    ));

    let hd = fixture("dnxhd_1080");
    assert_eq!(
        video_row(&hd, labels::PROFILE),
        Field::Header("DNXHD".into())
    );
}

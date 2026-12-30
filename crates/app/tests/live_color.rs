use anyplay_app::live_color::{LiveColorInput, live_color};
use anyplay_probe::{ColorOverrides, PlayerColor};
use anyplay_ui::labels;
use anyplay_ui::model::{ColorTag, FactId, FactValue, Field};

fn player(primaries: &str, transfer: &str, matrix: &str, range: &str) -> PlayerColor {
    PlayerColor {
        primaries: Some(primaries.into()),
        transfer: Some(transfer.into()),
        matrix: Some(matrix.into()),
        range: Some(range.into()),
    }
}

fn input<'a>(
    player: &'a PlayerColor,
    pixel_format: Option<&'a str>,
    height: Option<u32>,
) -> LiveColorInput<'a> {
    LiveColorInput {
        player,
        pixel_format,
        height,
        overrides: None,
    }
}

fn row<'a>(tab: &'a anyplay_ui::model::ColorTab, name: &str) -> &'a anyplay_ui::model::Row {
    tab.rows.iter().find(|r| r.name == name).expect(name)
}

fn tag(tab: &anyplay_ui::model::ColorTab, tag: ColorTag) -> &anyplay_ui::model::ColorTagRow {
    tab.tags.iter().find(|r| r.tag == tag).unwrap()
}

fn assumed(tab: &anyplay_ui::model::ColorTab, t: ColorTag) -> Option<&str> {
    let r = tag(tab, t);
    r.assumed.then_some(r.in_use.as_deref()).flatten()
}

#[test]
fn color_cell_names_the_live_color_tags() {
    // mpv decided BT.709 for an untagged HD camera.
    let p = player("bt.709", "bt.1886", "bt.709", "limited");
    let c = live_color(&input(&p, Some("uyvy422"), Some(1080)));
    assert_eq!(c.cell.id, FactId::Color);
    assert_eq!(c.cell.value, FactValue::Text("BT.709 LIMITED SDR".into()));
    // The camera sets no tag, so the cell says so.
    assert_eq!(c.cell.tags.len(), 1);
    assert_eq!(c.cell.tags[0].text, labels::ASSUMED);
}

#[test]
fn color_cell_shows_the_rule_when_the_player_has_not_decided() {
    // Before the first frame mpv gives "auto", and the picture height gives the rule.
    let auto = PlayerColor {
        primaries: Some("auto".into()),
        ..PlayerColor::default()
    };
    let hd = live_color(&input(&auto, None, Some(720)));
    assert_eq!(hd.cell.value, FactValue::Text("BT.709 LIMITED SDR".into()));
    let sd = live_color(&input(&auto, None, Some(480)));
    assert_eq!(
        sd.cell.value,
        FactValue::Text("SMPTE 170M LIMITED SDR".into())
    );
    assert_eq!(assumed(&sd.tab, ColorTag::Matrix), Some("BT.601"));
    assert_eq!(assumed(&hd.tab, ColorTag::Matrix), Some("BT.709"));
}

#[test]
fn color_tab_says_assumed_for_an_untagged_camera() {
    let p = player("bt.709", "bt.1886", "bt.709", "limited");
    let c = live_color(&input(&p, Some("nv12"), Some(1080)));
    for t in ColorTag::ALL {
        // The camera sends nothing, and the value in use carries the ASSUMED tag.
        assert_eq!(tag(&c.tab, t).file, Field::NotSet, "{t:?}");
        let value = if t == ColorTag::Range {
            "LIMITED"
        } else {
            "BT.709"
        };
        assert_eq!(assumed(&c.tab, t), Some(value), "{t:?}");
    }
    assert_eq!(
        row(&c.tab, labels::PIXEL_FORMAT).value,
        Field::Header("nv12".into())
    );
}

#[test]
fn color_is_blank_before_the_picture_has_a_size() {
    let none = PlayerColor::default();
    let c = live_color(&input(&none, None, None));
    assert!(c.tab.rows.is_empty() && c.tab.tags.is_empty());
    assert_eq!(c.cell.value, FactValue::NoHeader);
}

#[test]
fn an_rgb_camera_is_not_read_with_a_yuv_matrix() {
    // mpv may guess BT.709 for the frame, but red, green and blue have no matrix.
    let p = player("bt.709", "bt.1886", "bt.709", "limited");
    let c = live_color(&input(&p, Some("bgr0"), Some(1080)));
    assert_eq!(assumed(&c.tab, ColorTag::Matrix), Some("RGB"));
}

#[test]
fn a_live_override_is_in_the_cell_and_in_the_tab() {
    let p = player("bt.709", "bt.1886", "bt.709", "limited");
    let set = ColorOverrides {
        transfer: Some("hlg"),
        range: Some("full"),
        ..Default::default()
    };
    let with = |format, overrides| {
        live_color(&LiveColorInput {
            overrides,
            ..input(&p, Some(format), Some(1080))
        })
    };
    let c = with("uyvy422", Some(set));
    assert_eq!(c.cell.value, FactValue::Text("BT.709 FULL HDR".into()));
    assert_eq!(c.cell.tags[0].text, labels::OVERRIDE);
    let range = tag(&c.tab, ColorTag::Range);
    assert_eq!(
        (&range.file, range.in_use.as_deref(), range.chosen),
        (&Field::NotSet, Some("FULL"), Some(1))
    );
    // With no override the menus are there, at AUTO.
    let auto = with("uyvy422", Some(ColorOverrides::default()));
    assert!(
        auto.tab
            .tags
            .iter()
            .all(|t| !t.choices.is_empty() && t.chosen.is_none())
    );
    // An RGB source has no matrix and no limited range to put a value on.
    let rgb = with("bgr0", Some(set));
    assert!(tag(&rgb.tab, ColorTag::Matrix).choices.is_empty());
    assert!(tag(&rgb.tab, ColorTag::Range).choices.is_empty());
    assert_eq!(
        tag(&rgb.tab, ColorTag::Transfer).in_use.as_deref(),
        Some("HLG (ARIB STD-B67)")
    );
    // A stream that waits for its next connection keeps the values and says so.
    let lost = live_color(&LiveColorInput {
        overrides: Some(set),
        ..input(&p, None, None)
    });
    assert_eq!(lost.cell.tags[0].text, labels::OVERRIDE);
}

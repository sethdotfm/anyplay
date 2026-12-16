use anyplay_app::live_color::{LiveColorInput, live_color};
use anyplay_probe::PlayerColor;
use anyplay_ui::labels;
use anyplay_ui::model::{FactId, FactValue, Field};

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
        display_correction: false,
    }
}

fn row<'a>(tab: &'a anyplay_ui::model::ColorTab, name: &str) -> &'a anyplay_ui::model::Row {
    tab.rows.iter().find(|r| r.name == name).expect(name)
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
    assert_eq!(
        row(&sd.tab, labels::MATRIX).assumed.as_deref(),
        Some("BT.601")
    );
    assert_eq!(
        row(&hd.tab, labels::MATRIX).assumed.as_deref(),
        Some("BT.709")
    );
}

#[test]
fn color_tab_says_assumed_for_an_untagged_camera() {
    let p = player("bt.709", "bt.1886", "bt.709", "limited");
    let c = live_color(&input(&p, Some("nv12"), Some(1080)));
    for name in [
        labels::PRIMARIES,
        labels::TRANSFER,
        labels::MATRIX,
        labels::RANGE,
    ] {
        let r = row(&c.tab, name);
        // The camera sends nothing, and the value in use carries the ASSUMED tag.
        assert_eq!(r.value, Field::NotSet, "{name}");
        let value = if name == labels::RANGE {
            "LIMITED"
        } else {
            "BT.709"
        };
        assert_eq!(r.assumed.as_deref(), Some(value), "{name}");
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
    assert!(c.tab.rows.is_empty());
    assert_eq!(c.cell.value, FactValue::NoHeader);
}

#[test]
fn an_rgb_camera_is_not_read_with_a_yuv_matrix() {
    // mpv may guess BT.709 for the frame, but red, green and blue have no matrix.
    let p = player("bt.709", "bt.1886", "bt.709", "limited");
    let c = live_color(&input(&p, Some("bgr0"), Some(1080)));
    assert_eq!(row(&c.tab, labels::MATRIX).assumed.as_deref(), Some("RGB"));
}

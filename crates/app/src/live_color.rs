//! The COLOR cell and the COLOR tab of a camera (SPEC 5.3, 7.7). A camera has no header, and it
//! rarely tags its frames, so the tags are the ones that the picture is read with, marked ASSUMED
//! when the camera set none. The names that mpv decided win, then the rule for the picture size.

use anyplay_capture::color::{assumed_tags, is_rgb_format};
use anyplay_probe::{ColorField, ColorRow, PlayerColor, merge_row};
use anyplay_ui::labels;
use anyplay_ui::model::{ColorTab, FactCell, FactId, FactTag, FactValue, Field, Row};

/// mpv says "auto" or "unknown" for a value that it has not decided.
fn is_decided(value: &str) -> bool {
    !matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "auto" | "unknown" | "unspecified"
    )
}

/// What the player read, with the camera's pixel format and picture height.
pub struct LiveColorInput<'a> {
    pub player: &'a PlayerColor,
    pub pixel_format: Option<&'a str>,
    pub height: Option<u32>,
    pub display_correction: bool,
}

pub struct LiveColor {
    pub tab: ColorTab,
    pub cell: FactCell,
}

/// The four tags as rows: the camera's own value is NOT SET (it sends none), and the value that
/// the picture is read with is ASSUMED.
fn rows(input: &LiveColorInput<'_>) -> Option<[ColorRow; 4]> {
    let height = input.height?;
    let rgb = input.pixel_format.is_some_and(is_rgb_format);
    let rule = assumed_tags(height, rgb);
    let pick = |field, decided: &Option<String>, assumed: &'static str| {
        // An RGB frame is never read with a YUV matrix, whatever mpv guessed.
        let raw = match (field, rgb) {
            (ColorField::Matrix, true) => Some(assumed),
            _ => decided
                .as_deref()
                .filter(|v| is_decided(v))
                .or(Some(assumed)),
        };
        merge_row(field, None, raw)
    };
    let p = input.player;
    Some([
        pick(ColorField::Primaries, &p.primaries, rule.primaries),
        pick(ColorField::Transfer, &p.transfer, rule.transfer),
        pick(ColorField::Matrix, &p.matrix, rule.matrix),
        pick(ColorField::Range, &p.range, rule.range),
    ])
}

pub fn live_color(input: &LiveColorInput<'_>) -> LiveColor {
    let mut tab = ColorTab {
        display_correction: input.display_correction,
        ..ColorTab::default()
    };
    let Some(rows) = rows(input) else {
        return LiveColor {
            tab,
            cell: FactCell {
                id: FactId::Color,
                value: FactValue::NoHeader,
                tags: Vec::new(),
            },
        };
    };
    let names = [
        labels::PRIMARIES,
        labels::TRANSFER,
        labels::MATRIX,
        labels::RANGE,
    ];
    for (name, row) in names.into_iter().zip(&rows) {
        tab.rows.push(Row {
            name,
            value: Field::NotSet,
            assumed: row.assumed.then(|| row.player.clone()).flatten(),
        });
    }
    if let Some(format) = input.pixel_format {
        tab.rows.push(Row::new(
            labels::PIXEL_FORMAT,
            Field::Header(format.to_owned()),
        ));
    }
    let [primaries, _, _, range] = &rows;
    let parts: Vec<&str> = [primaries, range]
        .into_iter()
        .filter_map(|r| r.player.as_deref())
        .collect();
    let value = format!("{} {}", parts.join(" "), labels::SDR);
    let assumed = rows.iter().any(|r| r.assumed);
    LiveColor {
        tab,
        cell: FactCell {
            id: FactId::Color,
            value: FactValue::Text(value),
            tags: assumed
                .then(|| FactTag::new(labels::ASSUMED))
                .into_iter()
                .collect(),
        },
    }
}

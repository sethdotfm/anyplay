//! The COLOR cell and the COLOR tab of a camera (SPEC 5.3, 7.7). A camera has no header, and it
//! rarely tags its frames, so the tags are the ones that the picture is read with, marked ASSUMED
//! when the camera set none. The names that mpv decided win, then the rule for the picture size.

use anyplay_capture::color::{assumed_tags, is_rgb_format};
use anyplay_probe::{ColorField, ColorOverrides, ColorReport, PlayerColor, color_report_with};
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
    /// The operator's values. `None` while there is no picture to put them on.
    pub overrides: Option<ColorOverrides>,
}

pub struct LiveColor {
    pub tab: ColorTab,
    pub cell: FactCell,
}

/// The source's own tags are NOT SET (it sends none), and the values that the picture is read
/// with are ASSUMED, or the operator's.
fn report(input: &LiveColorInput<'_>) -> Option<ColorReport> {
    let height = input.height?;
    let rgb = input.pixel_format.is_some_and(is_rgb_format);
    let rule = assumed_tags(height, rgb);
    let pick = |field, decided: &Option<String>, assumed: &'static str| {
        // An RGB frame is never read with a YUV matrix, whatever mpv guessed.
        let raw = match (field, rgb) {
            (ColorField::Matrix, true) => assumed,
            _ => decided
                .as_deref()
                .filter(|v| is_decided(v))
                .unwrap_or(assumed),
        };
        Some(raw.to_owned())
    };
    let p = input.player;
    let player = PlayerColor {
        primaries: pick(ColorField::Primaries, &p.primaries, rule.primaries),
        transfer: pick(ColorField::Transfer, &p.transfer, rule.transfer),
        matrix: pick(ColorField::Matrix, &p.matrix, rule.matrix),
        range: pick(ColorField::Range, &p.range, rule.range),
    };
    Some(color_report_with(
        &Default::default(),
        &player,
        &input.overrides.unwrap_or_default(),
    ))
}

pub fn live_color(input: &LiveColorInput<'_>) -> LiveColor {
    let mut tab = ColorTab::default();
    let Some(c) = report(input) else {
        return LiveColor {
            tab,
            cell: FactCell {
                id: FactId::Color,
                value: FactValue::NoHeader,
                // A stream that lost its connection keeps the operator's values.
                tags: input
                    .overrides
                    .is_some_and(|o| o.any())
                    .then(|| FactTag::new(labels::OVERRIDE))
                    .into_iter()
                    .collect(),
            },
        };
    };
    let rgb = input.pixel_format.is_some_and(is_rgb_format);
    tab.tags = crate::color::tag_rows(&c, None, input.overrides, rgb);
    tab.tone_mapped = c.tone_mapped;
    if let Some(format) = input.pixel_format {
        tab.rows.push(Row::new(
            labels::PIXEL_FORMAT,
            Field::Header(format.to_owned()),
        ));
    }
    let parts: Vec<&str> = [&c.primaries, &c.range]
        .into_iter()
        .filter_map(|r| r.in_use())
        .collect();
    let curve = if c.tone_mapped {
        labels::HDR
    } else {
        labels::SDR
    };
    let value = format!("{} {curve}", parts.join(" "));
    LiveColor {
        tab,
        cell: FactCell {
            id: FactId::Color,
            value: FactValue::Text(value),
            tags: crate::color::cell_tags(&c, false),
        },
    }
}

//! The color tags for the view: the tag of the file, the value in use, a conflict between the
//! container and the bitstream, and the operator's override (SPEC 7.7, ADR 0008).

use anyplay_probe::{
    ColorField, ColorOverrides, ColorReport, ColorRow, TagSources, TagValue, color_name,
};
use anyplay_ui::labels;
use anyplay_ui::model::{ColorTag, ColorTagRow, FactTag, Field};

pub fn field(tag: ColorTag) -> ColorField {
    match tag {
        ColorTag::Primaries => ColorField::Primaries,
        ColorTag::Transfer => ColorField::Transfer,
        ColorTag::Matrix => ColorField::Matrix,
        ColorTag::Range => ColorField::Range,
    }
}

/// The value that the place `n` of a menu stands for. `None` is AUTO.
pub fn choice(tag: ColorTag, n: Option<usize>) -> Option<&'static str> {
    field(tag).choices().get(n?).copied()
}

fn row(c: &ColorReport, tag: ColorTag) -> &ColorRow {
    match tag {
        ColorTag::Primaries => &c.primaries,
        ColorTag::Transfer => &c.transfer,
        ColorTag::Matrix => &c.matrix,
        ColorTag::Range => &c.range,
    }
}

/// The four rows of the COLOR tab. `overrides` is `None` when nothing can be put over the tags,
/// and `rgb` says that the picture has no matrix and no limited range.
pub fn tag_rows(
    c: &ColorReport,
    sources: Option<&TagSources>,
    overrides: Option<ColorOverrides>,
    rgb: bool,
) -> Vec<ColorTagRow> {
    ColorTag::ALL
        .into_iter()
        .map(|tag| {
            let field = field(tag);
            let r = row(c, tag);
            let file = match &r.file {
                TagValue::Set { name, .. } => Field::Header(name.clone()),
                TagValue::NotSet => Field::NotSet,
            };
            let choices = match overrides {
                Some(_) if rgb && matches!(tag, ColorTag::Matrix | ColorTag::Range) => &[][..],
                Some(_) => field.choices(),
                None => &[],
            };
            let set = overrides.and_then(|o| o.get(field));
            ColorTagRow {
                conflict: sources
                    .and_then(|s| s.conflict(field))
                    .map(|c| (c.container, c.bitstream)),
                in_use: r.in_use().map(str::to_owned),
                assumed: r.assumed,
                choices: choices.iter().map(|v| color_name(field, v)).collect(),
                chosen: choices.iter().position(|v| Some(*v) == set),
                ..ColorTagRow::new(tag, file)
            }
        })
        .collect()
}

/// The tags of the COLOR cell. The override comes first and alone: the value already is the
/// operator's, and its press sets AUTO, which brings the other tags back.
pub fn cell_tags(c: &ColorReport, conflict: bool) -> Vec<FactTag> {
    let mut tags = Vec::new();
    if c.any_overridden() {
        tags.push(FactTag::new(labels::OVERRIDE));
    } else if conflict {
        tags.push(FactTag::new(labels::CONFLICT));
    } else if c.any_assumed() {
        tags.push(FactTag::new(labels::ASSUMED));
    }
    if c.tone_mapped {
        tags.push(FactTag::new(labels::HDR_TONE_MAPPED));
    }
    tags
}

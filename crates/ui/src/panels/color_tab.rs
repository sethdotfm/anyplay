//! The COLOR tab: the four color tags as a file column and a player column, then the rest.

use crate::labels;
use crate::model::{ColorTab, Field, LutStatus, Row};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::widgets::readout_table::{self, Cell, Line, Tone};
use egui::{Rect, Ui};

/// The rows that have a player value next to the file value.
const TAGS: [&str; 4] = [
    labels::PRIMARIES,
    labels::TRANSFER,
    labels::MATRIX,
    labels::RANGE,
];

/// File value, then player value. The player uses the file's value unless it assumed one.
fn tag_line(row: &Row) -> Line {
    let file = Cell::from_field(&row.value);
    let player = match &row.assumed {
        Some(v) => Cell::new(v.clone(), Tone::Caution).tagged(labels::ASSUMED),
        None => match &row.value {
            Field::Header(v) | Field::Measured(v) => Cell::new(v.clone(), Tone::Normal),
            other => Cell::from_field(other),
        },
    };
    Line::new(row.name, vec![file, player])
}

/// Grey while the LUT works. The other states say what is wrong.
pub fn lut_status_text(status: &LutStatus) -> (String, Tone) {
    match status {
        LutStatus::Applied => (labels::APPLIED.into(), Tone::Secondary),
        LutStatus::NotAvailable => (labels::NOT_AVAILABLE_NO_PICTURE.into(), Tone::Caution),
        LutStatus::Fault(reason) => (format!("{}. {reason}", labels::FAULT), Tone::Warning),
    }
}

pub fn lines(tab: &ColorTab) -> (Vec<Line>, Vec<Line>) {
    let mut tags = vec![Line::new(
        "",
        vec![
            Cell::new(labels::FILE_VALUE, Tone::Secondary),
            Cell::new(labels::PLAYER_VALUE, Tone::Secondary),
        ],
    )];
    let mut rest = Vec::new();
    for row in &tab.rows {
        if TAGS.contains(&row.name) {
            tags.push(tag_line(row));
        } else {
            rest.push(Line::from_row(row));
        }
    }
    if tab.tone_mapped {
        rest.push(Line::new(
            labels::DISPLAY,
            vec![Cell::word(labels::TONE_MAPPED_TO_SDR, Tone::Normal)],
        ));
    }
    if tab.display_correction {
        let name = if tab.tone_mapped { "" } else { labels::DISPLAY };
        rest.push(Line::new(
            name,
            vec![Cell::word(labels::DISPLAY_CORRECTION_ON, Tone::Normal)],
        ));
    }
    let lut = match &tab.lut {
        Some(name) => Cell::new(name.clone(), Tone::Normal),
        None => Cell::word(labels::NONE, Tone::Secondary),
    };
    rest.push(Line::new(labels::LUT, vec![lut]));
    // Under the name, so a long reason has the value column to itself.
    if let Some(status) = &tab.lut_status {
        let (text, tone) = lut_status_text(status);
        rest.push(Line::new("", vec![Cell::new(text, tone)]));
    }
    if let Some(reason) = &tab.lut_fault {
        let text = format!("{}. {reason}", labels::BAD_LUT_FILE);
        rest.push(Line::new("", vec![Cell::new(text, Tone::Caution)]));
    }
    (tags, rest)
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let (tags, rest) = lines(&cx.vm.tabs.color);
    scrolled(ui, rect, |ui| {
        if tags.len() > 1 {
            readout_table::show(ui, &tags);
        }
        readout_table::show(ui, &rest);
    });
}

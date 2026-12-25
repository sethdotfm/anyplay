//! The readout table of DESIGN.md: field names in secondary text, values right-aligned in Mono,
//! and a caution tag after a value that the player assumed. The tabs share it.

use crate::caution;
use crate::labels;
use crate::model::{Field, Row};
use crate::theme;
use crate::widgets::font;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, vec2};

pub const ROW_HEIGHT: f32 = 28.0;
/// Share of the width that the field names take (the mock uses 44%).
pub const NAME_FRACTION: f32 = 0.44;
/// A line with several value columns gives the names less room.
pub const NAME_FRACTION_MULTI: f32 = 0.26;
/// Space between a value and the tag after it.
const TAG_GAP: f32 = theme::SPACE_4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Secondary,
    Caution,
    Warning,
}

impl Tone {
    pub fn color(self) -> Color32 {
        match self {
            Tone::Normal => theme::now().text,
            Tone::Secondary => theme::now().text_muted,
            Tone::Caution => theme::now().status_warn,
            Tone::Warning => theme::now().status_error,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub text: String,
    pub tone: Tone,
    /// A caution tag after the value, such as ASSUMED.
    pub tag: Option<&'static str>,
}

impl Cell {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            tag: None,
        }
    }

    pub fn tagged(mut self, tag: &'static str) -> Self {
        self.tag = Some(tag);
        self
    }

    /// A value word: a caution word is `Tone::Caution`, any other word is `tone`.
    pub fn word(text: impl Into<String>, tone: Tone) -> Self {
        let text = text.into();
        let tone = if caution::is_caution_value(&text) {
            Tone::Caution
        } else {
            tone
        };
        Self {
            text,
            tone,
            tag: None,
        }
    }

    pub fn empty() -> Self {
        Self::new("", Tone::Normal)
    }

    /// A value from the header probe or from a job. The caption of the group says which.
    pub fn from_field(field: &Field) -> Self {
        match field {
            Field::NotInHeader => Self::word(labels::NOT_IN_HEADER, Tone::Secondary),
            Field::NotSet => Self::word(labels::NOT_SET, Tone::Secondary),
            Field::None => Self::word(labels::NONE, Tone::Secondary),
            Field::Header(v) | Field::Measured(v) => Self::word(v.clone(), Tone::Normal),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    /// One cell for each value column. The columns share the width after the names.
    pub cells: Vec<Cell>,
}

impl Line {
    pub fn new(name: impl Into<String>, cells: Vec<Cell>) -> Self {
        Self {
            name: name.into(),
            cells,
        }
    }

    /// One value column. A row with an assumed value shows that value with the ASSUMED tag.
    pub fn from_row(row: &Row) -> Self {
        let cell = match &row.assumed {
            Some(v) => Cell::new(v.clone(), Tone::Caution).tagged(labels::ASSUMED),
            None => Cell::from_field(&row.value),
        };
        Self::new(row.name, vec![cell])
    }
}

/// One line of text cut with an ellipsis at `width`.
pub(crate) fn one_line(
    ui: &Ui,
    text: &str,
    token: &theme::TextToken,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        LayoutJob::single_section(text.to_owned(), TextFormat::simple(font(token), color));
    job.wrap.max_width = width.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

fn paint_line(ui: &Ui, rect: Rect, line: &Line) {
    let painter = ui.painter();
    let fraction = if line.cells.len() > 1 {
        NAME_FRACTION_MULTI
    } else {
        NAME_FRACTION
    };
    let name_width = rect.width() * fraction;
    let name = one_line(
        ui,
        &line.name,
        &theme::BODY,
        theme::now().text_muted,
        name_width - TAG_GAP,
    );
    let y = |h: f32| rect.center().y - h / 2.0;
    painter.galley(
        Pos2::new(rect.left(), y(name.size().y)),
        name,
        theme::now().text_muted,
    );
    let columns = line.cells.len().max(1);
    let values = Rect::from_min_max(Pos2::new(rect.left() + name_width, rect.top()), rect.max);
    let column_width = values.width() / columns as f32;
    for (i, cell) in line.cells.iter().enumerate() {
        let right = values.left() + (i + 1) as f32 * column_width;
        let mut available = column_width - TAG_GAP;
        if let Some(tag) = cell.tag {
            let t = one_line(ui, tag, &theme::LABEL, theme::now().status_warn, available);
            let tag_x = right - t.size().x;
            painter.galley(
                Pos2::new(tag_x, y(t.size().y)),
                t.clone(),
                theme::now().status_warn,
            );
            available -= t.size().x + TAG_GAP;
        }
        let color = cell.tone.color();
        let value = one_line(ui, &cell.text, &theme::DATA, color, available);
        let tag_width = cell.tag.map_or(0.0, |tag| {
            one_line(ui, tag, &theme::LABEL, theme::now().status_warn, f32::MAX)
                .size()
                .x
                + TAG_GAP
        });
        painter.galley(
            Pos2::new(right - tag_width - value.size().x, y(value.size().y)),
            value,
            color,
        );
    }
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(theme::STROKE, theme::AP_METER_TRACK),
    );
}

/// Draws `lines` at the width of `ui` and returns the rect of each line.
pub fn show(ui: &mut Ui, lines: &[Line]) -> Vec<Rect> {
    let width = ui.available_width();
    let (area, _) =
        ui.allocate_exact_size(vec2(width, ROW_HEIGHT * lines.len() as f32), Sense::hover());
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let rect = Rect::from_min_size(
                area.min + vec2(0.0, ROW_HEIGHT * i as f32),
                vec2(width, ROW_HEIGHT),
            );
            if ui.is_rect_visible(rect) {
                paint_line(ui, rect, line);
            }
            rect
        })
        .collect()
}

pub fn show_rows(ui: &mut Ui, rows: &[Row]) -> Vec<Rect> {
    let lines: Vec<Line> = rows.iter().map(Line::from_row).collect();
    show(ui, &lines)
}

/// A label-style caption such as ANALYZED, with room above it.
pub fn caption(ui: &mut Ui, text: &str) -> Rect {
    ui.add_space(theme::SPACE_5);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font(&theme::LABEL),
        theme::now().text_muted,
    );
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + theme::SPACE_2),
        Sense::hover(),
    );
    ui.painter()
        .galley(rect.min, galley, theme::now().text_muted);
    rect
}

//! The COLOR tab: what the file says for each of the four color tags next to the value in use,
//! with a menu that puts another value over the tag, then the rest.

use crate::action::Action;
use crate::labels;
use crate::model::{ColorTab, ColorTagRow, LutStatus};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::readout_table::{self, Cell, Line, Tone, one_line};
use crate::widgets::{at, caret};
use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};

/// Shares of the width: the names and the tag of the file. The value in use takes the rest,
/// because its button has a caret.
const NAME_FRACTION: f32 = 0.22;
const FILE_FRACTION: f32 = 0.34;
/// The line of a tag: the button with a gap over and under it.
const TAG_HEIGHT: f32 = theme::CONTROL_H_SM + 2.0 * theme::SPACE_2;
/// A line under it: CONTAINER, BITSTREAM, ASSUMED or OVERRIDE.
const NOTE_HEIGHT: f32 = 18.0;

struct Columns {
    name: f32,
    file_right: f32,
    use_left: f32,
    right: f32,
}

impl Columns {
    fn of(rect: Rect) -> Self {
        let file_right = rect.left() + rect.width() * (NAME_FRACTION + FILE_FRACTION);
        Self {
            name: rect.left(),
            file_right,
            use_left: file_right + theme::SPACE_5,
            right: rect.right(),
        }
    }
}

/// Paints one text on the line `line`. It ends at `right`, or starts at `left` when there is no
/// `right`.
fn text(
    ui: &Ui,
    line: Rect,
    text: &str,
    token: &theme::TextToken,
    color: Color32,
    left: f32,
    right: Option<f32>,
) {
    let room = right.unwrap_or(line.right()) - left;
    let g = one_line(ui, text, token, color, room);
    let x = right.map_or(left, |r| r - g.size().x);
    let y = line.center().y - g.size().y / 2.0;
    ui.painter().galley(pos2(x, y), g, color);
}

fn tag_header(ui: &Ui, line: Rect) {
    let c = Columns::of(line);
    let muted = theme::now().text_muted;
    for (word, left, right) in [
        (labels::FILE_VALUE, c.name, c.file_right),
        (labels::VALUE_IN_USE, c.use_left, c.right),
    ] {
        text(ui, line, word, &theme::DATA, muted, left, Some(right));
    }
}

/// "PQ (SMPTE ST 2084)" is "PQ" in the table, where two values share the width. The menu has the
/// full name.
fn short(value: &str) -> &str {
    value.split(" (").next().unwrap_or(value)
}

/// The word under the value in use.
fn note(row: &ColorTagRow) -> Option<&'static str> {
    match (row.chosen, row.assumed) {
        (Some(_), _) => Some(labels::OVERRIDE),
        (None, true) => Some(labels::ASSUMED),
        _ => None,
    }
}

fn row_height(row: &ColorTagRow) -> f32 {
    let notes = if row.conflict.is_some() {
        2
    } else {
        usize::from(note(row).is_some())
    };
    TAG_HEIGHT + NOTE_HEIGHT * notes as f32
}

/// The table of the tags, in one block so that no gap comes between its rows.
fn tag_table(ui: &mut Ui, cx: &mut Cx, rows: &[ColorTagRow]) {
    if rows.is_empty() {
        return;
    }
    let width = ui.available_width();
    let height = readout_table::ROW_HEIGHT + rows.iter().map(row_height).sum::<f32>();
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    // The buttons must not move the cursor of `ui`, which is under the table already.
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let line = |y: f32, h: f32| Rect::from_min_size(pos2(area.left(), y), vec2(width, h));
    tag_header(&ui, line(area.top(), readout_table::ROW_HEIGHT));
    let mut y = area.top() + readout_table::ROW_HEIGHT;
    for row in rows {
        let h = row_height(row);
        tag_row(&mut ui, cx, row, line(y, h));
        y += h;
    }
}

fn tag_row(ui: &mut Ui, cx: &mut Cx, row: &ColorTagRow, area: Rect) {
    let width = area.width();
    let c = Columns::of(area);
    let line = Rect::from_min_size(area.min, vec2(width, TAG_HEIGHT));
    let note_line = |i: usize| {
        Rect::from_min_size(
            pos2(
                area.left(),
                line.bottom() - theme::SPACE_2 + NOTE_HEIGHT * i as f32,
            ),
            vec2(width, NOTE_HEIGHT),
        )
    };
    let (muted, warn) = (theme::now().text_muted, theme::now().status_warn);
    let name_end = c.name + width * NAME_FRACTION;
    text(ui, line, row.tag.label(), &theme::BODY, muted, c.name, None);
    let file = match &row.conflict {
        Some(_) => Cell::word(labels::CONFLICT, Tone::Normal),
        None => Cell::from_field(&row.file),
    };
    let file_right = Some(c.file_right);
    text(
        ui,
        line,
        short(&file.text),
        &theme::DATA,
        file.tone.color(),
        name_end,
        file_right,
    );
    if let Some((container, bitstream)) = &row.conflict {
        for (i, (place, value)) in [
            (labels::CONTAINER, container),
            (labels::BITSTREAM, bitstream),
        ]
        .into_iter()
        .enumerate()
        {
            let l = note_line(i);
            text(ui, l, place, &theme::LABEL, muted, c.name, None);
            text(
                ui,
                l,
                short(value),
                &theme::DATA,
                warn,
                name_end,
                file_right,
            );
        }
    }
    if let Some(note) = note(row) {
        let l = note_line(0);
        text(ui, l, note, &theme::LABEL, warn, c.use_left, Some(c.right));
    }
    let in_use = short(row.in_use.as_deref().unwrap_or(labels::NO_VALUE));
    if row.choices.is_empty() {
        let color = match (&row.in_use, row.assumed) {
            (None, _) => muted,
            (_, true) => warn,
            _ => theme::now().text,
        };
        text(
            ui,
            line,
            in_use,
            &theme::DATA,
            color,
            c.use_left,
            Some(c.right),
        );
    } else {
        let button = Rect::from_min_max(
            pos2(c.use_left, line.top() + theme::SPACE_2),
            pos2(c.right, line.bottom() - theme::SPACE_2),
        );
        tag_menu(ui, cx, row, in_use, button);
    }
    ui.painter().line_segment(
        [area.left_bottom(), area.right_bottom()],
        Stroke::new(theme::STROKE, theme::AP_METER_TRACK),
    );
}

fn tag_menu(ui: &mut Ui, cx: &mut Cx, row: &ColorTagRow, in_use: &str, button: Rect) {
    let open = cx.view.color_menu == Some(row.tag);
    let out = at(ui, button, |ui| {
        Button::new(in_use)
            .size(Size::Small)
            .width(button.width())
            .trailing(theme::CARET_ZONE)
            .selected(open)
            .show(ui)
    });
    let color = if open {
        theme::now().text_on_latch
    } else {
        theme::now().text
    };
    caret(
        ui.painter(),
        pos2(
            button.right() - theme::SPACE_4 - theme::CARET_WIDTH / 2.0,
            button.center().y,
        ),
        color,
    );
    if out.pressed {
        cx.view.color_menu = (!open).then_some(row.tag);
        return;
    }
    if !open {
        return;
    }
    let mut items = vec![Item::new(labels::AUTO)];
    items.extend(row.choices.iter().map(|c| Item::new(c)));
    let menu = Menu::new(ui.scope_id().with(("color_menu", row.tag)), button)
        .size(Size::Compact)
        .items(items)
        .selected(Some(row.chosen.map_or(0, |i| i + 1)))
        .show(ui);
    if let Some(i) = menu.chosen {
        cx.actions
            .push(Action::OverrideColor(row.tag, i.checked_sub(1)));
    }
    if menu.chosen.is_some() || menu.dismissed {
        cx.view.color_menu = None;
    }
}

/// Grey while the LUT works. The other states say what is wrong.
pub fn lut_status_text(status: &LutStatus) -> (String, Tone) {
    match status {
        LutStatus::Applied => (labels::APPLIED.into(), Tone::Secondary),
        LutStatus::NotAvailable => (labels::NOT_AVAILABLE_NO_PICTURE.into(), Tone::Caution),
        LutStatus::Fault(reason) => (format!("{}. {reason}", labels::FAULT), Tone::Warning),
    }
}

/// The lines under the four tags.
pub fn lines(tab: &ColorTab) -> Vec<Line> {
    let mut rest: Vec<Line> = tab.rows.iter().map(Line::from_row).collect();
    if tab.tone_mapped {
        rest.push(Line::new(
            labels::DISPLAY,
            vec![Cell::word(labels::TONE_MAPPED_TO_SDR, Tone::Normal)],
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
    rest
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tab = &cx.vm.tabs.color;
    let has_menu = |t| tab.tags.iter().any(|r| r.tag == t && !r.choices.is_empty());
    // A menu does not outlive its row, or Esc would close something that nobody sees.
    if cx.view.color_menu.is_some_and(|t| !has_menu(t)) {
        cx.view.color_menu = None;
    }
    let rest = lines(tab);
    scrolled(ui, rect, |ui| {
        tag_table(ui, cx, &tab.tags);
        readout_table::show(ui, &rest);
    });
}

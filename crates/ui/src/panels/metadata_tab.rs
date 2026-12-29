//! The METADATA tab: FIND and COPY AS JSON above everything that the probe reports, in sections
//! (format, each track, each chapter) with groups of rows inside. FIND is a fuzzy match. Only the rows in view are laid out, so a file with thousands of tags stays fast.

use crate::action::Action;
use crate::fuzzy::{MAX_CHARS, fuzzy_match};
use crate::labels;
use crate::model::{MetaGroup, MetadataTab};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Rect, ScrollArea, Sense, TextEdit, Ui, pos2, vec2};

/// Space above and below the text of a tag row.
const ROW_PAD: f32 = theme::SPACE_2;
const HEADER_HEIGHT: f32 = 32.0;
const GROUP_HEIGHT: f32 = 26.0;
/// Share of the width that keys take.
const KEY_FRACTION: f32 = 0.38;
const LINE_HEIGHT: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// The heading row of a section. The index is its first group.
    Section(usize),
    Group(usize),
    Tag(usize, usize),
}

/// A key that matches is worth more than a value that matches equally well.
const KEY_BONUS: i32 = 10;

/// The best score of a row for `needle`, from its key or its value.
fn row_score(needle: &str, key: &str, value: &str) -> Option<i32> {
    let by_key = fuzzy_match(needle, key).map(|m| m.score + KEY_BONUS);
    let by_value = fuzzy_match(needle, value).map(|m| m.score);
    by_key.into_iter().chain(by_value).max()
}

/// The rows to show. With no FIND text they are in file order. With text, a row stays only if the
/// needle matches its key or value, rows go best first inside a group, groups best first inside
/// a section, and sections best first. A group stays only with a matching row in it, and a
/// section only with a group.
pub fn visible(tab: &MetadataTab, find: &str) -> Vec<Item> {
    let needle = find.trim();
    // Sections are runs of groups with the same section name.
    /// A group index, its best score and its rows with their scores.
    type Part = (usize, i32, Vec<(usize, i32)>);
    struct Sect {
        first: usize,
        best: i32,
        groups: Vec<Part>,
    }
    let mut sections: Vec<Sect> = Vec::new();
    for (g, group) in tab.groups.iter().enumerate() {
        let mut rows: Vec<(usize, i32)> = group
            .tags
            .iter()
            .enumerate()
            .filter_map(|(t, (key, value))| {
                if needle.is_empty() {
                    Some((t, 0))
                } else {
                    row_score(needle, key, value).map(|s| (t, s))
                }
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        // Stable, so equal scores keep the file order.
        rows.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
        let best = rows[0].1;
        let new_section = sections
            .last()
            .is_none_or(|s| tab.groups[s.first].section != group.section);
        if new_section {
            sections.push(Sect {
                first: g,
                best,
                groups: Vec::new(),
            });
        }
        let sect = sections.last_mut().expect("a section was just made");
        sect.best = sect.best.max(best);
        sect.groups.push((g, best, rows));
    }
    if !needle.is_empty() {
        sections.sort_by_key(|s| std::cmp::Reverse(s.best));
        for s in &mut sections {
            s.groups
                .sort_by_key(|(_, best, _)| std::cmp::Reverse(*best));
        }
    }
    let mut out = Vec::new();
    for s in sections {
        out.push(Item::Section(s.first));
        for (g, _, rows) in s.groups {
            if !tab.groups[g].name.is_empty() {
                out.push(Item::Group(g));
            }
            out.extend(rows.into_iter().map(|(t, _)| Item::Tag(g, t)));
        }
    }
    out
}

/// Lines that `text` takes at `per_line` characters. The value font is monospaced and the
/// layout breaks anywhere, so this equals the laid-out count without laying out hidden rows.
fn lines_for(text: &str, per_line: usize) -> usize {
    let per_line = per_line.max(1);
    text.split('\n')
        .map(|l| l.chars().count().div_ceil(per_line).max(1))
        .sum()
}

/// The part of `value` that FIND searches, and whether that cuts it. The layout of a value of
/// several MB would stop the window for seconds.
fn shown(value: &str) -> (&str, bool) {
    // Each row asks in each frame, and a character is a byte at least.
    if value.len() <= MAX_CHARS {
        return (value, false);
    }
    match value.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => (&value[..end], true),
        None => (value, false),
    }
}

fn tag_height(painter: &egui::Painter, value: &str, per_line: usize, width: f32) -> f32 {
    let (text, cut) = shown(value);
    if !text.is_ascii() {
        // Characters of other scripts have other widths. egui keeps the layout between frames.
        let galley = painter.layout_job(value_job(value, &[], width));
        return galley.size().y + 2.0 * ROW_PAD;
    }
    // A cut value has its length on a line of its own.
    let lines = lines_for(text, per_line) + usize::from(cut);
    lines as f32 * LINE_HEIGHT + 2.0 * ROW_PAD
}

fn paint_section(ui: &Ui, rect: Rect, name: &str) {
    let galley =
        ui.painter()
            .layout_no_wrap(name.to_owned(), font(&theme::LABEL), theme::now().text);
    ui.painter().galley(
        pos2(
            rect.left(),
            rect.bottom() - galley.size().y - theme::SPACE_2,
        ),
        galley,
        theme::now().text,
    );
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
}

fn paint_group(ui: &Ui, rect: Rect, group: &MetaGroup) {
    let galley = ui.painter().layout_no_wrap(
        group.name.clone(),
        font(&theme::BODY),
        theme::now().text_muted,
    );
    ui.painter().galley(
        pos2(
            rect.left(),
            rect.bottom() - galley.size().y - theme::SPACE_2,
        ),
        galley,
        theme::now().text_muted,
    );
}

/// `text` with the characters at `marks` in the accent color, as one job so that it wraps whole.
fn marked_job(text: &str, marks: &[usize], token: &theme::TextToken, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut run = String::new();
    let mut run_marked = false;
    let flush = |job: &mut LayoutJob, run: &mut String, marked: bool| {
        if !run.is_empty() {
            let c = if marked { theme::now().accent } else { color };
            job.append(run, 0.0, TextFormat::simple(font(token), c));
            run.clear();
        }
    };
    for (i, ch) in text.chars().enumerate() {
        let is_marked = marks.binary_search(&i).is_ok();
        if is_marked != run_marked {
            flush(&mut job, &mut run, run_marked);
            run_marked = is_marked;
        }
        run.push(ch);
    }
    flush(&mut job, &mut run, run_marked);
    job
}

/// The value as it shows, with its length on a line of its own when it is cut.
fn value_job(value: &str, marks: &[usize], width: f32) -> LayoutJob {
    let (text, cut) = shown(value);
    let mut job = marked_job(text, marks, &theme::DATA, theme::now().text);
    if cut {
        let length = labels::characters_count(value.chars().count());
        let format = TextFormat::simple(font(&theme::DATA), theme::now().text_muted);
        let own_line = String::from('\n') + &length;
        job.append(&own_line, 0.0, format);
    }
    job.wrap.max_width = width;
    job.wrap.break_anywhere = true;
    job
}

/// Paints one row. Returns the rect of the value, which a press copies.
fn paint_tag(ui: &Ui, rect: Rect, row: (&str, &str), find: &str, key_w: f32) -> Rect {
    let (key, value) = row;
    let marks = |text: &str| {
        fuzzy_match(find, text)
            .map(|m| m.positions)
            .unwrap_or_default()
    };
    let mut kjob = marked_job(key, &marks(key), &theme::BODY, theme::now().text_muted);
    kjob.wrap.max_width = key_w - theme::SPACE_4;
    kjob.wrap.max_rows = 1;
    kjob.wrap.break_anywhere = true;
    let kg = ui.painter().layout_job(kjob);
    ui.painter().galley(
        pos2(rect.left(), rect.top() + ROW_PAD),
        kg,
        theme::now().text_muted,
    );
    let vjob = value_job(value, &marks(shown(value).0), rect.width() - key_w);
    let vg = ui.painter().layout_job(vjob);
    ui.painter().galley(
        pos2(rect.left() + key_w, rect.top() + ROW_PAD),
        vg,
        theme::now().text,
    );
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(theme::STROKE, theme::AP_METER_TRACK),
    );
    Rect::from_min_max(pos2(rect.left() + key_w, rect.top()), rect.max)
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let vm = cx.vm;
    let tab = &vm.tabs.metadata;
    // FIND and COPY AS JSON.
    let bar_h = theme::CONTROL_H;
    let copy_w = ui
        .painter()
        .layout_no_wrap(
            labels::COPY_AS_JSON.to_owned(),
            font(&theme::BUTTON),
            theme::now().text,
        )
        .size()
        .x
        + 2.0 * theme::BUTTON_COMPACT_PAD_X;
    let copy = Rect::from_min_size(pos2(rect.right() - copy_w, rect.top()), vec2(copy_w, bar_h));
    let find = Rect::from_min_max(
        rect.min,
        pos2(copy.left() - theme::SPACE_4, rect.top() + bar_h),
    );
    at(ui, find, |ui| {
        ui.add_sized(
            find.size(),
            TextEdit::singleline(&mut cx.view.find)
                .hint_text(labels::FIND)
                .font(font(&theme::DATA))
                .align(egui::Align2::LEFT_CENTER),
        );
    });
    if at(ui, copy, |ui| {
        Button::new(labels::COPY_AS_JSON)
            .size(Size::Compact)
            .show(ui)
            .pressed
    }) {
        cx.actions.push(Action::CopyText(tab.raw_json.clone()));
    }

    let list = Rect::from_min_max(
        pos2(rect.left(), rect.top() + bar_h + theme::SPACE_4),
        rect.max,
    );
    let items = visible(tab, &cx.view.find);
    if items.is_empty() && !cx.view.find.trim().is_empty() {
        let galley = ui.painter().layout_no_wrap(
            labels::NO_TAG_FOUND.to_owned(),
            font(&theme::LABEL),
            theme::now().text_muted,
        );
        ui.painter().galley(
            list.min + vec2(0.0, theme::SPACE_4),
            galley,
            theme::now().text_muted,
        );
        return;
    }
    // Rows always leave the solid scroll bar's width, so the bar never covers a value.
    let rows_w = (list.width() - theme::SCROLL_BAR_ROOM).max(1.0);
    let key_w = rows_w * KEY_FRACTION;
    let value_w = rows_w - key_w - theme::SPACE_4;
    let char_w = ui
        .painter()
        .layout_no_wrap("0".to_owned(), font(&theme::DATA), theme::now().text)
        .size()
        .x
        .max(1.0);
    let per_line = (value_w / char_w).floor() as usize;
    let painter = ui.painter().clone();
    let height = |item: &Item| match *item {
        Item::Section(_) => HEADER_HEIGHT,
        Item::Group(_) => GROUP_HEIGHT,
        Item::Tag(g, t) => tag_height(&painter, &tab.groups[g].tags[t].1, per_line, rows_w - key_w),
    };
    let total: f32 = items.iter().map(height).sum();

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(list);
    let find = cx.view.find.trim().to_owned();
    let mut copied = None;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_viewport(&mut child, |ui, viewport| {
            ui.set_width(rows_w);
            let (area, _) = ui.allocate_exact_size(vec2(rows_w, total), Sense::hover());
            let mut y = 0.0;
            for (n, item) in items.iter().enumerate() {
                let h = height(item);
                if y + h >= viewport.top() && y <= viewport.bottom() {
                    let row = Rect::from_min_size(area.min + vec2(0.0, y), vec2(area.width(), h));
                    match *item {
                        Item::Section(g) => paint_section(ui, row, &tab.groups[g].section),
                        Item::Group(g) => paint_group(ui, row, &tab.groups[g]),
                        Item::Tag(g, t) => {
                            let (key, value) = &tab.groups[g].tags[t];
                            let value_rect = paint_tag(ui, row, (key, value), &find, key_w);
                            // A press on the value copies it.
                            let id = ui.scope_id().with(("metadata_value", n));
                            let response = ui.interact(value_rect, id, Sense::click());
                            if response.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if response.clicked() {
                                copied = Some(value.clone());
                            }
                        }
                    }
                }
                y += h;
            }
        });
    if let Some(value) = copied {
        cx.actions.push(Action::CopyText(value));
    }
}

//! The METADATA tab: FIND and COPY AS JSON above a tree of tags grouped by container, track and
//! chapter. Only the rows in view are laid out, so a file with thousands of tags stays fast.

use crate::action::Action;
use crate::labels;
use crate::model::{MetaGroup, MetadataTab};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::{at, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{Rect, ScrollArea, TextEdit, Ui, pos2, vec2};

/// Space above and below the text of a tag row.
const ROW_PAD: f32 = theme::SPACE_2;
const HEADER_HEIGHT: f32 = 28.0;
/// Share of the width that keys take.
const KEY_FRACTION: f32 = 0.38;
const LINE_HEIGHT: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Group(usize),
    Tag(usize, usize),
}

/// Case-blind match on key or value. Empty text matches everything.
pub fn matches(needle_lower: &str, key: &str, value: &str) -> bool {
    needle_lower.is_empty()
        || key.to_lowercase().contains(needle_lower)
        || value.to_lowercase().contains(needle_lower)
}

/// The rows to show, in file order. A group stays only with a matching tag in it.
pub fn visible(tab: &MetadataTab, find: &str) -> Vec<Item> {
    let needle = find.trim().to_lowercase();
    let mut out = Vec::new();
    for (g, group) in tab.groups.iter().enumerate() {
        let start = out.len();
        out.push(Item::Group(g));
        for (t, (key, value)) in group.tags.iter().enumerate() {
            if matches(&needle, key, value) {
                out.push(Item::Tag(g, t));
            }
        }
        if out.len() == start + 1 {
            out.pop();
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

fn tag_height(value: &str, per_line: usize) -> f32 {
    lines_for(value, per_line) as f32 * LINE_HEIGHT + 2.0 * ROW_PAD
}

fn paint_group(ui: &Ui, rect: Rect, group: &MetaGroup) {
    let galley =
        ui.painter()
            .layout_no_wrap(group.name.clone(), font(&theme::LABEL), theme::TEXT_MUTED);
    ui.painter().galley(
        pos2(
            rect.left(),
            rect.bottom() - galley.size().y - theme::SPACE_2,
        ),
        galley,
        theme::TEXT_MUTED,
    );
}

fn paint_tag(ui: &Ui, rect: Rect, key: &str, value: &str, key_w: f32) {
    let mut kjob = LayoutJob::single_section(
        key.to_owned(),
        TextFormat::simple(font(&theme::BODY), theme::TEXT_MUTED),
    );
    kjob.wrap.max_width = key_w - theme::SPACE_4;
    kjob.wrap.max_rows = 1;
    kjob.wrap.break_anywhere = true;
    let kg = ui.painter().layout_job(kjob);
    ui.painter().galley(
        pos2(rect.left(), rect.top() + ROW_PAD),
        kg,
        theme::TEXT_MUTED,
    );
    let mut vjob = LayoutJob::single_section(
        value.to_owned(),
        TextFormat::simple(font(&theme::DATA), theme::TEXT),
    );
    vjob.wrap.max_width = rect.width() - key_w;
    vjob.wrap.break_anywhere = true;
    let vg = ui.painter().layout_job(vjob);
    ui.painter().galley(
        pos2(rect.left() + key_w, rect.top() + ROW_PAD),
        vg,
        theme::TEXT,
    );
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(theme::STROKE, theme::AP_METER_TRACK),
    );
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let tab = &cx.vm.tabs.metadata;
    // FIND and COPY AS JSON.
    let bar_h = theme::CONTROL_H;
    let copy_w = ui
        .painter()
        .layout_no_wrap(
            labels::COPY_AS_JSON.to_owned(),
            font(&theme::BUTTON),
            theme::TEXT,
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
            theme::TEXT_MUTED,
        );
        ui.painter().galley(
            list.min + vec2(0.0, theme::SPACE_4),
            galley,
            theme::TEXT_MUTED,
        );
        return;
    }
    let key_w = list.width() * KEY_FRACTION;
    let value_w = list.width() - key_w - theme::SPACE_4;
    let char_w = ui
        .painter()
        .layout_no_wrap("0".to_owned(), font(&theme::DATA), theme::TEXT)
        .size()
        .x
        .max(1.0);
    let per_line = (value_w / char_w).floor() as usize;
    let height = |item: &Item| match *item {
        Item::Group(_) => HEADER_HEIGHT,
        Item::Tag(g, t) => tag_height(&tab.groups[g].tags[t].1, per_line),
    };
    let total: f32 = items.iter().map(height).sum();

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(list);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_viewport(&mut child, |ui, viewport| {
            ui.set_width(list.width());
            let (area, _) = ui.allocate_exact_size(vec2(list.width(), total), egui::Sense::hover());
            let mut y = 0.0;
            for item in &items {
                let h = height(item);
                if y + h >= viewport.top() && y <= viewport.bottom() {
                    let row = Rect::from_min_size(area.min + vec2(0.0, y), vec2(area.width(), h));
                    match *item {
                        Item::Group(g) => paint_group(ui, row, &tab.groups[g]),
                        Item::Tag(g, t) => {
                            let (key, value) = &tab.groups[g].tags[t];
                            paint_tag(ui, row, key, value, key_w);
                        }
                    }
                }
                y += h;
            }
        });
}

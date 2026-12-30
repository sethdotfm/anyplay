//! The fact strip under the top bar (SPEC 7.9): eight header facts, each a press to its tab.

use crate::action::Action;
use crate::caution;
use crate::labels;
use crate::model::{FactId, FactValue, Session, Tab};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::{focus_ring, font};
use egui::{
    Color32, CornerRadius, CursorIcon, Key, PointerButton, Rect, Role, Sense, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};

const ROW_GAP: f32 = theme::SPACE_2;
/// Between the caption and its tag, so two long words never touch.
const TAG_GAP: f32 = theme::SPACE_2;
/// Between two tags: the vertical rule with its gap on each side.
const TAG_RULE_GAP: f32 = 2.0 * theme::RULE_GAP + theme::RULE_WIDTH;
const DASHES: &str = "--";

/// The eight cells in `FactId::ALL` order. CODEC takes the width the others leave.
pub fn cell_rects(strip: Rect) -> [Rect; 8] {
    let pad = theme::FACT_CELL_PAD_X;
    let fixed: f32 = theme::FACT_CELL_WIDTHS.iter().sum();
    // CODEC takes the strip's end padding into its cell, so its hover fill keeps a margin too.
    let codec = (strip.width() - pad - fixed).max(0.0);
    let mut x = strip.left();
    let mut out = [Rect::NOTHING; 8];
    for (i, rect) in out.iter_mut().enumerate() {
        let w = if i == 0 {
            codec
        } else {
            theme::FACT_CELL_WIDTHS[i - 1]
        };
        *rect = Rect::from_min_size(pos2(x, strip.top()), vec2(w, strip.height()));
        x += w;
    }
    out
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let empty = cx.vm.session == Session::Empty;
    let enabled = ui.is_enabled() && !empty;
    let pad = theme::FACT_CELL_PAD_X;
    let top =
        rect.center().y - (theme::FACT_CAPTION_HEIGHT + ROW_GAP + theme::FACT_VALUE_HEIGHT) / 2.0;
    for (i, (id, cell_rect)) in FactId::ALL.into_iter().zip(cell_rects(rect)).enumerate() {
        let cell = cx.vm.fact_strip.cell(id);
        let response = ui.interact(
            cell_rect,
            ui.scope_id().with(("fact", id as u8)),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, id.label()));
        // The AUDIO value names the active track in short; the hover gives its full name.
        let response = match audio_hover(cx, id) {
            Some(text) if enabled => response.on_hover_text(text),
            _ => response,
        };
        let hovered = enabled && response.hovered();
        if hovered {
            ui.painter()
                .rect_filled(cell_rect, CornerRadius::ZERO, theme::now().surface_hover);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let left = cell_rect.left() + pad;
        let right = cell_rect.right() - pad;

        let caption_color = if enabled {
            theme::now().text_muted
        } else {
            theme::now().text_disabled
        };
        let caption =
            ui.painter()
                .layout_no_wrap(id.label().to_owned(), font(&theme::LABEL), caption_color);
        let caption_width = caption.size().x;
        ui.painter().galley(pos2(left, top), caption, caption_color);

        let caption_end = left + caption_width;
        // Tags stack from the right end of the caption row. A tag that would reach the caption
        // is left out, unless it is a caution or SLOW word, which the operator must see.
        let mut tag_right = right;
        // The OVERRIDE tag has an X at its right: one press gives the tags of the file back.
        let auto = (enabled && cell.tags.iter().any(|t| t.text == labels::OVERRIDE))
            .then(|| auto_rect(cell_rect));
        if let Some(x) = auto {
            color_auto(ui, cx, x);
            tag_right = x.left();
        }
        let mut first = true;
        let mut cc_tag = None;
        for tag in cell.tags.iter().rev() {
            let must_show = caution::color(&tag.text).is_some() || tag.text == labels::SLOW;
            let color = if !enabled {
                theme::now().text_disabled
            } else if tag.text == labels::SLOW {
                theme::now().status_error
            } else {
                caution::color(&tag.text).unwrap_or(theme::now().text_muted)
            };
            let galley = ui
                .painter()
                .layout_no_wrap(tag.text.clone(), font(&theme::TAG), color);
            let fits = |x: f32| x >= caption_end + TAG_GAP;
            let mut x = tag_right - galley.size().x;
            if !first {
                x -= TAG_RULE_GAP;
            }
            if !fits(x) && !must_show {
                continue;
            }
            if !first {
                if fits(x) {
                    let mid = tag_right - TAG_RULE_GAP / 2.0;
                    let y = top + theme::FACT_CAPTION_HEIGHT / 2.0;
                    let half = theme::RULE_HEIGHT / 2.0;
                    ui.painter().vline(
                        mid.floor() + theme::RULE_WIDTH / 2.0,
                        y - half..=y + half,
                        Stroke::new(theme::RULE_WIDTH, theme::now().edge),
                    );
                } else {
                    // A caution word shows even in a full cell: the rule gives up its room.
                    x += TAG_RULE_GAP - TAG_GAP;
                }
            }
            first = false;
            let y = top + (theme::FACT_CAPTION_HEIGHT - galley.size().y) / 2.0;
            if labels::is_cc_tag(&tag.text) {
                cc_tag = Some(Rect::from_min_size(pos2(x, y), galley.size()));
            }
            ui.painter().galley(pos2(x, y), galley, color);
            tag_right = x;
        }

        let value_font = font(&theme::DATA);
        let value_top = top + theme::FACT_CAPTION_HEIGHT + ROW_GAP;
        let paint_value = |text: &str, color: Color32, x: f32| -> f32 {
            let value = ui
                .painter()
                .layout_no_wrap(text.to_owned(), value_font.clone(), color);
            let y = value_top + (theme::FACT_VALUE_HEIGHT - value.size().y) / 2.0;
            let w = value.size().x;
            ui.painter().galley(pos2(x, y), value, color);
            w
        };
        match &cell.value {
            _ if empty => {
                paint_value(DASHES, theme::now().text_disabled, left);
            }
            FactValue::Text(t) => {
                paint_value(t, theme::now().text, left);
            }
            FactValue::Rate {
                nominal,
                measured,
                slow,
            } => {
                let w = paint_value(nominal, theme::now().text, left);
                let color = match (enabled, slow) {
                    (false, _) => theme::now().text_disabled,
                    (true, true) => theme::now().status_error,
                    (true, false) => theme::now().text_muted,
                };
                paint_value(&labels::measured_rate_suffix(measured), color, left + w);
            }
            FactValue::NotInHeader => {
                paint_value(DASHES, theme::now().status_warn, left);
            }
            FactValue::NoHeader => {
                paint_value(DASHES, theme::now().text_muted, left);
            }
        }

        if i + 1 < FactId::ALL.len() {
            ui.painter().line_segment(
                [
                    pos2(cell_rect.right() - 0.5, rect.top() + theme::SPACE_3),
                    pos2(cell_rect.right() - 0.5, rect.bottom() - theme::SPACE_3),
                ],
                Stroke::new(theme::STROKE, theme::now().edge_soft),
            );
        }
        if enabled && response.has_focus() {
            focus_ring(ui, cell_rect);
        }
        // The press counts when the pointer goes down, as for a tab.
        let pressed = hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
            || enabled
                && response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        if pressed {
            // The CC tag opens the CAPTIONS tab.
            let on_cc = ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| cc_tag.is_some_and(|r| r.expand(theme::SPACE_2).contains(p)));
            let tab = if on_cc { Tab::Captions } else { id.tab() };
            cx.view.tab = tab;
            cx.actions.push(Action::ShowTab(tab));
        }
    }
}

/// The X of the COLOR cell: the glyph box of a button in the top right corner.
pub fn auto_rect(cell: Rect) -> Rect {
    let side = theme::BUTTON_GLYPH_BOX;
    Rect::from_min_size(
        pos2(cell.right() - theme::SPACE_2 - side, cell.top()),
        vec2(side, side),
    )
}

fn color_auto(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let response = ui.interact(rect, ui.scope_id().with("color_auto"), Sense::click());
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, true, labels::ALL_COLOR_TAGS_TO_AUTO));
    let color = if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        theme::now().text
    } else {
        theme::now().status_warn
    };
    let icon = Rect::from_center_size(rect.center(), vec2(1.0, 1.0) * theme::TIMELINE_RESET_ICON);
    let stroke = Stroke::new(theme::STROKE_THICK, color);
    ui.painter()
        .line_segment([icon.left_top(), icon.right_bottom()], stroke);
    ui.painter()
        .line_segment([icon.left_bottom(), icon.right_top()], stroke);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    // On the press, as for the cell under it.
    let pressed = response.hovered()
        && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
        || response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    if pressed {
        cx.actions.push(Action::ColorAuto);
    }
    response.on_hover_text(labels::ALL_COLOR_TAGS_TO_AUTO);
}

/// The AUDIO TRACK list row of the active track, for the AUDIO cell of a file with two or more tracks.
fn audio_hover(cx: &Cx, id: FactId) -> Option<String> {
    if id != FactId::Audio {
        return None;
    }
    let audio = &cx.vm.audio;
    let active = audio.active_track?;
    audio
        .track_choices
        .iter()
        .find(|c| c.pick == active)
        .map(|c| c.text.clone())
}

//! The fault strip of SPEC 7.4: annunciators, warnings first, and "+n MORE" when they do not fit.

use crate::action::Action;
use crate::labels;
use crate::model::{Evidence, Fault, Level};
use crate::shell::Cx;
use crate::theme::{self, Face, TextToken};
use crate::widgets::{focus_ring, font};
use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Key, Order, Pos2, Rect, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

const ANNUNCIATOR_TEXT: TextToken = TextToken {
    face: Face::Next,
    size: 14.0,
    weight: 600,
    letter_spacing: 0.04,
    line_height: None,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Style {
    Off,
    Caution,
    Warning,
}

impl Style {
    /// Fill and text of the annunciator components in DESIGN.md.
    fn colors(self) -> (Color32, Color32, Color32) {
        match self {
            Style::Off => (theme::WINDOW, theme::TEXT_DISABLED, theme::DIVIDER),
            Style::Caution => (
                theme::CAUTION_AMBER,
                theme::ON_CAUTION,
                theme::CAUTION_AMBER,
            ),
            Style::Warning => (theme::WARNING_RED, theme::ON_WARNING, theme::WARNING_RED),
        }
    }
}

impl From<Level> for Style {
    fn from(level: Level) -> Self {
        match level {
            Level::Caution => Style::Caution,
            Level::Warning => Style::Warning,
        }
    }
}

/// Warnings first, then cautions, each group in the order of first occurrence.
pub fn ordered(faults: &[Fault]) -> Vec<&Fault> {
    let mut out: Vec<&Fault> = faults
        .iter()
        .filter(|f| f.level() == Level::Warning)
        .collect();
    out.extend(faults.iter().filter(|f| f.level() == Level::Caution));
    out
}

fn width_of(ui: &Ui, text: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font(&ANNUNCIATOR_TEXT),
        theme::TEXT_PRIMARY,
    );
    galley.size().x + 2.0 * theme::S3
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    /// Number of annunciators shown, from the start of the ordered list.
    pub shown: usize,
    /// Hidden count, which "+n MORE" names. Zero means every fault fits.
    pub hidden: usize,
}

/// `widths` are annunciator widths in order, `more_width(n)` the width of "+n MORE".
pub fn plan(widths: &[f32], more_width: impl Fn(usize) -> f32, avail: f32) -> Plan {
    let gap = theme::S2;
    let total: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    if total <= avail {
        return Plan {
            shown: widths.len(),
            hidden: 0,
        };
    }
    let mut shown = widths.len();
    while shown > 0 {
        shown -= 1;
        let used: f32 = widths[..shown].iter().map(|w| w + gap).sum();
        if used + more_width(widths.len() - shown) <= avail {
            return Plan {
                shown,
                hidden: widths.len() - shown,
            };
        }
    }
    Plan {
        shown: 0,
        hidden: widths.len(),
    }
}

/// An annunciator. Returns true on the frame it is pressed.
fn annunciator(ui: &mut Ui, rect: Rect, text: &str, style: Style, pressable: bool) -> bool {
    let sense = if pressable && ui.is_enabled() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("annunciator", text)), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, pressable, text));
    let (fill, text_color, border) = style.colors();
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::RADIUS_MD as u8);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    let galley = painter.layout_no_wrap(text.to_owned(), font(&ANNUNCIATOR_TEXT), text_color);
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    if pressable && response.has_focus() {
        focus_ring(ui, rect);
    }
    let key = pressable
        && response.has_focus()
        && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    let pointer = pressable
        && response.hovered()
        && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
    if pressable && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    pointer || key
}

fn go_to_evidence(cx: &mut Cx, fault: &Fault) {
    match fault.evidence() {
        Evidence::Time(t) => cx.actions.push(Action::SeekTo(t)),
        Evidence::Tab(tab) => {
            cx.view.tab = tab;
            cx.actions.push(Action::ShowTab(tab));
        }
        Evidence::Nothing => {}
    }
}

/// The width that the whole strip needs with no "+n MORE", so the top bar can leave the rest to the name.
pub fn needed_width(ui: &Ui, faults: &[Fault]) -> f32 {
    if faults.is_empty() {
        return width_of(ui, labels::NO_FAULTS);
    }
    let widths: Vec<f32> = faults.iter().map(|f| width_of(ui, &f.label())).collect();
    widths.iter().sum::<f32>() + theme::S2 * (widths.len() - 1) as f32
}

/// Draws the strip right-aligned so that it ends at `rect.right()`, inside `rect`.
pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let h = theme::ANNUNCIATOR_HEIGHT;
    let top = rect.center().y - h / 2.0;
    if cx.vm.faults.is_empty() {
        let w = width_of(ui, labels::NO_FAULTS);
        let r = Rect::from_min_size(Pos2::new(rect.right() - w, top), Vec2::new(w, h));
        annunciator(ui, r, labels::NO_FAULTS, Style::Off, false);
        return;
    }
    let list = ordered(&cx.vm.faults);
    let labels_: Vec<String> = list.iter().map(|f| f.label()).collect();
    let widths: Vec<f32> = labels_.iter().map(|l| width_of(ui, l)).collect();
    let more_w = |n: usize| width_of(ui, &labels::more(n));
    let plan = plan(&widths, more_w, rect.width());

    let more_label = labels::more(plan.hidden);
    let mut total: f32 =
        widths[..plan.shown].iter().sum::<f32>() + theme::S2 * plan.shown.saturating_sub(1) as f32;
    let more_width = if plan.hidden > 0 {
        width_of(ui, &more_label)
    } else {
        0.0
    };
    if plan.hidden > 0 {
        total += more_width + if plan.shown > 0 { theme::S2 } else { 0.0 };
    }
    let mut x = rect.right() - total;
    for i in 0..plan.shown {
        let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(widths[i], h));
        if annunciator(ui, r, &labels_[i], list[i].level().into(), true) {
            go_to_evidence(cx, list[i]);
        }
        x += widths[i] + theme::S2;
    }
    if plan.hidden > 0 {
        let hidden_level = if list[plan.shown..]
            .iter()
            .any(|f| f.level() == Level::Warning)
        {
            Level::Warning
        } else {
            Level::Caution
        };
        let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(more_width, h));
        if annunciator(ui, r, &more_label, hidden_level.into(), true) {
            cx.view.fault_list_open = !cx.view.fault_list_open;
        }
        if cx.view.fault_list_open {
            full_list(ui, cx, r, &list);
        }
    } else {
        cx.view.fault_list_open = false;
    }
}

/// Every fault in a column under "+n MORE". A press on one goes to its evidence and closes the list.
fn full_list(ui: &mut Ui, cx: &mut Cx, anchor: Rect, list: &[&Fault]) {
    let widest = list
        .iter()
        .map(|f| width_of(ui, &f.label()))
        .fold(0.0, f32::max);
    let pos = Pos2::new(
        anchor.right() - widest - 2.0 * theme::S2,
        anchor.bottom() + theme::S1,
    );
    let mut area_rect = None;
    Area::new(ui.scope_id().with("fault_list"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .pivot(Align2::LEFT_TOP)
        .show(ui.ctx(), |ui| {
            let inner = Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::DIVIDER))
                .corner_radius(CornerRadius::same(theme::RADIUS_MD as u8))
                .inner_margin(theme::S2 as i8)
                .show(ui, |ui| {
                    let mut y = ui.cursor().top();
                    let x = ui.cursor().left();
                    for fault in list {
                        let label = fault.label();
                        let r = Rect::from_min_size(
                            Pos2::new(x, y),
                            Vec2::new(widest, theme::ANNUNCIATOR_HEIGHT),
                        );
                        ui.allocate_rect(r, Sense::hover());
                        if annunciator(ui, r, &label, fault.level().into(), true) {
                            go_to_evidence(cx, fault);
                            cx.view.fault_list_open = false;
                        }
                        y += theme::ANNUNCIATOR_HEIGHT + theme::S2;
                    }
                });
            area_rect = Some(inner.response.rect);
        });
    // A press outside the list and its anchor closes it.
    if let (Some(area), Some(pos)) = (area_rect, ui.input(|i| i.pointer.interact_pos()))
        && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && !area.contains(pos)
        && !anchor.contains(pos)
    {
        cx.view.fault_list_open = false;
    }
}

//! Joined segments: one row of buttons that share their edges, one of them chosen.

use super::{ELLIPSIS, Elide, elide, font};
use crate::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Id, PointerButton, Rect, Role, Sense, Ui, Vec2, WidgetInfo,
    pos2,
};

pub struct Segments<'a> {
    id: Id,
    labels: &'a [&'a str],
    chosen: Option<usize>,
    /// Smallest width of each segment. A label wider than its width widens the segment.
    widths: Option<&'a [f32]>,
    /// Full names, for labels that come from outside AnyPlay.
    names: Option<&'a [&'a str]>,
    small: bool,
}

impl<'a> Segments<'a> {
    /// `id` tells this row from every other one in the same Ui, for example the setting name.
    pub fn new(id: Id, labels: &'a [&'a str]) -> Self {
        Self {
            id,
            labels,
            chosen: None,
            widths: None,
            names: None,
            small: false,
        }
    }

    /// 30 px high with label type, for the SETTINGS rows.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    fn token(&self) -> &'static theme::TextToken {
        if self.small {
            &theme::LABEL
        } else {
            &theme::SEGMENT
        }
    }

    /// Drawn latched.
    pub fn chosen(mut self, chosen: Option<usize>) -> Self {
        self.chosen = chosen;
        self
    }

    pub fn widths(mut self, widths: &'a [f32]) -> Self {
        self.widths = Some(widths);
        self
    }

    /// Cuts a label at its width in place of a wider segment. The entry of `names` is then the
    /// accessible name, and the hover text of a label that does not show it.
    pub fn names(mut self, names: &'a [&'a str]) -> Self {
        self.names = Some(names);
        self
    }

    /// The text of each segment. Names of one family ("SLog3SGamut3.CineTo...") cut to the same
    /// few characters, so those start where they differ from each other.
    fn shown(&self, ui: &Ui, widths: &[f32]) -> Vec<String> {
        /// Kept when one name is the start of another.
        const LEAST: usize = 4;
        let whole = || self.labels.iter().map(|l| l.to_string());
        if self.names.is_none() {
            return whole().collect();
        }
        let cut = |text: &str, width: f32| {
            let room = width - 2.0 * theme::SEGMENT_PAD_X;
            let color = theme::now().text;
            let g = elide(ui, text, self.token(), color, room, Elide::End);
            g.text().to_owned()
        };
        let first: Vec<String> = whole().zip(widths).map(|(l, w)| cut(&l, *w)).collect();
        (0..first.len())
            .map(|i| {
                let label = self.labels[i];
                let shared = (0..first.len())
                    .filter(|j| first[*j] == first[i] && self.labels[*j] != label)
                    .map(|j| {
                        let pairs = label.chars().zip(self.labels[j].chars());
                        pairs.take_while(|(a, b)| a == b).count()
                    })
                    .max();
                let Some(shared) = shared else {
                    return first[i].clone();
                };
                let from = shared.min(label.chars().count().saturating_sub(LEAST));
                let rest: String = label.chars().skip(from).collect();
                cut(&format!("{ELLIPSIS}{rest}"), widths[i])
            })
            .collect()
    }

    /// The width of every segment, the label deciding when it is wider than the minimum.
    pub fn measure(&self, ui: &Ui) -> Vec<f32> {
        self.labels
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let min = self.widths.and_then(|w| w.get(i)).copied().unwrap_or(0.0);
                if self.names.is_some() {
                    return min;
                }
                let natural = ui
                    .painter()
                    .layout_no_wrap(label.to_string(), font(self.token()), theme::now().text)
                    .size()
                    .x;
                min.max(natural + 2.0 * theme::SEGMENT_PAD_X)
            })
            .collect()
    }

    /// Draws the row at the cursor. Returns the index pressed in this frame, or `None`. A press on
    /// the chosen segment is not a change, so it returns `None` too.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let widths = self.measure(ui);
        let shown = self.shown(ui, &widths);
        let enabled = ui.is_enabled();
        let total: f32 = widths.iter().sum();
        let height = if self.small {
            theme::CONTROL_H_SM
        } else {
            theme::CONTROL_H
        };
        let (row, _) = ui.allocate_exact_size(Vec2::new(total, height), Sense::hover());
        let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
        let last = self.labels.len() - 1;
        let mut pressed = None;
        let mut x = row.left();
        let mut slots = Vec::new();
        for (i, (label, width)) in self.labels.iter().zip(&widths).enumerate() {
            let slot = Rect::from_min_size(pos2(x, row.top()), Vec2::new(*width, row.height()));
            x += width;
            let id = self.id.with(i);
            let response = ui.interact(
                slot,
                id,
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let on = self.chosen == Some(i);
            let name = self.names.and_then(|n| n.get(i)).unwrap_or(label);
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, *name));
            let hovered = enabled && response.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if hovered && !on && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
                pressed = Some(i);
            }
            slots.push((
                slot,
                on,
                hovered,
                response.is_pointer_button_down_on(),
                enabled && response.has_focus(),
            ));
            if name != label {
                response.on_hover_text(*name);
            }
        }
        // The chosen segment draws last, so its border covers the shared edge.
        let order = (0..slots.len())
            .filter(|i| self.chosen != Some(*i))
            .chain(self.chosen.filter(|c| *c < slots.len()));
        for i in order {
            let (slot, on, hovered, held, focused) = slots[i];
            let outer = CornerRadius {
                nw: if i == 0 { radius.nw } else { 0 },
                sw: if i == 0 { radius.sw } else { 0 },
                ne: if i == last { radius.ne } else { 0 },
                se: if i == last { radius.se } else { 0 },
            };
            // The next segment starts 1 px inside this one's border, so the edge is 1 px.
            let paint = if i == 0 {
                slot
            } else {
                Rect::from_min_max(pos2(slot.left() - 1.0, slot.top()), slot.max)
            };
            let (fill, border, text) = if !enabled {
                (
                    theme::now().surface_control,
                    theme::now().edge,
                    theme::now().text_disabled,
                )
            } else if on {
                (
                    theme::now().latch,
                    theme::now().latch,
                    theme::now().text_on_latch,
                )
            } else {
                let fill = if hovered || held {
                    theme::now().surface_hover
                } else {
                    theme::now().surface_control
                };
                let border: Color32 = if held {
                    theme::now().text
                } else {
                    theme::now().edge
                };
                (fill, border, theme::now().text)
            };
            let painter = ui.painter();
            painter.rect_filled(paint, outer, fill);
            crate::widgets::border(painter, paint, outer, border);
            let galley = painter.layout_no_wrap(shown[i].clone(), font(self.token()), text);
            painter.galley(slot.center() - galley.size() / 2.0, galley, text);
            if focused {
                super::focus_ring(ui, slot);
            }
        }
        pressed
    }
}

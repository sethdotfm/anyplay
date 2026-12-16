//! The one menu: a list of buttons under or over its anchor that scrolls when it does not fit.

use super::button::{Button, Size};
use crate::theme;
use egui::style::{ScrollAnimation, ScrollStyle};
use egui::{
    Align2, Area, Context, CornerRadius, Frame, Id, LayerId, Order, PointerButton, Rect,
    ScrollArea, Stroke, Ui, Vec2, pos2, vec2,
};

/// The menu border, inside the menu rect.
const BORDER: f32 = 1.0;
/// Room the solid scroll bar takes from the rows: the bar and its gap to them.
const SCROLL_BAR_ROOM: f32 = theme::SCROLL_BAR_WIDTH + theme::SCROLL_BAR_INSET;

pub struct Item<'a> {
    label: &'a str,
    enabled: bool,
    key_hint: Option<&'a str>,
    detail: Option<&'a str>,
}

impl<'a> Item<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            enabled: true,
            key_hint: None,
            detail: None,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A value at the right end of the row, such as a length.
    pub fn detail(mut self, detail: &'a str) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn key_hint(mut self, key_hint: &'a str) -> Self {
        self.key_hint = Some(key_hint);
        self
    }
}

pub struct Menu<'a> {
    id: Id,
    anchor: Rect,
    items: Vec<Item<'a>>,
    selected: Option<usize>,
    size: Size,
}

pub struct Outcome {
    /// The index of the item pressed in this frame.
    pub chosen: Option<usize>,
    /// Where the menu is, border included.
    pub rect: Rect,
    /// A press landed outside the menu and its anchor. The caller closes the menu.
    pub dismissed: bool,
}

/// The menu rect for content of natural size `content` (border included) next to `anchor`.
/// Below when the content fits there or when below has the most room, else above. Never closer
/// than the margin token to a window edge, so a tall menu gets the room and scrolls.
pub fn place(anchor: Rect, content: Vec2, window: Rect) -> Rect {
    let m = theme::MENU_EDGE_MARGIN;
    let below_top = anchor.bottom() + theme::SPACE_2;
    let above_bottom = anchor.top() - theme::SPACE_2;
    let room_below = (window.bottom() - m - below_top).max(0.0);
    let room_above = (above_bottom - window.top() - m).max(0.0);
    let down = content.y <= room_below || room_below >= room_above;
    let height = content.y.min(if down { room_below } else { room_above });
    let top = if down {
        below_top
    } else {
        above_bottom - height
    };
    let max_width = theme::MENU_MAX_WIDTH.min(window.width() - 2.0 * m).max(0.0);
    let width = content.x.max(anchor.width()).min(max_width);
    let left = anchor
        .left()
        .min(window.right() - m - width)
        .max(window.left() + m);
    Rect::from_min_size(pos2(left, top), vec2(width, height))
}

#[derive(Clone, Default)]
struct Shown {
    pass: u64,
    rects: Vec<Rect>,
}

fn shown_id() -> Id {
    Id::NULL.with("anyplay_menus_shown")
}

/// The menus drawn in the last finished pass, for tests that check a panel uses this widget.
pub fn shown(ctx: &Context) -> Vec<Rect> {
    let s: Shown = ctx.data(|d| d.get_temp(shown_id())).unwrap_or_default();
    if s.pass + 1 == ctx.cumulative_pass_nr() {
        s.rects
    } else {
        Vec::new()
    }
}

impl<'a> Menu<'a> {
    /// `id` names the menu's layer and scroll state, for example `ui.scope_id().with("open_menu")`.
    pub fn new(id: Id, anchor: Rect) -> Self {
        Self {
            id,
            anchor,
            items: Vec::new(),
            selected: None,
            size: Size::Default,
        }
    }

    pub fn items(mut self, items: Vec<Item<'a>>) -> Self {
        self.items = items;
        self
    }

    /// Drawn latched, and in view when the menu opens.
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    /// Row size. Compact rows only where the anchor is compact.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Outcome {
        let ctx = ui.ctx().clone();
        let edge = theme::MENU_PAD + BORDER;
        let gap = theme::SPACE_4;
        let base = self.size.height();
        let pad_x = self.size.pad_x();
        let label_width = |text: &str, wrap: f32| {
            ui.painter()
                .layout(
                    text.to_owned(),
                    super::font(&theme::BUTTON),
                    theme::TEXT,
                    wrap,
                )
                .size()
        };
        let widest = self
            .items
            .iter()
            .map(|item| {
                let detail = item.detail.map_or(0.0, |d| {
                    ui.painter()
                        .layout_no_wrap(d.to_owned(), super::font(&theme::DATA), theme::TEXT)
                        .size()
                        .x
                        + theme::SPACE_5
                });
                label_width(item.label, f32::INFINITY).x + detail
            })
            .fold(0.0, f32::max)
            + 2.0 * pad_x;
        let window = ctx.content_rect();
        // The width follows from the rows alone, so row heights can follow from the width.
        let width = place(self.anchor, vec2(widest + 2.0 * edge, 0.0), window).width();
        // A row wraps when its label is wider than the menu allows (a device name).
        let heights = |row_width: f32| -> Vec<f32> {
            self.items
                .iter()
                .map(|item| {
                    let text = label_width(item.label, (row_width - 2.0 * pad_x).max(1.0));
                    base.max(text.y + 2.0 * theme::SPACE_3)
                })
                .collect()
        };
        let total = |h: &[f32]| h.iter().sum::<f32>() + (h.len() as f32 - 1.0).max(0.0) * gap;
        let mut row_heights = heights(width - 2.0 * edge);
        let mut rows_height = total(&row_heights);
        let natural = vec2(widest + 2.0 * edge, rows_height + 2.0 * edge);
        let mut rect = place(self.anchor, natural, window);
        let scrolls = rect.height() + 0.5 < natural.y;
        if scrolls {
            // The bar takes width from the rows, so they may wrap more.
            row_heights = heights(width - 2.0 * edge - SCROLL_BAR_ROOM);
            rows_height = total(&row_heights);
            let natural = vec2(
                widest + 2.0 * edge + SCROLL_BAR_ROOM,
                rows_height + 2.0 * edge,
            );
            rect = place(self.anchor, natural, window);
        }
        let view_height = (rect.height() - 2.0 * edge).max(0.0);
        let inner_width = (rect.width() - 2.0 * edge).max(0.0);
        let row_width = inner_width - if scrolls { SCROLL_BAR_ROOM } else { 0.0 };

        // Opening is a pass that follows one without this menu.
        let pass = ctx.cumulative_pass_nr();
        let last_key = self.id.with("last_pass");
        let last: Option<u64> = ctx.data(|d| d.get_temp(last_key));
        let opening = !matches!(last, Some(p) if p + 1 == pass || p == pass);
        ctx.data_mut(|d| d.insert_temp(last_key, pass));

        let mut scroll = ScrollArea::vertical()
            .id_salt(self.id.with("scroll"))
            .max_height(view_height)
            .auto_shrink([false, true]);
        if let (true, Some(i)) = (opening, self.selected) {
            // Center the selected row; the scroll area clamps the ends.
            let above: f32 = row_heights[..i].iter().map(|h| h + gap).sum();
            let row_center = above + row_heights[i] / 2.0;
            let max = (rows_height - view_height).max(0.0);
            scroll =
                scroll.vertical_scroll_offset((row_center - view_height / 2.0).clamp(0.0, max));
        }

        // A menu opened from a foreground sheet must draw over that sheet.
        let layer = LayerId::new(Order::Foreground, self.id);
        if ui.layer_id().order == Order::Foreground && ui.layer_id() != layer {
            ctx.set_sublayer(ui.layer_id(), layer);
        }

        let mut chosen = None;
        Area::new(self.id)
            .order(Order::Foreground)
            .fixed_pos(rect.min)
            .pivot(Align2::LEFT_TOP)
            .constrain(false)
            .show(&ctx, |ui| {
                Frame::new()
                    .fill(theme::SURFACE_OVERLAY)
                    .stroke(Stroke::new(BORDER, theme::EDGE_HARD))
                    .shadow(theme::OVERLAY_SHADOW)
                    .corner_radius(CornerRadius::same(theme::RADIUS_PANEL as u8))
                    .inner_margin(theme::MENU_PAD as i8)
                    .show(ui, |ui| {
                        // The area keeps last frame's size as the room for its content, so a menu
                        // that grows while open (a device list refresh) sets its size itself.
                        let size = vec2(inner_width, view_height);
                        ui.set_max_size(size);
                        ui.set_min_size(size);
                        style_scroll_bar(ui);
                        ui.spacing_mut().item_spacing = vec2(gap, gap);
                        scroll.show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(gap, gap);
                            for (i, item) in self.items.iter().enumerate() {
                                let mut button = Button::new(item.label)
                                    .size(self.size)
                                    .width(row_width)
                                    .wrap(true)
                                    .selected(self.selected == Some(i))
                                    .enabled(item.enabled);
                                if let Some(detail) = item.detail {
                                    button = button.detail(detail);
                                }
                                if let Some(hint) = item.key_hint {
                                    button = button.key_hint(hint);
                                }
                                if button.show(ui).pressed {
                                    chosen = Some(i);
                                }
                            }
                        });
                    });
            });

        ctx.data_mut(|d| {
            let s: &mut Shown = d.get_temp_mut_or_default(shown_id());
            if s.pass != pass {
                *s = Shown {
                    pass,
                    rects: Vec::new(),
                };
            }
            s.rects.push(rect);
        });

        let dismissed = chosen.is_none()
            && ctx.input(|i| {
                i.pointer.button_pressed(PointerButton::Primary)
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !rect.contains(p) && !self.anchor.contains(p))
            });
        Outcome {
            chosen,
            rect,
            dismissed,
        }
    }
}

/// The DESIGN.md scroll bar: solid, never floating over the rows, with a grey handle.
fn style_scroll_bar(ui: &mut Ui) {
    ui.spacing_mut().scroll = ScrollStyle {
        bar_width: theme::SCROLL_BAR_WIDTH,
        bar_inner_margin: theme::SCROLL_BAR_INSET,
        bar_outer_margin: 0.0,
        handle_min_length: theme::SPACE_8,
        ..ScrollStyle::solid()
    };
    // DESIGN.md allows no animation but state change.
    ui.style_mut().scroll_animation = ScrollAnimation::none();
    let v = ui.visuals_mut();
    v.extreme_bg_color = theme::SURFACE_BASE;
    let w = &mut v.widgets;
    w.inactive.bg_fill = theme::EDGE;
    w.hovered.bg_fill = theme::TEXT_MUTED;
    w.active.bg_fill = theme::TEXT_MUTED;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
        state.corner_radius = CornerRadius::same(theme::RADIUS_MARK as u8);
    }
}

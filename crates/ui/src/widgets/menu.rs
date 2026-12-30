//! The one menu: a list of buttons under or over its anchor that scrolls when it does not fit.

use super::button::{Button, Size};
use crate::theme;
use egui::emath::easing::quadratic_out;
use egui::style::ScrollAnimation;
use egui::{
    Align2, Area, Context, CornerRadius, Frame, Id, LayerId, Order, PointerButton, Rect,
    ScrollArea, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;

use theme::SCROLL_BAR_ROOM;

pub struct Item<'a> {
    label: &'a str,
    enabled: bool,
    key_hint: Option<&'a str>,
    detail: Option<&'a str>,
    link: bool,
    rule_above: bool,
}

impl<'a> Item<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            enabled: true,
            key_hint: None,
            detail: None,
            link: false,
            rule_above: false,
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

    /// Drawn as link text, not as a raised button.
    pub fn link(mut self) -> Self {
        self.link = true;
        self
    }

    /// A horizontal rule between this row and the one above it.
    pub fn rule_above(mut self, rule: bool) -> Self {
        self.rule_above = rule;
        self
    }

    pub fn key_hint(mut self, key_hint: &'a str) -> Self {
        self.key_hint = Some(key_hint);
        self
    }
}

/// The height between row `i` and the row above it. Link rows have no edges, so they touch.
fn space_above(items: &[Item], i: usize) -> f32 {
    if i == 0 {
        0.0
    } else if items[i].rule_above {
        2.0 * theme::SPACE_4 + theme::STROKE
    } else if items[i].link && items[i - 1].link {
        0.0
    } else {
        theme::SPACE_4
    }
}

/// The rule in the space over `row`.
fn paint_rule(painter: &egui::Painter, row: Rect) {
    painter.hline(
        row.x_range(),
        row.top() - theme::SPACE_4 - theme::STROKE / 2.0,
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
}

pub struct Menu<'a> {
    id: Id,
    anchor: Rect,
    items: Vec<Item<'a>>,
    selected: Option<usize>,
    size: Size,
    focus: Option<usize>,
    filter: egui::EventFilter,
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

/// How much of a menu or panel is on screen, 0 to 1. Opening takes `MENU_OPEN_S` and closing
/// `MENU_CLOSE_S`, from wherever the other motion stopped, so a press during either never waits.
/// Repaints are requested only while the value moves.
pub fn presence(ctx: &Context, id: Id, open: bool) -> f32 {
    let live_key = id.with("live");
    let live = ctx.data(|d| d.get_temp::<bool>(live_key)).unwrap_or(false);
    let v = if open {
        if !live {
            // The first call of an id would start at the target, so seed the animation at 0.
            ctx.animate_value_with_time(id, 0.0, theme::MENU_OPEN_S);
            ctx.data_mut(|d| d.insert_temp(live_key, true));
        }
        ctx.animate_value_with_time(id, 1.0, theme::MENU_OPEN_S)
    } else if live {
        let v = ctx.animate_value_with_time(id, 0.0, theme::MENU_CLOSE_S);
        if v <= 0.0 {
            ctx.data_mut(|d| d.insert_temp(live_key, false));
        }
        v
    } else {
        0.0
    };
    ctx.data_mut(|d| d.insert_temp(id.with("value"), v));
    v
}

/// The last value `presence` gave for `id`.
pub fn presence_value(ctx: &Context, id: Id) -> f32 {
    ctx.data(|d| d.get_temp(id.with("value"))).unwrap_or(0.0)
}

/// Opacity for a presence value.
pub fn fade(presence: f32) -> f32 {
    quadratic_out(presence)
}

/// Offset in px away from the anchor for a presence value: full at 0, none at 1.
pub fn slide(presence: f32) -> f32 {
    (1.0 - fade(presence)) * theme::MENU_SLIDE
}

/// A closed menu, kept to draw its fade-out. The caller stops calling `Menu::show` at once, and
/// this copy draws without taking input.
#[derive(Clone)]
struct Ghost {
    id: Id,
    pass: u64,
    rect: Rect,
    /// +1 when the menu is below its anchor, so it slides up on close.
    below: f32,
    pad_x: f32,
    token: theme::TextToken,
    rows: Vec<GhostRow>,
}

#[derive(Clone)]
struct GhostRow {
    rect: Rect,
    label: String,
    detail: Option<String>,
    selected: bool,
    enabled: bool,
    rule_above: bool,
}

fn ghosts_id() -> Id {
    Id::NULL.with("anyplay_menu_ghosts")
}

/// Registers, once for `ctx`, the end-of-pass drawing of menus that closed.
fn watch_closing(ctx: &Context) {
    let key = Id::NULL.with("anyplay_menu_ghosts_watched");
    if ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key, true));
    ctx.on_end_pass(
        theme::MENU_GHOST_HOOK,
        Arc::new(|ui: &mut Ui| paint_closing(ui.ctx())),
    );
}

fn paint_closing(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    let mut ghosts: Vec<Ghost> = ctx.data(|d| d.get_temp(ghosts_id())).unwrap_or_default();
    ghosts.retain(|g| {
        if g.pass == pass {
            return true;
        }
        let v = presence(ctx, g.id.with("presence"), false);
        if v <= 0.0 {
            return false;
        }
        paint_ghost(ctx, g, v);
        true
    });
    ctx.data_mut(|d| d.insert_temp(ghosts_id(), ghosts));
}

fn paint_ghost(ctx: &Context, g: &Ghost, v: f32) {
    let shift = vec2(0.0, -g.below * slide(v));
    let rect = g.rect.translate(shift);
    let mut painter = ctx.layer_painter(LayerId::new(Order::Foreground, g.id));
    painter.set_opacity(fade(v));
    let radius = CornerRadius::same(theme::RADIUS_PANEL as u8);
    painter.add(theme::now().overlay_shadow().as_shape(rect, radius));
    painter.rect(
        rect,
        radius,
        theme::now().surface_overlay,
        Stroke::new(theme::STROKE, theme::now().shadow_rim),
        StrokeKind::Inside,
    );
    let painter = painter.with_clip_rect(rect);
    for row in &g.rows {
        let row_rect = row.rect.translate(shift);
        if row.rule_above {
            paint_rule(&painter, row_rect);
        }
        let ink = match (row.selected, row.enabled) {
            (true, _) => theme::now().text_on_latch,
            (false, true) => theme::now().text,
            (false, false) => theme::now().text_disabled,
        };
        if row.selected {
            painter.rect_filled(
                row_rect,
                CornerRadius::same(theme::RADIUS_CONTROL as u8),
                theme::now().latch,
            );
        }
        painter.text(
            pos2(row_rect.left() + g.pad_x, row_rect.center().y),
            Align2::LEFT_CENTER,
            &row.label,
            super::font(&g.token),
            ink,
        );
        if let Some(detail) = &row.detail {
            painter.text(
                pos2(row_rect.right() - g.pad_x, row_rect.center().y),
                Align2::RIGHT_CENTER,
                detail,
                super::font(&theme::DATA),
                ink,
            );
        }
    }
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
            focus: None,
            filter: egui::EventFilter::default(),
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

    /// The row that has the keyboard, for a list that the caller moves with the arrows.
    pub fn focus(mut self, row: Option<usize>) -> Self {
        self.focus = row;
        self
    }

    /// The keys that the focused row keeps from egui's own focus moves.
    pub fn filter(mut self, filter: egui::EventFilter) -> Self {
        self.filter = filter;
        self
    }

    /// Row size. Compact rows only where the anchor is compact.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Outcome {
        let ctx = ui.ctx().clone();
        let edge = theme::MENU_PAD + theme::STROKE;
        let base = self.size.height();
        let pad_x = self.size.pad_x();
        let token = self.size.token();
        let label_width = |text: &str, wrap: f32| {
            ui.painter()
                .layout(
                    text.to_owned(),
                    super::font(&token),
                    theme::now().text,
                    wrap,
                )
                .size()
        };
        let detail_width = |item: &Item| {
            item.detail.map_or(0.0, |d| {
                ui.painter()
                    .layout_no_wrap(d.to_owned(), super::font(&theme::DATA), theme::now().text)
                    .size()
                    .x
                    + theme::SPACE_5
            })
        };
        let widest = self
            .items
            .iter()
            .map(|item| label_width(item.label, f32::INFINITY).x + detail_width(item))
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
                    let room = row_width - 2.0 * pad_x - detail_width(item);
                    let text = label_width(item.label, room.max(1.0));
                    base.max(text.y + 2.0 * theme::SPACE_3)
                })
                .collect()
        };
        let spaces: Vec<f32> = (0..self.items.len())
            .map(|i| space_above(&self.items, i))
            .collect();
        let total = |h: &[f32]| h.iter().chain(&spaces).sum::<f32>();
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
            let above: f32 = row_heights[..i].iter().chain(&spaces[..=i]).sum();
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

        watch_closing(&ctx);
        let presence_id = self.id.with("presence");
        let v = presence(&ctx, presence_id, true);
        // Opens from the anchor: below it the menu starts higher, above it lower.
        let below = if rect.center().y >= self.anchor.center().y {
            1.0
        } else {
            -1.0
        };
        let mut chosen = None;
        let mut scroll_y = 0.0;
        Area::new(self.id)
            .order(Order::Foreground)
            .fixed_pos(rect.min + vec2(0.0, -below * slide(v)))
            .pivot(Align2::LEFT_TOP)
            .constrain(false)
            .show(&ctx, |ui| {
                ui.multiply_opacity(fade(v));
                Frame::new()
                    .fill(theme::now().surface_overlay)
                    .stroke(Stroke::new(theme::STROKE, theme::now().shadow_rim))
                    .shadow(theme::now().overlay_shadow())
                    .corner_radius(CornerRadius::same(theme::RADIUS_PANEL as u8))
                    .inner_margin(theme::MENU_PAD as i8)
                    .show(ui, |ui| {
                        // The area keeps last frame's size as the room for its content, so a menu
                        // that grows while open (a device list refresh) sets its size itself.
                        let size = vec2(inner_width, view_height);
                        ui.set_max_size(size);
                        ui.set_min_size(size);
                        style_scroll_bar(ui);
                        let shown = scroll.show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            // The scroll area clips the focus ring of the first and last row.
                            if !scrolls {
                                ui.set_clip_rect(ui.clip_rect().expand(theme::MENU_PAD));
                            }
                            for (i, item) in self.items.iter().enumerate() {
                                ui.add_space(spaces[i]);
                                let mut button = Button::new(item.label)
                                    .size(self.size)
                                    .width(row_width)
                                    .wrap(true)
                                    .selected(self.selected == Some(i))
                                    .enabled(item.enabled)
                                    .link(item.link);
                                if let Some(detail) = item.detail {
                                    button = button.detail(detail);
                                }
                                if let Some(hint) = item.key_hint {
                                    button = button.key_hint(hint);
                                }
                                let out = button.show(ui);
                                if item.rule_above {
                                    paint_rule(ui.painter(), out.response.rect);
                                }
                                if out.pressed {
                                    chosen = Some(i);
                                }
                                if self.focus == Some(i) {
                                    out.response.request_focus();
                                    out.response.scroll_to_me(None);
                                    let id = out.response.id;
                                    ui.memory_mut(|m| m.set_focus_lock_filter(id, self.filter));
                                }
                            }
                        });
                        scroll_y = shown.state.clamped_offset().y;
                    });
            });

        let mut top = rect.top() + edge - scroll_y;
        let rows = self
            .items
            .iter()
            .zip(&row_heights)
            .enumerate()
            .map(|(i, (item, h))| {
                top += spaces[i];
                let row = Rect::from_min_size(pos2(rect.left() + edge, top), vec2(row_width, *h));
                top += h;
                GhostRow {
                    rect: row,
                    label: item.label.to_owned(),
                    detail: item.detail.map(str::to_owned),
                    selected: self.selected == Some(i),
                    enabled: item.enabled,
                    rule_above: item.rule_above,
                }
            })
            .collect();
        let ghost = Ghost {
            id: self.id,
            pass,
            rect,
            below,
            pad_x,
            token,
            rows,
        };
        ctx.data_mut(|d| {
            let list: &mut Vec<Ghost> = d.get_temp_mut_or_default(ghosts_id());
            match list.iter_mut().find(|g| g.id == ghost.id) {
                Some(slot) => *slot = ghost,
                None => list.push(ghost),
            }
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
    ui.spacing_mut().scroll = theme::scroll_style();
    // DESIGN.md allows no animation but state change.
    ui.style_mut().scroll_animation = ScrollAnimation::none();
    let v = ui.visuals_mut();
    v.extreme_bg_color = theme::now().surface_base;
    let w = &mut v.widgets;
    w.inactive.bg_fill = theme::now().edge;
    w.hovered.bg_fill = theme::now().text_muted;
    w.active.bg_fill = theme::now().text_muted;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
        state.corner_radius = CornerRadius::same(theme::RADIUS_MARK as u8);
    }
}

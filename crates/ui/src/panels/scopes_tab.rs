//! The SCOPES tab (SPEC 7.16) and the painting that the picture overlay shares with it. The scope
//! shows the displayed frame: the data comes from `app`, already binned by `anyplay-scopes`.
//! The plot is a dark well in both themes. MONO traces are grey; COLOR traces take picture colors,
//! never the status colors, so a scope still carries no state.

use crate::action::Action;
use crate::dock::{self, Source};
use crate::labels;
use crate::model::{ScopesView, Session, Tab};
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::segment::Segments;
use crate::widgets::{border, text};
use crate::workspace::Unit;
use anyplay_scopes::{
    Histogram, LEVELS, Parade, Scale, ScopeData, ScopeKind, Target, TraceMode, VECTOR_SIZE,
    Vectorscope, Waveform, graticule, skin_tone_line,
};
use egui::{
    ColorImage, CornerRadius, Id, Pos2, Rect, Shape, Stroke, TextureOptions, Ui, pos2, vec2,
};

/// The least height of one scope in the tab.
pub const HEIGHT: f32 = 220.0;
/// The least height of a scope when two or more share the tab: the scales still read.
pub const CELL_MIN_HEIGHT: f32 = 156.0;
/// Left and right margin of the plot: three digits of a scale label.
const SIDE: f32 = 36.0;
/// The row for the unit captions over the plot.
const TOP: f32 = 16.0;
/// The IRE ticks of a waveform.
const IRE_TICKS: [f32; 6] = [0.0, 20.0, 40.0, 60.0, 80.0, 100.0];
/// The bins of a histogram axis.
const LEVEL_TICKS: [usize; 5] = [0, 64, 128, 192, LEVELS - 1];

/// The kinds in the order of the name row.
pub const KINDS: [ScopeKind; 4] = ScopeKind::ALL;

/// The trace modes in the order of the segment row.
pub const MODES: [TraceMode; 2] = [TraceMode::Color, TraceMode::Mono];

pub fn mode_label(mode: TraceMode) -> &'static str {
    match mode {
        TraceMode::Color => labels::SCOPE_COLOR,
        TraceMode::Mono => labels::SCOPE_MONO,
    }
}

pub fn kind_label(kind: ScopeKind) -> &'static str {
    match kind {
        ScopeKind::Waveform => labels::WAVEFORM,
        ScopeKind::Parade => labels::PARADE,
        ScopeKind::Vectorscope => labels::VECTOR,
        ScopeKind::Histogram => labels::HISTOGRAM,
    }
}

fn caption(ui: &Ui, pos: Pos2, s: &str) -> Rect {
    text(ui, pos, s, &theme::METER_SCALE, theme::now().text_muted)
}

/// A caption inside the well: its color does not follow the theme, as the well does not.
fn well_caption(ui: &Ui, pos: Pos2, s: &str) -> Rect {
    text(ui, pos, s, &theme::METER_SCALE, theme::AP_SCOPE_TEXT)
}

fn well(ui: &Ui, plot: Rect) {
    ui.painter()
        .rect_filled(plot, CornerRadius::ZERO, theme::AP_SCOPE_WELL);
}

fn caption_right(ui: &Ui, right: f32, top: f32, s: &str) {
    let width = ui
        .painter()
        .layout_no_wrap(
            s.to_owned(),
            crate::widgets::font(&theme::METER_SCALE),
            theme::now().text_muted,
        )
        .size()
        .x;
    caption(ui, pos2(right - width, top), s);
}

fn picture_of(ui: &Ui, id: Id, image: ColorImage, rect: Rect) {
    let handle =
        ui.ctx()
            .load_texture_cached(format!("{id:?}"), id, image, TextureOptions::NEAREST);
    ui.painter().add(Shape::image(
        handle.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        theme::SCOPE_TEXTURE_TINT,
    ));
}

/// The color of a waveform trace: grey, one fixed color (a parade part), or the mean pixel color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    Mono,
    Fixed(egui::Color32),
    Mean,
}

/// The waveform as a texture: row 0 is the top of the scope, the highest level.
pub fn waveform_image(w: &Waveform, tint: Tint) -> ColorImage {
    let max = w.max_count();
    let mut pixels = Vec::with_capacity(w.columns * LEVELS);
    for row in 0..LEVELS {
        let level = LEVELS - 1 - row;
        for column in 0..w.columns {
            let count = w.count(column, level);
            pixels.push(match tint {
                Tint::Mono => theme::scope_trace(count, max),
                Tint::Fixed(c) => theme::scope_trace_in(c, count, max),
                Tint::Mean => match w.mean_rgb(column, level) {
                    Some(mean) => theme::scope_trace_mean(mean, count, max),
                    None => theme::scope_trace(count, max),
                },
            });
        }
    }
    ColorImage::new([w.columns, LEVELS], pixels)
}

/// The hue of each vectorscope bin, by `y * VECTOR_SIZE + x`. Made once: it depends only on the
/// position, and a fresh one each frame would cost a millisecond or more.
fn vector_hues() -> &'static [egui::Color32] {
    static HUES: std::sync::OnceLock<Vec<egui::Color32>> = std::sync::OnceLock::new();
    HUES.get_or_init(|| {
        let at = |i: usize| i as f32 / (VECTOR_SIZE - 1) as f32 - 0.5;
        (0..VECTOR_SIZE * VECTOR_SIZE)
            .map(|i| theme::scope_hue(at(i % VECTOR_SIZE), at(i / VECTOR_SIZE)))
            .collect()
    })
}

/// The vectorscope as a texture: row 0 is the top, the most red (largest Cr).
pub fn vector_image(v: &Vectorscope, mode: TraceMode) -> ColorImage {
    let max = v.max_count();
    let mut pixels = Vec::with_capacity(VECTOR_SIZE * VECTOR_SIZE);
    for row in 0..VECTOR_SIZE {
        let cr = VECTOR_SIZE - 1 - row;
        for x in 0..VECTOR_SIZE {
            let count = v.count(x, cr);
            pixels.push(match mode {
                TraceMode::Mono => theme::scope_trace(count, max),
                TraceMode::Color if count == 0 => theme::scope_trace(0, max),
                TraceMode::Color => {
                    theme::scope_trace_in(vector_hues()[cr * VECTOR_SIZE + x], count, max)
                }
            });
        }
    }
    ColorImage::new([VECTOR_SIZE, VECTOR_SIZE], pixels)
}

/// The R, G and B parts of the parade and the histogram, in `mode`, and LUMA.
pub fn part_colors(mode: TraceMode) -> [egui::Color32; 3] {
    match mode {
        TraceMode::Mono => [theme::AP_METER_RMS; 3],
        TraceMode::Color => [
            theme::AP_SCOPE_RED,
            theme::AP_SCOPE_GREEN,
            theme::AP_SCOPE_BLUE,
        ],
    }
}

fn hline(ui: &Ui, plot: Rect, y: f32) {
    ui.painter().line_segment(
        [pos2(plot.left(), y), pos2(plot.right(), y)],
        Stroke::new(theme::STROKE, theme::AP_SCOPE_GRID),
    );
}

/// The IRE scale on the left, the code value scale on the right, and the unit over each.
fn level_axes(ui: &Ui, rect: Rect, plot: Rect, scale: Scale) {
    caption(
        ui,
        pos2(rect.left() + theme::SPACE_2, rect.top() + theme::SPACE_1),
        labels::IRE,
    );
    caption_right(
        ui,
        rect.right() - theme::SPACE_2,
        rect.top() + theme::SPACE_1,
        labels::CODE,
    );
    for ire in IRE_TICKS {
        let y = plot.bottom() - ire / 100.0 * plot.height();
        hline(ui, plot, y);
        let label = format!("{ire:.0}");
        caption(ui, pos2(rect.left() + theme::SPACE_2, y - 6.0), &label);
        caption_right(
            ui,
            rect.right() - theme::SPACE_2,
            y - 6.0,
            &scale.code_at_ire(ire).to_string(),
        );
    }
}

/// The plot of a waveform or a parade: the well inside the scale margins.
pub fn level_plot(rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(rect.left() + SIDE, rect.top() + TOP + theme::SPACE_3),
        pos2(rect.right() - SIDE, rect.bottom() - theme::SPACE_3),
    )
}

fn paint_waveform(ui: &Ui, rect: Rect, w: Option<&Waveform>, s: &ScopesView, id: Id) {
    let plot = level_plot(rect);
    well(ui, plot);
    level_axes(ui, rect, plot, Scale::new(s.range));
    if let Some(w) = w {
        let tint = match s.mode {
            TraceMode::Mono => Tint::Mono,
            TraceMode::Color => Tint::Mean,
        };
        picture_of(ui, id, waveform_image(w, tint), plot);
    }
}

fn paint_parade(ui: &Ui, rect: Rect, p: Option<&Parade>, s: &ScopesView, id: Id) {
    let plot = level_plot(rect);
    well(ui, plot);
    level_axes(ui, rect, plot, Scale::new(s.range));
    let colors = part_colors(s.mode);
    let slot = plot.width() / 3.0;
    let names = [labels::SCOPE_RED, labels::SCOPE_GREEN, labels::SCOPE_BLUE];
    for (i, name) in names.into_iter().enumerate() {
        let part = Rect::from_min_size(
            pos2(plot.left() + i as f32 * slot, plot.top()),
            vec2(slot, plot.height()),
        );
        caption(
            ui,
            pos2(part.center().x - 3.0, rect.top() + theme::SPACE_1),
            name,
        );
        if i > 0 {
            ui.painter().line_segment(
                [part.left_top(), part.left_bottom()],
                Stroke::new(theme::STROKE, theme::AP_SCOPE_GRID),
            );
        }
        if let Some(p) = p {
            let w = [&p.r, &p.g, &p.b][i];
            let tint = match s.mode {
                TraceMode::Mono => Tint::Mono,
                TraceMode::Color => Tint::Fixed(colors[i]),
            };
            picture_of(ui, id.with(i), waveform_image(w, tint), part);
        }
    }
}

fn target_name(t: Target) -> &'static str {
    match t {
        Target::Red => labels::SCOPE_RED,
        Target::Yellow => labels::SCOPE_YELLOW,
        Target::Green => labels::SCOPE_GREEN,
        Target::Cyan => labels::SCOPE_CYAN,
        Target::Blue => labels::SCOPE_BLUE,
        Target::Magenta => labels::SCOPE_MAGENTA,
    }
}

fn paint_vector(ui: &Ui, rect: Rect, v: Option<&Vectorscope>, s: &ScopesView, id: Id) {
    let side = rect.width().min(rect.height()) - 2.0 * theme::SPACE_3;
    let plot = Rect::from_center_size(rect.center(), vec2(side, side));
    let at = |cb: f32, cr: f32| pos2(plot.center().x + cb * side, plot.center().y - cr * side);
    // The target names and the legend sit around the circle, so the well fills the frame.
    well(ui, rect.shrink(theme::SPACE_1));
    let p = ui.painter();
    let edge = Stroke::new(theme::STROKE, theme::AP_SCOPE_GRID);
    p.circle_stroke(plot.center(), side / 2.0, edge);
    p.line_segment([plot.center_top(), plot.center_bottom()], edge);
    p.line_segment([plot.left_center(), plot.right_center()], edge);
    if let Some(v) = v {
        picture_of(ui, id, vector_image(v, s.mode), plot);
    }
    for mark in graticule(s.matrix) {
        let half = if mark.percent == 100 { 5.0 } else { 3.0 };
        p.rect_stroke(
            Rect::from_center_size(at(mark.cb, mark.cr), vec2(2.0 * half, 2.0 * half)),
            CornerRadius::ZERO,
            Stroke::new(theme::STROKE, theme::AP_SCOPE_MARK),
            egui::StrokeKind::Middle,
        );
        if mark.percent == 100 {
            let name = target_name(mark.target);
            let pos = at(mark.cb, mark.cr) + vec2(half + 2.0, -6.0);
            well_caption(ui, pos, name);
        }
    }
    let skin = skin_tone_line();
    p.line_segment(
        [plot.center(), at(skin.cb, skin.cr)],
        Stroke::new(theme::STROKE_THICK, theme::AP_SCOPE_MARK),
    );
    well_caption(ui, at(skin.cb, skin.cr) + vec2(4.0, -2.0), labels::SKIN);
    // What the two boxes mean.
    well_caption(
        ui,
        pos2(rect.left() + theme::SPACE_2, rect.bottom() - 30.0),
        labels::PERCENT_75,
    );
    well_caption(
        ui,
        pos2(rect.left() + theme::SPACE_2, rect.bottom() - 17.0),
        labels::PERCENT_100,
    );
}

/// The plot of a histogram: the well over the code value axis.
pub fn histogram_plot(rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(rect.left() + SIDE, rect.top() + theme::SPACE_3),
        pos2(rect.right() - SIDE, rect.bottom() - TOP - theme::SPACE_3),
    )
}

fn paint_histogram(ui: &Ui, rect: Rect, h: Option<&Histogram>, s: &ScopesView) {
    let scale = Scale::new(s.range);
    let plot = histogram_plot(rect);
    well(ui, plot);
    let [r, g, b] = part_colors(s.mode);
    let strips = [
        (labels::LUMA, h.map(|h| &h.luma), theme::AP_METER_HOLD),
        (labels::SCOPE_RED, h.map(|h| &h.r), r),
        (labels::SCOPE_GREEN, h.map(|h| &h.g), g),
        (labels::SCOPE_BLUE, h.map(|h| &h.b), b),
    ];
    let strip_h = plot.height() / strips.len() as f32;
    for (i, (name, bins, color)) in strips.into_iter().enumerate() {
        let strip = Rect::from_min_size(
            pos2(plot.left(), plot.top() + i as f32 * strip_h),
            vec2(plot.width(), strip_h),
        );
        caption(ui, pos2(rect.left() + theme::SPACE_2, strip.top()), name);
        hline(ui, strip, strip.bottom());
        let Some(bins) = bins else { continue };
        let max = bins.iter().copied().max().unwrap_or(0).max(1) as f32;
        let bar = strip.width() / LEVELS as f32;
        for (level, count) in bins.iter().enumerate() {
            if *count == 0 {
                continue;
            }
            let height = (*count as f32 / max).sqrt() * (strip_h - 2.0);
            let x = strip.left() + level as f32 * bar;
            ui.painter().rect_filled(
                Rect::from_min_max(
                    pos2(x, strip.bottom() - height),
                    pos2(x + bar.max(1.0), strip.bottom()),
                ),
                CornerRadius::ZERO,
                color,
            );
        }
    }
    let axis_y = plot.bottom() + theme::SPACE_1;
    caption(ui, pos2(rect.left() + theme::SPACE_2, axis_y), labels::CODE);
    for level in LEVEL_TICKS {
        let x = plot.left() + (level as f32 + 0.5) / LEVELS as f32 * plot.width();
        let label = scale.code_at_level(level).to_string();
        let width = ui
            .painter()
            .layout_no_wrap(
                label.clone(),
                crate::widgets::font(&theme::METER_SCALE),
                theme::now().text_muted,
            )
            .size()
            .x;
        // The ends of the axis stay inside the plot.
        let left = (x - width / 2.0).clamp(plot.left(), plot.right() - width);
        caption(ui, pos2(left, axis_y), &label);
    }
}

/// Where the scopes that are on go in the tab: one fills `area`, two stack, three or four make a
/// 2 x 2 grid in the order of the name row (three leave the last cell empty).
pub fn cells(area: Rect, count: usize) -> Vec<Rect> {
    let gap = theme::SPACE_2;
    match count {
        0 => Vec::new(),
        1 => vec![area],
        2 => {
            let h = (area.height() - gap) / 2.0;
            (0..2)
                .map(|i| {
                    Rect::from_min_size(
                        pos2(area.left(), area.top() + i as f32 * (h + gap)),
                        vec2(area.width(), h),
                    )
                })
                .collect()
        }
        n => {
            let size = vec2((area.width() - gap) / 2.0, (area.height() - gap) / 2.0);
            (0..n.min(4))
                .map(|i| {
                    let (col, row) = ((i % 2) as f32, (i / 2) as f32);
                    Rect::from_min_size(
                        pos2(
                            area.left() + col * (size.x + gap),
                            area.top() + row * (size.y + gap),
                        ),
                        size,
                    )
                })
                .collect()
        }
    }
}

/// The least height of the tab's scope area for `count` scopes.
pub fn area_min_height(count: usize) -> f32 {
    match count {
        0 | 1 => HEIGHT,
        _ => 2.0 * CELL_MIN_HEIGHT + theme::SPACE_2,
    }
}

/// Each scope of `kinds` in its cell of `cells`.
pub fn paint_all(ui: &Ui, cells: &[Rect], s: &ScopesView, kinds: &[ScopeKind], id: Id) {
    for (kind, cell) in kinds.iter().zip(cells) {
        paint(ui, *cell, s, *kind, id.with(kind));
    }
}

/// Paints one scope in `rect`: its frame, its axes with their units, and the data if there is any.
/// `id` is unique for each place that paints, so the textures do not fight over a name.
pub fn paint(ui: &Ui, rect: Rect, s: &ScopesView, kind: ScopeKind, id: Id) {
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    ui.painter()
        .rect_filled(rect, radius, theme::now().surface_base);
    border(ui.painter(), rect, radius, theme::now().edge_soft);
    let data = s.data_of(kind);
    match kind {
        ScopeKind::Waveform => paint_waveform(
            ui,
            rect,
            match data {
                Some(ScopeData::Waveform(w)) => Some(w),
                _ => None,
            },
            s,
            id,
        ),
        ScopeKind::Parade => paint_parade(
            ui,
            rect,
            match data {
                Some(ScopeData::Parade(p)) => Some(p),
                _ => None,
            },
            s,
            id,
        ),
        ScopeKind::Vectorscope => paint_vector(
            ui,
            rect,
            match data {
                Some(ScopeData::Vectorscope(v)) => Some(v),
                _ => None,
            },
            s,
            id,
        ),
        ScopeKind::Histogram => paint_histogram(
            ui,
            rect,
            match data {
                Some(ScopeData::Histogram(h)) => Some(h),
                _ => None,
            },
            s,
        ),
    }
}

/// One scope that left the tab, in its own place. `rect` is the whole unit.
pub fn show_unit(ui: &mut Ui, cx: &mut Cx, kind: ScopeKind, rect: Rect) {
    let inner = rect.shrink2(vec2(theme::SPACE_5, theme::SPACE_4));
    let id = ui.scope_id().with("scope_unit");
    paint(ui, inner, &cx.vm.scopes, kind, id);
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let vm = cx.vm;
    let s = &vm.scopes;
    // A scope that left the tab has its own place. Its name brings it back.
    let out: Vec<ScopeKind> = KINDS
        .into_iter()
        .filter(|k| !cx.view.workspace.in_scopes_tab(*k))
        .collect();
    let here: Vec<ScopeKind> = s
        .kinds
        .iter()
        .copied()
        .filter(|k| !out.contains(k))
        .collect();
    let window = dock::viewport_id(Unit::Tab(Tab::Scopes));
    let source = if ui.ctx().viewport_id() == window {
        Source::Floating(Unit::Tab(Tab::Scopes))
    } else {
        Source::Main
    };
    scrolled(ui, rect, |ui| {
        // Toggles: any set of scopes can be on, but not none.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::SPACE_1;
            for kind in KINDS {
                let is_out = out.contains(&kind);
                let on = s.is_on(kind) && !is_out;
                let pressed = Button::new(kind_label(kind))
                    .size(Size::Compact)
                    .selected(on)
                    .show(ui)
                    .pressed;
                if pressed && is_out {
                    if dock::put_back(cx, Unit::Scope(kind)) {
                        cx.actions.push(Action::WorkspaceChanged);
                    }
                } else if pressed && s.toggled(kind) != s.kinds {
                    cx.actions.push(Action::ToggleScopeKind(kind));
                }
            }
        });
        ui.add_space(theme::SPACE_2);
        ui.horizontal(|ui| {
            let names: Vec<&str> = MODES.iter().map(|m| mode_label(*m)).collect();
            let chosen = MODES.iter().position(|m| *m == s.mode);
            if let Some(i) = Segments::new(ui.scope_id().with("scope_mode"), &names)
                .chosen(chosen)
                .show(ui)
            {
                cx.actions.push(Action::SetScopeMode(MODES[i]));
            }
            ui.add_space(theme::SPACE_2);
            let toggled = Button::new(labels::OVERLAY)
                .size(Size::Compact)
                .selected(s.overlay)
                .key_hint(labels::KEY_S)
                .show(ui)
                .pressed;
            if toggled {
                cx.actions.push(Action::SetScopeOverlay(!s.overlay));
            }
        });
        ui.add_space(theme::SPACE_2);
        super::view_aids::controls(ui, cx);
        ui.add_space(theme::SPACE_2);
        // The scopes fill the rest of the drawer, and scroll when it is too short for them.
        let rest = rect.bottom() - ui.cursor().top() - theme::SPACE_2;
        let height = rest.max(area_min_height(here.len()));
        let (area, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
        let cells = cells(area, here.len());
        paint_all(ui, &cells, s, &here, ui.scope_id().with("scope_tab"));
        // Fullscreen has no docked units, so there is nowhere to drag to.
        if !(cx.vm.fullscreen && cx.vm.session != Session::Empty) {
            for (kind, cell) in here.iter().zip(cells) {
                dock::grip(ui, cx, Unit::Scope(*kind), cell, source);
            }
        }
    });
}

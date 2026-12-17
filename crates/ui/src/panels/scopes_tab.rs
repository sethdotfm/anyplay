//! The SCOPES tab (SPEC 7.16) and the painting that the picture overlay shares with it. The scope
//! shows the displayed frame: the data comes from `app`, already binned by `anyplay-scopes`.
//! All greys: a scope carries no state, and a hue would read as one.

use crate::action::Action;
use crate::labels;
use crate::model::ScopesView;
use crate::panels::tabs::scrolled;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::segment::Segments;
use crate::widgets::{border, text};
use anyplay_scopes::{
    Histogram, LEVELS, Parade, Scale, ScopeData, ScopeKind, Target, VECTOR_SIZE, Vectorscope,
    Waveform, graticule, skin_tone_line,
};
use egui::{
    ColorImage, CornerRadius, Id, Pos2, Rect, Shape, Stroke, TextureOptions, Ui, pos2, vec2,
};

/// Height of the scope in the tab.
pub const HEIGHT: f32 = 220.0;
/// Left and right margin of the plot: three digits of a scale label.
const SIDE: f32 = 36.0;
/// The row for the unit captions over the plot.
const TOP: f32 = 16.0;
/// The IRE ticks of a waveform.
const IRE_TICKS: [f32; 6] = [0.0, 20.0, 40.0, 60.0, 80.0, 100.0];
/// The bins of a histogram axis.
const LEVEL_TICKS: [usize; 5] = [0, 64, 128, 192, LEVELS - 1];

/// The kinds in the order of the segment row.
pub const KINDS: [ScopeKind; 4] = [
    ScopeKind::Waveform,
    ScopeKind::Parade,
    ScopeKind::Vectorscope,
    ScopeKind::Histogram,
];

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

fn waveform_image(w: &Waveform) -> ColorImage {
    let max = w.max_count();
    let mut pixels = Vec::with_capacity(w.columns * LEVELS);
    // Row 0 is the top of the scope: the highest level.
    for row in 0..LEVELS {
        let level = LEVELS - 1 - row;
        for column in 0..w.columns {
            pixels.push(theme::scope_trace(w.count(column, level), max));
        }
    }
    ColorImage::new([w.columns, LEVELS], pixels)
}

fn vector_image(v: &Vectorscope) -> ColorImage {
    let max = v.max_count();
    let mut pixels = Vec::with_capacity(VECTOR_SIZE * VECTOR_SIZE);
    for row in 0..VECTOR_SIZE {
        let cr = VECTOR_SIZE - 1 - row;
        for x in 0..VECTOR_SIZE {
            pixels.push(theme::scope_trace(v.count(x, cr), max));
        }
    }
    ColorImage::new([VECTOR_SIZE, VECTOR_SIZE], pixels)
}

fn hline(ui: &Ui, plot: Rect, y: f32) {
    ui.painter().line_segment(
        [pos2(plot.left(), y), pos2(plot.right(), y)],
        Stroke::new(theme::STROKE, theme::now().edge_soft),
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

fn paint_waveform(ui: &Ui, rect: Rect, w: Option<&Waveform>, scale: Scale, id: Id) {
    let plot = Rect::from_min_max(
        pos2(rect.left() + SIDE, rect.top() + TOP + theme::SPACE_3),
        pos2(rect.right() - SIDE, rect.bottom() - theme::SPACE_3),
    );
    level_axes(ui, rect, plot, scale);
    if let Some(w) = w {
        picture_of(ui, id, waveform_image(w), plot);
    }
}

fn paint_parade(ui: &Ui, rect: Rect, p: Option<&Parade>, scale: Scale, id: Id) {
    let plot = Rect::from_min_max(
        pos2(rect.left() + SIDE, rect.top() + TOP + theme::SPACE_3),
        pos2(rect.right() - SIDE, rect.bottom() - theme::SPACE_3),
    );
    level_axes(ui, rect, plot, scale);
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
                Stroke::new(theme::STROKE, theme::now().edge_soft),
            );
        }
        if let Some(p) = p {
            let w = [&p.r, &p.g, &p.b][i];
            picture_of(ui, id.with(i), waveform_image(w), part);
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
    let p = ui.painter();
    let edge = Stroke::new(theme::STROKE, theme::now().edge_soft);
    p.circle_stroke(plot.center(), side / 2.0, edge);
    p.line_segment([plot.center_top(), plot.center_bottom()], edge);
    p.line_segment([plot.left_center(), plot.right_center()], edge);
    if let Some(v) = v {
        picture_of(ui, id, vector_image(v), plot);
    }
    for mark in graticule(s.matrix) {
        let half = if mark.percent == 100 { 5.0 } else { 3.0 };
        p.rect_stroke(
            Rect::from_center_size(at(mark.cb, mark.cr), vec2(2.0 * half, 2.0 * half)),
            CornerRadius::ZERO,
            Stroke::new(theme::STROKE, theme::now().edge),
            egui::StrokeKind::Middle,
        );
        if mark.percent == 100 {
            let name = target_name(mark.target);
            let pos = at(mark.cb, mark.cr) + vec2(half + 2.0, -6.0);
            caption(ui, pos, name);
        }
    }
    let skin = skin_tone_line();
    p.line_segment(
        [plot.center(), at(skin.cb, skin.cr)],
        Stroke::new(theme::STROKE_THICK, theme::now().edge),
    );
    caption(ui, at(skin.cb, skin.cr) + vec2(4.0, -2.0), labels::SKIN);
    // What the two boxes mean.
    caption(
        ui,
        pos2(rect.left() + theme::SPACE_2, rect.bottom() - 30.0),
        labels::PERCENT_75,
    );
    caption(
        ui,
        pos2(rect.left() + theme::SPACE_2, rect.bottom() - 17.0),
        labels::PERCENT_100,
    );
}

fn paint_histogram(ui: &Ui, rect: Rect, h: Option<&Histogram>, scale: Scale) {
    let plot = Rect::from_min_max(
        pos2(rect.left() + SIDE, rect.top() + theme::SPACE_3),
        pos2(rect.right() - SIDE, rect.bottom() - TOP - theme::SPACE_3),
    );
    let strips = [
        (labels::LUMA, h.map(|h| &h.luma), theme::AP_METER_HOLD),
        (labels::SCOPE_RED, h.map(|h| &h.r), theme::AP_METER_RMS),
        (labels::SCOPE_GREEN, h.map(|h| &h.g), theme::AP_METER_RMS),
        (labels::SCOPE_BLUE, h.map(|h| &h.b), theme::AP_METER_RMS),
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

/// Paints one scope in `rect`: its frame, its axes with their units, and the data if there is any.
/// `id` is unique for each place that paints, so the textures do not fight over a name.
pub fn paint(ui: &Ui, rect: Rect, s: &ScopesView, id: Id) {
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    ui.painter()
        .rect_filled(rect, radius, theme::now().surface_base);
    border(ui.painter(), rect, radius, theme::now().edge_soft);
    let scale = Scale::new(s.range);
    let data = s.data.as_ref();
    match s.kind {
        ScopeKind::Waveform => paint_waveform(
            ui,
            rect,
            match data {
                Some(ScopeData::Waveform(w)) => Some(w),
                _ => None,
            },
            scale,
            id,
        ),
        ScopeKind::Parade => paint_parade(
            ui,
            rect,
            match data {
                Some(ScopeData::Parade(p)) => Some(p),
                _ => None,
            },
            scale,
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
            scale,
        ),
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let s = &cx.vm.scopes;
    scrolled(ui, rect, |ui| {
        let names: Vec<&str> = KINDS.iter().map(|k| kind_label(*k)).collect();
        let chosen = KINDS.iter().position(|k| *k == s.kind);
        if let Some(i) = Segments::new(ui.scope_id().with("scope_kind"), &names)
            .chosen(chosen)
            .show(ui)
        {
            cx.actions.push(Action::SetScopeKind(KINDS[i]));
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
        ui.add_space(theme::SPACE_2);
        let (scope, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), egui::Sense::hover());
        paint(ui, scope, s, ui.scope_id().with("scope_tab"));
    });
}

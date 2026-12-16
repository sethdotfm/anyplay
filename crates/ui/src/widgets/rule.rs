//! The vertical rule that joins parts of a line. A label holds `SEPARATOR` in its text and a
//! plugin draws the line over the marker, so the rule does not depend on a font glyph and every
//! panel that paints a galley gets it. The bundled font has no U+2502, so a plain string
//! (hover text, copied text) uses `|`.

use crate::theme;
use egui::{Context, Pos2, Shape, Stroke, Ui, epaint::TextShape};

/// The only character the font adds to the line for the rule. Nothing else in the UI uses it.
pub const MARK: char = '\u{2009}';

use crate::labels::{SEPARATOR, SEPARATOR_PLAIN};

// `SEPARATOR` has two spaces each side, which gives the gap of `rule-gap` at the text sizes of
// DESIGN.md. `SEPARATOR_PLAIN` is for a place that cannot draw: hover text and the clipboard.

/// `text` with every separator as `PLAIN`.
pub fn plain(text: &str) -> String {
    text.replace(SEPARATOR, SEPARATOR_PLAIN)
}

/// Whether `text` holds a rule to draw.
pub fn has_rule(text: &str) -> bool {
    text.contains(MARK)
}

/// Where the rules of one text shape go: the x of the center and the y span.
pub fn rule_segments(shape: &TextShape) -> Vec<[Pos2; 2]> {
    let mut out = Vec::new();
    for placed in &shape.galley.rows {
        let band = placed.rect();
        let mid = (band.top() + band.bottom()) / 2.0;
        let half = theme::RULE_HEIGHT / 2.0;
        for g in &placed.row.glyphs {
            if g.chr == MARK {
                let x = (shape.pos.x + placed.pos.x + g.pos.x + g.advance_width / 2.0).floor()
                    + theme::RULE_WIDTH / 2.0;
                let y = shape.pos.y + mid;
                out.push([Pos2::new(x, y - half), Pos2::new(x, y + half)]);
            }
        }
    }
    out
}

fn collect(shape: &Shape, out: &mut Vec<[Pos2; 2]>) {
    match shape {
        Shape::Text(t) => out.extend(rule_segments(t)),
        Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

/// Draws the rules of every text painted this pass.
#[derive(Default)]
pub struct RulePlugin;

impl egui::Plugin for RulePlugin {
    fn debug_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        draw(ui.ctx());
    }
}

fn draw(ctx: &Context) {
    let layers: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
    for layer in layers {
        let mut found: Vec<(egui::Rect, [Pos2; 2])> = Vec::new();
        ctx.graphics_mut(|g| {
            for clipped in g.entry(layer).all_entries() {
                let mut segs = Vec::new();
                collect(&clipped.shape, &mut segs);
                found.extend(segs.into_iter().map(|s| (clipped.clip_rect, s)));
            }
        });
        for (clip, seg) in found {
            ctx.layer_painter(layer)
                .with_clip_rect(clip)
                .line_segment(seg, Stroke::new(theme::RULE_WIDTH, theme::now().edge));
        }
    }
}

/// Registers the plugin once per context.
pub fn install(ctx: &Context) {
    ctx.add_plugin(RulePlugin);
}

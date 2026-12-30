//! Shared by the panel tests: a harness that draws one panel in its region, and readers for what egui painted.
#![allow(dead_code)]

use anyplay_ui::action::Action;
use anyplay_ui::model::ViewModel;
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{fonts, theme};
use egui::{Color32, Rect, Shape, Ui};
use egui_kittest::Harness;

pub struct Panel {
    pub vm: ViewModel,
    pub view: ViewState,
    pub actions: Vec<Action>,
}

pub type Show = fn(&mut Ui, &mut Cx, Rect);
pub type Pick = fn(&Regions) -> Rect;

pub fn harness<'a>(vm: ViewModel, size: [f32; 2], pick: Pick, show: Show) -> Harness<'a, Panel> {
    harness_at(vm, size, 1.0, pick, show)
}

/// As `harness`, with `scale` pixels for each point.
pub fn harness_at<'a>(
    vm: ViewModel,
    size: [f32; 2],
    scale: f32,
    pick: Pick,
    show: Show,
) -> Harness<'a, Panel> {
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            move |ui, panel| {
                let rect = pick(&Regions::of(ui.ctx().content_rect()));
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm,
                view: ViewState::default(),
                actions: Vec::new(),
            },
        )
}

fn flatten<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| flatten(s, out)),
        other => out.push(other),
    }
}

pub fn shapes<'a, S>(h: &'a Harness<'_, S>) -> Vec<&'a Shape> {
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        flatten(&clipped.shape, &mut out);
    }
    out
}

/// Fill colors of every rectangle painted at exactly `rect`.
pub fn fills_at<S>(h: &Harness<S>, rect: Rect) -> Vec<Color32> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.rect == rect && r.fill != Color32::TRANSPARENT => Some(r.fill),
            _ => None,
        })
        .collect()
}

/// Color of the painted text `text`, if any.
pub fn text_color<S>(h: &Harness<S>, text: &str) -> Option<Color32> {
    shapes(h).into_iter().find_map(|s| match s {
        Shape::Text(t) if t.galley.text() == text => Some(t.galley.job.sections[0].format.color),
        _ => None,
    })
}

pub fn texts<S>(h: &Harness<S>) -> Vec<String> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// Every fill color painted inside `region`, for "no amber or red here" checks.
pub fn fill_colors_in<S>(h: &Harness<S>, region: Rect) -> Vec<Color32> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if region.contains_rect(r.rect) && r.fill != Color32::TRANSPARENT => {
                Some(r.fill)
            }
            _ => None,
        })
        .collect()
}

/// Fill colors of painted polygons (icons) whose points all lie inside `region`.
pub fn polygon_fills_in<S>(h: &Harness<S>, region: Rect) -> Vec<Color32> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Path(p)
                if p.fill != Color32::TRANSPARENT
                    && p.points.iter().all(|pt| region.contains(*pt)) =>
            {
                Some(p.fill)
            }
            _ => None,
        })
        .collect()
}

/// Stroke colors of rectangles painted at exactly `rect`.
pub fn strokes_at<S>(h: &Harness<S>, rect: Rect) -> Vec<Color32> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.rect == rect && r.stroke.width > 0.0 => Some(r.stroke.color),
            _ => None,
        })
        .collect()
}

/// Bounding rects of every painted text.
pub fn text_rects<S>(h: &Harness<S>) -> Vec<(String, Rect)> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => None,
        })
        .collect()
}

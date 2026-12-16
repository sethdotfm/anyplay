mod common;

use anyplay_ui::model::*;
use anyplay_ui::shell::{Output, Shell};
use anyplay_ui::{fonts, testing, theme};
use common::*;
use egui::{Color32, Rect, Shape, StrokeKind};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
}

fn app<'a>(vm: ViewModel) -> Harness<'a, App> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| app.last = Some(app.shell.show(ui, &app.vm)),
            App {
                shell: Shell::default(),
                vm,
                last: None,
            },
        );
    h.run_steps(2);
    h
}

/// A wide file, so the letterbox shows above and below the picture.
fn letterboxed() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.picture.aspect = 2.39;
    vm
}

fn out<'a>(h: &'a Harness<App>) -> &'a Output {
    h.state().last.as_ref().unwrap()
}

/// Every rectangle outline painted with the `edge` color.
fn outlines(h: &Harness<App>) -> Vec<(Rect, StrokeKind)> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r)
                if r.stroke.width > 0.0
                    && r.stroke.color == theme::now().edge
                    && r.stroke_kind == StrokeKind::Outside =>
            {
                Some((r.rect, r.stroke_kind))
            }
            _ => None,
        })
        .collect()
}

fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn picture_surround_is_not_black() {
    assert_ne!(theme::AP_VIDEO_SURROUND, Color32::BLACK);
    assert!(contrast(theme::AP_VIDEO_SURROUND, Color32::BLACK) >= 1.4);
    // The picture region is filled with it while a file plays.
    let h = app(letterboxed());
    let picture = out(&h).picture_rect;
    assert!(fills_at(&h, picture).contains(&theme::AP_VIDEO_SURROUND));
}

#[test]
fn picture_surround_differs_from_black_bars_and_from_the_panels() {
    let s = theme::AP_VIDEO_SURROUND;
    // Black bars in the file and white content both stand out.
    assert!(contrast(s, Color32::BLACK) >= 1.4);
    assert!(contrast(s, Color32::WHITE) >= 10.0);
    // Neither theme's panels read as the surround.
    for p in [&theme::DARK, &theme::LIGHT] {
        for panel in [p.surface_base, p.surface_raised] {
            assert!(contrast(s, panel) >= 1.2, "{panel:?}");
        }
    }
    // Error text sits on the surround and keeps 4.5:1. The light palette is not checked: it
    // is for light panels, and error_text still draws it on the dark surround.
    let p = &theme::DARK;
    assert!(contrast(s, p.status_error) >= 4.5, "error label");
    assert!(contrast(s, p.text_muted) >= 4.5, "error reason");
}

#[test]
fn video_rect_has_an_outline() {
    let h = app(letterboxed());
    let o = out(&h);
    assert!(
        o.video_rect.height() < o.picture_rect.height(),
        "no letterbox"
    );
    assert!(
        outlines(&h).iter().any(|(r, _)| *r == o.video_rect),
        "{:?}",
        outlines(&h)
    );
}

#[test]
fn outline_never_covers_a_picture_pixel() {
    let h = app(letterboxed());
    let video = out(&h).video_rect;
    let found = outlines(&h)
        .into_iter()
        .find(|(r, _)| *r == video)
        .expect("outline");
    assert_eq!(found.1, StrokeKind::Outside);
    // The stroke is 1 px wide and lies outside the rect it outlines.
    let stroke = shapes(&h).into_iter().find_map(|s| match s {
        Shape::Rect(r) if r.rect == video && r.stroke.color == theme::now().edge => {
            Some(r.stroke.width)
        }
        _ => None,
    });
    assert_eq!(stroke, Some(1.0));
}

#[test]
fn no_outline_without_a_picture_to_outline() {
    let mut error = letterboxed();
    error.picture.error = Some((Fault::new(FaultKind::FileNotFound), "Gone.".into()));
    assert!(outlines(&app(error)).is_empty());
    assert!(outlines(&app(testing::empty())).is_empty());
}

#[test]
fn fullscreen_surround_stays_black_with_no_outline() {
    let mut vm = letterboxed();
    vm.fullscreen = true;
    let h = app(vm);
    let window = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0], SIZE[1]));
    assert!(fills_at(&h, window).contains(&Color32::BLACK));
    assert!(!fills_at(&h, window).contains(&theme::AP_VIDEO_SURROUND));
    assert!(outlines(&h).is_empty());
}

use anyplay_app::app::paint_picture;
use anyplay_ui::model::Badge;
use anyplay_ui::{fonts, theme};
use eframe::egui::epaint::Shape;
use eframe::egui::{Context, LayerId, Order, Pos2, Rect, vec2};
use std::sync::Arc;

#[test]
fn badges_draw_over_the_picture() {
    let ctx = Context::default();
    theme::apply(&ctx);
    fonts::install(&ctx);
    let video = Rect::from_min_size(Pos2::new(0.0, 40.0), vec2(800.0, 450.0));
    let badges = vec![Badge {
        text: "BT.709".into(),
        caution: true,
    }];
    let mut out = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
        let painter = ui.ctx().layer_painter(LayerId::new(
            Order::Middle,
            eframe::egui::Id::NULL.with("video"),
        ));
        let picture = eframe::egui::PaintCallback {
            rect: video,
            callback: Arc::new(()),
        };
        paint_picture(&painter, picture, &badges, video);
    });
    out.textures_delta.clear();
    let mut order = Vec::new();
    for clipped in &out.shapes {
        collect(&clipped.shape, &mut order);
    }
    let picture = order.iter().position(|k| *k == Kind::Picture).unwrap();
    let tag = order.iter().position(|k| *k == Kind::Text).unwrap();
    assert!(picture < tag, "badge text after the picture: {order:?}");
    // Every badge shape follows the picture, none before.
    assert!(order[..picture].iter().all(|k| *k == Kind::Other));
}

#[derive(Debug, PartialEq)]
enum Kind {
    Picture,
    Text,
    Other,
}

fn collect(s: &Shape, out: &mut Vec<Kind>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
        Shape::Callback(_) => out.push(Kind::Picture),
        Shape::Text(_) => out.push(Kind::Text),
        _ => out.push(Kind::Other),
    }
}

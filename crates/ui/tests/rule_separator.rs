mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::{fact_strip, top_bar};
use anyplay_ui::widgets::rule;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Shape};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1920.0, 1080.0];

/// The vertical rule segments painted by the plugin: a line of the rule width in the edge color.
fn rules<S>(h: &Harness<S>) -> Vec<[Pos2; 2]> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::LineSegment { points, stroke }
                if stroke.width == theme::RULE_WIDTH
                    && stroke.color == theme::EDGE
                    && points[0].x == points[1].x =>
            {
                Some(*points)
            }
            _ => None,
        })
        .collect()
}

fn sources(dir: &str, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(path.to_str().unwrap(), out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push((
                path.display().to_string(),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
}

#[test]
fn no_middle_dot_left_in_labels_or_panels() {
    for (name, text) in labels::all() {
        assert!(!text.contains('\u{b7}'), "{name} = {text:?}");
    }
    let root = env!("CARGO_MANIFEST_DIR");
    let mut files = Vec::new();
    sources(&format!("{root}/src"), &mut files);
    sources(&format!("{root}/../app/src"), &mut files);
    for (path, text) in files {
        // The font test lists the glyph as a character the font must have.
        if path.ends_with("fonts.rs") || path.ends_with("rule_separator.rs") {
            continue;
        }
        assert!(
            !text.contains('\u{b7}') && !text.contains("u{b7}") && !text.contains("u{00b7}"),
            "{path} holds a middle dot"
        );
    }
}

#[test]
fn top_bar_file_line_uses_rules() {
    let mut vm = testing::normal_file();
    vm.top_bar.summary = Some(format!(
        "QuickTime / MOV{s}00:00:05{s}209.2 KB",
        s = labels::SEPARATOR
    ));
    let mut h = harness(vm, SIZE, |r| r.top_bar, top_bar::show);
    h.run();
    let summary = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with("QuickTime"))
        .expect("summary")
        .1;
    let inside: Vec<_> = rules(&h)
        .into_iter()
        .filter(|p| summary.contains(p[0]))
        .collect();
    assert_eq!(inside.len(), 2, "{:?}", rules(&h));
    for p in inside {
        assert_eq!(p[1].y - p[0].y, theme::RULE_HEIGHT);
    }
}

#[test]
fn fact_strip_rate_uses_a_rule() {
    let mut vm = testing::normal_file();
    vm.fact_strip.cells = vec![FactCell {
        id: FactId::FrameRate,
        value: FactValue::Rate {
            nominal: "25 fps".into(),
            measured: "25.0".into(),
            slow: false,
        },
        tags: Vec::new(),
    }];
    let mut h = harness(vm, SIZE, |r| r.fact_strip, fact_strip::show);
    h.run();
    let measured = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.ends_with("25.0") && t.contains(rule::MARK))
        .expect("measured rate")
        .1;
    let nominal = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "25 fps")
        .expect("nominal rate")
        .1;
    let found: Vec<_> = rules(&h)
        .into_iter()
        .filter(|p| p[0].x > nominal.right() && p[0].x < measured.right())
        .collect();
    assert_eq!(found.len(), 1, "{:?}", rules(&h));
}

#[test]
fn rule_uses_the_theme_token() {
    let mut vm = testing::normal_file();
    vm.top_bar.summary = Some(format!("A{s}B", s = labels::SEPARATOR));
    let mut h = harness(vm, SIZE, |r| r.top_bar, top_bar::show);
    h.run();
    let found = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::LineSegment { points, stroke } if points[0].x == points[1].x => {
                Some((points[1].y - points[0].y, *stroke))
            }
            _ => None,
        })
        .filter(|(len, _)| *len == theme::RULE_HEIGHT)
        .collect::<Vec<_>>();
    assert!(!found.is_empty());
    for (_, stroke) in found {
        assert_eq!(stroke.width, theme::RULE_WIDTH);
        assert_eq!(stroke.color, theme::now().edge);
    }
    assert_eq!(theme::RULE_WIDTH, theme::STROKE);
}

#[test]
fn copied_text_has_no_middle_dot() {
    let text = format!("MP4{s}00:00:05{s}183.0 KB", s = labels::SEPARATOR);
    let plain = rule::plain(&text);
    assert_eq!(plain, "MP4 | 00:00:05 | 183.0 KB");
    assert!(!plain.contains('\u{b7}') && !plain.contains(rule::MARK));
}

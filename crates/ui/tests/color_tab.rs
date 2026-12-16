mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::{tabs, video_badges};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 1500.0];

fn is_amber(c: Color32) -> bool {
    c == theme::CAUTION_AMBER
}

fn color_tab<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Color;
    h.run();
    h
}

fn tagged_row(name: &'static str, v: &str) -> Row {
    Row::new(name, Field::Header(v.into()))
}

fn tagged() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.color = ColorTab {
        rows: vec![
            tagged_row(labels::PRIMARIES, "BT.709"),
            tagged_row(labels::TRANSFER, "BT.1886"),
            tagged_row(labels::MATRIX, "BT.601"),
            tagged_row(labels::RANGE, "LIMITED"),
            tagged_row(labels::PIXEL_FORMAT, "yuv420p"),
            tagged_row(labels::BIT_DEPTH, "8 bit"),
            tagged_row(labels::CHROMA_SUBSAMPLING, "4:2:0"),
            Row::new(labels::MASTERING_DISPLAY, Field::None),
            Row::new(labels::MAX_CLL, Field::None),
        ],
        tone_mapped: false,
        display_correction: false,
    };
    vm
}

fn untagged() -> ViewModel {
    let mut vm = tagged();
    let assumed = |name, v: &str| Row {
        assumed: Some(v.into()),
        ..Row::new(name, Field::NotSet)
    };
    vm.tabs.color.rows[..4].clone_from_slice(&[
        assumed(labels::PRIMARIES, "BT.709"),
        assumed(labels::TRANSFER, "BT.1886"),
        assumed(labels::MATRIX, "BT.709"),
        assumed(labels::RANGE, "LIMITED"),
    ]);
    vm
}

fn count(h: &Harness<'_, Panel>, text: &str) -> usize {
    texts(h).iter().filter(|t| *t == text).count()
}

#[test]
fn color_tab_all_tags_set() {
    let h = color_tab(tagged());
    for v in ["BT.709", "BT.1886", "BT.601", "LIMITED"] {
        assert!(count(&h, v) >= 2, "{v} should show in both columns");
    }
    assert_eq!(count(&h, labels::FILE_VALUE), 1);
    assert_eq!(count(&h, labels::PLAYER_VALUE), 1);
    let tabs_rect = Regions::of(Rect::from_min_size(
        Pos2::ZERO,
        egui::vec2(SIZE[0], SIZE[1]),
    ))
    .tabs;
    assert!(!fill_colors_in(&h, tabs_rect).into_iter().any(is_amber));
    for s in shapes(&h) {
        if let Shape::Text(t) = s {
            for sec in &t.galley.job.sections {
                assert!(
                    !is_amber(sec.format.color),
                    "amber text {:?}",
                    t.galley.text()
                );
            }
        }
    }
    assert_eq!(count(&h, labels::ASSUMED), 0);
}

#[test]
fn color_tab_not_set_and_assumed() {
    let h = color_tab(untagged());
    assert_eq!(count(&h, labels::NOT_SET), 4);
    assert_eq!(count(&h, labels::ASSUMED), 4);
    assert_eq!(text_color(&h, labels::NOT_SET), Some(theme::CAUTION_AMBER));
    assert_eq!(text_color(&h, labels::ASSUMED), Some(theme::CAUTION_AMBER));
    assert_eq!(text_color(&h, "BT.1886"), Some(theme::CAUTION_AMBER));
    // The player value sits right of the file value, in the same row.
    let rects = text_rects(&h);
    let range = rects.iter().find(|(t, _)| t == labels::RANGE).unwrap().1;
    let in_row: Vec<_> = rects
        .iter()
        .filter(|(_, r)| (r.center().y - range.center().y).abs() < 3.0)
        .collect();
    let not_set = in_row.iter().find(|(t, _)| t == labels::NOT_SET).unwrap().1;
    let player = in_row.iter().find(|(t, _)| t == "LIMITED").unwrap().1;
    assert!(player.left() > not_set.right());
}

#[test]
fn color_tab_hdr_values() {
    let mut vm = tagged();
    vm.tabs.color.rows[7] = Row::new(
        labels::MASTERING_DISPLAY,
        Field::Header("0.0050 \u{2013} 1000 cd/m2".into()),
    );
    vm.tabs.color.rows[8] = Row::new(labels::MAX_CLL, Field::Header("1000 cd/m2".into()));
    let h = color_tab(vm);
    assert_eq!(count(&h, "1000 cd/m2"), 1);
    assert!(
        texts(&h)
            .iter()
            .any(|t| t.contains("cd/m2") && t.contains("0.0050"))
    );
    assert_eq!(count(&h, labels::NONE), 0);
    // No side data: the word NONE, in grey.
    let h = color_tab(tagged());
    assert_eq!(count(&h, labels::NONE), 2);
    assert_eq!(text_color(&h, labels::NONE), Some(theme::TEXT_SECONDARY));
}

#[test]
fn color_tab_display_row() {
    let mut hdr = tagged();
    hdr.tabs.color.tone_mapped = true;
    let h = color_tab(hdr);
    assert_eq!(count(&h, labels::DISPLAY), 1);
    assert_eq!(
        text_color(&h, labels::TONE_MAPPED_TO_SDR),
        Some(theme::CAUTION_AMBER)
    );
    assert_eq!(count(&h, labels::DISPLAY_CORRECTION_ON), 0);

    let mut icc = tagged();
    icc.tabs.color.display_correction = true;
    let h = color_tab(icc);
    assert_eq!(count(&h, labels::DISPLAY_CORRECTION_ON), 1);
    assert_eq!(count(&h, labels::TONE_MAPPED_TO_SDR), 0);

    let mut both = tagged();
    both.tabs.color.tone_mapped = true;
    both.tabs.color.display_correction = true;
    let h = color_tab(both);
    assert_eq!(count(&h, labels::DISPLAY), 1);
    assert_eq!(count(&h, labels::TONE_MAPPED_TO_SDR), 1);
    assert_eq!(count(&h, labels::DISPLAY_CORRECTION_ON), 1);

    // Neither: no display row.
    assert_eq!(count(&color_tab(tagged()), labels::DISPLAY), 0);
}

fn badges<'a>(list: Vec<Badge>) -> Harness<'a, Panel> {
    let mut vm = testing::normal_file();
    vm.picture.badges = list;
    let mut h = harness(vm, [1440.0, 900.0], |r| r.picture, video_badges::show);
    h.run();
    h
}

fn badge(text: &str, caution: bool) -> Badge {
    Badge {
        text: text.into(),
        caution,
    }
}

fn tag_rect(h: &Harness<'_, Panel>, text: &str) -> Rect {
    let t = text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap()
        .1;
    // The outline is the rect around the text.
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.rect.contains_rect(t) && r.stroke.width > 0.0 => Some(r.rect),
            _ => None,
        })
        .next()
        .unwrap_or_else(|| panic!("no outline for {text}"))
}

#[test]
fn badges_normal() {
    let h = badges(vec![
        badge("BT.709", false),
        badge("LIMITED", false),
        badge(labels::SDR, false),
    ]);
    for text in ["BT.709", "LIMITED", labels::SDR] {
        assert_eq!(text_color(&h, text), Some(theme::TEXT_SECONDARY));
        let r = tag_rect(&h, text);
        assert_eq!(strokes_at(&h, r), [theme::TEXT_SECONDARY]);
    }
    // In a row, left to right, from the top left of the picture.
    let a = tag_rect(&h, "BT.709");
    let b = tag_rect(&h, "LIMITED");
    let c = tag_rect(&h, labels::SDR);
    assert!(a.right() <= b.left() && b.right() <= c.left());
    let picture = anyplay_ui::shell::Regions::of(Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1440.0, 900.0),
    ))
    .picture;
    assert!(a.left() - picture.left() < 40.0 && a.top() - picture.top() < 24.0);
}

#[test]
fn badges_assumed() {
    let h = badges(vec![
        badge("BT.709", true),
        badge("LIMITED", true),
        badge(labels::SDR, false),
    ]);
    assert_eq!(text_color(&h, "BT.709"), Some(theme::CAUTION_AMBER));
    assert_eq!(
        strokes_at(&h, tag_rect(&h, "LIMITED")),
        [theme::CAUTION_AMBER]
    );
    assert_eq!(
        strokes_at(&h, tag_rect(&h, labels::SDR)),
        [theme::TEXT_SECONDARY]
    );
}

#[test]
fn badges_hdr() {
    let h = badges(vec![
        badge("BT.2020", false),
        badge(labels::HDR_TONE_MAPPED, true),
    ]);
    assert_eq!(
        text_color(&h, labels::HDR_TONE_MAPPED),
        Some(theme::CAUTION_AMBER)
    );
    assert_eq!(
        strokes_at(&h, tag_rect(&h, labels::HDR_TONE_MAPPED)),
        [theme::CAUTION_AMBER]
    );
}

#[test]
fn badges_none_draw_nothing() {
    let h = badges(vec![]);
    assert!(texts(&h).is_empty());
}

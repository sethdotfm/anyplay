mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{metadata_tab, tabs};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing};
use common::*;
use egui::{Pos2, Rect, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use std::time::Instant;

const SIZE: [f32; 2] = [1440.0, 1500.0];
const VIDEO_GROUP: &str = "TRACK 1 \u{00b7} VIDEO";
const AUDIO_GROUP: &str = "TRACK 2 \u{00b7} AUDIO";

fn tag(k: &str, v: &str) -> (String, String) {
    (k.into(), v.into())
}

fn group(name: &str, tags: Vec<(String, String)>) -> MetaGroup {
    MetaGroup {
        name: name.into(),
        tags,
    }
}

fn model() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.metadata = MetadataTab {
        groups: vec![
            group(
                "CONTAINER",
                vec![
                    tag("major_brand", "qt"),
                    tag("creation_time", "2026-01-02T03:04:05Z"),
                    tag("encoder", "Lavf61"),
                ],
            ),
            group(
                VIDEO_GROUP,
                vec![
                    tag("handler_name", "VideoHandler"),
                    tag("timecode", "10:00:00:00"),
                ],
            ),
            group(AUDIO_GROUP, vec![tag("language", "eng")]),
            group("CHAPTER 1", vec![tag("title", "Intro")]),
        ],
        raw_json: "{\"streams\": []}".into(),
    };
    vm
}

fn tab<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    sized(vm, SIZE)
}

fn sized<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Metadata;
    h.run();
    h
}

fn type_find(h: &mut Harness<'_, Panel>, text: &str) {
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text(text);
    h.run();
}

fn y_of(h: &Harness<'_, Panel>, text: &str) -> f32 {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text} not drawn"))
        .1
        .top()
}

fn has(h: &Harness<'_, Panel>, text: &str) -> bool {
    texts(h).iter().any(|t| t == text)
}

#[test]
fn metadata_tree_groups() {
    let h = tab(model());
    let order = [
        "CONTAINER",
        "major_brand",
        "creation_time",
        "encoder",
        VIDEO_GROUP,
        "handler_name",
        "timecode",
        AUDIO_GROUP,
        "language",
        "CHAPTER 1",
        "title",
    ];
    let ys: Vec<f32> = order.iter().map(|t| y_of(&h, t)).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "file order: {ys:?}");
    // Values sit on the row of their key.
    assert!((y_of(&h, "Lavf61") - y_of(&h, "encoder")).abs() < 6.0);
}

#[test]
fn metadata_find_filters() {
    let mut h = tab(model());
    type_find(&mut h, "time");
    assert_eq!(h.state().view.find, "time");
    for shown in ["CONTAINER", "creation_time", VIDEO_GROUP, "timecode"] {
        assert!(has(&h, shown), "{shown} hidden");
    }
    for hidden in [
        "major_brand",
        "encoder",
        "handler_name",
        AUDIO_GROUP,
        "language",
        "CHAPTER 1",
        "title",
    ] {
        assert!(!has(&h, hidden), "{hidden} shown");
    }
    // Case-blind on the value: "VIDEOHANDLER" finds a row by its value.
    h.state_mut().view.find = "VIDEOHANDLER".into();
    h.run();
    assert!(has(&h, "handler_name") && !has(&h, "creation_time"));
    // And on the key.
    h.state_mut().view.find = "LANGUAGE".into();
    h.run();
    assert!(has(&h, "language") && has(&h, AUDIO_GROUP) && !has(&h, "handler_name"));
}

#[test]
fn metadata_visible_helper() {
    let vm = model();
    let tab = &vm.tabs.metadata;
    assert_eq!(metadata_tab::visible(tab, "").len(), 4 + 7);
    assert_eq!(metadata_tab::visible(tab, "  ").len(), 11);
    assert!(metadata_tab::visible(tab, "zzz").is_empty());
    assert_eq!(metadata_tab::visible(tab, "TIME").len(), 4);
}

#[test]
fn metadata_find_no_result() {
    let mut h = tab(model());
    type_find(&mut h, "zzz");
    assert_eq!(
        texts(&h)
            .iter()
            .filter(|t| *t == labels::NO_TAG_FOUND)
            .count(),
        1
    );
    assert!(!has(&h, "CONTAINER") && !has(&h, "encoder"));
    // Clearing the text brings the tree back.
    h.state_mut().view.find.clear();
    h.run();
    assert!(!has(&h, labels::NO_TAG_FOUND) && has(&h, "encoder"));
}

#[test]
fn metadata_copy_json() {
    let mut h = tab(model());
    h.get_by_label(labels::COPY_AS_JSON).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::CopyText("{\"streams\": []}".into())]
    );
}

// The tabs get half of the spare height, so the window is taller than when they got it all.
const TALL: [f32; 2] = [1440.0, 3600.0];

fn content() -> Rect {
    tabs::content(
        Regions::of(Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(TALL[0], TALL[1]),
        ))
        .tabs,
    )
}

#[test]
fn metadata_long_values_wrap() {
    let long = "abcdefghij ".repeat(182);
    let mut vm = model();
    vm.tabs.metadata.groups[0].tags[0].1 = long;
    let h = sized(vm, TALL);
    let c = content();
    let rects = text_rects(&h);
    let value: Vec<_> = rects
        .iter()
        .filter(|(t, r)| r.height() > 100.0 && t.len() > 1000)
        .collect();
    assert_eq!(value.len(), 1, "the long value is one wrapped block");
    let (_, r) = value[0];
    assert!(r.right() <= c.right() + 1.0, "widened the column: {r:?}");
    assert!(r.height() > 20.0 * 10.0, "did not wrap");
    // The next row starts below the wrapped block.
    assert!(y_of(&h, "creation_time") >= r.bottom() - 1.0);
    for (_, r) in rects.iter().filter(|(_, r)| r.top() >= c.top()) {
        assert!(r.right() <= c.right() + 1.0, "{r:?}");
    }
}

#[test]
fn metadata_1000_tags_fast() {
    let mut vm = model();
    vm.tabs.metadata.groups = vec![group(
        "CONTAINER",
        (0..1000)
            .map(|i| tag(&format!("key_{i}"), &format!("value number {i}")))
            .collect(),
    )];
    let mut h = tab(vm);
    // Only the rows in view are drawn.
    let drawn = texts(&h).iter().filter(|t| t.starts_with("key_")).count();
    assert!(drawn > 5 && drawn < 80, "{drawn} rows drawn");
    h.run();
    let mut best = f64::MAX;
    for _ in 0..10 {
        let start = Instant::now();
        h.run();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
    }
    assert!(best < 4.0, "frame took {best} ms");
}

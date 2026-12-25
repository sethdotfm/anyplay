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
const VIDEO_GROUP: &str = "TRACK 1  \u{2009}  VIDEO";
const AUDIO_GROUP: &str = "TRACK 2  \u{2009}  AUDIO";

fn tag(k: &str, v: &str) -> (String, String) {
    (k.into(), v.into())
}

/// A section with one unnamed group: its fields, under the section heading.
fn group(name: &str, tags: Vec<(String, String)>) -> MetaGroup {
    MetaGroup {
        section: name.into(),
        name: String::new(),
        tags,
    }
}

fn part(section: &str, name: &str, tags: Vec<(String, String)>) -> MetaGroup {
    MetaGroup {
        section: section.into(),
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
fn a_long_value_with_wide_characters_keeps_its_row() {
    let mut vm = model();
    vm.tabs.metadata.groups[0].tags[0].1 = "\u{6620}\u{50cf}\u{306e}".repeat(150);
    let h = sized(vm, TALL);
    let (_, value) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with('\u{6620}'))
        .expect("the value shows");
    let next = y_of(&h, "creation_time");
    assert!(next >= value.bottom() - 1.0, "{next} {value:?}");
    assert!(next <= value.bottom() + 20.0, "a hole under the value");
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

fn sections_model() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.metadata = MetadataTab {
        groups: vec![
            part(
                "FORMAT",
                "",
                vec![tag("probe_score", "100"), tag("nb_streams", "3")],
            ),
            part("FORMAT", "TAGS", vec![tag("major_brand", "qt")]),
            part("TRACK 1", "", vec![tag("codec_name", "h264")]),
            part(
                "TRACK 1",
                "DISPOSITION",
                vec![tag("default", "1"), tag("forced", "0")],
            ),
            part(
                "TRACK 1",
                "SIDE DATA",
                vec![tag(
                    "mastering_display_metadata",
                    "red_x=34000/50000, max_luminance=10000000/10000",
                )],
            ),
            part("CHAPTER 1", "TAGS", vec![tag("title", "Intro")]),
        ],
        raw_json: String::new(),
    };
    vm
}

#[test]
fn metadata_tab_groups_by_section() {
    let h = tab(sections_model());
    // A section name is a heading row, once, before its groups. A group name is a smaller
    // heading inside it. An unnamed group has no heading.
    let order = [
        "FORMAT",
        "probe_score",
        "nb_streams",
        "TAGS",
        "major_brand",
        "TRACK 1",
        "codec_name",
        "DISPOSITION",
        "default",
        "forced",
        "SIDE DATA",
        "mastering_display_metadata",
        "CHAPTER 1",
        "title",
    ];
    let texts = texts(&h);
    for heading in ["FORMAT", "TRACK 1", "CHAPTER 1"] {
        assert_eq!(
            texts.iter().filter(|t| *t == heading).count(),
            1,
            "{heading} is one heading row"
        );
    }
    // TAGS is under FORMAT and under CHAPTER 1, so it shows twice.
    assert_eq!(texts.iter().filter(|t| *t == "TAGS").count(), 2);
    let mut last = f32::MIN;
    let mut seen_tags = 0;
    for name in order {
        let y = if name == "TAGS" {
            // The first TAGS row is the format's, and the second is the chapter's.
            let ys: Vec<f32> = text_rects(&h)
                .into_iter()
                .filter(|(t, _)| t == name)
                .map(|(_, r)| r.top())
                .collect();
            seen_tags += 1;
            ys[seen_tags.min(ys.len()) - 1]
        } else {
            y_of(&h, name)
        };
        assert!(y > last, "{name} is out of order");
        last = y;
    }
    // The section heading is the stronger one: full text color, with a line under it. The group
    // heading is muted.
    assert_eq!(
        text_color(&h, "DISPOSITION"),
        Some(anyplay_ui::theme::TEXT_MUTED)
    );
    assert_eq!(
        text_color(&h, "FORMAT"),
        Some(anyplay_ui::theme::TEXT),
        "section names read as headings"
    );
}

#[test]
fn find_keeps_a_section_only_with_a_match_in_it() {
    let mut h = tab(sections_model());
    type_find(&mut h, "dflt");
    assert!(has(&h, "TRACK 1") && has(&h, "DISPOSITION") && has(&h, "default"));
    for hidden in ["FORMAT", "CHAPTER 1", "major_brand", "forced", "codec_name"] {
        assert!(!has(&h, hidden), "{hidden} shown");
    }
}

/// The characters of `text` that were painted in the highlight color.
fn marked(h: &Harness<'_, Panel>, text: &str) -> String {
    for s in shapes(h) {
        if let egui::Shape::Text(t) = s
            && t.galley.text() == text
        {
            return t
                .galley
                .job
                .sections
                .iter()
                .filter(|sec| sec.format.color == anyplay_ui::theme::ACCENT)
                .map(|sec| &text[sec.byte_range.start.0..sec.byte_range.end.0])
                .collect();
        }
    }
    panic!("{text} not drawn");
}

#[test]
fn find_box_highlights_matched_characters() {
    let mut vm = sections_model();
    vm.tabs.metadata.groups[2]
        .tags
        .push(tag("mastering_display", "BT.2020 1000 nits"));
    let mut h = tab(vm);
    // Nothing is marked before the operator types.
    assert_eq!(marked(&h, "mastering_display"), "");
    type_find(&mut h, "mdsp");
    assert_eq!(marked(&h, "mastering_display"), "mdsp");
    // The marks follow the best match: word starts, then the run.
    // The value is marked too, where it matches.
    h.state_mut().view.find = "nits".into();
    h.run();
    assert_eq!(marked(&h, "BT.2020 1000 nits"), "nits");
    // A letter that was typed in capitals marks the same letters.
    h.state_mut().view.find = "MDSP".into();
    h.run();
    assert_eq!(marked(&h, "mastering_display"), "mdsp");
}

#[test]
fn find_box_ranks_the_best_match_first() {
    let mut vm = sections_model();
    vm.tabs.metadata.groups = vec![part(
        "FORMAT",
        "",
        vec![
            tag("xdxixsxp", "1"),
            tag("display_matrix", "2"),
            tag("xdisp", "3"),
        ],
    )];
    let mut h = tab(vm);
    type_find(&mut h, "disp");
    let ys = ["display_matrix", "xdisp", "xdxixsxp"].map(|t| y_of(&h, t));
    assert!(ys[0] < ys[1] && ys[1] < ys[2], "best first: {ys:?}");
}

#[test]
fn find_box_shows_nothing_for_no_match() {
    let mut h = tab(sections_model());
    type_find(&mut h, "qqqq");
    assert_eq!(
        texts(&h)
            .iter()
            .filter(|t| *t == labels::NO_TAG_FOUND)
            .count(),
        1
    );
    for text in ["FORMAT", "TRACK 1", "TAGS", "default", "major_brand"] {
        assert!(!has(&h, text), "{text} shown for no match");
    }
    assert!(
        anyplay_ui::panels::metadata_tab::visible(&h.state().vm.tabs.metadata, "qqqq").is_empty()
    );
}

#[test]
fn a_press_on_a_value_copies_it() {
    let mut h = tab(sections_model());
    let r = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "qt")
        .expect("value drawn")
        .1;
    h.hover_at(r.center());
    h.run();
    h.drag_at(r.center());
    h.run();
    h.drop_at(r.center());
    h.run();
    assert_eq!(h.state().actions, [Action::CopyText("qt".into())]);
}

/// A layout of several MB of text stops the window for seconds.
#[test]
fn a_very_long_value_shows_cut_and_copies_whole() {
    const LONG: usize = 200_000;
    let value = "0123456789".repeat(LONG / 10);
    let mut vm = testing::normal_file();
    vm.tabs.metadata.groups = vec![group(
        "FORMAT",
        vec![tag("blob", &value), tag("after", "next")],
    )];
    let mut h = tab(vm);
    let longest = texts(&h).iter().map(|t| t.chars().count()).max();
    assert!(longest < Some(20_000), "{longest:?} characters in one text");
    let (_, shown) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with("0123456789"))
        .expect("the value shows");
    let click = shown.min + egui::vec2(20.0, 10.0);
    h.hover_at(click);
    h.run();
    h.drag_at(click);
    h.run();
    h.drop_at(click);
    h.run();
    assert_eq!(h.state().actions, [Action::CopyText(value)]);
    // The row is as high as what it shows, so its length is at the end of it.
    let drawn = texts(&h).into_iter().find(|t| t.starts_with("0123456789"));
    assert!(drawn.is_some_and(|t| t.ends_with(&labels::characters_count(LONG))));
}

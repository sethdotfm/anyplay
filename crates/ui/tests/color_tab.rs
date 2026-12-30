mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::tabs;
use anyplay_ui::shell::Regions;
use anyplay_ui::widgets::readout_table::Tone;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Pos2, Rect, Shape};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 1500.0];

fn is_amber(c: Color32) -> bool {
    c == theme::STATUS_WARN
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

/// A tag that the file sets, with the menu of a file.
fn tag(tag: ColorTag, v: &str) -> ColorTagRow {
    let choices: &[&str] = match tag {
        ColorTag::Primaries => &["BT.709", "BT.2020", "DISPLAY P3", "DCI-P3"],
        ColorTag::Transfer => &["BT.709", "PQ (SMPTE ST 2084)", "HLG (ARIB STD-B67)"],
        ColorTag::Matrix => &["BT.709", "BT.601", "BT.2020 NC", "YCGCO"],
        ColorTag::Range => &["LIMITED", "FULL"],
    };
    ColorTagRow {
        in_use: Some(v.into()),
        choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        ..ColorTagRow::new(tag, Field::Header(v.into()))
    }
}

fn tagged() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.color = ColorTab {
        tags: vec![
            tag(ColorTag::Primaries, "BT.709"),
            tag(ColorTag::Transfer, "BT.1886"),
            tag(ColorTag::Matrix, "BT.601"),
            tag(ColorTag::Range, "LIMITED"),
        ],
        rows: vec![
            tagged_row(labels::PIXEL_FORMAT, "yuv420p"),
            tagged_row(labels::BIT_DEPTH, "8 bit"),
            tagged_row(labels::CHROMA_SUBSAMPLING, "4:2:0"),
            Row::new(labels::MASTERING_DISPLAY, Field::None),
            Row::new(labels::MAX_CLL, Field::None),
        ],
        tone_mapped: false,
        lut: None,
        ..Default::default()
    };
    vm
}

fn untagged() -> ViewModel {
    let mut vm = tagged();
    for (row, v) in vm
        .tabs
        .color
        .tags
        .iter_mut()
        .zip(["BT.709", "BT.1886", "BT.709", "LIMITED"])
    {
        row.file = Field::NotSet;
        row.in_use = Some(v.into());
        row.assumed = true;
    }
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
    assert_eq!(count(&h, labels::VALUE_IN_USE), 1);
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
    assert_eq!(text_color(&h, labels::NOT_SET), Some(theme::STATUS_WARN));
    assert_eq!(text_color(&h, labels::ASSUMED), Some(theme::STATUS_WARN));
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
    vm.tabs.color.rows[3] = Row::new(
        labels::MASTERING_DISPLAY,
        Field::Header("0.0050 \u{2013} 1000 cd/m2".into()),
    );
    vm.tabs.color.rows[4] = Row::new(labels::MAX_CLL, Field::Header("1000 cd/m2".into()));
    let h = color_tab(vm);
    assert_eq!(count(&h, "1000 cd/m2"), 1);
    assert!(
        texts(&h)
            .iter()
            .any(|t| t.contains("cd/m2") && t.contains("0.0050"))
    );
    // The LUT row says NONE too, so only that one is left.
    assert_eq!(count(&h, labels::NONE), 1);
    // No side data: the word NONE, in grey.
    let h = color_tab(tagged());
    assert_eq!(count(&h, labels::NONE), 3);
    assert_eq!(text_color(&h, labels::NONE), Some(theme::TEXT_MUTED));
}

#[test]
fn color_tab_display_row() {
    let mut hdr = tagged();
    hdr.tabs.color.tone_mapped = true;
    let h = color_tab(hdr);
    assert_eq!(count(&h, labels::DISPLAY), 1);
    assert_eq!(
        text_color(&h, labels::TONE_MAPPED_TO_SDR),
        Some(theme::STATUS_WARN)
    );

    // An SDR file: no display row.
    assert_eq!(count(&color_tab(tagged()), labels::DISPLAY), 0);
}

#[test]
fn color_tab_names_the_active_lut() {
    let rows = |h: &Harness<Panel>| texts(h);
    // No LUT: the row says NONE.
    let h = color_tab(tagged());
    let t = rows(&h);
    let at = |name: &str| t.iter().position(|x| x == name);
    let lut = at(labels::LUT).unwrap_or_else(|| panic!("{t:?}"));
    assert_eq!(t[lut + 1], labels::NONE, "{t:?}");
    // A LUT: the row names it.
    let mut vm = tagged();
    vm.tabs.color.lut = Some("Invert.cube".into());
    let h = color_tab(vm);
    let t = rows(&h);
    let lut = t.iter().position(|x| x == labels::LUT).unwrap();
    assert_eq!(t[lut + 1], "Invert.cube", "{t:?}");
}

#[test]
fn live_color_tab_says_assumed_in_a_camera_session() {
    let mut vm = untagged();
    vm.session = Session::Live;
    let h = color_tab(vm);
    assert_eq!(count(&h, labels::NOT_SET), 4);
    assert_eq!(count(&h, labels::ASSUMED), 4);
}

#[test]
fn the_lut_status_shows_what_mpv_did() {
    let status = |status, fault: Option<&str>| {
        let mut vm = tagged();
        vm.tabs.color.lut = Some("show.cube".into());
        vm.tabs.color.lut_status = status;
        vm.tabs.color.lut_fault = fault.map(Into::into);
        anyplay_ui::panels::color_tab::lines(&vm.tabs.color)
            .into_iter()
            .flat_map(|l| l.cells)
            .map(|c| (c.text, c.tone))
            .collect::<Vec<_>>()
    };
    let has = |cells: &[(String, Tone)], text: &str, tone| {
        cells.iter().any(|(t, c)| t == text && *c == tone)
    };
    assert!(has(
        &status(Some(LutStatus::Applied), None),
        labels::APPLIED,
        Tone::Secondary
    ));
    assert!(has(
        &status(Some(LutStatus::NotAvailable), None),
        labels::NOT_AVAILABLE_NO_PICTURE,
        Tone::Caution
    ));
    let fault = status(Some(LutStatus::Fault("No GPU.".into())), Some("Line 2."));
    assert!(has(&fault, "FAULT. No GPU.", Tone::Warning));
    assert!(has(&fault, "BAD LUT FILE. Line 2.", Tone::Caution));
}

fn row_of(vm: &mut ViewModel, tag: ColorTag) -> &mut ColorTagRow {
    let i = ColorTag::ALL.iter().position(|t| *t == tag).unwrap();
    &mut vm.tabs.color.tags[i]
}

/// A press goes down and up at `p`.
fn press(h: &mut Harness<'_, Panel>, p: Pos2) {
    h.drag_at(p);
    h.step();
    h.drop_at(p);
    h.run();
}

/// The rect of `text` that is lowest right: the value in use of a row, or a row of its menu.
fn last_rect(h: &Harness<'_, Panel>, text: &str) -> Rect {
    text_rects(h)
        .into_iter()
        .filter(|(t, _)| t == text)
        .map(|(_, r)| r)
        .max_by(|a, b| (a.left() + a.top()).total_cmp(&(b.left() + b.top())))
        .unwrap_or_else(|| panic!("{text}: {:?}", texts(h)))
}

#[test]
fn each_tag_has_a_menu_with_auto_first() {
    for (tag, choice, want) in [
        (ColorTag::Matrix, "BT.2020 NC", Some(2)),
        (ColorTag::Range, "FULL", Some(1)),
        (ColorTag::Primaries, "DCI-P3", Some(3)),
        (ColorTag::Transfer, "HLG (ARIB STD-B67)", Some(2)),
        (ColorTag::Range, labels::AUTO, None),
    ] {
        let mut h = color_tab(tagged());
        let shown = row_of(&mut h.state_mut().vm, tag).in_use.clone().unwrap();
        let name = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == tag.label())
            .unwrap()
            .1;
        let button = text_rects(&h)
            .into_iter()
            .filter(|(t, r)| *t == shown && (r.center().y - name.center().y).abs() < 3.0)
            .max_by(|a, b| a.1.left().total_cmp(&b.1.left()))
            .unwrap()
            .1;
        press(&mut h, button.center());
        assert_eq!(h.state().view.color_menu, Some(tag));
        assert_eq!(count(&h, labels::AUTO), 1);
        let p = last_rect(&h, choice).center();
        press(&mut h, p);
        assert_eq!(
            h.state().actions,
            [Action::OverrideColor(tag, want)],
            "{choice}"
        );
        assert_eq!(h.state().view.color_menu, None, "the menu closes");
    }
}

#[test]
fn an_override_shows_next_to_the_tag_of_the_file() {
    let mut vm = tagged();
    let row = row_of(&mut vm, ColorTag::Matrix);
    row.in_use = Some("BT.2020 NC".into());
    row.chosen = Some(2);
    let h = color_tab(vm);
    assert_eq!(count(&h, labels::OVERRIDE), 1);
    assert_eq!(text_color(&h, labels::OVERRIDE), Some(theme::STATUS_WARN));
    let rects = text_rects(&h);
    let find = |text: &str| rects.iter().find(|(t, _)| t == text).unwrap().1;
    // The file still says BT.601, left of the value in use and under FILE VALUE.
    let (file, used) = (find("BT.601"), find("BT.2020 NC"));
    assert!((file.center().y - used.center().y).abs() < 3.0);
    assert!(file.right() < used.left());
    assert!((file.right() - find(labels::FILE_VALUE).right()).abs() < 2.0);
    // OVERRIDE is under the value in use, not under the value of the file.
    assert!(find(labels::OVERRIDE).left() > file.right());
}

#[test]
fn a_conflict_shows_both_values() {
    let mut vm = tagged();
    row_of(&mut vm, ColorTag::Matrix).conflict = Some(("BT.2020 NC".into(), "BT.601".into()));
    let h = color_tab(vm);
    let rects = text_rects(&h);
    let same_row = |a: &str, b: &str| {
        let at = |t: &str| {
            rects
                .iter()
                .filter(|(x, _)| x == t)
                .map(|r| r.1.center().y)
                .collect::<Vec<_>>()
        };
        at(a)
            .iter()
            .any(|y| at(b).iter().any(|z| (y - z).abs() < 3.0))
    };
    assert!(same_row(labels::MATRIX, labels::CONFLICT));
    assert!(same_row(labels::CONTAINER, "BT.2020 NC"));
    assert!(same_row(labels::BITSTREAM, "BT.601"));
    assert_eq!(text_color(&h, labels::CONFLICT), Some(theme::STATUS_WARN));
}

#[test]
fn a_tag_without_choices_has_no_button() {
    let mut vm = tagged();
    for row in &mut vm.tabs.color.tags {
        row.choices.clear();
    }
    let mut h = color_tab(vm);
    let p = last_rect(&h, "BT.601").center();
    press(&mut h, p);
    assert_eq!(h.state().view.color_menu, None);
    assert!(h.state().actions.is_empty());
}

/// No value is cut at the narrowest right column, in the state with the most text.
#[test]
fn the_tags_fit_the_narrowest_column() {
    let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(theme::RIGHT_COLUMN_MIN_WIDTH, 700.0));
    let mut vm = tagged();
    let row = row_of(&mut vm, ColorTag::Transfer);
    row.conflict = Some(("PQ (SMPTE ST 2084)".into(), "HLG (ARIB STD-B67)".into()));
    row.in_use = Some("PQ (SMPTE ST 2084)".into());
    row.chosen = Some(1);
    let row = row_of(&mut vm, ColorTag::Primaries);
    row.file = Field::Header("SMPTE 170M".into());
    row.in_use = Some("SMPTE 170M".into());
    let row = row_of(&mut vm, ColorTag::Matrix);
    row.file = Field::NotInHeader;
    row.in_use = Some("SMPTE 240M".into());
    let mut h = harness(
        vm,
        area.size().into(),
        |_| Rect::from_min_size(Pos2::ZERO, egui::vec2(theme::RIGHT_COLUMN_MIN_WIDTH, 700.0)),
        tabs::show,
    );
    h.state_mut().view.tab = Tab::Color;
    h.run();
    let cut: Vec<_> = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) if t.galley.elided => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(cut, [""; 0], "cut");
    // The table has the short name, and nothing leaves the column.
    assert!(texts(&h).iter().any(|t| t == "HLG"));
    for (t, r) in text_rects(&h) {
        assert!(area.contains_rect(r), "{t} {r:?}");
    }
}

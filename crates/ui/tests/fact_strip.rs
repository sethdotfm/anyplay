mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{alpha_view, error_text, fact_strip};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect};
use egui_kittest::{Harness, kittest::Queryable};

const W1440: [f32; 2] = [1440.0, 900.0];
const W1280: [f32; 2] = [1280.0, 720.0];

fn cell(id: FactId, value: &str, tags: &[FactTag]) -> FactCell {
    FactCell {
        id,
        value: FactValue::Text(value.into()),
        tags: tags.to_vec(),
    }
}

fn header_facts() -> FactStrip {
    FactStrip {
        cells: vec![
            cell(FactId::Codec, "ProRes 422 HQ", &[]),
            cell(FactId::FrameSize, "1920\u{d7}1080", &[]),
            cell(FactId::FrameRate, "25 fps", &[]),
            cell(FactId::Scan, "PROGRESSIVE", &[]),
            cell(FactId::Color, "BT.709 LIMITED SDR", &[]),
            cell(FactId::Audio, "16 CH 48 kHz 24 bit", &[]),
            cell(FactId::Duration, "00:02:00:00", &[]),
            cell(FactId::BitRate, "184 Mb/s", &[]),
        ],
    }
}

fn strip<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.fact_strip, fact_strip::show);
    h.run();
    h
}

fn file_with(strip: FactStrip) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.fact_strip = strip;
    vm
}

fn region(size: [f32; 2]) -> Regions {
    Regions::of(Rect::from_min_size(
        Pos2::ZERO,
        egui::vec2(size[0], size[1]),
    ))
}

#[test]
fn fact_strip_shows_header_facts() {
    let mut facts = header_facts();
    facts.cells[0].tags = vec![FactTag::new(labels::ALPHA)];
    facts.cells[2].tags = vec![FactTag::new(labels::VFR_LIKELY)];
    facts.cells[6].value = FactValue::NotInHeader;
    facts.cells.pop();
    let h = strip(file_with(facts), W1440);
    let painted = texts(&h);
    for id in FactId::ALL {
        assert!(painted.iter().any(|t| t == id.label()), "{}", id.label());
    }
    for want in [
        "ProRes 422 HQ",
        "1920\u{d7}1080",
        "25 fps",
        "PROGRESSIVE",
        "BT.709 LIMITED SDR",
        "16 CH 48 kHz 24 bit",
        labels::ALPHA,
        labels::VFR_LIKELY,
    ] {
        assert!(painted.iter().any(|t| t == want), "{want}: {painted:?}");
    }
    // A value that the header lacks is "--" in amber. The cell that the list lacks has no header: grey.
    let dashes: Vec<_> = text_rects(&h)
        .into_iter()
        .filter(|(t, _)| t == "--")
        .collect();
    assert_eq!(dashes.len(), 2);
    assert_eq!(text_color(&h, labels::VFR_LIKELY), Some(theme::STATUS_WARN));
    assert_eq!(text_color(&h, labels::ALPHA), Some(theme::TEXT_MUTED));
    assert_eq!(text_color(&h, "ProRes 422 HQ"), Some(theme::TEXT));
}

#[test]
fn dashes_are_amber_for_a_file_and_grey_without_a_header() {
    let mut facts = header_facts();
    facts.cells[7].value = FactValue::NotInHeader;
    facts.cells[6].value = FactValue::NoHeader;
    let h = strip(file_with(facts), W1440);
    let colors: Vec<_> = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "--" => {
                Some(t.galley.job.sections[0].format.color)
            }
            _ => None,
        })
        .collect();
    assert!(colors.contains(&theme::STATUS_WARN) && colors.contains(&theme::TEXT_MUTED));
}

#[test]
fn fact_strip_fits_longest_values_at_1280() {
    let tag = |t: &str| vec![FactTag::new(t)];
    let facts = FactStrip {
        cells: vec![
            cell(
                FactId::Codec,
                "QuickTime Animation",
                &[FactTag::new(labels::ALPHA)],
            ),
            cell(FactId::FrameSize, "7680\u{d7}4320", &[]),
            cell(FactId::FrameRate, "119.88 fps", &tag(labels::VFR_LIKELY)),
            cell(FactId::Scan, "INTERLACED TFF", &[]),
            cell(
                FactId::Color,
                "SMPTE 170M LIMITED SDR",
                &tag(labels::HDR_TONE_MAPPED),
            ),
            cell(FactId::Audio, "32 CH 48 kHz 24 bit", &[]),
            cell(FactId::Duration, "10:00:00:00", &[]),
            cell(FactId::BitRate, "999 Mb/s", &[]),
        ],
    };
    let h = strip(file_with(facts), W1280);
    let cells = fact_strip::cell_rects(region(W1280).fact_strip);
    let all = text_rects(&h);
    assert!(all.len() >= 16, "{all:?}");
    for (text, rect) in all {
        let home = cells
            .iter()
            .find(|c| c.contains(rect.center()))
            .unwrap_or_else(|| panic!("{text} is outside every cell"));
        assert!(
            home.left() <= rect.left() && rect.right() <= home.right(),
            "{text} {rect:?} leaves its cell {home:?}"
        );
    }
    // The caption and the tag do not meet.
    let rects = text_rects(&h);
    let width = |t: &str| rects.iter().find(|(x, _)| x == t).unwrap().1;
    assert!(width(labels::FRAME_RATE).right() < width(labels::VFR_LIKELY).left());
    assert!(width(labels::TAB_COLOR).right() < width(labels::HDR_TONE_MAPPED).left());
}

#[test]
fn fact_strip_widths_follow_the_revision() {
    let cells = fact_strip::cell_rects(region(W1280).fact_strip);
    let widths: Vec<f32> = cells.iter().map(|c| c.width()).collect();
    assert_eq!(
        widths[1..],
        [112.0, 192.0, 144.0, 208.0, 184.0, 120.0, 104.0]
    );
    // The spare width goes to CODEC.
    let wide = fact_strip::cell_rects(region(W1440).fact_strip);
    assert_eq!(wide[1].width(), 112.0);
    assert_eq!(wide[0].width() - cells[0].width(), 160.0);
    assert_eq!(region(W1280).fact_strip.height(), 48.0);
}

#[test]
fn fact_cell_press_opens_related_tab() {
    let expected = [
        (FactId::Codec, Tab::Video),
        (FactId::FrameSize, Tab::Video),
        (FactId::FrameRate, Tab::Video),
        (FactId::Scan, Tab::Video),
        (FactId::Color, Tab::Color),
        (FactId::Audio, Tab::Audio),
        (FactId::Duration, Tab::File),
        (FactId::BitRate, Tab::File),
    ];
    for (id, tab) in expected {
        let mut h = strip(file_with(header_facts()), W1440);
        // Start on a tab that is none of the targets.
        h.state_mut().view.tab = Tab::Metadata;
        h.get_by_label(id.label()).click();
        h.run();
        assert_eq!(h.state().view.tab, tab, "{}", id.label());
        assert_eq!(h.state().actions, [Action::ShowTab(tab)], "{}", id.label());
    }
}

#[test]
fn fact_cell_press_does_nothing_in_the_empty_state() {
    let mut h = strip(testing::empty(), W1440);
    assert!(texts(&h).iter().filter(|t| *t == "--").count() == 8);
    for id in FactId::ALL {
        assert_eq!(text_color(&h, id.label()), Some(theme::TEXT_DISABLED));
    }
    let p = fact_strip::cell_rects(region(W1440).fact_strip)[1].center();
    h.hover_at(p);
    h.step();
    h.drag_at(p);
    h.step();
    h.drop_at(p);
    h.step();
    assert!(h.state().actions.is_empty());
}

#[test]
fn color_cell_shows_assumed_tag() {
    let mut facts = header_facts();
    facts.cells[4].tags = vec![FactTag::new(labels::ASSUMED)];
    let h = strip(file_with(facts), W1440);
    assert!(texts(&h).iter().any(|t| t == labels::ASSUMED));
    assert_eq!(text_color(&h, labels::ASSUMED), Some(theme::STATUS_WARN));
    let rects = text_rects(&h);
    let tag = rects.iter().find(|(t, _)| t == labels::ASSUMED).unwrap().1;
    let color_cell = fact_strip::cell_rects(region(W1440).fact_strip)[4];
    assert!(color_cell.contains_rect(tag));
}

#[test]
fn picture_has_no_badges() {
    let mut vm = file_with(header_facts());
    vm.picture.alpha = true;
    vm.fact_strip.cells[4].tags = vec![FactTag::new(labels::ASSUMED)];
    vm.fact_strip.cells[0].tags = vec![FactTag::new(labels::ALPHA)];
    let mut h = harness(
        vm,
        [1440.0, 900.0],
        |r| r.picture,
        |ui, cx, rect| {
            error_text::show(ui, cx, rect);
            alpha_view::show(ui, cx, rect);
        },
    );
    h.run();
    // The only text on the picture is the ALPHA VIEW control.
    let painted = texts(&h);
    for word in [
        "BT.709",
        "LIMITED",
        labels::SDR,
        labels::ASSUMED,
        labels::HDR_TONE_MAPPED,
    ] {
        assert!(!painted.iter().any(|t| t == word), "{word}: {painted:?}");
    }
    assert!(!painted.iter().any(|t| t == labels::ALPHA), "{painted:?}");
}

#[test]
fn empty_fact_cells_show_no_value() {
    let h = strip(testing::empty(), W1440);
    let all = texts(&h);
    for id in FactId::ALL {
        assert!(all.iter().any(|t| t == id.label()), "{}", id.label());
    }
    assert_eq!(all.iter().filter(|t| *t == "--").count(), FactId::ALL.len());
    for (t, c) in shapes(&h).into_iter().filter_map(|s| match s {
        egui::Shape::Text(t) => Some((
            t.galley.text().to_owned(),
            t.galley.job.sections[0].format.color,
        )),
        _ => None,
    }) {
        assert_eq!(c, theme::TEXT_DISABLED, "{t} is not disabled text");
    }
}

#[test]
fn fact_strip_shows_dar() {
    let mut facts = header_facts();
    facts.cells[1].tags = vec![FactTag::new("16:9")];
    let h = strip(file_with(facts), W1440);
    assert!(texts(&h).iter().any(|t| t == "16:9"));
    // A header conflict replaces the DAR with a caution word.
    let mut facts = header_facts();
    facts.cells[1].tags = vec![FactTag::new(labels::CONFLICT)];
    let h = strip(file_with(facts), W1440);
    assert_eq!(text_color(&h, labels::CONFLICT), Some(theme::STATUS_WARN));
}

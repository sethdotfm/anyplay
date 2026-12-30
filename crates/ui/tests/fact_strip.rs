mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{alpha_view, error_text, fact_strip, picture};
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
    // Cell 6 is left of cell 7: grey without a header, then amber for the value that is not in it.
    let mut dashes: Vec<_> = shapes(&h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "--" => {
                Some((t.pos.x, t.galley.job.sections[0].format.color))
            }
            _ => None,
        })
        .collect();
    dashes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let colors: Vec<_> = dashes.into_iter().map(|(_, c)| c).collect();
    assert_eq!(colors, [theme::TEXT_MUTED, theme::STATUS_WARN]);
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
        [128.0, 192.0, 144.0, 208.0, 184.0, 120.0, 104.0]
    );
    // The spare width goes to CODEC.
    let wide = fact_strip::cell_rects(region(W1440).fact_strip);
    assert_eq!(wide[1].width(), 128.0);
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
fn the_override_tag_has_a_press_that_sets_auto() {
    for size in [W1280, W1440] {
        let mut facts = header_facts();
        facts.cells[4] = cell(
            FactId::Color,
            "SMPTE 170M LIMITED SDR",
            &[FactTag::new(labels::OVERRIDE)],
        );
        let mut h = strip(file_with(facts), size);
        assert_eq!(text_color(&h, labels::OVERRIDE), Some(theme::STATUS_WARN));
        let color_cell = fact_strip::cell_rects(region(size).fact_strip)[4];
        let x = fact_strip::auto_rect(color_cell);
        assert!(color_cell.contains_rect(x));
        assert!(x.width() >= 24.0 && x.height() >= 24.0);
        let rects = text_rects(&h);
        let at = |t: &str| rects.iter().find(|(s, _)| s == t).unwrap().1;
        assert!(
            at(labels::OVERRIDE).right() <= x.left() + 1.0,
            "{:?} {x:?}",
            at(labels::OVERRIDE)
        );
        assert!(at(labels::OVERRIDE).left() > at(FactId::Color.label()).right());
        // One press, and it does not open the tab.
        h.drag_at(x.center());
        h.step();
        h.drop_at(x.center());
        h.run();
        assert_eq!(h.state().actions, [Action::ColorAuto]);
        // Beside the X the cell opens the COLOR tab as before.
        h.state_mut().actions.clear();
        let p = color_cell.left_center() + egui::vec2(20.0, 0.0);
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.run();
        assert_eq!(h.state().actions, [Action::ShowTab(Tab::Color)]);
    }
}

#[test]
fn the_color_cell_has_no_press_for_auto_without_an_override() {
    let mut facts = header_facts();
    facts.cells[4].tags = vec![FactTag::new(labels::CONFLICT)];
    let mut h = strip(file_with(facts), W1280);
    let x = fact_strip::auto_rect(fact_strip::cell_rects(region(W1280).fact_strip)[4]);
    h.drag_at(x.center());
    h.step();
    h.drop_at(x.center());
    h.run();
    assert_eq!(h.state().actions, [Action::ShowTab(Tab::Color)]);
}

fn picture_with(vm: ViewModel) -> egui_kittest::Harness<'static, Panel> {
    harness(
        vm,
        [1440.0, 900.0],
        |r| r.picture,
        |ui, cx, rect| {
            error_text::show(ui, cx, rect);
            picture::show(ui, cx, rect);
            alpha_view::show(ui, cx, rect);
        },
    )
}

#[test]
fn picture_has_no_badges() {
    let mut vm = file_with(header_facts());
    vm.picture.alpha = true;
    vm.fact_strip.cells[4].tags = vec![FactTag::new(labels::ASSUMED)];
    vm.fact_strip.cells[0].tags = vec![FactTag::new(labels::ALPHA)];
    let mut h = picture_with(vm);
    h.run();
    // The color, tone and alpha facts stay in the fact strip. Nothing on the picture looks like a button.
    let painted = texts(&h);
    for word in [
        "BT.709",
        "LIMITED",
        labels::SDR,
        labels::ASSUMED,
        labels::HDR_TONE_MAPPED,
        labels::ALPHA,
        labels::FILL,
        labels::KEY,
        labels::SPLIT,
    ] {
        assert!(!painted.iter().any(|t| t == word), "{word}: {painted:?}");
    }
}

#[test]
fn alpha_badge_is_absent_without_alpha() {
    let mut vm = file_with(header_facts());
    vm.picture.alpha = false;
    let mut h = picture_with(vm);
    h.run();
    assert!(
        !texts(&h).iter().any(|t| t == labels::ALPHA),
        "{:?}",
        texts(&h)
    );
    // A track with alpha but no picture (a failed open) has no badge either.
    let mut vm = file_with(header_facts());
    vm.picture.alpha = true;
    vm.picture.error = Some((
        Fault::new(FaultKind::CannotPlayThisFile),
        "No decoder.".into(),
    ));
    let mut h = picture_with(vm);
    h.run();
    assert!(!texts(&h).iter().any(|t| t == labels::ALPHA));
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

fn rate_facts(live: Option<(&str, bool)>) -> FactStrip {
    let mut facts = header_facts();
    facts.cells[2] = match live {
        Some((measured, slow)) => FactCell {
            id: FactId::FrameRate,
            value: FactValue::Rate {
                nominal: "25 fps".into(),
                measured: measured.into(),
                slow,
            },
            tags: if slow {
                vec![FactTag::new(labels::SLOW)]
            } else {
                Vec::new()
            },
        },
        None => cell(FactId::FrameRate, "25 fps", &[]),
    };
    facts
}

#[test]
fn frame_rate_cell_shows_the_measured_rate_while_playing() {
    let h = strip(file_with(rate_facts(Some(("24.9", false)))), W1280);
    let t = texts(&h);
    assert!(t.iter().any(|x| x == "25 fps"), "{t:?}");
    assert!(t.iter().any(|x| x == "  \u{2009}  24.9"), "{t:?}");
}

#[test]
fn frame_rate_cell_is_neutral_when_the_player_keeps_up() {
    let h = strip(file_with(rate_facts(Some(("25.0", false)))), W1280);
    assert_eq!(text_color(&h, "  \u{2009}  25.0"), Some(theme::TEXT_MUTED));
    assert_eq!(text_color(&h, "25 fps"), Some(theme::TEXT));
    assert!(!texts(&h).iter().any(|x| x == labels::SLOW));
}

#[test]
fn frame_rate_cell_is_red_with_slow_when_behind() {
    let h = strip(file_with(rate_facts(Some(("19.0", true)))), W1280);
    assert_eq!(
        text_color(&h, "  \u{2009}  19.0"),
        Some(theme::STATUS_ERROR)
    );
    assert_eq!(text_color(&h, labels::SLOW), Some(theme::STATUS_ERROR));
    // The caption and SLOW do not meet in the 192 px cell.
    let rects = text_rects(&h);
    let r = |t: &str| rects.iter().find(|(x, _)| x == t).unwrap().1;
    assert!(r(labels::FRAME_RATE).right() < r(labels::SLOW).left());
}

#[test]
fn frame_rate_cell_shows_only_the_nominal_rate_when_paused() {
    let h = strip(file_with(rate_facts(None)), W1280);
    let t = texts(&h);
    assert!(t.iter().any(|x| x == "25 fps"));
    assert!(!t.iter().any(|x| x.contains('\u{2009}')), "{t:?}");
    assert!(!t.iter().any(|x| x == labels::SLOW));
}

#[test]
fn dar_text_does_not_overlap_the_frame_size_caption() {
    for dar in ["16:9", "2.39:1", "21:9"] {
        let mut facts = header_facts();
        facts.cells[1].tags = vec![FactTag::new(dar)];
        let h = strip(file_with(facts), W1280);
        let rects = text_rects(&h);
        let caption = rects
            .iter()
            .find(|(x, _)| x == labels::FRAME_SIZE)
            .unwrap()
            .1;
        if let Some((_, tag)) = rects.iter().find(|(x, _)| x == dar) {
            assert!(caption.right() < tag.left(), "{dar} meets the caption");
        }
        // The value never loses its place.
        assert!(texts(&h).iter().any(|x| x == "1920\u{d7}1080"));
    }
}

#[test]
fn fact_cells_keep_their_padding() {
    // CODEC's caption sits a full pad inside its cell, and the 16:9 tag a full pad from the rule.
    let mut facts = header_facts();
    facts.cells[1].tags = vec![FactTag::new("16:9")];
    for size in [W1280, W1440] {
        let mut h = strip(file_with(facts.clone()), size);
        h.run();
        let cells = fact_strip::cell_rects(region(size).fact_strip);
        let rects = text_rects(&h);
        let at = |t: &str| {
            rects
                .iter()
                .find(|(x, _)| x == t)
                .unwrap_or_else(|| panic!("{t}"))
                .1
        };
        let pad = theme::FACT_CELL_PAD_X;
        assert!(
            at(labels::CODEC).left() >= cells[0].left() + pad - 0.5,
            "{:?}",
            at(labels::CODEC)
        );
        let tag = at("16:9");
        assert!(
            tag.right() <= cells[1].right() - pad + 0.5,
            "{tag:?} {:?}",
            cells[1]
        );
        assert!(at(labels::FRAME_SIZE).right() < tag.left());
    }
}

#[test]
fn fact_strip_draws_a_rule_between_two_tags() {
    // The x of each vertical rule in the caption row of CODEC.
    let rules = |tags: &[FactTag]| -> (Vec<f32>, Vec<(String, egui::Rect)>) {
        let facts = FactStrip {
            cells: vec![cell(FactId::Codec, "ProRes 4444", tags)],
        };
        let h = strip(file_with(facts), W1280);
        let codec = fact_strip::cell_rects(region(W1280).fact_strip)[0].shrink(4.0);
        let xs = shapes(&h)
            .into_iter()
            .filter_map(|s| match s {
                egui::Shape::LineSegment { points: [a, b], .. }
                    if a.x == b.x && codec.contains(*a) && codec.contains(*b) =>
                {
                    Some(a.x)
                }
                _ => None,
            })
            .collect();
        (xs, text_rects(&h))
    };
    let alpha = FactTag::new(labels::ALPHA);
    let cc = FactTag::cc(2).unwrap();
    let (xs, texts) = rules(&[alpha.clone(), cc]);
    let rect = |t: &str| texts.iter().find(|(x, _)| x == t).unwrap().1;
    assert_eq!(xs.len(), 1, "{xs:?}");
    assert!(rect(labels::ALPHA).right() < xs[0] && xs[0] < rect("CC 2").left());
    // One tag has nothing to be divided from.
    assert!(rules(&[alpha]).0.is_empty());
}

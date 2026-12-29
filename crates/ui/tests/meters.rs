mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::loudness;
use anyplay_ui::panels::meters::{self, Bracket};
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Key, Modifiers, Pos2, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn regions(size: [f32; 2]) -> Regions {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1])))
}

fn model(n: usize) -> ViewModel {
    ViewModel {
        audio: testing::mono_audio(n),
        ..testing::normal_file()
    }
}

fn panel<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    harness(vm, size, |r| r.meters, meters::show)
}

fn press(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

fn layout(n: usize) -> meters::Layout {
    layout_at(SIZE, n)
}

fn layout_at(size: [f32; 2], n: usize) -> meters::Layout {
    meters::layout(regions(size).meters, n)
}

fn is_grey(c: Color32) -> bool {
    // Belay neutrals lean a little blue, so "grey" means a hue spread of 24 or less.
    c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b()) <= 24
}

#[test]
fn meters_16_and_32_fit() {
    for n in [16, 32] {
        let section = regions(SIZE).meters;
        let l = layout(n);
        assert_eq!(l.channels.len(), n);
        for pair in l.channels.windows(2) {
            assert!(
                pair[0].column.right() < pair[1].column.left(),
                "columns overlap"
            );
        }
        let first = l.channels[0].column;
        let last = l.channels[n - 1].column;
        assert!(
            last.right() <= section.right() - theme::SPACE_5 + 0.01,
            "{n} channels run past the column"
        );
        assert!(first.left() >= section.left() + theme::SPACE_5 + 28.0);
        assert!(
            l.brackets.bottom() <= section.bottom(),
            "brackets leave the section"
        );
        // About 29 px at 16 channels, about 13 px at 32, at the default width (DESIGN.md).
        let w = first.width();
        if n == 16 {
            assert!((27.0..=30.0).contains(&w), "{w}");
        } else {
            assert!((12.0..=14.0).contains(&w), "{w}");
        }
        // Every SOLO cell is a click target, at the first, middle and last channel.
        let mut h = panel(model(n), SIZE);
        h.run();
        for number in [1, n / 2, n] {
            let cell = l.channels[number - 1].solo;
            h.state_mut().actions.clear();
            press(&mut h, cell.center());
            assert_eq!(
                h.state().actions,
                [Action::ToggleSolo(number)],
                "channel {number}"
            );
        }
    }
}

#[test]
fn control_band_has_the_volume_only() {
    let h = panel(model(8), SIZE);
    let l = layout(8);
    let section = regions(SIZE).meters;
    // The fader takes the band from inset to inset.
    assert!((l.volume.left() - (section.left() + theme::SPACE_5)).abs() < 0.01);
    assert!((l.volume.right() - (section.right() - theme::SPACE_5)).abs() < 0.01);
    assert!(l.reset.top() > section.top() + theme::METER_CONTROL_BAND);
    // SOLO, MUTE and MONITOR are captions of the strip rows now, never buttons in the band.
    for label in [labels::SOLO, labels::MUTE, labels::MONITOR] {
        assert!(h.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn meter_bar_is_at_most_40_px_wide() {
    for n in [1, 2, 8, 16, 32] {
        let l = layout(n);
        for c in &l.channels {
            assert!(c.bar.width() <= theme::METER_BAR_MAX_WIDTH + 0.01, "{n}");
        }
        for pair in l.channels.windows(2) {
            assert!(
                (pair[1].bar.left() - pair[0].bar.right() - 2.0).abs() < 0.01,
                "bars are 2 px apart"
            );
        }
    }
    assert_eq!(theme::METER_BAR_MAX_WIDTH, 40.0);
    // Two channels stay at 40 px, not two slabs that fill the column.
    assert_eq!(layout(2).channels[0].bar.width(), 40.0);
    assert!(layout(16).channels[0].bar.width() < 40.0);
}

#[test]
fn meter_scale_has_unit() {
    let mut h = panel(model(8), SIZE);
    h.run();
    let l = layout(8);
    let (_, unit) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::DBFS)
        .expect("dBFS under the scale");
    // On the bottom line at the left of the scale, clear of the -60 label and of the SOLO row.
    let bottom = l.channels[0].bar.bottom();
    assert!(
        unit.bottom() <= bottom + 1.0 && unit.top() >= bottom - 16.0,
        "{unit:?} {bottom}"
    );
    assert!(unit.bottom() <= l.channels[0].solo.top(), "{unit:?}");
    assert!(unit.left() >= l.scale.left() && unit.right() <= l.scale.right());
    let (_, sixty) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "\u{2212}60")
        .expect("-60");
    assert!(unit.right() < sixty.left(), "{unit:?} {sixty:?}");
}

#[test]
fn scale_labels_do_not_overlap_at_min_height() {
    // 1280 x 600 is short enough that the bars sit at the 120 px minimum.
    let size = [1280.0, 600.0];
    assert_eq!(layout_at(size, 8).channels[0].bar.height(), 120.0);
    let mut h = panel(model(8), size);
    h.run();
    let marks = [
        "0",
        "\u{2212}6",
        "\u{2212}12",
        "\u{2212}20",
        "\u{2212}30",
        "\u{2212}40",
        "\u{2212}60",
    ];
    let mut rects: Vec<Rect> = text_rects(&h)
        .into_iter()
        .filter(|(t, _)| marks.contains(&t.as_str()))
        .map(|(_, r)| r)
        .collect();
    assert_eq!(rects.len(), marks.len());
    rects.sort_by(|a, b| a.top().total_cmp(&b.top()));
    for pair in rects.windows(2) {
        assert!(
            pair[0].bottom() <= pair[1].top() + 0.01,
            "{:?} touches {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn channel_numbers_show_odd_channels_above_16() {
    let numbers = |h: &Harness<Panel>| -> Vec<String> {
        text_rects(h)
            .into_iter()
            .map(|(t, _)| t)
            .filter(|t| t.parse::<usize>().is_ok())
            .collect()
    };
    for (count, odd_only) in [(16, false), (17, true), (32, true)] {
        let mut h = panel(model(count), SIZE);
        h.run();
        let shown = numbers(&h);
        assert!(shown.contains(&"1".to_owned()), "{count}");
        assert_eq!(shown.contains(&"2".to_owned()), !odd_only, "{count}");
        let l = layout(count);
        assert_eq!(l.channels[1].numbered, !odd_only);
        assert!(l.channels[2].numbered);
        // Each number sits in its channel's SOLO cell.
        let (_, one) = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == "1")
            .expect("channel 1");
        assert!(l.channels[0].solo.contains_rect(one), "{count}");
    }
}

#[test]
fn strip_rows_sit_under_the_bars_with_captions_at_the_side() {
    for n in [2, 16, 32] {
        let l = layout(n);
        for c in &l.channels {
            assert!(
                c.solo.top() >= c.bar.bottom() + theme::METER_NUMBERS_GAP - 0.01,
                "{n}"
            );
            assert!(c.mute.top() >= c.solo.bottom() + theme::METER_STRIP_GAP - 0.01);
            assert!(c.monitor.top() >= c.mute.bottom() + theme::METER_STRIP_GAP - 0.01);
            assert_eq!(c.solo.height(), theme::METER_STRIP_ROW);
            // Square, or as wide as a narrower bar, and centered under the bar.
            let side = c.bar.width().min(theme::METER_STRIP_ROW);
            assert!((c.solo.width() - side).abs() < 0.01, "{n}");
            assert!((c.solo.center().x - c.bar.center().x).abs() < 0.01, "{n}");
            assert!(c.monitor.bottom() <= l.brackets.top() - theme::METER_BRACKET_GAP + 0.01);
        }
        assert!((l.solo_caption.center().y - l.channels[0].solo.center().y).abs() < 0.01);
        assert!((l.monitor_caption.center().y - l.channels[0].monitor.center().y).abs() < 0.01);
    }
    let mut h = panel(model(32), SIZE);
    h.run();
    let l = layout(32);
    for (label, row) in [
        (labels::SOLO, l.solo_caption),
        (labels::MUTE, l.mute_caption),
        (labels::MONITOR, l.monitor_caption),
    ] {
        let (_, r) = text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} caption"));
        assert!(
            r.left() >= l.scale.left() && r.right() <= l.scale.right(),
            "{label} {r:?}"
        );
        assert!(
            r.right() <= l.channels[0].bar.left(),
            "{label} clear of the bars"
        );
        assert!((r.center().y - row.center().y).abs() < 1.0, "{label}");
    }
}

#[test]
fn strip_cells_solo_mute_and_route() {
    let mut h = panel(model(16), SIZE);
    h.run();
    let l = layout(16);
    press(&mut h, l.channels[4].solo.center());
    assert_eq!(h.state().actions, [Action::ToggleSolo(5)]);
    press(&mut h, l.channels[4].mute.center());
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleMute(5)));
    press(&mut h, l.channels[2].monitor.center());
    assert_eq!(h.state().actions.last(), Some(&Action::CycleRoute(3)));
    // The cells are buttons with their channel in the name.
    h.get_by_label(&labels::ch_solo(16));
    h.get_by_label(&labels::ch_mute(16));
    h.get_by_label(&labels::ch_output(16));
}

#[test]
fn a_press_on_an_unclipped_bar_does_nothing() {
    let mut h = panel(model(16), SIZE);
    h.run();
    press(&mut h, layout(16).channels[4].bar.center());
    assert!(h.state().actions.is_empty());
}

#[test]
fn latched_strip_cells_take_the_latch_fill() {
    let mut vm = model(4);
    vm.audio.channels[1].soloed = true;
    vm.audio.channels[2].muted = true;
    let mut h = panel(vm, SIZE);
    h.run();
    let l = layout(4);
    let filled = |h: &Harness<Panel>, r: Rect| {
        shapes(h).into_iter().any(|s| match s {
            egui::Shape::Rect(x) => x.fill == theme::now().latch && x.rect == r,
            _ => false,
        })
    };
    assert!(filled(&h, l.channels[1].solo));
    assert!(!filled(&h, l.channels[1].mute));
    assert!(filled(&h, l.channels[2].mute));
    assert!(!filled(&h, l.channels[0].solo));
}

fn routes_model() -> ViewModel {
    let mut vm = model(4);
    let ch = &mut vm.audio.channels;
    ch[0].route = Some(Side::Left);
    ch[1].route = Some(Side::Right);
    ch[2].route = Some(Side::Mono);
    ch[3].route = None;
    vm
}

#[test]
fn route_marker_shows_route_from_model() {
    let mut h = panel(routes_model(), SIZE);
    h.run();
    let l = layout(4);
    let want = [
        Some(labels::ROUTE_LEFT),
        Some(labels::ROUTE_RIGHT),
        Some(labels::ROUTE_MONO),
        None,
    ];
    for (i, text) in want.iter().enumerate() {
        let shown: Vec<_> = text
            .map(|t| (t.to_string(), theme::CURRENT))
            .into_iter()
            .collect();
        assert_eq!(
            text_in(&h, l.channels[i].monitor),
            shown,
            "channel {}",
            i + 1
        );
        h.get_by_label(&labels::ch_output(i + 1));
    }
}

#[test]
fn reset_returns_action() {
    let mut h = panel(model(8), SIZE);
    h.run();
    h.get_by_label(labels::RESET).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ResetMeters]);
}

#[test]
fn alt_number_keys_solo_channels() {
    let mut h = panel(model(16), SIZE);
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num5);
    h.run();
    assert_eq!(h.state().actions, [Action::ToggleSolo(5)]);
    h.key_press_modifiers(Modifiers::ALT, Key::Num0);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleSolo(10)));
    // No channel 9 in a six channel file.
    let mut h = panel(
        ViewModel {
            audio: testing::mono_audio(6),
            ..testing::normal_file()
        },
        SIZE,
    );
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num9);
    h.run();
    assert!(h.state().actions.is_empty());
}

fn states_model() -> ViewModel {
    let mut vm = model(6);
    let ch = &mut vm.audio.channels;
    ch[1].soloed = true;
    ch[2].muted = true;
    ch[3].silent = true;
    ch[3].peak_dbfs = f32::NEG_INFINITY;
    ch[4].clipped = true;
    ch[4].peak_dbfs = 0.0;
    ch[4].true_peak_dbtp = 0.2;
    ch[5].route = Some(Side::Right);
    vm
}

fn text_in(h: &Harness<Panel>, rect: Rect) -> Vec<(String, Color32)> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if rect.contains_rect(t.visual_bounding_rect()) => Some((
                t.galley.text().to_string(),
                t.galley.job.sections[0].format.color,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn meter_states_draw() {
    let mut h = panel(states_model(), SIZE);
    h.run();
    let l = layout(6);

    // Normal: number in secondary text, no state color anywhere in the column.
    let normal = &l.channels[0];
    assert_eq!(
        text_in(&h, normal.solo),
        [("1".to_string(), theme::TEXT_MUTED)]
    );
    assert!(fill_colors_in(&h, normal.column).into_iter().all(is_grey));
    assert_eq!(fills_at(&h, normal.clip), [theme::AP_METER_TRACK]);

    // Soloed: the SOLO cell takes the latch fill, and its number the latch ink.
    let solo = &l.channels[1];
    assert!(fills_at(&h, solo.solo).contains(&theme::LATCH));
    assert_eq!(
        text_in(&h, solo.solo),
        [("2".to_string(), theme::TEXT_ON_LATCH)]
    );

    // Muted: bar at 35 percent, number struck through in the disabled color.
    let muted = &l.channels[2];
    let faded = theme::AP_METER_PEAK.gamma_multiply(0.35);
    assert!(
        fill_colors_in(&h, muted.bar).contains(&faded),
        "bar is not faded"
    );
    assert!(!fill_colors_in(&h, muted.bar).contains(&theme::AP_METER_PEAK));
    assert_eq!(
        text_in(&h, muted.solo),
        [("3".to_string(), theme::TEXT_DISABLED)]
    );
    assert!(fills_at(&h, muted.mute).contains(&theme::LATCH));

    // No signal: the number is amber.
    let silent = &l.channels[3];
    assert_eq!(
        text_in(&h, silent.solo),
        [("4".to_string(), theme::STATUS_WARN)]
    );

    // Clipped: red clip light and a red segment at the top of the bar.
    let clipped = &l.channels[4];
    assert_eq!(fills_at(&h, clipped.clip), [theme::STATUS_ERROR]);
    assert!(fill_colors_in(&h, clipped.bar).contains(&theme::STATUS_ERROR));

    // Monitor marker.
    assert_eq!(
        text_in(&h, l.channels[5].monitor),
        [(labels::ROUTE_RIGHT.to_string(), theme::CURRENT)]
    );
    assert!(
        text_in(&h, l.channels[0].monitor).is_empty(),
        "no route is a blank button"
    );
}

#[test]
fn meter_grey_when_healthy() {
    let mut h = panel(model(16), SIZE);
    h.run();
    let section = regions(SIZE).meters;
    let l = layout(16);
    for c in &l.channels {
        for color in fill_colors_in(&h, c.column) {
            assert!(is_grey(color), "{color:?} in a healthy channel");
        }
    }
    // The mode row has its latched selection, and nothing else in the section is colored.
    let colored: Vec<_> = fill_colors_in(&h, section)
        .into_iter()
        .filter(|c| !is_grey(*c))
        .collect();
    assert!(colored.is_empty(), "{colored:?}");
    assert!(!shapes(&h).into_iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == theme::STATUS_WARN || r.fill == theme::STATUS_ERROR)));
    // The bar does reach -3 dBFS.
    let bar = l.channels[0].bar;
    let y = meters::db_to_y(bar, -3.0);
    let peak = Rect::from_min_max(Pos2::new(bar.left(), y), bar.right_bottom());
    assert_eq!(fills_at(&h, peak), [theme::AP_METER_PEAK]);
}

#[test]
fn meter_amber_above_true_peak_limit() {
    let mut vm = model(2);
    vm.audio.channels[0].peak_dbfs = -2.0;
    vm.audio.channels[0].true_peak_dbtp = -0.5;
    vm.audio.channels[1].peak_dbfs = -2.0;
    vm.audio.channels[1].true_peak_dbtp = -1.0; // at the limit, not above it
    let mut h = panel(vm, SIZE);
    h.run();
    let l = layout(2);
    let bar = l.channels[0].bar;
    let hot = Rect::from_min_max(
        Pos2::new(bar.left(), meters::db_to_y(bar, -0.5)),
        Pos2::new(bar.right(), meters::db_to_y(bar, -1.0)),
    );
    assert_eq!(fills_at(&h, hot), [theme::STATUS_WARN]);
    // Grey below the limit.
    let grey = Rect::from_min_max(
        Pos2::new(bar.left(), meters::db_to_y(bar, -1.0)),
        bar.right_bottom(),
    );
    assert_eq!(fills_at(&h, grey), [theme::AP_METER_PEAK]);
    assert!(
        !fill_colors_in(&h, l.channels[1].column).contains(&theme::STATUS_WARN),
        "amber at the limit"
    );

    // A different limit moves the boundary.
    let mut vm = model(1);
    vm.audio.true_peak_limit_dbtp = -6.0;
    let mut h = panel(vm, SIZE);
    h.run();
    assert!(
        fill_colors_in(&h, layout(1).channels[0].column).contains(&theme::STATUS_WARN),
        "-3 dBFS is above a -6 dBTP limit"
    );
}

#[test]
fn track_brackets() {
    let mono16: Vec<Track> = (1..=16)
        .map(|n| Track {
            number: n,
            channel_count: 1,
            layout: "mono".into(),
        })
        .collect();
    assert_eq!(
        meters::brackets(&mono16),
        [Bracket {
            label: "TRACKS 1-16  \u{2009}  MONO".into(),
            first_channel: 0,
            channel_count: 16
        }]
    );
    let surround = [Track {
        number: 1,
        channel_count: 6,
        layout: "5.1".into(),
    }];
    assert_eq!(
        meters::brackets(&surround),
        [Bracket {
            label: "TRACK 1  \u{2009}  5.1".into(),
            first_channel: 0,
            channel_count: 6
        }]
    );
    // Monos next to each other share a bracket. A multichannel track splits them.
    let mixed = [
        Track {
            number: 1,
            channel_count: 1,
            layout: "mono".into(),
        },
        Track {
            number: 2,
            channel_count: 1,
            layout: "mono".into(),
        },
        Track {
            number: 3,
            channel_count: 2,
            layout: "stereo".into(),
        },
        Track {
            number: 4,
            channel_count: 1,
            layout: "mono".into(),
        },
    ];
    let b = meters::brackets(&mixed);
    assert_eq!(b.len(), 3);
    assert_eq!(
        b[0],
        Bracket {
            label: "TRACKS 1-2  \u{2009}  MONO".into(),
            first_channel: 0,
            channel_count: 2
        }
    );
    assert_eq!(
        b[1],
        Bracket {
            label: "TRACK 3  \u{2009}  STEREO".into(),
            first_channel: 2,
            channel_count: 2
        }
    );
    assert_eq!(
        b[2],
        Bracket {
            label: "TRACK 4  \u{2009}  MONO".into(),
            first_channel: 4,
            channel_count: 1
        }
    );
    assert!(meters::brackets(&[]).is_empty());

    // Drawn: one label over 16 channels, one over the 6 channels of a 5.1 track.
    let mut h = panel(model(16), SIZE);
    h.run();
    let all = texts(&h);
    assert_eq!(all.iter().filter(|t| t.contains("TRACK")).count(), 1);
    assert!(all.contains(&"TRACKS 1-16  \u{2009}  MONO".to_string()));

    let mut h = panel(testing::normal_file(), SIZE);
    h.run();
    let l = layout(6);
    let rects = text_rects(&h);
    let (_, r) = rects
        .iter()
        .find(|(t, _)| t == "TRACK 1  \u{2009}  5.1")
        .expect("no 5.1 bracket");
    assert!(r.left() >= l.channels[0].column.left() && r.right() <= l.channels[5].column.right());
    let line = shapes(&h).into_iter().any(|s| matches!(s, egui::Shape::LineSegment { points, .. }
        if points[0].x == l.channels[0].column.left() && points[1].x == l.channels[5].column.right()));
    assert!(line, "no bracket line over the six channels");
}

#[test]
fn meters_show_no_audio_note() {
    let mut h = panel(testing::no_audio_file(), SIZE);
    h.run();
    let all = texts(&h);
    assert!(all.contains(&labels::NO_AUDIO.to_string()), "{all:?}");
    assert!(!all.iter().any(|t| t.contains("IN FILE")), "{all:?}");
    // Grey secondary text: a normal state, not a caution.
    assert_eq!(text_color(&h, labels::NO_AUDIO), Some(theme::TEXT_MUTED));
    assert_ne!(text_color(&h, labels::NO_AUDIO), Some(theme::STATUS_WARN));
    let section = regions(SIZE).meters;
    let colors = fill_colors_in(&h, section);
    assert!(!colors.contains(&theme::STATUS_WARN), "amber without audio");
    assert!(!colors.contains(&theme::STATUS_ERROR), "red without audio");
    // Centred across the meter area, below the control band.
    let (_, r) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::NO_AUDIO)
        .unwrap();
    assert!(
        (r.center().x - section.center().x).abs() < 2.0,
        "{r:?} in {section:?}"
    );
    assert!(r.top() > layout(0).volume.bottom());
    assert!(r.bottom() < layout(0).reset.top());
    let l = layout(0);
    assert!(l.channels.is_empty());
    assert!(
        !colors.contains(&theme::AP_METER_TRACK),
        "bars drawn without audio"
    );
    // RESET is disabled, so a press does nothing.
    h.get_by_label(labels::RESET).click();
    h.run();
    assert!(h.state().actions.is_empty());
    // Live without an audio input shows the same note.
    let mut h = panel(
        ViewModel {
            audio: Audio::default(),
            ..testing::live()
        },
        SIZE,
    );
    h.run();
    assert_eq!(text_color(&h, labels::NO_AUDIO), Some(theme::TEXT_MUTED));
}

fn loud<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r| r.loudness, loudness::show)
}

#[test]
fn loudness_cells_units() {
    let mut h = loud(testing::normal_file());
    h.run();
    let all = texts(&h);
    assert_eq!(all.iter().filter(|t| *t == labels::LUFS).count(), 3);
    assert_eq!(all.iter().filter(|t| *t == labels::DBTP).count(), 1);
    for caption in [
        labels::MOMENTARY,
        labels::SHORT_TERM,
        labels::INTEGRATED,
        labels::TRUE_PEAK,
    ] {
        assert!(all.contains(&caption.to_string()), "{caption}");
    }
    assert!(
        all.contains(&"LOUDNESS  \u{2009}  CH 1+2".to_string()),
        "source caption: {all:?}"
    );
    for value in [
        "\u{2212}23.4",
        "\u{2212}23.0",
        "\u{2212}23.1",
        "\u{2212}4.0",
    ] {
        assert!(all.contains(&value.to_string()), "{value} in {all:?}");
    }
    let cells = loudness::cells(regions(SIZE).loudness);
    assert_eq!(cells.len(), 4);
    for c in cells {
        assert_eq!(fills_at(&h, c), [theme::SURFACE_BASE]);
    }
}

#[test]
fn loudness_value_text() {
    assert_eq!(loudness::value_text(-23.04, false), "\u{2212}23.0");
    assert_eq!(loudness::value_text(0.0, true), "+0.0");
    assert_eq!(loudness::value_text(0.44, true), "+0.4");
    assert_eq!(
        loudness::value_text(-0.04, true),
        "+0.0",
        "rounds to zero, shows no minus"
    );
}

#[test]
fn loudness_true_peak_warning() {
    let with = |tp: f32| {
        let mut vm = testing::normal_file();
        vm.loudness.true_peak_dbtp = Some(tp);
        let mut h = loud(vm);
        h.run();
        h
    };
    let h = with(0.4);
    assert_eq!(text_color(&h, "+0.4"), Some(theme::STATUS_ERROR));
    let h = with(0.0);
    assert_eq!(
        text_color(&h, "+0.0"),
        Some(theme::STATUS_WARN),
        "above the -1 dBTP limit but not a clip"
    );
    assert_ne!(text_color(&h, "+0.0"), Some(theme::STATUS_ERROR));
    let h = with(-1.0);
    assert_eq!(text_color(&h, "\u{2212}1.0"), Some(theme::TEXT));
    let h = with(-6.0);
    assert_eq!(text_color(&h, "\u{2212}6.0"), Some(theme::TEXT));
}

#[test]
fn loudness_without_values_shows_no_number() {
    let mut h = loud(ViewModel {
        loudness: Loudness::default(),
        ..testing::normal_file()
    });
    h.run();
    let all = texts(&h);
    assert_eq!(all.iter().filter(|t| *t == labels::NO_VALUE).count(), 4);
}

#[test]
fn track_layout_words_are_operator_words() {
    use anyplay_ui::labels::layout_name;
    assert_eq!(layout_name("mono", 1), "MONO");
    assert_eq!(layout_name("stereo", 2), "STEREO");
    assert_eq!(layout_name("5.1", 6), "5.1");
    assert_eq!(layout_name("5.1(side)", 6), "5.1");
    assert_eq!(layout_name("7.1", 8), "7.1");
    // mpv's internal names and layouts with no operator word read as a channel count.
    assert_eq!(layout_name("unknown16", 16), "16 CH");
    assert_eq!(layout_name("unknown", 4), "4 CH");
    assert_eq!(layout_name("quad", 4), "4 CH");
    assert_eq!(layout_name("", 3), "3 CH");
    assert_eq!(layout_name("", 0), "--");
}

#[test]
fn bracket_never_shows_an_internal_layout_name() {
    let t = [Track {
        number: 1,
        channel_count: 16,
        layout: "unknown16".into(),
    }];
    let b = meters::brackets(&t);
    assert_eq!(b[0].label, "TRACK 1  \u{2009}  16 CH");
}

/// DESIGN.md owns the look and `mock.html` is its reference render, so the drawn marks follow it.
#[test]
fn scale_marks_match_the_mock() {
    let mock = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/mock.html"),
    )
    .unwrap();
    let line = mock
        .lines()
        .find(|l| l.starts_with("const SCALE = ["))
        .expect("scale array in mock.html");
    let marks: Vec<i32> = line[line.find('[').unwrap() + 1..line.find(']').unwrap()]
        .split(',')
        .map(|v| v.trim().parse().unwrap())
        .collect();
    assert_eq!(marks, [0, -6, -12, -20, -30, -40, -60]);
    let mut h = panel(model(2), SIZE);
    h.run();
    let all = texts(&h);
    for m in marks {
        let want = if m == 0 {
            "0".to_owned()
        } else {
            format!("{}{}", labels::MINUS, -m)
        };
        assert!(all.contains(&want), "mark {want} not drawn");
        // Each number is centered on its level, as a share of the 60 dB scale.
        let l = layout(2);
        let bar = l.channels[0].bar;
        let y = bar.top() - m as f32 / 60.0 * bar.height();
        let near = text_rects(&h)
            .into_iter()
            .filter(|(t, r)| *t == want && l.scale.expand(12.0).contains(r.center()))
            .any(|(_, r)| (r.center().y - y).abs() < 1.0);
        assert!(near, "mark {want} is not at {y}");
    }
    // SPEC 6.2 lists -18, -24 too: it is out of step with the design and not drawn.
    for m in ["18", "24"] {
        assert!(!all.contains(&format!("{}{m}", labels::MINUS)));
    }
}

#[test]
fn loudness_cells_blank_without_audio() {
    // Values left over from an earlier file must not show against a file without audio.
    let mut h = loud(ViewModel {
        audio: Audio::default(),
        ..testing::normal_file()
    });
    h.run();
    let all = texts(&h);
    assert_eq!(
        all.iter().filter(|t| *t == labels::NO_VALUE).count(),
        4,
        "{all:?}"
    );
    assert!(
        !all.iter().any(|t| t.contains('\u{2212}')),
        "a number shows: {all:?}"
    );
    assert!(
        !all.iter()
            .any(|t| t.contains("CH 1+2") || t.contains("INTEGRATED  \u{2009}  ")),
        "a source or a span without audio: {all:?}"
    );
    assert_eq!(text_color(&h, labels::NO_VALUE), Some(theme::TEXT_MUTED));

    let mut h = loud(testing::no_audio_file());
    h.run();
    assert_eq!(
        texts(&h).iter().filter(|t| *t == labels::NO_VALUE).count(),
        4
    );
}

#[test]
fn meters_scale_to_min_bar_height() {
    let bar_height = |section: Rect| meters::layout(section, 16).channels[0].bar.height();
    assert_eq!(theme::METER_BAR_MIN_HEIGHT, 120.0);

    // The bars take the room that the section gives them, one pixel for one pixel.
    let at = |height: f32| Rect::from_min_size(Pos2::new(880.0, 56.0), vec2(560.0, height));
    let small = meters::section_height(theme::METER_BAR_MIN_HEIGHT);
    assert_eq!(bar_height(at(small)), theme::METER_BAR_MIN_HEIGHT);
    assert_eq!(
        bar_height(at(small + 50.0)),
        theme::METER_BAR_MIN_HEIGHT + 50.0
    );
    // Never shorter than the token, even in a section that is too small.
    assert_eq!(bar_height(at(small - 40.0)), theme::METER_BAR_MIN_HEIGHT);
    // DESIGN.md: 210 px under the control band with bars at the minimum.
    assert_eq!(
        meters::section_height(theme::METER_BAR_MIN_HEIGHT),
        theme::METER_CONTROL_BAND + 210.0
    );
    for n in [1, 16, 32] {
        let l = meters::layout(at(small), n);
        assert!(l.brackets.bottom() <= at(small).bottom() + 0.01, "{n}");
        for c in &l.channels {
            assert_eq!(c.bar.height(), theme::METER_BAR_MIN_HEIGHT);
            assert!(c.column.bottom() <= l.brackets.top());
        }
    }

    // In the shell: a taller window gives taller bars; a short one stops at the token.
    let bars: Vec<f32> = [
        [1280.0, 600.0],
        [1280.0, 720.0],
        [1440.0, 900.0],
        [1440.0, 1200.0],
    ]
    .into_iter()
    .map(|size| {
        let r = regions(size);
        assert_eq!(
            r.meters.height(),
            meters::section_height(bar_height(r.meters))
        );
        bar_height(r.meters)
    })
    .collect();
    assert_eq!(bars[0], theme::METER_BAR_MIN_HEIGHT);
    // At 1280 x 720 only 8 px are spare, and the bars take half of them.
    assert_eq!(bars[1], theme::METER_BAR_MIN_HEIGHT + 4.0);
    assert!(bars[2] > bars[1], "{bars:?}");
    assert!(bars[3] > bars[2], "{bars:?}");
}

fn caption_model() -> ViewModel {
    let mut vm = testing::normal_file();
    // 01:00:12:05 at 12.0 s and 25 fps, 120 s long.
    vm.loudness.counted_from = Some(2.0);
    vm
}

#[test]
fn loudness_caption_names_the_span() {
    let mut h = loud(caption_model());
    h.run();
    let all = texts(&h);
    assert!(
        all.contains(&"LOUDNESS  \u{2009}  CH 1+2".to_string()),
        "{all:?}"
    );
    assert!(
        all.contains(&"INTEGRATED  \u{2009}  FROM 01:00:02:05".to_string()),
        "{all:?}"
    );
    // Both caption lines sit above the cells.
    let cells = loudness::cells(regions(SIZE).loudness);
    for (t, r) in text_rects(&h) {
        if t.starts_with("LOUDNESS") || t.starts_with("INTEGRATED  \u{2009}  ") {
            assert!(r.bottom() <= cells[0].top(), "{t}");
        }
    }
}

#[test]
fn loudness_caption_names_in_and_out_with_a_range() {
    let mut vm = caption_model();
    vm.range.set_in(20.0, 120.0);
    vm.range.set_out(50.0, 120.0);
    let mut h = loud(vm);
    h.run();
    let all = texts(&h);
    assert!(
        all.contains(&"INTEGRATED  \u{2009}  IN 01:00:20:05 TO OUT 01:00:50:05".to_string()),
        "{all:?}"
    );
    assert!(!all.iter().any(|t| t.contains("FROM")));
}

#[test]
fn loudness_cells_fit_at_min_column() {
    // 880 wide puts the right column at its 440 px minimum.
    let size = [880.0, 800.0];
    assert_eq!(regions(size).right.width(), theme::RIGHT_COLUMN_MIN_WIDTH);
    let mut vm = caption_model();
    vm.range.set_in(20.0, 120.0);
    vm.range.set_out(50.0, 120.0);
    vm.loudness.momentary_lufs = Some(-59.9);
    vm.loudness.short_term_lufs = Some(-59.9);
    vm.loudness.integrated_lufs = Some(-59.9);
    vm.loudness.true_peak_dbtp = Some(12.3);
    let mut h = harness(vm, size, |r| r.loudness, loudness::show);
    h.run();
    let section = regions(size).loudness;
    let cells = loudness::cells(section);
    let all = text_rects(&h);
    for cell in cells {
        let inside: Vec<&(String, Rect)> = all
            .iter()
            .filter(|(_, r)| cell.contains(r.center()))
            .collect();
        assert!(
            inside.len() >= 3,
            "caption, value and unit in {cell:?}: {inside:?}"
        );
        for (t, r) in &inside {
            assert!(
                r.left() >= cell.left() && r.right() <= cell.right() - 1.0,
                "{t} {r:?} leaves {cell:?}"
            );
        }
        for pair in inside.windows(2) {
            assert!(
                pair[0].1.right() <= pair[1].1.left() + 0.01,
                "{pair:?} touch"
            );
        }
    }
    // The longest caption line fits the column.
    let (_, line) = all
        .iter()
        .find(|(t, _)| t.starts_with("INTEGRATED  \u{2009}  IN"))
        .unwrap();
    assert!(
        line.right() <= section.right() - theme::SPACE_5 + 0.01,
        "{line:?}"
    );
    // The grid is 2 x 2: two cells on each row.
    assert_eq!(cells[0].top(), cells[1].top());
    assert_eq!(cells[2].top(), cells[3].top());
    assert!(cells[2].top() >= cells[0].bottom());
}

#[test]
fn empty_state_has_no_meter_note() {
    let mut h = panel(testing::empty(), SIZE);
    h.run();
    assert!(!texts(&h).contains(&labels::NO_AUDIO.to_string()));
    // A file with no audio still says so.
    let mut h = panel(
        ViewModel {
            audio: Audio::default(),
            ..testing::normal_file()
        },
        SIZE,
    );
    h.run();
    assert!(texts(&h).contains(&labels::NO_AUDIO.to_string()));
}

#[test]
fn live_loudness_from_caption_has_no_milliseconds() {
    let mut vm = testing::live();
    vm.loudness.counted_from = Some(0.0);
    let mut h = loud(vm);
    h.run();
    let all = texts(&h);
    assert!(all.iter().any(|t| t.ends_with("FROM 00:00:00")), "{all:?}");
    assert!(
        !all.iter().any(|t| t.contains('.') && t.contains(':')),
        "{all:?}"
    );
}

#[test]
fn meter_bars_scale_with_the_height() {
    let base = Rect::from_min_size(Pos2::ZERO, vec2(560.0, meters::section_height(120.0)));
    let tall = Rect::from_min_size(Pos2::ZERO, vec2(560.0, meters::section_height(300.0)));
    let (a, b) = (meters::layout(base, 8), meters::layout(tall, 8));
    for (short, long) in a.channels.iter().zip(&b.channels) {
        assert_eq!(short.bar.height(), 120.0);
        assert_eq!(long.bar.height(), 300.0);
        assert_eq!(short.bar.width(), long.bar.width());
    }
    // The scale marks follow: 0 dBFS at the top, the floor at the bottom, for each height.
    for (l, bar) in [(&a, 120.0), (&b, 300.0)] {
        let r = l.channels[0].bar;
        assert_eq!(meters::db_to_y(r, 0.0), r.top());
        assert_eq!(meters::db_to_y(r, -60.0), r.bottom());
        assert_eq!(r.height(), bar);
    }
    // A section under the minimum still gets the minimum bar.
    let tiny = Rect::from_min_size(Pos2::ZERO, vec2(560.0, 50.0));
    assert_eq!(
        meters::layout(tiny, 8).channels[0].bar.height(),
        theme::METER_BAR_MIN_HEIGHT
    );
}

fn volume_model(db: f32) -> ViewModel {
    let mut vm = model(4);
    vm.audio.volume_db = db;
    vm
}

fn volumes(h: &Harness<Panel>) -> Vec<f32> {
    h.state()
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::SetVolume(db) => Some(*db),
            _ => None,
        })
        .collect()
}

#[test]
fn volume_fader_stops_at_zero_db() {
    let l = layout(4);
    let v = l.volume;
    assert_eq!(meters::volume_at(v, v.right() + 500.0), 0.0);
    assert_eq!(meters::volume_at(v, v.left() - 500.0), VOLUME_OFF_DB);
    for x in (-50..400).step_by(7) {
        let db = meters::volume_at(v, v.left() + x as f32);
        assert!((VOLUME_OFF_DB..=0.0).contains(&db), "{db} at {x}");
    }
    // A drag that runs past the right end stays at 0 dB.
    let mut h = panel(volume_model(-12.0), SIZE);
    let inside = v.center();
    h.hover_at(inside);
    h.run();
    h.drag_at(inside);
    h.run();
    h.hover_at(egui::pos2(v.right() + 300.0, inside.y));
    h.run();
    h.drop_at(egui::pos2(v.right() + 300.0, inside.y));
    h.run();
    let sent = volumes(&h);
    assert!(!sent.is_empty(), "no volume action");
    assert!(
        sent.iter().all(|db| *db <= 0.0),
        "gain above 0 dB: {sent:?}"
    );
    assert_eq!(sent.last(), Some(&0.0));
}

#[test]
fn the_hand_pointer_shows_only_on_the_volume_fader() {
    let v = layout(4).volume;
    let mut h = panel(volume_model(-12.0), SIZE);
    let mut cursor_at = |p| {
        h.hover_at(p);
        h.run();
        h.output().platform_output.cursor_icon
    };
    let hand = egui::CursorIcon::PointingHand;
    assert_eq!(cursor_at(v.center()), hand);
    assert_ne!(cursor_at(egui::pos2(2.0, 2.0)), hand);
}

#[test]
fn volume_fader_double_click_goes_back_to_zero_db() {
    let l = layout(4);
    // 20 ms a frame keeps both presses inside egui's double click time.
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_step_dt(0.02)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            anyplay_ui::fonts::install(ctx);
        })
        .build_ui_state(
            |ui, panel: &mut Panel| {
                let rect = regions(SIZE).meters;
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    meters::show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm: volume_model(-24.0),
                view: ViewState::default(),
                actions: Vec::new(),
            },
        );
    h.run();
    let at = l.volume.center();
    h.hover_at(at);
    h.run();
    for _ in 0..2 {
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.step();
    }
    h.run();
    assert_eq!(volumes(&h).last(), Some(&0.0), "{:?}", h.state().actions);
}

#[test]
fn volume_text_shows_db_and_off() {
    assert_eq!(meters::volume_text(0.0), "0 dB");
    assert_eq!(
        meters::volume_text(-12.0),
        format!("{}12 dB", labels::MINUS)
    );
    assert_eq!(meters::volume_text(VOLUME_OFF_DB), "OFF");
    assert_eq!(meters::volume_text(-0.2), "0 dB");
}

#[test]
fn reset_sits_under_the_strip_names_away_from_the_fader() {
    for size in [[440.0, 900.0], [1280.0, 720.0], SIZE] {
        for n in [0, 1, 2, 16, 32] {
            let l = layout_at(size, n);
            let section = regions(size).meters;
            let mut h = panel(model(n), size);
            h.run();
            // The drawn button has the planned size: its label did not widen it.
            assert_eq!(
                h.get_by_label(labels::RESET).rect(),
                l.reset,
                "{size:?} {n}"
            );
            assert!(l.reset.top() >= l.monitor_caption.bottom());
            assert!(l.reset.right() < l.brackets.left(), "{size:?} {n}");
            // The meter handle covers the last pixels of the section.
            let handle_top = section.bottom() - theme::METER_HANDLE_HEIGHT / 2.0;
            assert!(l.reset.bottom() <= handle_top + 0.01, "{size:?} {n}");
            assert!(l.volume.width() >= 60.0, "{size:?} {:?}", l.volume);
        }
    }
}

#[test]
fn volume_fader_is_dead_without_audio() {
    let vm = ViewModel {
        audio: Audio::default(),
        ..testing::normal_file()
    };
    let mut h = panel(vm, SIZE);
    let v = layout(0).volume;
    press(&mut h, v.center());
    assert!(volumes(&h).is_empty());
}

#[test]
fn alt_number_solos_the_channel() {
    let mut h = panel(model(16), SIZE);
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num4);
    h.run();
    assert_eq!(h.state().actions, [Action::ToggleSolo(4)]);
    h.key_press_modifiers(Modifiers::ALT, Key::Num0);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleSolo(10)));
    // A plain number key is the jump of the app, so the meters leave it.
    let before = h.state().actions.len();
    h.key_press(Key::Num4);
    h.run();
    assert_eq!(h.state().actions.len(), before);
}

#[test]
fn volume_caption_and_value_never_overlap() {
    for width in [440.0, 520.0, 640.0, 1440.0] {
        for db in [0.0, -12.0, -59.0, anyplay_ui::model::VOLUME_OFF_DB] {
            let mut h = panel(volume_model(db), [width, 900.0]);
            h.run();
            let rects = text_rects(&h);
            let value = meters::volume_text(db);
            let v = rects
                .iter()
                .find(|(t, _)| *t == value)
                .unwrap_or_else(|| panic!("{width} {value}: {rects:?}"))
                .1;
            if let Some((_, c)) = rects.iter().find(|(t, _)| t == labels::VOLUME) {
                assert!(c.right() < v.left(), "{width} {db}: {c:?} {v:?}");
            }
        }
    }
}

fn clipped_model(n: usize, clipped: &[usize]) -> ViewModel {
    let mut vm = model(n);
    for &c in clipped {
        vm.audio.channels[c - 1].clipped = true;
    }
    vm
}

fn shift_press(h: &mut Harness<Panel>, p: Pos2) {
    h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
    h.run();
    press(h, p);
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run();
}

#[test]
fn click_on_a_clipped_channel_clears_only_its_latch() {
    let mut h = panel(clipped_model(4, &[2, 3]), SIZE);
    h.run();
    press(&mut h, layout(4).channels[1].column.center());
    assert_eq!(h.state().actions, [Action::ClearClip(Some(2))]);
}

#[test]
fn shift_click_clears_every_clip_latch() {
    let mut h = panel(clipped_model(4, &[2, 3]), SIZE);
    h.run();
    shift_press(&mut h, layout(4).channels[0].column.center());
    assert_eq!(h.state().actions, [Action::ClearClip(None)]);
}

#[test]
fn click_on_an_unlatched_channel_does_nothing() {
    let mut h = panel(clipped_model(4, &[2]), SIZE);
    h.run();
    press(&mut h, layout(4).channels[0].column.center());
    assert!(h.state().actions.is_empty());
}

#[test]
fn a_latched_channel_hover_text_names_the_click() {
    let mut h = panel(clipped_model(4, &[2]), SIZE);
    h.run();
    h.hover_at(layout(4).channels[1].column.center());
    h.run();
    h.run();
    h.get_by_label_contains("RESET CH 2");
    h.get_by_label_contains("SHIFT TO RESET ALL");
}

#[test]
fn bar_height_is_linear_in_db_and_empty_without_a_level() {
    let bar = Rect::from_min_size(Pos2::new(10.0, 100.0), vec2(40.0, 300.0));
    for (db, y) in [(-15.0, 175.0), (-30.0, 250.0), (-45.0, 325.0)] {
        assert_eq!(meters::db_to_y(bar, db), y, "{db}");
    }
    // Above 0 dBFS the bar is full, never taller.
    assert_eq!(meters::db_to_y(bar, 3.0), bar.top());
    for none in [f32::NEG_INFINITY, f32::NAN, -90.0] {
        assert_eq!(meters::db_to_y(bar, none), bar.bottom(), "{none}");
    }
}

#[test]
fn each_bar_shows_its_own_peak_rms_and_hold() {
    let mut vm = model(2);
    for (ch, (peak, rms, hold)) in vm
        .audio
        .channels
        .iter_mut()
        .zip([(-12.0, -24.0, -6.0), (-30.0, -42.0, -15.0)])
    {
        ch.peak_dbfs = peak;
        ch.true_peak_dbtp = peak;
        ch.rms_dbfs = rms;
        ch.hold_dbfs = hold;
    }
    let mut h = panel(vm, SIZE);
    h.run();
    let l = layout(2);
    for (c, (peak, rms, hold)) in l
        .channels
        .iter()
        .zip([(-12.0, -24.0, -6.0), (-30.0, -42.0, -15.0)])
    {
        // Heights as a share of the 60 dB scale, not through `db_to_y`.
        let y = |db: f32| c.bar.top() - db / 60.0 * c.bar.height();
        let rects = |color: Color32| -> Vec<Rect> {
            shapes(&h)
                .into_iter()
                .filter_map(|s| match s {
                    egui::Shape::Rect(r) if r.fill == color && c.bar.contains_rect(r.rect) => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect()
        };
        for (color, db) in [(theme::AP_METER_PEAK, peak), (theme::AP_METER_RMS, rms)] {
            let r = rects(color);
            assert_eq!(r.len(), 1, "{db}: {r:?}");
            assert!((r[0].top() - y(db)).abs() < 0.1, "{db}: {r:?}");
            assert_eq!(r[0].bottom(), c.bar.bottom());
        }
        // The reference line of the scale.
        let reference = shapes(&h).into_iter().any(|s| match s {
            egui::Shape::LineSegment { points, stroke } => {
                stroke.color == theme::TEXT_DISABLED
                    && c.bar.expand(0.5).contains(points[0])
                    && (points[0].y - y(-20.0)).abs() < 0.5
            }
            _ => false,
        });
        assert!(reference, "no line at -20 dBFS");
        let r = rects(theme::AP_METER_HOLD);
        assert_eq!(r.len(), 1, "{r:?}");
        assert!((r[0].center().y - y(hold)).abs() < 0.1, "{r:?}");
    }
}

#[test]
fn arrow_keys_step_the_focused_fader_by_one_db() {
    for (from, key, want) in [
        (-12.0, egui::Key::ArrowRight, -11.0),
        (-12.0, egui::Key::ArrowLeft, -13.0),
        (0.0, egui::Key::ArrowRight, 0.0),
        (-59.0, egui::Key::ArrowLeft, VOLUME_OFF_DB),
        (VOLUME_OFF_DB, egui::Key::ArrowLeft, VOLUME_OFF_DB),
    ] {
        let mut h = panel(volume_model(from), SIZE);
        h.run();
        h.key_press(key);
        h.run();
        assert!(volumes(&h).is_empty(), "no focus, no change");
        h.get_by_label(labels::VOLUME).focus();
        h.run();
        h.key_press(key);
        h.run();
        assert_eq!(volumes(&h), [want], "{from} {key:?}");
    }
}

#[test]
fn volume_handle_sits_at_the_level_that_a_press_there_sets() {
    let v = layout(4).volume;
    let r = meters::VOLUME_HANDLE_W / 2.0;
    for (db, share) in [(0.0, 1.0), (-15.0, 0.75), (-30.0, 0.5), (-45.0, 0.25)] {
        let x = v.left() + r + share * (v.width() - 2.0 * r);
        assert_eq!(meters::volume_at(v, x), db);
        // Whole dB between the marks.
        assert_eq!(meters::volume_at(v, x - 0.2), db);
        let mut h = panel(volume_model(db), SIZE);
        h.run();
        // The handle is the tallest narrow box on the fader.
        let handle = shapes(&h)
            .into_iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(b)
                    if v.expand(8.0).contains_rect(b.rect)
                        && b.rect.width() <= meters::VOLUME_HANDLE_W + 0.1 =>
                {
                    Some(b.rect)
                }
                _ => None,
            })
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .expect("a handle");
        assert!(
            (handle.center().x - x).abs() < 0.6,
            "{db}: {handle:?} at {x}"
        );
    }
}

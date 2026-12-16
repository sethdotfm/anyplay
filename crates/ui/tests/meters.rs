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
        // Every bar is a click target over its full height, at the first, middle and last channel.
        let mut h = panel(model(n), SIZE);
        h.run();
        for number in [1, n / 2, n] {
            let bar = l.channels[number - 1].bar;
            for y in [bar.top() + 1.0, bar.center().y, bar.bottom() - 1.0] {
                h.state_mut().actions.clear();
                press(&mut h, Pos2::new(bar.center().x, y));
                assert_eq!(
                    h.state().actions,
                    [Action::ToggleSolo(number)],
                    "channel {number} at y {y}"
                );
            }
        }
    }
}

/// The joined segments draw the chosen one 1 px wider than its slot, so the stroke is found by its centre.
fn selected(h: &Harness<Panel>, label: &str) -> bool {
    let centre = h.get_by_label(label).rect().center();
    shapes(h).into_iter().any(|s| match s {
        egui::Shape::Rect(r) => r.stroke.color == theme::LATCH && r.rect.contains(centre),
        _ => false,
    })
}

#[test]
fn mode_row_default_solo() {
    let mut h = panel(model(8), SIZE);
    h.run();
    assert_eq!(h.state().view.mode, Mode::Solo);
    assert!(selected(&h, labels::SOLO));
    assert!(!selected(&h, labels::MUTE));
    assert!(!selected(&h, labels::MONITOR));
    assert!(
        !selected(&h, labels::RESET),
        "RESET is an action, never a mode"
    );

    h.get_by_label(labels::MUTE).click();
    h.run();
    assert_eq!(h.state().view.mode, Mode::Mute);
    assert!(selected(&h, labels::MUTE));
    assert!(!selected(&h, labels::SOLO));
    assert!(
        h.state().actions.is_empty(),
        "choosing a mode is view state"
    );
}

#[test]
fn reset_is_apart_from_the_modes() {
    let h = panel(model(8), SIZE);
    let rect = |label: &str| h.get_by_label(label).rect();
    let (solo, mute, monitor, reset) = (
        rect(labels::SOLO),
        rect(labels::MUTE),
        rect(labels::MONITOR),
        rect(labels::RESET),
    );
    // The three modes are one joined control: no gap between them.
    assert!(
        (mute.left() - solo.right()).abs() <= 1.0,
        "{solo:?} {mute:?}"
    );
    assert!((monitor.left() - mute.right()).abs() <= 1.0);
    // RESET is a separate button at the right end of the row.
    assert!(
        reset.left() - monitor.right() >= 40.0,
        "{monitor:?} {reset:?}"
    );
    let section = regions(SIZE).meters;
    assert!((reset.right() - (section.right() - theme::SPACE_5)).abs() <= 1.0);
    assert!(!selected(&h, labels::RESET));
    assert_eq!(layout(8).reset, reset);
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
    assert!(unit.top() >= l.channels[0].bar.bottom(), "{unit:?}");
    assert!(unit.bottom() <= l.brackets.top());
    assert!(unit.left() >= l.scale.left() && unit.right() <= l.scale.right());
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
fn channel_numbers_stagger_above_16_channels() {
    let y = |h: &Harness<Panel>, n: usize| {
        text_rects(h)
            .into_iter()
            .find(|(t, _)| *t == n.to_string())
            .unwrap_or_else(|| panic!("number {n}"))
            .1
            .top()
    };
    for (count, staggered) in [(16, false), (17, true), (32, true)] {
        let mut h = panel(model(count), SIZE);
        h.run();
        let dy = y(&h, 2) - y(&h, 1);
        if staggered {
            assert!((dy - 14.0).abs() < 1.0, "{count}: {dy}");
            assert!((y(&h, 3) - y(&h, 1)).abs() < 0.01);
        } else {
            assert!(dy.abs() < 0.01, "{count}: {dy}");
        }
        // The track bracket sits 4 px under the numbers.
        let l = layout(count);
        assert!((l.brackets.top() - l.channels[0].column.bottom() - 4.0).abs() < 0.01);
    }
}

#[test]
fn meter_press_in_solo_mode() {
    let mut h = panel(model(16), SIZE);
    h.run();
    press(&mut h, layout(16).channels[4].column.center());
    assert_eq!(h.state().actions, [Action::ToggleSolo(5)]);
}

#[test]
fn meter_press_in_mute_mode() {
    let mut h = panel(model(16), SIZE);
    h.get_by_label(labels::MUTE).click();
    h.run();
    press(&mut h, layout(16).channels[4].column.center());
    assert_eq!(h.state().actions, [Action::ToggleMute(5)]);
}

#[test]
fn meter_press_in_monitor_mode() {
    let mut h = panel(model(16), SIZE);
    h.get_by_label(labels::MONITOR).click();
    h.run();
    let l = layout(16);
    press(&mut h, l.channels[2].column.center());
    assert_eq!(h.state().actions, [Action::CycleRoute(3)]);
    press(&mut h, l.channels[2].number.center());
    assert_eq!(h.state().actions.last(), Some(&Action::CycleRoute(3)));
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
        (labels::ROUTE_LEFT, theme::CURRENT),
        (labels::ROUTE_RIGHT, theme::CURRENT),
        (labels::ROUTE_MONO, theme::CURRENT),
        (labels::ROUTE_OFF, theme::TEXT_MUTED),
    ];
    for (i, (text, color)) in want.iter().enumerate() {
        assert_eq!(
            text_in(&h, l.channels[i].monitor),
            [(text.to_string(), *color)],
            "channel {}",
            i + 1
        );
        h.get_by_label(&labels::ch_output(i + 1));
    }
}

#[test]
fn route_marker_press_sends_cycle_route() {
    let mut h = panel(routes_model(), SIZE);
    h.run();
    let l = layout(4);
    // SOLO mode: the marker still changes the route, and the rest of the column solos.
    press(&mut h, l.channels[2].monitor.center());
    assert_eq!(h.state().actions, [Action::CycleRoute(3)]);
    press(&mut h, l.channels[0].bar.center());
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleSolo(1)));
    // Number keys do the mode action, never a route change.
    h.key_press_modifiers(Modifiers::ALT, Key::Num2);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleSolo(2)));
    let before = h.state().actions.len();
    h.get_by_label(&labels::ch_output(4)).click();
    h.run();
    assert_eq!(h.state().actions.len(), before + 1);
    assert_eq!(h.state().actions.last(), Some(&Action::CycleRoute(4)));
}

#[test]
fn reset_returns_action() {
    let mut h = panel(model(8), SIZE);
    h.get_by_label(labels::MUTE).click();
    h.run();
    h.get_by_label(labels::RESET).click();
    h.run();
    assert_eq!(h.state().actions, [Action::ResetMeters]);
    assert_eq!(
        h.state().view.mode,
        Mode::Solo,
        "RESET leaves the mode at SOLO"
    );
}

#[test]
fn number_keys_act_on_channels() {
    let mut h = panel(model(16), SIZE);
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num5);
    h.run();
    assert_eq!(h.state().actions, [Action::ToggleSolo(5)]);
    h.key_press_modifiers(Modifiers::ALT, Key::Num0);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleSolo(10)));
    h.get_by_label(labels::MUTE).click();
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num1);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleMute(1)));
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

#[test]
fn monitor_number_keys_cycle_routes() {
    let mut h = panel(model(16), SIZE);
    h.get_by_label(labels::MONITOR).click();
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num3);
    h.run();
    assert_eq!(h.state().actions, [Action::CycleRoute(3)]);
    h.key_press_modifiers(Modifiers::ALT, Key::Num0);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::CycleRoute(10)));
    // No channel 9 in a six channel file.
    let mut h = panel(
        ViewModel {
            audio: testing::mono_audio(6),
            ..testing::normal_file()
        },
        SIZE,
    );
    h.get_by_label(labels::MONITOR).click();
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
        text_in(&h, normal.number),
        [("1".to_string(), theme::TEXT_MUTED)]
    );
    assert!(fill_colors_in(&h, normal.column).into_iter().all(is_grey));
    assert_eq!(fills_at(&h, normal.clip), [theme::AP_METER_TRACK]);

    // Soloed: number on the latch fill with its ink.
    let solo = &l.channels[1];
    assert_eq!(fills_at(&h, solo.number), [theme::LATCH]);
    assert_eq!(
        text_in(&h, solo.number),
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
        text_in(&h, muted.number),
        [("3".to_string(), theme::TEXT_DISABLED)]
    );
    let struck = shapes(&h).into_iter().any(|s| match s {
        egui::Shape::LineSegment { points, stroke } => {
            stroke.color == theme::TEXT_DISABLED
                && muted.number.contains(points[0])
                && muted.number.contains(points[1])
                && points[0].y == points[1].y
        }
        _ => false,
    });
    assert!(struck, "no strike through the number");

    // No signal: the number is amber.
    let silent = &l.channels[3];
    assert_eq!(
        text_in(&h, silent.number),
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
    assert_eq!(
        text_in(&h, l.channels[0].monitor),
        [(labels::ROUTE_OFF.to_string(), theme::TEXT_MUTED)]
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
    // Centred across the meter area, below the mode row.
    let (_, r) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::NO_AUDIO)
        .unwrap();
    assert!(
        (r.center().x - section.center().x).abs() < 2.0,
        "{r:?} in {section:?}"
    );
    assert!(r.top() > layout(0).modes.bottom());
    let l = layout(0);
    assert!(l.channels.is_empty());
    assert!(
        !colors.contains(&theme::AP_METER_TRACK),
        "bars drawn without audio"
    );
    // The mode buttons are disabled, so a press does nothing.
    h.get_by_label(labels::MUTE).click();
    h.run();
    assert_eq!(h.state().view.mode, Mode::Solo);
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
    // The fixed parts are smaller than the old 364 px section with its 212 px bars.
    assert!(meters::section_height(212.0) < 364.0);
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
    // At 1280 x 720 only 26 px are spare, and the bars take half of them.
    assert_eq!(bars[1], theme::METER_BAR_MIN_HEIGHT + 13.0);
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
fn volume_fader_sits_between_modes_and_reset() {
    for size in [[440.0, 900.0], SIZE] {
        let l = layout_at(size, 4);
        assert!(l.modes.right() <= l.volume.left(), "{size:?}");
        assert!(l.volume.right() <= l.reset.left(), "{size:?}");
        assert!(l.volume.width() >= 60.0, "{size:?} {:?}", l.volume);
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
fn click_on_an_unlatched_channel_keeps_the_mode_action() {
    let mut h = panel(clipped_model(4, &[2]), SIZE);
    h.run();
    press(&mut h, layout(4).channels[0].column.center());
    assert_eq!(h.state().actions, [Action::ToggleSolo(1)]);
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

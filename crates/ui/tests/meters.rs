mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::loudness;
use anyplay_ui::panels::meters::{self, Bracket};
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Key, Pos2, Rect, vec2};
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
    meters::layout(regions(SIZE).meters, n)
}

fn is_grey(c: Color32) -> bool {
    c.r() == c.g() && c.g() == c.b()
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
            last.right() <= section.right() - theme::S3 + 0.01,
            "{n} channels run past the column"
        );
        assert!(first.left() >= section.left() + theme::S3 + 28.0);
        assert!(
            l.brackets.bottom() <= section.bottom(),
            "brackets leave the section"
        );
        // About 25 px at 16 channels, about 11 px at 32 (DESIGN.md).
        let w = first.width();
        if n == 16 {
            assert!((22.0..=26.0).contains(&w), "{w}");
        } else {
            assert!((9.0..=12.0).contains(&w), "{w}");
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

fn selected(h: &Harness<Panel>, label: &str) -> bool {
    strokes_at(h, h.get_by_label(label).rect()).contains(&theme::SELECT_CYAN)
}

#[test]
fn mode_row_default_solo() {
    let mut h = panel(model(8), SIZE);
    h.run();
    assert_eq!(h.state().view.mode, Mode::Solo);
    assert!(selected(&h, labels::SOLO));
    assert!(!selected(&h, labels::MUTE));
    assert!(
        h.query_by_label("MONITOR").is_none(),
        "the route tag replaces the MONITOR mode"
    );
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
fn mode_buttons_are_compact_and_share_the_row() {
    let h = panel(model(8), SIZE);
    let l = layout(8);
    for (rect, label) in l
        .modes
        .iter()
        .zip([labels::SOLO, labels::MUTE, labels::RESET])
    {
        let r = h.get_by_label(label).rect();
        assert_eq!(r.height(), theme::BUTTON_COMPACT_HEIGHT);
        assert!(
            (r.left() - rect.left()).abs() < 0.01 && (r.width() - rect.width()).abs() < 0.01,
            "{label} {r:?} {rect:?}"
        );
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
fn route_tag_shows_route_from_model() {
    let mut h = panel(routes_model(), SIZE);
    h.run();
    let l = layout(4);
    let want = [
        (labels::ROUTE_LEFT, theme::SELECT_CYAN),
        (labels::ROUTE_RIGHT, theme::SELECT_CYAN),
        (labels::ROUTE_MONO, theme::SELECT_CYAN),
        (labels::ROUTE_OFF, theme::TEXT_SECONDARY),
    ];
    for (i, (text, color)) in want.iter().enumerate() {
        assert_eq!(
            text_in(&h, l.channels[i].route),
            [(text.to_string(), *color)],
            "channel {}",
            i + 1
        );
        // The tag is a control with its own name, so a screen reader can find it.
        h.get_by_label(&labels::ch_output(i + 1));
    }
    // The tag sits on a control fill, the same grey in every route.
    let fills: Vec<_> = (0..4).map(|i| fills_at(&h, l.channels[i].route)).collect();
    assert!(fills.iter().all(|f| f == &[theme::CONTROL]), "{fills:?}");
    // The tag draws what the model says and nothing else: a new model moves it.
    let mut vm = routes_model();
    vm.audio.channels[0].route = None;
    vm.audio.channels[3].route = Some(Side::Left);
    let mut h = panel(vm, SIZE);
    h.run();
    assert_eq!(
        text_in(&h, l.channels[0].route),
        [(labels::ROUTE_OFF.to_string(), theme::TEXT_SECONDARY)]
    );
    assert_eq!(
        text_in(&h, l.channels[3].route),
        [(labels::ROUTE_LEFT.to_string(), theme::SELECT_CYAN)]
    );
}

#[test]
fn route_tag_press_sends_cycle_route() {
    let mut h = panel(routes_model(), SIZE);
    h.run();
    let l = layout(4);
    press(&mut h, l.channels[2].route.center());
    assert_eq!(h.state().actions, [Action::CycleRoute(3)]);
    // In MUTE mode too: the tag is not a mode action.
    h.get_by_label(labels::MUTE).click();
    h.run();
    press(&mut h, l.channels[0].route.center());
    assert_eq!(h.state().actions.last(), Some(&Action::CycleRoute(1)));
    // The rest of the column still does the mode action.
    press(&mut h, l.channels[0].bar.center());
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleMute(1)));
    press(&mut h, l.channels[0].number.center());
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleMute(1)));
    // Number keys do the mode action, never a route change.
    h.key_press(Key::Num2);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleMute(2)));
    assert_eq!(
        h.state()
            .actions
            .iter()
            .filter(|a| matches!(a, Action::CycleRoute(_)))
            .count(),
        2
    );
    // The tag is a button that the keyboard can press.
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
    assert_eq!(h.state().view.mode, Mode::Mute, "RESET changed the mode");
}

#[test]
fn number_keys_act_on_channels() {
    let mut h = panel(model(16), SIZE);
    h.run();
    h.key_press(Key::Num5);
    h.run();
    assert_eq!(h.state().actions, [Action::ToggleSolo(5)]);
    h.key_press(Key::Num0);
    h.run();
    assert_eq!(h.state().actions.last(), Some(&Action::ToggleSolo(10)));
    h.get_by_label(labels::MUTE).click();
    h.run();
    h.key_press(Key::Num1);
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
    h.key_press(Key::Num9);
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
        [("1".to_string(), theme::TEXT_SECONDARY)]
    );
    assert!(fill_colors_in(&h, normal.column).into_iter().all(is_grey));
    assert_eq!(fills_at(&h, normal.clip), [theme::METER_TRACK]);

    // Soloed: number on cyan with the on-select text.
    let solo = &l.channels[1];
    assert_eq!(fills_at(&h, solo.number), [theme::SELECT_CYAN]);
    assert_eq!(
        text_in(&h, solo.number),
        [("2".to_string(), theme::ON_SELECT)]
    );

    // Muted: bar at 35 percent, number struck through in the disabled color.
    let muted = &l.channels[2];
    let faded = theme::METER_PEAK.gamma_multiply(0.35);
    assert!(
        fill_colors_in(&h, muted.bar).contains(&faded),
        "bar is not faded"
    );
    assert!(!fill_colors_in(&h, muted.bar).contains(&theme::METER_PEAK));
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
        [("4".to_string(), theme::CAUTION_AMBER)]
    );

    // Clipped: red clip light and a red segment at the top of the bar.
    let clipped = &l.channels[4];
    assert_eq!(fills_at(&h, clipped.clip), [theme::WARNING_RED]);
    assert!(fill_colors_in(&h, clipped.bar).contains(&theme::WARNING_RED));

    // Route tags.
    assert_eq!(
        text_in(&h, l.channels[5].route),
        [(labels::ROUTE_RIGHT.to_string(), theme::SELECT_CYAN)]
    );
    assert_eq!(
        text_in(&h, l.channels[0].route),
        [(labels::ROUTE_OFF.to_string(), theme::TEXT_SECONDARY)]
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
    // The mode row has its cyan selection, and nothing else in the section is colored.
    let colored: Vec<_> = fill_colors_in(&h, section)
        .into_iter()
        .filter(|c| !is_grey(*c))
        .collect();
    assert!(colored.is_empty(), "{colored:?}");
    assert!(!shapes(&h).into_iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == theme::CAUTION_AMBER || r.fill == theme::WARNING_RED)));
    // The bar does reach -3 dBFS.
    let bar = l.channels[0].bar;
    let y = meters::db_to_y(bar, -3.0);
    let peak = Rect::from_min_max(Pos2::new(bar.left(), y), bar.right_bottom());
    assert_eq!(fills_at(&h, peak), [theme::METER_PEAK]);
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
    assert_eq!(fills_at(&h, hot), [theme::CAUTION_AMBER]);
    // Grey below the limit.
    let grey = Rect::from_min_max(
        Pos2::new(bar.left(), meters::db_to_y(bar, -1.0)),
        bar.right_bottom(),
    );
    assert_eq!(fills_at(&h, grey), [theme::METER_PEAK]);
    assert!(
        !fill_colors_in(&h, l.channels[1].column).contains(&theme::CAUTION_AMBER),
        "amber at the limit"
    );

    // A different limit moves the boundary.
    let mut vm = model(1);
    vm.audio.true_peak_limit_dbtp = -6.0;
    let mut h = panel(vm, SIZE);
    h.run();
    assert!(
        fill_colors_in(&h, layout(1).channels[0].column).contains(&theme::CAUTION_AMBER),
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
            label: "TRACKS 1-16 \u{00b7} MONO".into(),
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
            label: "TRACK 1 \u{00b7} 5.1".into(),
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
            label: "TRACKS 1-2 \u{00b7} MONO".into(),
            first_channel: 0,
            channel_count: 2
        }
    );
    assert_eq!(
        b[1],
        Bracket {
            label: "TRACK 3 \u{00b7} STEREO".into(),
            first_channel: 2,
            channel_count: 2
        }
    );
    assert_eq!(
        b[2],
        Bracket {
            label: "TRACK 4 \u{00b7} MONO".into(),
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
    assert!(all.contains(&"TRACKS 1-16 \u{00b7} MONO".to_string()));

    let mut h = panel(testing::normal_file(), SIZE);
    h.run();
    let l = layout(6);
    let rects = text_rects(&h);
    let (_, r) = rects
        .iter()
        .find(|(t, _)| t == "TRACK 1 \u{00b7} 5.1")
        .expect("no 5.1 bracket");
    assert!(r.left() >= l.channels[0].column.left() && r.right() <= l.channels[5].column.right());
    let line = shapes(&h).into_iter().any(|s| matches!(s, egui::Shape::LineSegment { points, .. }
        if points[0].x == l.channels[0].column.left() && points[1].x == l.channels[5].column.right()));
    assert!(line, "no bracket line over the six channels");
}

#[test]
fn meters_no_audio() {
    let mut h = panel(testing::no_audio_file(), SIZE);
    h.run();
    assert!(texts(&h).contains(&labels::NO_AUDIO_IN_FILE.to_string()));
    let l = layout(0);
    assert!(l.channels.is_empty());
    let colors = fill_colors_in(&h, regions(SIZE).meters);
    assert!(
        !colors.contains(&theme::METER_TRACK),
        "bars drawn without audio"
    );
    // The mode buttons are disabled, so a press does nothing.
    h.get_by_label(labels::MUTE).click();
    h.run();
    assert_eq!(h.state().view.mode, Mode::Solo);
    // Live without an audio input says so in its own words.
    let mut h = panel(
        ViewModel {
            audio: Audio::default(),
            ..testing::live()
        },
        SIZE,
    );
    h.run();
    assert!(texts(&h).contains(&labels::NO_AUDIO.to_string()));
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
        all.contains(&"CH 1+2".to_string()),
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
        assert_eq!(fills_at(&h, c), [theme::WINDOW]);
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
    assert_eq!(text_color(&h, "+0.4"), Some(theme::WARNING_RED));
    let h = with(0.0);
    assert_eq!(
        text_color(&h, "+0.0"),
        Some(theme::CAUTION_AMBER),
        "above the -1 dBTP limit but not a clip"
    );
    assert_ne!(text_color(&h, "+0.0"), Some(theme::WARNING_RED));
    let h = with(-1.0);
    assert_eq!(text_color(&h, "\u{2212}1.0"), Some(theme::TEXT_PRIMARY));
    let h = with(-6.0);
    assert_eq!(text_color(&h, "\u{2212}6.0"), Some(theme::TEXT_PRIMARY));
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
    assert_eq!(b[0].label, "TRACK 1 \u{00b7} 16 CH");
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
        .find(|l| l.starts_with("[0,-6"))
        .expect("scale array in mock.html");
    let marks: Vec<i32> = line[1..line.find(']').unwrap()]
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

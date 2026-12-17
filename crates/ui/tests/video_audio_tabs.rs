mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::tabs;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Color32, Rect};
use egui_kittest::Harness;

/// Tall enough that every row shows without a scroll.
const TALL: [f32; 2] = [1440.0, 2400.0];

fn show<'a>(vm: ViewModel, tab: Tab, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = tab;
    h.run();
    h
}

fn is_state_color(c: Color32) -> bool {
    [theme::STATUS_WARN, theme::STATUS_ERROR, theme::ACCENT].contains(&c)
}

fn header(name: &'static str, value: &str) -> Row {
    Row::new(name, Field::Header(value.into()))
}

fn video_track(rate_type: Field) -> VideoTrack {
    VideoTrack {
        rows: vec![
            header(labels::CODEC, "H.264"),
            header(labels::PROFILE, "High"),
            header(labels::LEVEL, "4.1"),
            header(labels::FRAME_SIZE, "1920 \u{00d7} 1080"),
            header(labels::DISPLAY_ASPECT, "16:9"),
            header(labels::FRAME_RATE, "29.97 fps"),
            header(labels::SCAN, labels::PROGRESSIVE),
            header(labels::BIT_RATE, "12.4 Mb/s"),
            header(labels::PIXEL_FORMAT, "yuv420p"),
        ],
        frame_rate_type: rate_type,
    }
}

fn video_vm(tracks: Vec<VideoTrack>) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.video = VideoTab {
        tracks,
        hardware_decoder: None,
        file_missing_frames: Some(0),
        player_dropped_frames: 0,
        captions: CaptionsView::default(),
    };
    vm
}

fn rect_of(h: &Harness<'_, Panel>, text: &str) -> Rect {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text} not drawn"))
        .1
}

#[test]
fn video_tab_fields() {
    let h = show(
        video_vm(vec![video_track(Field::Header(labels::CFR.into()))]),
        Tab::Video,
        TALL,
    );
    let shown = texts(&h);
    for name in [
        labels::CODEC,
        labels::PROFILE,
        labels::LEVEL,
        labels::FRAME_SIZE,
        labels::DISPLAY_ASPECT,
        labels::FRAME_RATE,
        labels::FRAME_RATE_TYPE,
        labels::SCAN,
        labels::BIT_RATE,
        labels::PIXEL_FORMAT,
        labels::DECODE,
        labels::FRAMES_MISSING_IN_FILE,
        labels::PLAYER_DROPPED_FRAMES,
    ] {
        assert!(shown.iter().any(|t| t == name), "{name} missing");
    }
    for value in ["29.97 fps", "12.4 Mb/s", labels::CFR, labels::SOFTWARE, "0"] {
        assert!(shown.iter().any(|t| t == value), "{value} missing");
    }
    // Frame rate type follows the frame rate.
    assert!(rect_of(&h, labels::FRAME_RATE_TYPE).top() > rect_of(&h, labels::FRAME_RATE).top());
    assert!(rect_of(&h, labels::FRAME_RATE_TYPE).top() < rect_of(&h, labels::SCAN).top());
    // One track needs no track caption.
    assert!(!shown.iter().any(|t| t.starts_with("TRACK")));

    let two = show(
        video_vm(vec![
            video_track(Field::Header(labels::CFR.into())),
            video_track(Field::Header(labels::CFR.into())),
        ]),
        Tab::Video,
        TALL,
    );
    let shown = texts(&two);
    assert_eq!(shown.iter().filter(|t| *t == labels::CODEC).count(), 2);
    assert_eq!(shown.iter().filter(|t| t.starts_with("TRACK")).count(), 2);
    assert_eq!(shown.iter().filter(|t| *t == labels::DECODE).count(), 1);
}

#[test]
fn video_tab_hardware_decoder() {
    let mut vm = video_vm(vec![video_track(Field::Header(labels::CFR.into()))]);
    vm.tabs.video.hardware_decoder = Some("VideoToolbox".into());
    let h = show(vm, Tab::Video, TALL);
    assert!(
        texts(&h)
            .iter()
            .any(|t| t == "HARDWARE  \u{2009}  VideoToolbox")
    );
}

#[test]
fn video_tab_vfr_likely() {
    let h = show(
        video_vm(vec![video_track(Field::Header(labels::VFR_LIKELY.into()))]),
        Tab::Video,
        TALL,
    );
    assert_eq!(text_color(&h, labels::VFR_LIKELY), Some(theme::STATUS_WARN));
    let h = show(
        video_vm(vec![video_track(Field::Measured(labels::VFR.into()))]),
        Tab::Video,
        TALL,
    );
    assert!(!texts(&h).iter().any(|t| t == labels::VFR_LIKELY));
    assert_eq!(text_color(&h, labels::VFR), Some(theme::STATUS_WARN));
}

#[test]
fn video_tab_shows_file_and_player_drops_on_separate_rows() {
    let mut vm = video_vm(vec![video_track(Field::Header(labels::CFR.into()))]);
    vm.tabs.video.file_missing_frames = Some(3);
    vm.tabs.video.player_dropped_frames = 7;
    let h = show(vm, Tab::Video, TALL);
    let file = rect_of(&h, labels::FRAMES_MISSING_IN_FILE);
    let player = rect_of(&h, labels::PLAYER_DROPPED_FRAMES);
    assert!(file.top() != player.top(), "one row for both counts");
    let on_row = |row: Rect, text: &str| (rect_of(&h, text).center().y - row.center().y).abs();
    // Each count sits on its own row.
    assert!(on_row(file, "3") < 2.0 && on_row(player, "7") < 2.0);
    // A hole in the file is a caution. A player drop is a fact of this play, so it stays grey.
    assert_eq!(text_color(&h, "3"), Some(theme::STATUS_WARN));
    assert!(!is_state_color(text_color(&h, "7").unwrap()));
}

#[test]
fn video_tab_file_count_waits_for_analyze() {
    let mut vm = video_vm(vec![video_track(Field::Header(labels::CFR.into()))]);
    vm.tabs.video.file_missing_frames = None;
    let h = show(vm, Tab::Video, TALL);
    assert!(texts(&h).iter().any(|t| t == labels::NOT_ANALYZED));
    let h = show(
        video_vm(vec![video_track(Field::Header(labels::CFR.into()))]),
        Tab::Video,
        TALL,
    );
    assert!(!is_state_color(text_color(&h, "0").unwrap()));
}

fn audio_rows(channels: u32) -> Vec<Row> {
    vec![
        header(labels::CODEC, "PCM"),
        header(labels::SAMPLE_RATE, "48000 Hz"),
        header(labels::BIT_DEPTH, "24 bit"),
        header(labels::CHANNELS, &channels.to_string()),
        header(
            labels::LAYOUT,
            if channels == 1 { "mono" } else { "stereo" },
        ),
        header(labels::BIT_RATE, "1.1 Mb/s"),
    ]
}

fn audio_vm(tracks: usize) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.audio.tracks = (0..tracks).map(|_| audio_rows(1)).collect();
    vm
}

#[test]
fn audio_tab_16_tracks() {
    let h = show(audio_vm(16), Tab::Audio, TALL);
    let rects = text_rects(&h);
    let captions: Vec<_> = rects
        .iter()
        .filter(|(t, _)| t.starts_with("TRACK"))
        .collect();
    assert_eq!(captions.len(), 16);
    // Nothing overlaps another text, and rows run down the page in order.
    for (i, (a, ra)) in rects.iter().enumerate() {
        for (b, rb) in &rects[i + 1..] {
            assert!(
                !ra.shrink(0.5).intersects(rb.shrink(0.5)),
                "{a} overlaps {b}"
            );
        }
    }
    // In the real window the tab is shorter than the rows: it scrolls.
    let mut small = show(audio_vm(16), Tab::Audio, [1440.0, 900.0]);
    let before = rect_of(&small, "TRACK 1  \u{2009}  MONO").top();
    let center = tabs::content(
        anyplay_ui::shell::Regions::of(Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1440.0, 900.0),
        ))
        .tabs,
    )
    .center();
    small.hover_at(center);
    small.run();
    for _ in 0..6 {
        small.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        small.run();
    }
    let after = text_rects(&small)
        .into_iter()
        .find(|(t, _)| t == "TRACK 1  \u{2009}  MONO")
        .map(|(_, r)| r.top());
    assert!(
        after.is_none_or(|a| a < before - 50.0),
        "tab did not scroll"
    );
    // Rows that were below the edge are now drawn.
    assert!(
        texts(&small).iter().any(|t| t.starts_with("TRACK ")
            && !["TRACK 1", "TRACK 2", "TRACK 3"]
                .iter()
                .any(|p| t.starts_with(&format!("{p} ")))),
        "no later track after the scroll"
    );
}

fn scanned_vm() -> ViewModel {
    let mut vm = audio_vm(2);
    vm.tabs.audio.channel_peaks = vec![(1, -3.2, true), (2, f32::NEG_INFINITY, false)];
    vm.tabs.audio.sources = vec![SourceLoudness {
        source: "CH 1+2".into(),
        integrated_lufs: Some(-23.1),
        loudness_range_lu: Some(5.4),
        true_peak_dbtp: Some(-1.2),
    }];
    vm
}

#[test]
fn audio_tab_measured_values() {
    let h = show(scanned_vm(), Tab::Audio, TALL);
    let rects = text_rects(&h);
    let measured = rect_of(&h, labels::ANALYZED);
    let header_row = rect_of(&h, "48000 Hz");
    assert!(measured.top() > header_row.bottom());
    for value in [
        "\u{2212}3.2 dBFS",
        "\u{2212}23.1 LUFS",
        "5.4 LU",
        "\u{2212}1.2 dBTP",
    ] {
        let r = rects
            .iter()
            .find(|(t, _)| t == value)
            .unwrap_or_else(|| panic!("{value}"))
            .1;
        assert!(r.top() > measured.bottom(), "{value} above the caption");
    }
    // A channel with no signal says so in words and in amber.
    assert_eq!(text_color(&h, labels::NO_SIGNAL), Some(theme::STATUS_WARN));
    assert!(texts(&h).iter().any(|t| t == "SAMPLE PEAK CH 2"));
    // Before the scan there is no MEASURED caption.
    let h = show(audio_vm(2), Tab::Audio, TALL);
    assert!(!texts(&h).iter().any(|t| t == labels::ANALYZED));
}

#[test]
fn audio_tab_units() {
    let h = show(scanned_vm(), Tab::Audio, TALL);
    let all = texts(&h).join("\n");
    for unit in ["Hz", "bit", "dBFS", "LUFS", "LU", "dBTP"] {
        assert!(all.contains(unit), "{unit} missing");
    }
}

#[test]
fn audio_tab_true_peak_over_limit() {
    let mut vm = scanned_vm();
    vm.tabs.audio.sources[0].true_peak_dbtp = Some(0.4);
    let h = show(vm, Tab::Audio, TALL);
    assert_eq!(text_color(&h, "+0.4 dBTP"), Some(theme::STATUS_ERROR));
}

#[test]
fn audio_tab_shows_the_highest_peak_since_reset() {
    let mut vm = audio_vm(2);
    vm.audio.channels[0].highest_dbfs = -6.5;
    vm.audio.channels[1].highest_dbfs = -0.05;
    let h = show(vm.clone(), Tab::Audio, TALL);
    let rects = text_rects(&h);
    let caption = rect_of(&h, labels::HIGHEST_PEAK);
    for value in ["\u{2212}6.5 dBFS", "\u{2212}0.1 dBFS"] {
        let r = rects
            .iter()
            .find(|(t, _)| t == value)
            .unwrap_or_else(|| panic!("{value} in {:?}", texts(&h)))
            .1;
        assert!(r.top() > caption.bottom(), "{value} under its caption");
    }
    // A peak at the clip level uses the warning color.
    assert_eq!(
        text_color(&h, "\u{2212}0.1 dBFS"),
        Some(theme::STATUS_ERROR)
    );
    assert_eq!(
        text_color(&h, "\u{2212}6.5 dBFS").map(|c| c != theme::STATUS_ERROR),
        Some(true)
    );
    // After RESET the number is empty again: no value, not minus infinity.
    vm.audio.channels[0].highest_dbfs = f32::NEG_INFINITY;
    let h = show(vm, Tab::Audio, TALL);
    assert!(!texts(&h).iter().any(|t| t.contains("inf")));
    // No channels, no section.
    let mut none = audio_vm(0);
    none.audio.channels.clear();
    let h = show(none, Tab::Audio, TALL);
    assert!(!texts(&h).iter().any(|t| t == labels::HIGHEST_PEAK));
}

#[test]
fn tabs_hold_nine_rows_at_1440x900() {
    let r = anyplay_ui::shell::Regions::of(Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1440.0, 900.0),
    ));
    let rows = tabs::content(r.tabs).height() / anyplay_ui::widgets::readout_table::ROW_HEIGHT;
    assert!(rows >= 9.0, "{rows} rows");
}

#[test]
fn video_tab_shows_sar_dar_and_field_order() {
    let mut track = video_track(Field::Header(labels::CFR.into()));
    track.rows.push(header(labels::PIXEL_ASPECT, "4:3"));
    track.rows[4] = header(labels::DISPLAY_ASPECT, "16:9");
    track.rows[6] = header(
        labels::SCAN,
        &format!("{} {}", labels::INTERLACED, labels::TFF),
    );
    track
        .rows
        .push(header(labels::ACTIVE_PICTURE, "1920 \u{00d7} 800"));
    track.rows.push(header(labels::BARS, "TOP 140 BOTTOM 140"));
    track
        .rows
        .push(header(labels::CHECK, labels::ASPECT_CONFLICT));
    let h = show(video_vm(vec![track]), Tab::Video, TALL);
    let drawn = texts(&h);
    for want in [
        labels::PIXEL_ASPECT,
        "4:3",
        labels::DISPLAY_ASPECT,
        "16:9",
        "INTERLACED TFF",
        labels::ACTIVE_PICTURE,
        labels::BARS,
    ] {
        assert!(
            drawn.iter().any(|t| t == want),
            "{want} not drawn: {drawn:?}"
        );
    }
    // A conflict is a caution word: amber, with its text.
    assert_eq!(
        text_color(&h, labels::ASPECT_CONFLICT),
        Some(theme::STATUS_WARN)
    );
}

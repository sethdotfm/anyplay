//! Audio tracks in the UI: the AUDIO TRACK control, the track blocks and groups of the AUDIO tab
//! and the AUDIO cell's hover (SPEC 6.1, 7.8, 7.9).

mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{fact_strip, tabs};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::Rect;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

const TALL: [f32; 2] = [1440.0, 2400.0];
const SMALL: [f32; 2] = [1280.0, 720.0];

fn header(name: &'static str, value: &str) -> Row {
    Row::new(name, Field::Header(value.into()))
}

/// The rows that `app` builds for one track.
fn rows(
    title: Option<&str>,
    language: &str,
    channels: u32,
    default: bool,
    forced: bool,
) -> Vec<Row> {
    let yes = |on: bool| if on { labels::YES } else { labels::NO };
    vec![
        Row::new(
            labels::TRACK_TITLE,
            title.map_or(Field::None, |t| Field::Header(t.into())),
        ),
        header(labels::LANGUAGE, language),
        header(labels::CODEC, "PCM signed 24-bit little-endian"),
        header(labels::SAMPLE_RATE, "48000 Hz"),
        header(labels::BIT_DEPTH, "24 bit"),
        header(labels::CHANNELS, &channels.to_string()),
        header(
            labels::LAYOUT,
            if channels == 1 { "mono" } else { "stereo" },
        ),
        header(labels::BIT_RATE, "2.3 Mb/s"),
        header(labels::DEFAULT, yes(default)),
        header(labels::FORCED, yes(forced)),
    ]
}

fn info(n: usize, name: Option<&str>, summary: &str) -> AudioTrackInfo {
    AudioTrackInfo {
        heading: labels::track_head(n, name),
        summary: summary.into(),
        unknown_code: false,
    }
}

fn choice(pick: ActiveTrack, text: &str) -> TrackChoice {
    TrackChoice {
        pick,
        text: text.into(),
    }
}

/// English and French stereo tracks, track `active` playing.
fn two_langs(active: ActiveTrack) -> ViewModel {
    let mut vm = testing::normal_file();
    let sep = labels::SEPARATOR;
    vm.tabs.audio.tracks = vec![
        rows(Some("English"), &format!("eng{sep}English"), 2, true, false),
        rows(Some("Francais"), &format!("fre{sep}French"), 2, false, true),
    ];
    vm.tabs.audio.track_info = vec![info(1, Some("ENGLISH"), ""), info(2, Some("FRANCAIS"), "")];
    vm.audio.active_track = Some(active);
    vm.audio.track_choices = vec![
        choice(
            ActiveTrack::Track(1),
            &format!("TRACK 1{sep}ENGLISH{sep}2 CH"),
        ),
        choice(
            ActiveTrack::Track(2),
            &format!("TRACK 2{sep}FRANCAIS{sep}2 CH"),
        ),
        choice(ActiveTrack::All, labels::ALL_TRACKS),
    ];
    vm
}

/// `n` untagged mono tracks in one group.
fn monos(n: usize, active: ActiveTrack) -> ViewModel {
    let mut vm = testing::normal_file();
    let summary = format!("{}{}{}", labels::MONO, labels::SEPARATOR, labels::UNDEFINED);
    vm.tabs.audio.tracks = (0..n)
        .map(|_| rows(None, labels::UNDEFINED, 1, false, false))
        .collect();
    vm.tabs.audio.track_info = (1..=n).map(|i| info(i, None, &summary)).collect();
    vm.tabs.audio.groups = vec![TrackGroup {
        first: 0,
        last: n - 1,
        heading: labels::track_group_head(1, n, "PCM 24 bit 48 kHz"),
    }];
    vm.audio.active_track = Some(active);
    vm.audio.track_choices = (1..=n)
        .map(|i| choice(ActiveTrack::Track(i), &labels::track_short(i)))
        .chain([choice(ActiveTrack::All, labels::ALL_TRACKS)])
        .collect();
    vm
}

fn audio_tab<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, Panel> {
    let mut h = harness(vm, size, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Audio;
    h.run();
    h
}

/// The value painted on the `name` row after the heading `heading`.
fn value_after(h: &Harness<'_, Panel>, heading: &str, name: &str) -> (String, Rect) {
    let rects = text_rects(h);
    let top = rects
        .iter()
        .find(|(t, _)| t == heading)
        .unwrap_or_else(|| panic!("{heading} not painted: {:?}", texts(h)))
        .1
        .top();
    let row = rects
        .iter()
        .filter(|(t, r)| t == name && r.top() > top)
        .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
        .unwrap_or_else(|| panic!("{name} not painted after {heading}"))
        .1;
    rects
        .into_iter()
        .filter(|(t, r)| {
            t != name && (r.center().y - row.center().y).abs() < 2.0 && r.left() > row.right()
        })
        .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
        .unwrap_or_else(|| panic!("no value on the {name} row"))
}

fn head(n: usize, name: &str) -> String {
    labels::track_head(n, Some(name))
}

// ---------- the AUDIO tab ----------

#[test]
fn audio_tab_lists_every_track_with_title_language_codec_layout_and_flags() {
    let h = audio_tab(two_langs(ActiveTrack::Track(1)), TALL);
    for (n, name, title) in [(1, "ENGLISH", "English"), (2, "FRANCAIS", "Francais")] {
        let heading = head(n, name);
        h.get_by_label(&heading);
        for row in [
            labels::TRACK_TITLE,
            labels::LANGUAGE,
            labels::CODEC,
            labels::CHANNELS,
            labels::LAYOUT,
            labels::SAMPLE_RATE,
            labels::BIT_DEPTH,
            labels::DEFAULT,
            labels::FORCED,
        ] {
            value_after(&h, &heading, row);
        }
        assert_eq!(value_after(&h, &heading, labels::TRACK_TITLE).0, title);
        assert_eq!(value_after(&h, &heading, labels::LAYOUT).0, "stereo");
    }
}

#[test]
fn audio_tab_language_shows_code_and_english_name() {
    let h = audio_tab(two_langs(ActiveTrack::Track(1)), TALL);
    let (text, _) = value_after(&h, &head(2, "FRANCAIS"), labels::LANGUAGE);
    assert_eq!(text, format!("fre{}French", labels::SEPARATOR));
    assert_eq!(text_color(&h, &text), Some(theme::now().text));
}

#[test]
fn audio_tab_untagged_language_is_undefined_in_yellow() {
    let mut vm = two_langs(ActiveTrack::Track(1));
    vm.tabs.audio.tracks[1][1] = header(labels::LANGUAGE, labels::UNDEFINED);
    let h = audio_tab(vm, TALL);
    let (text, _) = value_after(&h, &head(2, "FRANCAIS"), labels::LANGUAGE);
    assert_eq!(text, labels::UNDEFINED);
    assert_eq!(
        text_color(&h, labels::UNDEFINED),
        Some(theme::now().status_warn)
    );
}

#[test]
fn audio_tab_unknown_language_code_is_yellow() {
    let mut vm = two_langs(ActiveTrack::Track(1));
    vm.tabs.audio.tracks[1][1] = header(labels::LANGUAGE, "xx-YY");
    vm.tabs.audio.track_info[1].unknown_code = true;
    let h = audio_tab(vm, TALL);
    assert_eq!(text_color(&h, "xx-YY"), Some(theme::now().status_warn));
    assert_eq!(
        text_color(&h, labels::UNKNOWN_CODE),
        Some(theme::now().status_warn)
    );
}

#[test]
fn audio_tab_no_title_shows_a_grey_dash() {
    let mut vm = two_langs(ActiveTrack::Track(1));
    vm.tabs.audio.tracks[1][0] = Row::new(labels::TRACK_TITLE, Field::None);
    let h = audio_tab(vm, TALL);
    let (text, _) = value_after(&h, &head(2, "FRANCAIS"), labels::TRACK_TITLE);
    assert_eq!(text, labels::NO_VALUE);
    assert_eq!(
        text_color(&h, labels::NO_VALUE),
        Some(theme::now().text_muted)
    );
    assert!(!texts(&h).iter().any(|t| t == labels::NONE));
}

#[test]
fn audio_tab_flags_show_default_and_forced() {
    let h = audio_tab(two_langs(ActiveTrack::Track(1)), TALL);
    let one = head(1, "ENGLISH");
    let two = head(2, "FRANCAIS");
    assert_eq!(value_after(&h, &one, labels::DEFAULT).0, labels::YES);
    assert_eq!(value_after(&h, &one, labels::FORCED).0, labels::NO);
    assert_eq!(value_after(&h, &two, labels::DEFAULT).0, labels::NO);
    assert_eq!(value_after(&h, &two, labels::FORCED).0, labels::YES);
}

fn group_rows(h: &Harness<'_, Panel>) -> Vec<String> {
    texts(h)
        .into_iter()
        .filter(|t| t.starts_with("TRACK ") && !t.contains(labels::SEPARATOR))
        .collect()
}

#[test]
fn audio_tab_collapses_a_group_of_eight_or_more() {
    let h = audio_tab(monos(8, ActiveTrack::All), TALL);
    let heading = labels::track_group_head(1, 8, "PCM 24 bit 48 kHz");
    assert_eq!(
        heading,
        format!(
            "TRACKS 1 TO 8{}8 x MONO PCM 24 bit 48 kHz",
            labels::SEPARATOR
        )
    );
    h.get_by_label(&heading);
    assert!(group_rows(&h).is_empty(), "{:?}", group_rows(&h));
    // A group of four starts open, one row per track.
    let h = audio_tab(monos(4, ActiveTrack::All), TALL);
    assert_eq!(group_rows(&h).len(), 4);
    let summary = format!("{}{}{}", labels::MONO, labels::SEPARATOR, labels::UNDEFINED);
    assert_eq!(text_color(&h, &summary), Some(theme::now().status_warn));
}

#[test]
fn audio_tab_group_heading_press_opens_and_closes() {
    let mut h = audio_tab(monos(8, ActiveTrack::All), TALL);
    let heading = labels::track_group_head(1, 8, "PCM 24 bit 48 kHz");
    h.get_by_label(&heading).click();
    h.run();
    assert_eq!(group_rows(&h).len(), 8);
    h.get_by_label(&heading).click();
    h.run();
    assert!(group_rows(&h).is_empty());
    assert!(h.state().actions.is_empty(), "a group press picks nothing");
}

#[test]
fn audio_tab_collapsed_group_still_shows_the_active_track() {
    // The list is hidden here, so its button does not paint the name too.
    let mut vm = monos(16, ActiveTrack::Track(5));
    vm.audio.track_choices.clear();
    let h = audio_tab(vm, TALL);
    assert_eq!(group_rows(&h), ["TRACK 5"]);
    // The row has the latch mark.
    let row = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "TRACK 5")
        .unwrap()
        .1;
    let band = Rect::from_min_max(
        egui::pos2(row.left() - 4.0, row.top()),
        egui::pos2(row.left() + 2.0, row.bottom()),
    );
    let marked = shapes(&h).into_iter().any(|s| {
        matches!(s, egui::Shape::Rect(r) if r.rect.intersects(band) && r.fill == theme::now().latch)
    });
    assert!(marked, "the active row has the latch mark");
}

#[test]
fn audio_tab_sixteen_tracks_fit_at_1280_by_720() {
    let mut vm = monos(16, ActiveTrack::Track(5));
    vm.audio = testing::mono_audio(16);
    vm.audio.active_track = Some(ActiveTrack::Track(5));
    vm.audio.track_choices = monos(16, ActiveTrack::Track(5)).audio.track_choices;
    let h = audio_tab(vm, SMALL);
    let body = tabs::content(
        anyplay_ui::shell::Regions::of(Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(SMALL[0], SMALL[1]),
        ))
        .tabs,
    );
    let visible = |text: &str| {
        text_rects(&h)
            .into_iter()
            .any(|(t, r)| t == text && body.contains_rect(r))
    };
    assert!(visible(labels::AUDIO_TRACK), "{:?}", texts(&h));
    assert!(visible(&labels::track_group_head(
        1,
        16,
        "PCM 24 bit 48 kHz"
    )));
    assert!(visible("TRACK 5"));
    assert!(
        visible(labels::HIGHEST_PEAK),
        "the peaks start on the first screen"
    );
}

// ---------- AUDIO TRACK ----------

#[test]
fn audio_track_control_lists_tracks_and_all_tracks() {
    let mut h = audio_tab(two_langs(ActiveTrack::Track(2)), TALL);
    h.get_by_label("TRACK 2").click();
    h.run();
    for c in two_langs(ActiveTrack::Track(2)).audio.track_choices {
        h.get_by_label(&c.text);
    }
}

#[test]
fn escape_closes_the_audio_track_list() {
    let mut h = audio_tab(two_langs(ActiveTrack::Track(1)), TALL);
    let open = |h: &Harness<'_, Panel>| h.query_by_label(labels::ALL_TRACKS).is_some();
    h.get_by_label("TRACK 1").click();
    h.run();
    assert!(open(&h));
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!open(&h));
    assert!(h.state().actions.is_empty());
}

#[test]
fn audio_track_control_press_sends_the_pick() {
    let mut h = audio_tab(two_langs(ActiveTrack::Track(1)), TALL);
    h.get_by_label("TRACK 1").click();
    h.run();
    h.get_by_label(labels::ALL_TRACKS).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::PickAudioTrack(ActiveTrack::All)]
    );
}

#[test]
fn audio_track_control_hidden_with_one_track() {
    let mut vm = two_langs(ActiveTrack::Track(1));
    vm.tabs.audio.tracks.truncate(1);
    vm.tabs.audio.track_info.truncate(1);
    vm.audio.track_choices.clear();
    let h = audio_tab(vm, TALL);
    assert!(!texts(&h).iter().any(|t| t == labels::AUDIO_TRACK));
}

#[test]
fn audio_track_control_disabled_in_live_mode() {
    let mut vm = two_langs(ActiveTrack::Track(1));
    vm.session = Session::Live;
    let mut h = audio_tab(vm, TALL);
    assert!(h.get_by_label("TRACK 1").accesskit_node().is_disabled());
    h.get_by_label("TRACK 1").click();
    h.run();
    assert!(h.state().actions.is_empty());
}

#[test]
fn audio_track_control_disabled_while_a_job_runs() {
    let mut vm = two_langs(ActiveTrack::Track(1));
    vm.job = Job::Running { percent: 40.0 };
    let mut h = audio_tab(vm, TALL);
    let control = h.get_by_label("TRACK 1");
    assert!(control.accesskit_node().is_disabled());
    let at = control.rect().center();
    h.hover_at(at);
    for _ in 0..30 {
        h.step();
    }
    h.run();
    assert!(
        texts(&h).iter().any(|t| t == labels::STOP_THE_JOB),
        "hover text: {:?}",
        texts(&h)
    );
    // The track headings do not pick either.
    h.get_by_label(&head(2, "FRANCAIS")).click();
    h.run();
    assert!(h.state().actions.is_empty());
}

#[test]
fn track_heading_press_picks_the_track() {
    let mut h = audio_tab(two_langs(ActiveTrack::Track(1)), TALL);
    h.get_by_label(&head(2, "FRANCAIS")).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::PickAudioTrack(ActiveTrack::Track(2))]
    );
    // The active heading is latched.
    let latch = theme::now().latch;
    let r = h.get_by_label(&head(1, "ENGLISH")).rect();
    assert!(fills_at(&h, r).contains(&latch));
    let r = h.get_by_label(&head(2, "FRANCAIS")).rect();
    assert!(!fills_at(&h, r).contains(&latch));
}

#[test]
fn analyzed_caption_names_the_track() {
    let mut vm = two_langs(ActiveTrack::Track(2));
    vm.analyzed_track = Some("TRACK 1".into());
    assert_eq!(
        tabs::analyzed_caption(&vm),
        format!("{}{}TRACK 1", labels::ANALYZED, labels::SEPARATOR)
    );
}

#[test]
fn fact_strip_audio_hover_names_the_active_track() {
    let mut vm = two_langs(ActiveTrack::Track(2));
    vm.fact_strip.cells = vec![FactCell {
        id: FactId::Audio,
        value: FactValue::Text(format!("T2{}2 CH 48 kHz", labels::SEPARATOR)),
        tags: vec![FactTag::new(&labels::track_count(2))],
    }];
    let mut h = harness(vm, SMALL, |r| r.fact_strip, fact_strip::show);
    h.run();
    assert_eq!(text_color(&h, "2 TRACKS"), Some(theme::now().text_muted));
    let at = h.get_by_label(FactId::Audio.label()).rect().center();
    h.hover_at(at);
    for _ in 0..30 {
        h.step();
    }
    h.run();
    let full = format!("TRACK 2{0}FRANCAIS{0}2 CH", labels::SEPARATOR);
    assert!(texts(&h).contains(&full), "{:?}", texts(&h));
}

//! Captions in the UI: the CC tag of the fact strip, the CAPTIONS section of the VIDEO tab, the
//! CAPTIONS group of the settings and the caution words (SPEC 7.8, 7.9, 7.12, 9).

mod common;

use anyplay_ui::action::{Action, Setting};
use anyplay_ui::caution;
use anyplay_ui::model::*;
use anyplay_ui::panels::{fact_strip, tabs, top_bar, video_tab};
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::Rect;
use egui_kittest::{Harness, kittest::Queryable};

const TALL: [f32; 2] = [1440.0, 2400.0];

fn header(v: &str) -> Field {
    Field::Header(v.into())
}

fn srt_track(id: u32, n: usize, language: Field) -> CaptionTrackView {
    CaptionTrackView {
        id,
        heading: labels::caption_track_head(n, "SRT"),
        rows: vec![
            CaptionRow::new(labels::FORMAT, header("SRT")),
            CaptionRow::new(labels::LANGUAGE, language),
            CaptionRow::new(labels::DEFAULT, header(labels::ON)),
            CaptionRow::new(labels::FORCED, header(labels::OFF)),
        ],
        cue_rows: vec![
            CaptionRow::new(labels::CUES, Field::NotInHeader),
            CaptionRow::new(labels::FIRST_CUE, Field::NotInHeader),
            CaptionRow::new(labels::LAST_CUE, Field::NotInHeader),
        ],
    }
}

fn captions_vm(tracks: Vec<CaptionTrackView>) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.tabs.video.captions = CaptionsView {
        show: true,
        selected: tracks.first().map(|t| t.id),
        tracks,
        analyzed: false,
        enabled: true,
    };
    vm
}

fn video_tab<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, TALL, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Video;
    h.run();
    h
}

/// The row of `name` that comes after the heading of track `heading`, and its color.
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

#[test]
fn fact_strip_cc_tag_shows_track_count() {
    let tag = FactTag::cc(3).unwrap();
    assert_eq!(tag.text, "CC 3");
    let mut vm = testing::normal_file();
    vm.fact_strip.cells = vec![FactCell {
        id: FactId::Codec,
        value: FactValue::Text("H.264".into()),
        tags: vec![FactTag::new(labels::ALPHA), tag],
    }];
    let mut h = harness(vm, [1280.0, 720.0], |r| r.fact_strip, fact_strip::show);
    h.run();
    // A fact, so grey, like ALPHA.
    assert_eq!(text_color(&h, "CC 3"), Some(theme::now().text_muted));
    assert_eq!(text_color(&h, labels::ALPHA), Some(theme::now().text_muted));
}

#[test]
fn fact_strip_cc_tag_hidden_with_no_tracks() {
    assert_eq!(FactTag::cc(0), None);
    assert!(labels::is_cc_tag("CC 12"));
    assert!(!labels::is_cc_tag("CC"));
    assert!(!labels::is_cc_tag(labels::ALPHA));
    let mut vm = testing::normal_file();
    vm.fact_strip.cells = vec![FactCell {
        id: FactId::Codec,
        value: FactValue::Text("H.264".into()),
        tags: FactTag::cc(0).into_iter().collect(),
    }];
    let mut h = harness(vm, [1280.0, 720.0], |r| r.fact_strip, fact_strip::show);
    h.run();
    assert!(
        !texts(&h).iter().any(|t| t.starts_with("CC")),
        "{:?}",
        texts(&h)
    );
}

#[test]
fn fact_strip_cc_tag_press_opens_captions_section() {
    let mut vm = testing::normal_file();
    vm.fact_strip.cells = vec![FactCell {
        id: FactId::Codec,
        value: FactValue::Text("H.264".into()),
        tags: vec![FactTag::cc(2).unwrap()],
    }];
    let mut h = harness(vm, [1280.0, 720.0], |r| r.fact_strip, fact_strip::show);
    h.state_mut().view.tab = Tab::Audio;
    h.run();
    let tag = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "CC 2")
        .unwrap()
        .1;
    h.hover_at(tag.center());
    h.run();
    h.event(egui::Event::PointerButton {
        pos: tag.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    assert_eq!(h.state().view.tab, Tab::Video);
    assert!(h.state().actions.contains(&Action::ShowTab(Tab::Video)));
    assert!(video_tab::captions_requested(&h.ctx));

    // The VIDEO tab, with many rows above the section, scrolls CAPTIONS into view.
    let mut vm = captions_vm(vec![srt_track(1, 1, header("eng"))]);
    vm.tabs.video.tracks = (0..12)
        .map(|_| VideoTrack {
            rows: vec![Row::new(labels::FRAME_RATE, header("25 fps"))],
            frame_rate_type: Field::Header("CFR".into()),
        })
        .collect();
    let mut h = harness(vm, [1280.0, 720.0], |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Video;
    h.run();
    let tabs_rect = Regions::of(h.ctx.content_rect()).tabs;
    let head = |h: &Harness<'_, Panel>| {
        text_rects(h)
            .into_iter()
            .find(|(t, _)| t == labels::CAPTIONS_NAME)
            .map(|(_, r)| r)
    };
    assert!(
        head(&h).is_none_or(|r| !tabs_rect.contains_rect(r)),
        "CAPTIONS starts out of view"
    );
    video_tab::request_captions(&h.ctx);
    h.run_steps(4);
    let r = head(&h).expect("CAPTIONS painted");
    assert!(tabs_rect.contains_rect(r), "{r:?} not in {tabs_rect:?}");
    assert!(!video_tab::captions_requested(&h.ctx));
}

#[test]
fn captions_section_lists_every_track() {
    let mut cc = srt_track(3, 1, header("eng \u{b7} English"));
    cc.heading = labels::caption_track_head(1, "CC1");
    cc.rows[0] = CaptionRow::new(labels::FORMAT, header("CEA-608"));
    cc.rows
        .push(CaptionRow::new(labels::CHANNEL, header("CC1")));
    let mut side = srt_track(4, 2, header("eng \u{b7} English"));
    side.rows
        .push(CaptionRow::new(labels::SOURCE, header("clip.srt")));
    let h = video_tab(captions_vm(vec![cc, side]));
    let all = texts(&h);
    for want in [
        labels::CAPTIONS_NAME,
        "CAPTIONS 1  \u{2009}  CC1",
        "CAPTIONS 2  \u{2009}  SRT",
        "CEA-608",
        labels::CHANNEL,
        labels::SOURCE,
        "clip.srt",
        labels::OPEN_CAPTION_FILE,
    ] {
        assert!(all.iter().any(|t| t == want), "{want} not in {all:?}");
    }
    for name in [
        labels::FORMAT,
        labels::LANGUAGE,
        labels::DEFAULT,
        labels::FORCED,
        labels::CUES,
        labels::FIRST_CUE,
        labels::LAST_CUE,
    ] {
        assert_eq!(
            all.iter().filter(|t| *t == name).count(),
            2,
            "{name} once per track"
        );
    }
}

#[test]
fn captions_section_shows_not_in_header_before_analyze() {
    let h = video_tab(captions_vm(vec![srt_track(1, 1, header("eng"))]));
    let head = labels::caption_track_head(1, "SRT");
    for name in [labels::CUES, labels::FIRST_CUE, labels::LAST_CUE] {
        let (text, _) = value_after(&h, &head, name);
        assert_eq!(text, labels::NOT_IN_HEADER, "{name}");
    }
    assert_eq!(
        text_color(&h, labels::NOT_IN_HEADER),
        Some(theme::now().status_warn)
    );
    assert!(!texts(&h).iter().any(|t| t == labels::ANALYZED));
}

#[test]
fn captions_section_shows_cue_count_and_times_after_analyze() {
    let mut t = srt_track(1, 1, header("eng"));
    t.cue_rows = vec![
        CaptionRow::new(labels::CUES, Field::Measured("3".into())),
        CaptionRow::new(labels::FIRST_CUE, Field::Measured("00:00:00:12".into())),
        CaptionRow::new(labels::LAST_CUE, Field::Measured("00:00:04:00".into())),
    ];
    let mut vm = captions_vm(vec![t]);
    vm.tabs.video.captions.analyzed = true;
    let h = video_tab(vm);
    let head = labels::caption_track_head(1, "SRT");
    assert_eq!(value_after(&h, &head, labels::CUES).0, "3");
    assert_eq!(value_after(&h, &head, labels::FIRST_CUE).0, "00:00:00:12");
    assert_eq!(value_after(&h, &head, labels::LAST_CUE).0, "00:00:04:00");
    assert_eq!(text_color(&h, "3"), Some(theme::now().text));
    assert!(texts(&h).iter().any(|t| t == labels::ANALYZED));
}

#[test]
fn captions_section_no_cues_is_a_yellow_caution() {
    let mut t = srt_track(1, 1, header("eng"));
    t.cue_rows = vec![
        CaptionRow::new(labels::CUES, Field::Measured("0".into())).tagged(labels::NO_CUES),
        CaptionRow::new(labels::FIRST_CUE, Field::None),
        CaptionRow::new(labels::LAST_CUE, Field::None),
    ];
    let mut vm = captions_vm(vec![t]);
    vm.tabs.video.captions.analyzed = true;
    let h = video_tab(vm);
    assert_eq!(
        text_color(&h, labels::NO_CUES),
        Some(theme::now().status_warn)
    );
    assert!(caution::is_caution_value(labels::NO_CUES));
    // It is a caution, never the red of a warning.
    let reds = texts(&h)
        .into_iter()
        .filter(|t| text_color(&h, t) == Some(theme::now().status_error))
        .count();
    assert_eq!(reds, 0);
}

#[test]
fn captions_section_not_supported_is_a_yellow_caution() {
    let mut t = srt_track(1, 1, header("deu \u{b7} German"));
    t.heading = labels::caption_track_head(1, "DVB_TELETEXT");
    t.rows[0] =
        CaptionRow::new(labels::FORMAT, header("dvb_teletext")).tagged(labels::NOT_SUPPORTED);
    let mut undefined = srt_track(2, 2, header(labels::UNDEFINED));
    undefined.rows[1] = CaptionRow::new(labels::LANGUAGE, header(labels::UNDEFINED));
    let mut unknown = srt_track(3, 3, header("qqq"));
    unknown.rows[1] = CaptionRow::new(labels::LANGUAGE, header("qqq")).tagged(labels::UNKNOWN_CODE);
    let h = video_tab(captions_vm(vec![t, undefined, unknown]));
    for word in [
        labels::NOT_SUPPORTED,
        labels::UNDEFINED,
        labels::UNKNOWN_CODE,
    ] {
        assert_eq!(
            text_color(&h, word),
            Some(theme::now().status_warn),
            "{word}"
        );
    }
    assert_eq!(text_color(&h, "dvb_teletext"), Some(theme::now().text));
}

fn bar<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, [1280.0, 720.0], |r| r.top_bar, top_bar::show);
    h.run();
    h
}

fn two_tracks() -> ViewModel {
    captions_vm(vec![
        srt_track(1, 1, header("eng")),
        srt_track(7, 2, header(labels::UNDEFINED)),
    ])
}

/// Presses the selector that reads `face`, then the row `choice`, and gives the actions.
fn choose(vm: ViewModel, face: &str, choice: &str) -> Vec<Action> {
    let mut h = bar(vm);
    h.get_by_label(face).click();
    h.run();
    h.get_by_label(choice).click();
    h.run();
    assert!(!h.state().view.caption_menu, "a choice closes the menu");
    h.state().actions.clone()
}

#[test]
fn caption_selector_picks_a_track_off_or_a_file() {
    let second = labels::caption_track_head(2, "SRT");
    assert_eq!(
        choose(two_tracks(), "CAPTIONS 1", &second),
        [Action::SelectCaptionTrack(7)],
        "the action has mpv's id, not the row number"
    );
    assert_eq!(
        choose(two_tracks(), "CAPTIONS 1", labels::OFF),
        [Action::ShowCaptions(false)]
    );
    assert_eq!(
        choose(two_tracks(), "CAPTIONS 1", labels::OPEN_CAPTION_FILE),
        [Action::OpenCaptionsDialog]
    );
}

#[test]
fn caption_selector_language_reads_on_the_latched_row() {
    let mut h = bar(two_tracks());
    h.get_by_label("CAPTIONS 1").click();
    h.run();
    assert_eq!(text_color(&h, "eng"), Some(theme::now().text_on_latch));
    assert!(!texts(&h).iter().any(|t| t == labels::UNDEFINED));
}

#[test]
fn caption_selector_is_latched_while_captions_show() {
    let fills = |vm: ViewModel, face: &str| {
        let h = bar(vm);
        let r = h.get_by_label(face).rect();
        fills_at(&h, r)
    };
    let latch = theme::now().latch;
    assert!(fills(two_tracks(), "CAPTIONS 1").contains(&latch));
    let mut off = two_tracks();
    off.tabs.video.captions.show = false;
    assert!(!fills(off, labels::CAPTIONS_OFF).contains(&latch));
}

#[test]
fn caption_selector_names_the_choice_and_keeps_its_width() {
    let on = bar(two_tracks());
    let mut vm = two_tracks();
    vm.tabs.video.captions.show = false;
    let off = bar(vm);
    assert_eq!(
        on.get_by_label("CAPTIONS 1").rect(),
        off.get_by_label(labels::CAPTIONS_OFF).rect()
    );
}

#[test]
fn caption_selector_shows_only_for_a_file_with_tracks() {
    let mut error = two_tracks();
    error.picture.error = Some((Fault::new(FaultKind::CannotPlayThisFile), String::new()));
    for vm in [
        captions_vm(Vec::new()),
        testing::live(),
        testing::empty(),
        error,
    ] {
        let mut h = bar(vm);
        h.state_mut().view.caption_menu = true;
        h.run();
        assert!(!texts(&h).iter().any(|t| t.starts_with("CAPTIONS")));
        assert!(!h.state().view.caption_menu, "no open menu is left behind");
    }
}

#[test]
fn caption_selector_sits_left_of_alpha_view_at_1280() {
    let mut vm = two_tracks();
    vm.picture.alpha = true;
    vm.top_bar.name = "a_very_long_file_name_".repeat(12);
    let h = bar(vm);
    let selector = h.get_by_label("CAPTIONS 1").rect();
    let alpha = h.get_by_label(AlphaView::Fill.label()).rect();
    assert!(selector.right() < alpha.left(), "{selector:?} {alpha:?}");
    let name = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t.starts_with("a_very"))
        .expect("the name")
        .1;
    assert!(name.right() < selector.left(), "{name:?} {selector:?}");
}

#[test]
fn captions_section_has_facts_and_no_selector() {
    let h = video_tab(two_tracks());
    let head = labels::caption_track_head(1, "SRT");
    assert!(texts(&h).contains(&head));
    assert!(
        h.query_by_role_and_label(egui::Role::Button, &head)
            .is_none(),
        "the pick is in the top bar"
    );
}

#[test]
fn captions_section_open_captions_button_sends_action() {
    let mut h = video_tab(captions_vm(Vec::new()));
    h.get_by_label(labels::OPEN_CAPTION_FILE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::OpenCaptionsDialog]);

    // Live mode has no captions, so no section.
    let mut vm = captions_vm(Vec::new());
    vm.tabs.video.captions.enabled = false;
    let h = video_tab(vm);
    assert!(!texts(&h).iter().any(|t| t.contains("CAPTIONS")));
}

fn settings<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = Harness::builder()
        .with_size([1440.0, 1800.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, panel: &mut Panel| {
                let rect = Regions::of(ui.ctx().content_rect()).top_bar;
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    top_bar::show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm,
                view: ViewState::default(),
                actions: Vec::new(),
            },
        );
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    h.state_mut().actions.clear();
    h
}

#[test]
fn settings_sections_stand_out_from_the_rows() {
    let h = settings(testing::normal_file());
    let size = |label: &str| {
        shapes(&h)
            .into_iter()
            .find_map(|s| match s {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.job.sections[0].format.font_id.size)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label} not painted"))
    };
    // Heading over row name over control.
    for head in [labels::CAPTIONS_NAME, labels::PLUGINS] {
        assert!(size(head) > size(labels::POSITION), "{head}");
    }
    assert!(size(labels::POSITION) > size(labels::BOTTOM));
}

#[test]
fn settings_panel_has_caption_rows() {
    let h = settings(testing::normal_file());
    let all = texts(&h);
    for want in [
        labels::CAPTIONS_NAME,
        labels::SIZE,
        labels::TEXT,
        labels::BOX,
        labels::OUTLINE,
        labels::POSITION,
        labels::SIZE_XL,
        labels::YELLOW,
        labels::HEX,
        "#FFFFFF",
        "75%",
        labels::BOTTOM,
    ] {
        assert!(all.iter().any(|t| t == want), "{want} not in {all:?}");
    }
    assert_eq!(
        text_color(&h, labels::SIZE_M),
        Some(theme::now().text_on_latch),
        "the default is latched"
    );
    // The CAPTIONS rows come after the existing rows and before the plugins.
    let top = |label: &str| {
        text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == label)
            .unwrap()
            .1
            .top()
    };
    assert!(top(labels::LOUDNESS_TARGET) < top(labels::CAPTIONS_NAME));
    let order = [
        labels::CAPTIONS_NAME,
        labels::POSITION,
        labels::SIZE,
        labels::TEXT,
        labels::BOX,
        labels::OUTLINE,
        labels::PLUGINS,
    ]
    .map(top);
    assert!(order.is_sorted(), "{order:?}");
}

#[test]
fn settings_panel_caption_controls_send_actions() {
    let d = CaptionSettings::default();
    let cases = [
        (
            labels::SIZE_XL,
            CaptionSettings {
                size: CaptionSize::Xl,
                ..d
            },
        ),
        (
            labels::YELLOW,
            CaptionSettings {
                text: CaptionColor::Yellow,
                ..d
            },
        ),
        (
            labels::HEX,
            CaptionSettings {
                text: CaptionColor::Hex,
                ..d
            },
        ),
        (
            labels::TOP,
            CaptionSettings {
                position: CaptionPosition::Top,
                ..d
            },
        ),
    ];
    for (label, want) in cases {
        let mut h = settings(testing::normal_file());
        h.get_by_label(label).click();
        h.run();
        assert_eq!(
            h.state().actions,
            [Action::SetSetting(Setting::Captions(want))],
            "{label}"
        );
    }
}

#[test]
fn hex_color_text_reads_six_digits_only() {
    assert_eq!(parse_hex_color("#FF8800"), Some([0xff, 0x88, 0]));
    assert_eq!(parse_hex_color("ff8800"), Some([0xff, 0x88, 0]));
    for bad in ["", "#", "#FF880", "#FF88000", "#GG8800", "\u{e9}8800"] {
        assert_eq!(parse_hex_color(bad), None, "{bad}");
    }
    assert_eq!(hex_color_text([0xff, 0x08, 0]), "#FF0800");
}

#[test]
fn hex_field_lines_up_with_the_text_segments() {
    let h = settings(testing::normal_file());
    let field = h.get_by_role(egui::Role::TextInput).rect();
    let segment = h.get_by_label(labels::HEX).rect();
    assert_eq!(field.y_range(), segment.y_range());
    assert!(segment.right() < field.left());
}

#[test]
fn hex_field_replaces_the_color_and_drops_bad_text() {
    let mut h = settings(testing::normal_file());
    h.get_by_role(egui::Role::TextInput).focus();
    h.run();
    // The old color is selected, so typing replaces it. Not a color yet: nothing goes out.
    h.event(egui::Event::Text("ff88".into()));
    h.run();
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);
    h.event(egui::Event::Text("00".into()));
    h.run();
    let want = CaptionSettings {
        text: CaptionColor::Hex,
        hex: [0xff, 0x88, 0],
        ..CaptionSettings::default()
    };
    assert_eq!(
        h.state().actions.last(),
        Some(&Action::SetSetting(Setting::Captions(want)))
    );

    let mut h = settings(testing::normal_file());
    h.get_by_role(egui::Role::TextInput).focus();
    h.run();
    h.event(egui::Event::Text("12".into()));
    h.run();
    assert!(texts(&h).iter().any(|t| t == "12"));
    h.ctx.memory_mut(|m| m.stop_text_input());
    h.run();
    assert!(texts(&h).iter().any(|t| t == "#FFFFFF"), "{:?}", texts(&h));
    assert!(h.state().actions.is_empty());
}

#[test]
fn opacity_slider_steps_by_five_and_waits_for_the_box() {
    let press = |vm: ViewModel, fraction: f32| {
        let mut h = settings(vm);
        let r = h.get_by_label(labels::BOX_OPACITY).rect();
        let at = egui::pos2(r.left() + fraction * r.width(), r.center().y);
        h.hover_at(at);
        h.run();
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
        h.state().actions.clone()
    };
    let sent = |a: &[Action]| match a.last() {
        Some(Action::SetSetting(Setting::Captions(c))) => c.box_opacity,
        other => panic!("{other:?}"),
    };
    assert_eq!(sent(&press(testing::normal_file(), 0.0)), 0);
    assert_eq!(sent(&press(testing::normal_file(), 1.0)), 100);
    let part = sent(&press(testing::normal_file(), 0.2));
    assert!(part > 0 && part < 75 && part % 5 == 0, "{part}");
    let mut off = testing::normal_file();
    off.settings.captions.box_on = false;
    assert!(press(off, 0.2).is_empty(), "no box, so no opacity to set");
}

#[test]
fn caution_list_includes_no_cues() {
    assert!(caution::is_caution_value(labels::NO_CUES));
    assert_eq!(
        caution::color(labels::NO_CUES),
        Some(theme::now().status_warn)
    );
}

#[test]
fn caution_list_includes_undefined_and_unknown_code() {
    for w in [
        labels::UNDEFINED,
        labels::UNKNOWN_CODE,
        labels::NOT_SUPPORTED,
    ] {
        assert!(caution::is_caution_value(w), "{w}");
        assert_eq!(caution::color(w), Some(theme::now().status_warn), "{w}");
    }
    // A real language value is not a caution.
    assert!(!caution::is_caution_value(
        "zxx \u{b7} No linguistic content"
    ));
}

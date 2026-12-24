mod common;

use anyplay_ui::action::Action;
use anyplay_ui::caution;
use anyplay_ui::model::*;
use anyplay_ui::panels::{alarm_sidebar, fact_strip, tabs};
use anyplay_ui::shell::{Output, Shell};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::Shape;
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 1500.0];

const CAUTION_WORDS: [&str; 18] = [
    labels::NOT_SET,
    labels::NOT_IN_HEADER,
    labels::STATS_NOT_AVAILABLE,
    labels::TIMECODE_NOT_SET,
    labels::ASSUMED,
    labels::VFR_LIKELY,
    labels::VFR,
    labels::TONE_MAPPED_TO_SDR,
    labels::HDR_TONE_MAPPED,
    labels::DISPLAY_CORRECTION_ON,
    labels::CONFLICT,
    labels::ASPECT_CONFLICT,
    labels::FIELD_CONFLICT,
    labels::LOSS,
    labels::NO_CUES,
    labels::NOT_SUPPORTED,
    labels::UNDEFINED,
    labels::UNKNOWN_CODE,
];

fn tab_panel<'a>(vm: ViewModel, tab: Tab) -> Harness<'a, Panel> {
    let mut h = harness(vm, SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = tab;
    h.run();
    h
}

fn row(name: &'static str, v: &str) -> Row {
    Row::new(name, Field::Header(v.into()))
}

#[test]
fn caution_value_words_use_warn() {
    for w in CAUTION_WORDS {
        assert_eq!(caution::color(w), Some(theme::STATUS_WARN), "{w}");
    }
    let mut vm = testing::normal_file();
    vm.tabs.file.rows = vec![
        Row::new(labels::REEL_NAME, Field::NotInHeader),
        Row::new(labels::START_TIMECODE, Field::NotSet),
    ];
    let h = tab_panel(vm.clone(), Tab::File);
    assert_eq!(
        text_color(&h, labels::NOT_IN_HEADER),
        Some(theme::STATUS_WARN)
    );
    assert_eq!(text_color(&h, labels::NOT_SET), Some(theme::STATUS_WARN));

    vm.tabs.video.tracks = vec![VideoTrack {
        rows: vec![row(labels::FRAME_RATE, "25 fps")],
        frame_rate_type: Field::Measured(labels::VFR.into()),
    }];
    let h = tab_panel(vm.clone(), Tab::Video);
    assert_eq!(text_color(&h, labels::VFR), Some(theme::STATUS_WARN));

    vm.tabs.color.display_correction = true;
    vm.tabs.color.tone_mapped = true;
    let h = tab_panel(vm.clone(), Tab::Color);
    assert_eq!(
        text_color(&h, labels::DISPLAY_CORRECTION_ON),
        Some(theme::STATUS_WARN)
    );
    assert_eq!(
        text_color(&h, labels::TONE_MAPPED_TO_SDR),
        Some(theme::STATUS_WARN)
    );

    vm.fact_strip = FactStrip {
        cells: vec![FactCell {
            id: FactId::FrameRate,
            value: FactValue::Text("25 fps".into()),
            tags: vec![
                FactTag::new(labels::VFR_LIKELY),
                FactTag::new(labels::ALPHA),
            ],
        }],
    };
    let mut h = harness(vm, SIZE, |r| r.fact_strip, fact_strip::show);
    h.run();
    assert_eq!(text_color(&h, labels::VFR_LIKELY), Some(theme::STATUS_WARN));
    assert_eq!(text_color(&h, labels::ALPHA), Some(theme::TEXT_MUTED));
}

#[test]
fn none_and_no_audio_are_not_colored() {
    assert_eq!(caution::color(labels::NONE), None);
    assert_eq!(caution::color(labels::NO_AUDIO), None);
    assert_eq!(caution::color("MOV"), None);
    assert_eq!(caution::color("~"), None);
    assert_eq!(caution::color("--"), None);

    let mut vm = testing::normal_file();
    vm.tabs.color.rows = vec![Row::new(labels::MAX_CLL, Field::None)];
    let h = tab_panel(vm.clone(), Tab::Color);
    assert_eq!(text_color(&h, labels::NONE), Some(theme::TEXT_MUTED));

    vm.fact_strip = FactStrip {
        cells: vec![
            FactCell {
                id: FactId::Audio,
                value: FactValue::Text(labels::NO_AUDIO.into()),
                tags: vec![],
            },
            FactCell {
                id: FactId::Codec,
                value: FactValue::NoHeader,
                tags: vec![],
            },
        ],
    };
    let mut h = harness(vm, SIZE, |r| r.fact_strip, fact_strip::show);
    h.run();
    assert_eq!(text_color(&h, labels::NO_AUDIO), Some(theme::TEXT));
    assert_eq!(text_color(&h, "--"), Some(theme::TEXT_MUTED));
}

#[test]
fn caution_value_adds_no_sidebar_entry() {
    let mut vm = testing::normal_file();
    vm.tabs.file.rows = vec![Row::new(labels::REEL_NAME, Field::NotInHeader)];
    vm.tabs.color.rows = vec![Row {
        assumed: Some("BT.709".into()),
        ..Row::new(labels::PRIMARIES, Field::NotSet)
    }];
    vm.fact_strip = FactStrip {
        cells: vec![FactCell {
            id: FactId::Codec,
            value: FactValue::NotInHeader,
            tags: vec![FactTag::new(labels::VFR_LIKELY)],
        }],
    };
    vm.faults.clear();
    vm.occurrences.clear();
    let mut h = harness(vm, SIZE, |r| r.alarms, alarm_sidebar::show);
    h.run();
    let shown = texts(&h);
    assert!(shown.iter().any(|t| t == labels::NO_ALARM), "{shown:?}");
    for w in CAUTION_WORDS {
        assert!(!shown.iter().any(|t| t == w), "{w} in the sidebar");
    }
}

struct App {
    shell: Shell,
    vm: ViewModel,
    actions: Vec<Action>,
}

#[test]
fn good_file_shows_no_error_and_no_warn_mark() {
    let mut vm = testing::normal_file();
    vm.tabs.file.rows = vec![
        row(labels::CONTAINER, "MOV"),
        row(labels::REEL_NAME, "A001"),
    ];
    vm.fact_strip = FactStrip {
        cells: vec![
            FactCell {
                id: FactId::Codec,
                value: FactValue::Text("ProRes 422 HQ".into()),
                tags: vec![FactTag::new(labels::ALPHA)],
            },
            FactCell {
                id: FactId::Color,
                value: FactValue::Text("BT.709 LIMITED SDR".into()),
                tags: vec![],
            },
        ],
    };
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out: Output = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
            },
            App {
                shell: Shell::default(),
                vm,
                actions: Vec::new(),
            },
        );
    h.run();
    let _ = &h.state().actions;
    for s in shapes(&h) {
        let (fill, stroke, text) = match s {
            Shape::Rect(r) => (Some(r.fill), Some(r.stroke.color), None),
            Shape::Path(p) => (Some(p.fill), None, None),
            Shape::Text(t) => (None, None, Some(t.galley.job.sections[0].format.color)),
            _ => continue,
        };
        for c in [fill, stroke, text].into_iter().flatten() {
            assert_ne!(c, theme::STATUS_ERROR, "red on a good file");
            assert_ne!(c, theme::LAMP_ERROR, "a red lamp on a good file");
            assert_ne!(c, theme::STATUS_WARN, "amber on a good file");
        }
    }
}

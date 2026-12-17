//! A photo shows its camera facts in a PHOTO group of the FILE tab and the METADATA tab.

mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::tabs;
use anyplay_ui::{labels, testing};
use common::*;
use egui_kittest::Harness;

// Tall enough for the whole PHOTO group without a scroll.
const SIZE: [f32; 2] = [1440.0, 1600.0];

fn header(v: &str) -> Field {
    Field::Header(v.into())
}

/// A CR2 as `app` fills the model.
fn photo() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.top_bar.name = "IMG_0001.CR2".into();
    vm.transport.still = true;
    vm.tabs.file.rows = Vec::new();
    vm.tabs.file.photo = vec![
        Row::new(labels::MAKE, header("Canon")),
        Row::new(labels::MODEL, header("Canon EOS R5")),
        Row::new(labels::LENS, Field::NotInHeader),
        Row::new(labels::ISO, header("400")),
        Row::new(labels::SHUTTER, header("1/250 s")),
        Row::new(labels::APERTURE, header("f/2.8")),
        Row::new(labels::FOCAL_LENGTH, header("50 mm")),
        Row::new(labels::CAPTURE_TIME, header("2026-12-16 10:30:05")),
        Row::new(labels::RAW_SIZE, header("8192\u{d7}5464")),
        Row::new(labels::BIT_DEPTH, header("14 bit")),
    ];
    vm.tabs.metadata.groups = vec![MetaGroup {
        section: labels::PHOTO.into(),
        name: String::new(),
        tags: vec![
            (labels::MAKE.into(), "Canon".into()),
            (labels::MODEL.into(), "Canon EOS R5".into()),
            (labels::SHUTTER.into(), "1/250 s".into()),
        ],
    }];
    vm
}

fn painted_in(tab: Tab) -> Vec<String> {
    let mut h: Harness<Panel> = harness(photo(), SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = tab;
    h.run();
    h.run();
    assert_eq!(h.state().view.tab, tab);
    texts(&h)
}

#[test]
fn photo_facts_show_in_the_file_tab() {
    let painted = painted_in(Tab::File);
    for want in [
        labels::PHOTO,
        labels::MAKE,
        "Canon",
        labels::MODEL,
        "Canon EOS R5",
        labels::ISO,
        "400",
        labels::SHUTTER,
        "1/250 s",
        labels::APERTURE,
        "f/2.8",
        labels::FOCAL_LENGTH,
        "50 mm",
        labels::CAPTURE_TIME,
        "2026-12-16 10:30:05",
        labels::RAW_SIZE,
        "8192\u{d7}5464",
        labels::BIT_DEPTH,
        "14 bit",
    ] {
        assert!(
            painted.iter().any(|t| t == want),
            "{want} not drawn: {painted:?}"
        );
    }
    // The missing lens is the amber NOT IN HEADER of any header field.
    assert!(painted.iter().any(|t| t == labels::LENS), "{painted:?}");
}

#[test]
fn photo_metadata_shows_in_the_metadata_tab() {
    let painted = painted_in(Tab::Metadata);
    for want in [
        labels::PHOTO,
        labels::MAKE,
        "Canon",
        labels::SHUTTER,
        "1/250 s",
    ] {
        assert!(
            painted.iter().any(|t| t.contains(want)),
            "{want} not drawn: {painted:?}"
        );
    }
}

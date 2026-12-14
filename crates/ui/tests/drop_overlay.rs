mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::drop_overlay;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{DroppedFile, Pos2, Rect, vec2};
use egui_kittest::Harness;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SIZE: [f32; 2] = [1440.0, 900.0];

#[derive(Debug)]
struct File(PathBuf);

impl DroppedFile for File {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not readable in tests".into())
    }
}

fn window() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))
}

fn overlay<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(
        vm,
        SIZE,
        |r: &Regions| r.top_bar.union(r.right).union(r.transport),
        drop_overlay::show,
    )
}

fn hovering(mut vm: ViewModel, pointer: Option<Pos2>) -> ViewModel {
    vm.drop = Some(DropHover { pointer });
    vm
}

fn drop_files(h: &mut Harness<Panel>, names: &[&str]) {
    for n in names {
        h.input_mut()
            .dropped_files
            .push(Arc::new(File(PathBuf::from(n))));
    }
    h.step();
}

#[test]
fn overlay_hidden_without_hover() {
    let mut h = overlay(testing::normal_file());
    h.run();
    assert!(texts(&h).is_empty());
    assert!(fills_at(&h, window()).is_empty());
    let mut h = overlay(testing::empty());
    h.run();
    assert!(texts(&h).is_empty());
}

#[test]
fn overlay_one_zone_when_empty() {
    let mut h = overlay(hovering(testing::empty(), None));
    h.run();
    assert_eq!(texts(&h), [labels::PLAY_IN_THIS_WINDOW]);
    assert_eq!(drop_overlay::zones(window(), false).len(), 1);
}

#[test]
fn overlay_two_zones_with_session() {
    let mut h = overlay(hovering(testing::normal_file(), None));
    h.run();
    let all = texts(&h);
    for t in [
        labels::PLAY_IN_THIS_WINDOW,
        labels::ZONE_CLOSES_FILE,
        labels::OPEN_NEW_WINDOW,
        labels::ZONE_KEEPS_FILE,
    ] {
        assert!(all.contains(&t.to_string()), "{t}: {all:?}");
    }
    let z = drop_overlay::zones(window(), true);
    assert_eq!(z.len(), 2);
    assert_eq!(z[0].size(), z[1].size());
    assert_eq!(z[0].top(), z[1].top());
    assert_eq!(z[1].left() - z[0].right(), theme::S3);
    assert_eq!(z[0].left(), theme::S5);
    // Each title sits inside its own zone.
    let rects = text_rects(&h);
    let find = |t: &str| rects.iter().find(|(s, _)| s == t).unwrap().1;
    assert!(z[0].contains_rect(find(labels::PLAY_IN_THIS_WINDOW)));
    assert!(z[1].contains_rect(find(labels::OPEN_NEW_WINDOW)));
}

#[test]
fn overlay_hover_selects_zone() {
    let z = drop_overlay::zones(window(), true);
    for (zone, hot, cold) in [
        (0, labels::PLAY_IN_THIS_WINDOW, labels::OPEN_NEW_WINDOW),
        (1, labels::OPEN_NEW_WINDOW, labels::PLAY_IN_THIS_WINDOW),
    ] {
        let mut h = overlay(hovering(testing::normal_file(), Some(z[zone].center())));
        h.run();
        assert_eq!(text_color(&h, hot), Some(theme::SELECT_CYAN), "zone {zone}");
        assert_eq!(
            text_color(&h, cold),
            Some(theme::TEXT_PRIMARY),
            "zone {zone}"
        );
        // The selected zone has a 3 px cyan border.
        let border = shapes(&h).into_iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.rect == z[zone] && r.stroke.color == theme::SELECT_CYAN && r.stroke.width == 3.0));
        assert!(border, "no cyan border on zone {zone}");
    }
    // No pointer, no selection.
    let mut h = overlay(hovering(testing::normal_file(), None));
    h.run();
    assert_eq!(
        text_color(&h, labels::PLAY_IN_THIS_WINDOW),
        Some(theme::TEXT_PRIMARY)
    );
    assert_eq!(
        text_color(&h, labels::OPEN_NEW_WINDOW),
        Some(theme::TEXT_PRIMARY)
    );
}

#[test]
fn drop_left_returns_open_here() {
    let z = drop_overlay::zones(window(), true);
    let mut h = overlay(hovering(testing::normal_file(), Some(z[0].center())));
    h.run();
    drop_files(&mut h, &["/synthetic/a.mov"]);
    assert_eq!(
        h.state().actions,
        [Action::OpenFile("/synthetic/a.mov".into())]
    );
}

#[test]
fn drop_right_returns_new_window() {
    let z = drop_overlay::zones(window(), true);
    let mut h = overlay(hovering(testing::normal_file(), Some(z[1].center())));
    h.run();
    drop_files(&mut h, &["/synthetic/a.mov"]);
    assert_eq!(
        h.state().actions,
        [Action::OpenInNewWindow("/synthetic/a.mov".into())]
    );
}

#[test]
fn drop_uses_the_last_pointer_when_the_hover_has_ended() {
    let z = drop_overlay::zones(window(), true);
    let mut h = overlay(hovering(testing::normal_file(), Some(z[1].center())));
    h.run();
    h.state_mut().vm.drop = None;
    drop_files(&mut h, &["/synthetic/a.mov"]);
    assert_eq!(
        h.state().actions,
        [Action::OpenInNewWindow("/synthetic/a.mov".into())]
    );
    assert_eq!(h.state().view.drop_pointer, None);
}

#[test]
fn drop_with_unknown_pointer_keeps_the_current_file() {
    let mut h = overlay(testing::normal_file());
    drop_files(&mut h, &["/synthetic/a.mov"]);
    assert_eq!(
        h.state().actions,
        [Action::OpenInNewWindow("/synthetic/a.mov".into())]
    );
}

#[test]
fn drop_on_the_empty_window_plays_here() {
    let mut h = overlay(hovering(testing::empty(), Some(Pos2::new(10.0, 10.0))));
    h.run();
    drop_files(&mut h, &["/synthetic/a.mov"]);
    assert_eq!(
        h.state().actions,
        [Action::OpenFile("/synthetic/a.mov".into())]
    );
}

#[test]
fn drop_many_files() {
    let z = drop_overlay::zones(window(), true);
    let mut h = overlay(hovering(testing::normal_file(), Some(z[0].center())));
    h.run();
    drop_files(
        &mut h,
        &["/synthetic/a.mov", "/synthetic/b.mov", "/synthetic/c.mov"],
    );
    assert_eq!(
        h.state().actions,
        [
            Action::OpenFile("/synthetic/a.mov".into()),
            Action::Fault(FaultKind::OneFileOnly)
        ]
    );
    // One file adds no fault, and no drop adds nothing.
    let mut h = overlay(hovering(testing::normal_file(), Some(z[0].center())));
    h.run();
    assert!(h.state().actions.is_empty());
}

#[test]
fn overlay_is_opaque() {
    let mut h = overlay(hovering(testing::normal_file(), None));
    h.run();
    assert_eq!(fills_at(&h, window()), [theme::WINDOW]);
    assert_eq!(theme::WINDOW.a(), 255);
    // Nothing but flat fills and strokes: no meshes (blur or images) and no extra layers of alpha.
    let meshes = shapes(&h)
        .into_iter()
        .filter(|s| matches!(s, egui::Shape::Mesh(_)))
        .count();
    assert_eq!(meshes, 0);
    assert!(fill_colors_in(&h, window()).iter().all(|c| c.a() == 255));
}

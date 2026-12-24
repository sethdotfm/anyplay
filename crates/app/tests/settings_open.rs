//! The whole app with SETTINGS open: what the panels under it are told.

use anyplay_app::app::AnyPlay;
use anyplay_app::cli::Cli;
use anyplay_ui::labels;
use eframe::{App, egui};
use egui::{Event, Key, Modifiers, Pos2, vec2};

/// Stands for the paint callback of the video in the texts of a frame.
const VIDEO: &str = "the video";

struct Window {
    ctx: egui::Context,
    app: AnyPlay,
    fullscreen: bool,
    time: f64,
}

impl Window {
    /// The file never plays here, so the session stays as it opens: a file with no error yet.
    fn new() -> Self {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let cli = Cli {
            open: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml").into()),
            exit_after_ms: Some(3_600_000),
            ..Default::default()
        };
        let mut w = Self {
            app: AnyPlay::new(&cc, cli, Default::default()),
            ctx,
            fullscreen: false,
            time: 0.0,
        };
        w.settle();
        w
    }

    /// One frame. Returns the texts it draws.
    fn frame(&mut self, events: Vec<Event>) -> Vec<String> {
        self.time += 0.1;
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let info = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
        info.fullscreen = Some(self.fullscreen);
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = self.ctx.run_ui(raw, |ui| {
            self.app.logic(ui.ctx(), &mut frame);
            self.app.ui(ui, &mut frame);
        });
        let mut texts = Vec::new();
        for c in std::mem::take(&mut out.shapes) {
            walk(&c.shape, &mut texts);
        }
        out.drop_without_applying_deltas();
        texts
    }

    /// Long enough for the motion of a panel.
    fn settle(&mut self) -> Vec<String> {
        for _ in 0..9 {
            self.frame(Vec::new());
        }
        self.frame(Vec::new())
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) -> Vec<String> {
        for pressed in [true, false] {
            self.frame(vec![
                Event::ModifiersChanged(if pressed { modifiers } else { Modifiers::NONE }),
                Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                },
            ]);
        }
        self.settle()
    }
}

fn walk(s: &egui::Shape, out: &mut Vec<String>) {
    match s {
        egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
        egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
        egui::Shape::Callback(_) => out.push(VIDEO.to_owned()),
        _ => {}
    }
}

/// The video is a callback in a layer of its own, and the safe frames go over it.
#[test]
#[ignore = "long"]
fn the_safe_frames_are_over_the_video() {
    let mut w = Window::new();
    let texts = w.key(Key::G, Modifiers::NONE);
    let at = |word: &str| texts.iter().position(|t| t == word).expect(word);
    assert!(at(VIDEO) < at(labels::ACTION_SAFE));
}

fn has(texts: &[String], word: &str) -> bool {
    texts.iter().any(|t| t == word)
}

#[test]
#[ignore = "long"]
fn the_picture_keys_wait_while_settings_is_open() {
    let mut w = Window::new();
    assert!(has(
        &w.key(Key::Comma, Modifiers::COMMAND),
        labels::HARDWARE_DECODE
    ));
    assert!(
        !has(&w.key(Key::G, Modifiers::NONE), labels::ACTION_SAFE),
        "G shows the safe frames under SETTINGS"
    );
    assert!(!has(
        &w.key(Key::Escape, Modifiers::NONE),
        labels::HARDWARE_DECODE
    ));
    assert!(
        has(&w.key(Key::G, Modifiers::NONE), labels::ACTION_SAFE),
        "with SETTINGS closed the key works"
    );
}

#[test]
#[ignore = "long"]
fn the_panel_keys_do_nothing_in_fullscreen() {
    let mut w = Window::new();
    w.fullscreen = true;
    w.settle();
    w.key(Key::Comma, Modifiers::COMMAND);
    w.key(Key::Slash, Modifiers::COMMAND);
    w.fullscreen = false;
    let texts = w.settle();
    assert!(!has(&texts, labels::HARDWARE_DECODE), "SETTINGS came up");
    assert!(!has(&texts, labels::SHORTCUTS), "SHORTCUTS came up");
}

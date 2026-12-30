//! A hidden window: eframe calls `App::logic` and not `App::ui` (minimized, or covered on macOS).

use anyplay_app::app::AnyPlay;
use anyplay_app::cli::Cli;
use eframe::{App, egui};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Exit = Arc<Mutex<Option<i32>>>;

/// The end that a run gets when it only has to stay out of the settings file and the registry.
const FAR_END: Duration = Duration::from_secs(3600);

fn app(ctx: &egui::Context, cli: Cli) -> (AnyPlay, Exit) {
    let exit = Exit::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    (AnyPlay::new(&cc, cli, exit.clone()), exit)
}

fn input(minimized: bool) -> egui::RawInput {
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    let window = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
    window.minimized = Some(minimized);
    window.occluded = Some(false);
    raw
}

/// What eframe does for a hidden window: logic only, and a full pass when the app asked for one.
/// Returns whether it asked.
fn hidden_step(ctx: &egui::Context, app: &mut AnyPlay) -> bool {
    let mut frame = eframe::Frame::_new_kittest();
    let raw = input(true);
    let out = ctx.run_logic(&raw, |ctx| app.logic(ctx, &mut frame));
    let paints = out
        .viewport_commands
        .values()
        .flatten()
        .any(|c| *c == egui::ViewportCommand::RequestPaintWhileHidden);
    if paints {
        ctx.run_ui(raw, |ui| {
            app.logic(ui.ctx(), &mut frame);
            app.ui(ui, &mut frame);
        })
        .drop_without_applying_deltas();
    }
    paints
}

#[test]
fn work_goes_on_while_the_window_is_hidden() {
    let ctx = egui::Context::default();
    let (mut app, exit) = app(
        &ctx,
        Cli {
            open: Some("/no/such/file.mov".into()),
            exit_after_first_frame: true,
            ..Default::default()
        },
    );
    let start = Instant::now();
    while exit.lock().unwrap().is_none() && start.elapsed() < Duration::from_secs(3) {
        hidden_step(&ctx, &mut app);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        *exit.lock().unwrap(),
        Some(1),
        "the file does not exist, and the hidden window never found out"
    );
}

/// The delays that hidden calls ask for, once the start has settled.
fn hidden_delays(open: Option<&str>) -> Vec<Duration> {
    let ctx = egui::Context::default();
    let cli = Cli {
        open: open.map(Into::into),
        exit_after_ms: Some(FAR_END.as_millis() as u64),
        ..Default::default()
    };
    let (mut app, _exit) = app(&ctx, cli);
    let delays: Arc<Mutex<Vec<Duration>>> = Arc::default();
    let theirs = delays.clone();
    ctx.set_request_repaint_callback(move |info| theirs.lock().unwrap().push(info.delay));
    for _ in 0..40 {
        hidden_step(&ctx, &mut app);
        std::thread::sleep(Duration::from_millis(5));
    }
    delays.lock().unwrap().clear();
    for _ in 0..10 {
        hidden_step(&ctx, &mut app);
    }
    let mut seen = delays.lock().unwrap().clone();
    seen.retain(|d| *d < FAR_END / 2);
    seen
}

/// A covered macOS window gets its calls with no pause, so a request for an immediate one spins.
#[test]
fn a_hidden_window_asks_for_calls_at_a_slow_pace() {
    assert_eq!(
        hidden_delays(None),
        [],
        "with nothing open there is nothing to wait for"
    );
    let open = hidden_delays(Some("/no/such/file.mov"));
    assert!(!open.is_empty(), "nothing calls the hidden window again");
    assert!(
        open.iter().all(|d| *d >= Duration::from_millis(50)),
        "{open:?}"
    );
}

/// mpv loads the file only when its render context exists, and a paint makes that.
#[test]
#[ignore = "long"]
fn a_hidden_window_asks_for_the_paint_that_makes_the_render_context() {
    let ctx = egui::Context::default();
    let (mut app, _exit) = app(
        &ctx,
        Cli {
            open: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml").into()),
            exit_after_ms: Some(FAR_END.as_millis() as u64),
            ..Default::default()
        },
    );
    assert!(hidden_step(&ctx, &mut app), "no paint asked for");
}

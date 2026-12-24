//! The alarm rows, the timeline marks and the graph lines stay between frames. A unit keeps its
//! ids when it moves, so what it kept must give way to its new place and size.

use anyplay_ui::model::*;
use anyplay_ui::shell::Shell;
use anyplay_ui::workspace::{DockSide, Place, Target, Unit, Workspace};
use anyplay_ui::{fonts, testing, theme};
use egui::Shape;
use egui_kittest::Harness;

/// A name and a change of the workspace.
type Step<'a> = (&'a str, &'a dyn Fn(&mut Workspace));

const AUDIO: Unit = Unit::Tab(Tab::Audio);

fn harness<'a>(vm: ViewModel, workspace: Workspace) -> Harness<'a, (Shell, ViewModel)> {
    let mut shell = Shell::default();
    shell.view.tab = Tab::Audio;
    shell.view.workspace = workspace;
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, (shell, vm)| {
                shell.show(ui, vm);
            },
            (shell, vm),
        );
    h.run_steps(30);
    h
}

/// Every shape in view, in paint order.
fn drawn(h: &Harness<(Shell, ViewModel)>) -> Vec<String> {
    fn add(shape: &Shape, clip: egui::Rect, out: &mut Vec<String>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| add(s, clip, out)),
            s if !s.visual_bounding_rect().intersects(clip) => {}
            // Without the galley, which names its place in the font atlas.
            Shape::Text(t) => out.push(format!("{:?} {:?}", t.pos, t.galley.text())),
            s => out.push(format!("{s:?}")),
        }
    }
    let mut out = Vec::new();
    for s in &h.output().shapes {
        add(&s.shape, s.clip_rect, &mut out);
    }
    out
}

/// 40 clips, and two graph lines over 120 s.
fn vm() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.events = (0..40)
        .map(|i| FaultEvent {
            kind: EventKind::Clip,
            data: EventData {
                channels: vec![1 + i % 16],
                peak_db: Some(-0.04),
                frames: Some(1),
            },
            start: 3.0 * i as f64,
            end: None,
        })
        .collect();
    vm.occurrences = group_occurrences(&vm.events);
    vm.tabs.audio.channel_peaks = vec![(1, -3.0, true), (2, -3.0, true)];
    vm.tabs.audio.peak_series = (1..=2)
        .map(|n| GraphSeries {
            name: format!("CH {n}"),
            start_s: 0.0,
            step_s: 0.1,
            values: (0..1200).map(|i| -20.0 - ((i * n) % 17) as f32).collect(),
        })
        .collect();
    vm
}

#[test]
fn a_moved_or_resized_panel_draws_as_new() {
    let side = |unit, side| move |w: &mut Workspace| assert!(w.move_to(unit, Target::Side(side)));
    let wide = |side, size| move |w: &mut Workspace| w.side_mut(side).size = Some(size);
    let steps: [Step; 7] = [
        ("alarms right", &side(Unit::Alarms, DockSide::Right)),
        ("alarms left", &side(Unit::Alarms, DockSide::Left)),
        ("left wide", &wide(DockSide::Left, 330.0)),
        ("timeline top", &side(Unit::Timeline, DockSide::Top)),
        ("audio left", &side(AUDIO, DockSide::Left)),
        ("audio floats", &|w| {
            assert!(w.send_away(AUDIO, Place::Floating(None)));
        }),
        ("audio docks", &|w| assert!(w.dock(AUDIO))),
    ];
    let mut h = harness(vm(), Workspace::default());
    let mut last = drawn(&h);
    for (name, step) in steps {
        step(&mut h.state_mut().0.view.workspace);
        h.run_steps(30);
        let kept = drawn(&h);
        let new = drawn(&harness(vm(), h.state().0.view.workspace.clone()));
        assert_ne!(kept, last, "{name} changed nothing");
        assert!(
            kept == new,
            "{name}: {} and {} shapes",
            kept.len(),
            new.len()
        );
        last = kept;
    }
}

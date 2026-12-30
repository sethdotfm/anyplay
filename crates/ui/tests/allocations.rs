//! Heap allocations of the UI for one frame of steady playback. It covers `Shell::show`: every
//! panel, the text layout and the shapes, in a headless `egui_kittest` harness. It does not cover
//! `view_model_for` in the app, the tessellation, the GL painter or libmpv. `ANYPLAY_TRACE=1` prints
//! the count for a whole frame of the real app.

#[allow(unsafe_code)]
#[path = "../../app/src/alloc_count.rs"]
mod alloc_count;

use anyplay_ui::model::*;
use anyplay_ui::shell::Shell;
use anyplay_ui::{fonts, testing, theme};
use egui_kittest::Harness;
use std::time::{Duration, Instant};

#[global_allocator]
static ALLOCATOR: alloc_count::Counting = alloc_count::Counting;

struct App {
    shell: Shell,
    vm: ViewModel,
    /// Of the last frame.
    allocations: u64,
    time: Duration,
}

fn harness<'a>(vm: ViewModel, tab: Tab) -> Harness<'a, App> {
    let mut shell = Shell::default();
    shell.view.tab = tab;
    Harness::builder()
        .with_size([1440.0, 900.0])
        .with_step_dt(1.0 / 25.0)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app| {
                let (before, start) = (alloc_count::count(), Instant::now());
                let out = app.shell.show(ui, &app.vm);
                app.time = start.elapsed();
                app.allocations = alloc_count::count() - before;
                drop(out);
            },
            App {
                shell,
                vm,
                allocations: 0,
                time: Duration::ZERO,
            },
        )
}

/// Plays 40 frames at 25 fps with moving meters. Gives the median allocations and time per frame
/// after the first ten, which fill the caches.
fn play(vm: ViewModel, tab: Tab) -> (u64, Duration) {
    let mut h = harness(vm, tab);
    let mut frames = Vec::new();
    for i in 0..40_u32 {
        let vm = &mut h.state_mut().vm;
        let t = &mut vm.transport;
        t.playing = true;
        t.position = 12.0 + f64::from(i) / 25.0;
        t.frame_number = Some(300 + u64::from(i));
        t.timecode = format!("01:00:{:02}:{:02}", 12 + i / 25, i % 25);
        for c in &mut vm.audio.channels {
            c.rms_dbfs = -18.0 - (i % 7) as f32;
        }
        h.step();
        if i >= 10 {
            frames.push((h.state().allocations, h.state().time));
        }
    }
    let mut counts: Vec<u64> = frames.iter().map(|f| f.0).collect();
    let mut times: Vec<Duration> = frames.iter().map(|f| f.1).collect();
    counts.sort_unstable();
    times.sort_unstable();
    (counts[counts.len() / 2], times[times.len() / 2])
}

/// `count` one frame clips on 16 channels, over the first two minutes.
fn with_events(count: usize) -> ViewModel {
    let mut vm = testing::faulty_file();
    vm.faults.clear();
    vm.marks.clear();
    vm.events = (0..count)
        .map(|i| {
            let start = 120.0 * i as f64 / count as f64;
            FaultEvent {
                kind: EventKind::Clip,
                data: EventData {
                    channels: vec![1 + i % 16],
                    peak_db: Some(-0.04),
                    frames: Some(1),
                },
                start,
                end: Some(start),
            }
        })
        .collect();
    vm.occurrences = group_occurrences(&vm.events);
    vm
}

/// 400 s with the full 4000 points for each of 16 channels, smoothed.
fn with_graphs() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.duration = 400.0;
    vm.settings.smoothing = Smoothing::High;
    vm.tabs.audio.channel_peaks = (1..=16).map(|c| (c, -3.0, true)).collect();
    vm.tabs.audio.peak_series = (1..=16)
        .map(|n| GraphSeries {
            name: format!("CH {n}"),
            start_s: 0.0,
            step_s: 0.1,
            values: (0..4000).map(|i| -20.0 - ((i * n) % 17) as f32).collect(),
        })
        .collect();
    vm
}

/// The caps are the recorded counts and a tenth more. A change that needs more says why.
#[test]
fn steady_playback_allocations_per_frame() {
    let measure = |name: &str, vm: ViewModel, tab: Tab, cap: u64| {
        let (count, time) = play(vm, tab);
        println!("{name}: {count} allocations per frame, {time:?}");
        assert!(count > 0, "{name}: the counter does not count");
        assert!(
            count <= cap,
            "{name}: {count} allocations, the cap is {cap}"
        );
        count
    };
    measure("normal file", testing::normal_file(), Tab::File, 1040);
    let few = measure("50 events", with_events(50), Tab::File, 1400);
    let many = measure("5000 events", with_events(5000), Tab::File, 1400);
    measure("16 graph lines", with_graphs(), Tab::Audio, 1400);
    // More events on the same channels are more marks, and a mark allocates nothing.
    assert!(many <= few + 50, "{few} with 50 events, {many} with 5000");
}

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::shell::{Output, Regions, Shell};
use anyplay_ui::{fonts, labels, testing, theme};
use egui::{Rect, ViewportId};
use egui_kittest::{Harness, kittest::Queryable};

pub struct App {
    pub shell: Shell,
    pub vm: ViewModel,
    pub last: Option<Output>,
    pub actions: Vec<Action>,
}

pub fn harness<'a>(vm: ViewModel, size: [f32; 2]) -> Harness<'a, App> {
    Harness::builder()
        .with_size(size)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app| {
                let out = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
                app.last = Some(out);
            },
            App {
                shell: Shell::default(),
                vm,
                last: None,
                actions: Vec::new(),
            },
        )
}

fn regions(h: &Harness<App>) -> Regions {
    h.state().last.as_ref().unwrap().regions
}

const SIZES: [[f32; 2]; 2] = [[1440.0, 900.0], [1280.0, 720.0]];

#[test]
fn shell_regions_present() {
    for size in SIZES {
        let h = harness(testing::normal_file(), size);
        let r = regions(&h);
        let [w, ht] = size;
        assert_eq!(
            r.top_bar,
            Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, 56.0)),
            "{size:?}"
        );
        assert_eq!(r.right.width(), 480.0, "{size:?}");
        assert_eq!(r.right.top(), 56.0);
        assert_eq!(r.right.bottom(), ht);
        assert_eq!(r.right.right(), w);
        assert_eq!(r.transport.height(), 88.0);
        assert_eq!(r.timeline.height(), 56.0);
        assert_eq!(r.transport.bottom(), ht);
        assert_eq!(r.timeline.bottom(), r.transport.top());
        assert_eq!(r.picture.bottom(), r.timeline.top());
        assert_eq!(r.picture.top(), 56.0);
        for left in [r.timeline, r.transport] {
            assert_eq!(left.left(), 0.0);
            assert_eq!(left.right(), w - 480.0);
        }
        assert_eq!(r.picture.left(), theme::ALARM_SIDEBAR_WIDTH);
        assert_eq!(r.picture.right(), w - 480.0);
        // The picture keeps room for a 16:9 picture at the smallest window.
        assert!(
            r.picture.height() >= 500.0,
            "{size:?}: picture {:?}",
            r.picture
        );
    }
}

#[test]
fn regions_have_alarm_sidebar_left_of_picture() {
    for size in SIZES {
        let h = harness(testing::faulty_file(), size);
        let r = regions(&h);
        assert_eq!(r.alarms.left(), 0.0, "{size:?}");
        assert_eq!(r.alarms.width(), theme::ALARM_SIDEBAR_WIDTH, "{size:?}");
        assert_eq!(r.alarms.top(), r.top_bar.bottom(), "{size:?}");
        assert_eq!(r.alarms.bottom(), r.timeline.top(), "{size:?}");
        // The picture is narrower; the timeline and transport keep the full left width.
        assert_eq!(r.picture.left(), r.alarms.right(), "{size:?}");
        assert_eq!(r.picture.top(), r.alarms.top());
        assert_eq!(r.picture.bottom(), r.alarms.bottom());
        assert_eq!(r.timeline.left(), r.alarms.left());
        assert_eq!(r.transport.left(), r.alarms.left());
        assert_eq!(r.timeline.right(), r.picture.right());
        assert!(!r.alarms.intersects(r.picture.shrink(0.5)));
        assert!(!r.alarms.intersects(r.right));

        // The sidebar keeps its width with no alarm, so the picture does not move.
        assert_eq!(regions(&harness(testing::normal_file(), size)), r);
        assert_eq!(regions(&harness(testing::empty(), size)), r);

        // The shell draws the alarms in the sidebar, not in the top bar.
        for label in ["CH 2 CLIP", "CH 7 NO SIGNAL"] {
            let row = h.get_by_label(label).rect();
            assert!(r.alarms.contains_rect(row), "{size:?}: {label} at {row:?}");
        }
        let h = harness(testing::normal_file(), size);
        assert!(
            r.alarms
                .contains_rect(h.get_by_label(labels::NO_ALARM).rect())
        );
    }
}

#[test]
fn shell_empty_state() {
    for size in SIZES {
        let h = harness(testing::empty(), size);
        let normal = harness(testing::normal_file(), size);
        assert_eq!(
            regions(&h),
            regions(&normal),
            "regions move in the Empty state"
        );
        let picture = regions(&h).picture;
        for label in [labels::OPEN_FILE, labels::OPEN_CAMERA] {
            let r = h.get_by_label(label).rect();
            assert!(picture.contains_rect(r), "{label} outside the picture area");
            assert_eq!(r.height(), theme::BUTTON_TRANSPORT_HEIGHT);
        }
        // Centered as a pair.
        let a = h.get_by_label(labels::OPEN_FILE).rect();
        let b = h.get_by_label(labels::OPEN_CAMERA).rect();
        let pair_center = (a.left() + b.right()) / 2.0;
        assert!((pair_center - picture.center().x).abs() < 1.0);
        assert!(h.query_by_label(labels::HELP_EMPTY).is_some());
    }
}

#[test]
fn shell_empty_actions() {
    let mut h = harness(testing::empty(), SIZES[0]);
    h.get_by_label(labels::OPEN_FILE).click();
    h.run();
    assert_eq!(h.state().actions, [Action::OpenFileDialog]);
    h.get_by_label(labels::OPEN_CAMERA).click();
    h.run();
    assert_eq!(
        h.state().actions,
        [Action::OpenFileDialog, Action::OpenCamera]
    );
}

#[test]
fn shell_file_state_has_no_empty_buttons() {
    let h = harness(testing::normal_file(), SIZES[0]);
    assert!(h.query_by_label(labels::OPEN_FILE).is_none());
    assert!(h.query_by_label(labels::HELP_EMPTY).is_none());
}

#[test]
fn shell_no_repaint_when_idle() {
    let mut h = harness(testing::faulty_file(), SIZES[0]);
    h.run();
    for _ in 0..2 {
        h.step();
        let delay = h.output().viewport_output[&ViewportId::ROOT].repaint_delay;
        assert!(!delay.is_zero(), "idle frame asks for a repaint");
    }
}

#[test]
fn shell_picture_rect_reported() {
    let h = harness(testing::normal_file(), SIZES[0]);
    let out = h.state().last.as_ref().unwrap();
    assert_eq!(out.picture_rect, out.regions.picture);
    assert_eq!(
        out.picture_rect,
        Rect::from_min_max(egui::pos2(168.0, 56.0), egui::pos2(960.0, 756.0))
    );
    // 16:9 in a 792 x 700 area: full width, letterboxed in height.
    assert_eq!(out.video_rect.width(), 792.0);
    assert!((out.video_rect.height() - 445.5).abs() < 0.01);
    assert_eq!(out.video_rect.center(), out.picture_rect.center());
    assert!(out.picture_rect.contains_rect(out.video_rect));

    let h = harness(testing::normal_file(), SIZES[1]);
    let out = h.state().last.as_ref().unwrap();
    // 632 x 520: the width decides.
    assert_eq!(out.video_rect.width(), 632.0);
    assert!((out.video_rect.height() - 355.5).abs() < 0.01);
}

#[test]
fn shell_renders_sample_models_without_panic() {
    let mut models = vec![
        testing::empty(),
        testing::normal_file(),
        testing::faulty_file(),
        testing::live(),
        testing::no_audio_file(),
    ];
    let mut wide = testing::faulty_file();
    wide.audio = testing::mono_audio(32);
    models.push(wide);
    for size in SIZES {
        for vm in &models {
            let mut h = harness(vm.clone(), size);
            h.run();
            let r = regions(&h);
            assert_eq!(r.top_bar.width(), size[0]);
        }
    }
}

#[test]
fn shell_error_in_picture_area() {
    let mut vm = testing::normal_file();
    vm.picture.error = Some((
        Fault::new(FaultKind::CannotPlayThisFile),
        "Codec is not supported.".into(),
    ));
    let mut h = harness(vm, SIZES[0]);
    h.run();
}

/// Compile-time list. Adding a field to a model struct breaks this test until the new field is
/// matched to a SPEC item here.
#[test]
fn view_model_covers_spec() {
    let ViewModel {
        session,       // 3, 5.3: Empty, File, Live
        top_bar,       // 7.3: name, path on hover, summary
        faults,        // 7.4, 9: the alarm sidebar
        picture,       // 7.9 badges, 7.14 picture error, aspect
        transport,     // 4.3, 4.4, 7.7: buttons, timecode, speed
        marks,         // 7.7: fault marks on the timeline
        video_in,      // 7.11
        mode,          // 7.11
        audio_in,      // 7.11
        live_wait,     // 5.4: waiting for the system prompt
        audio,         // 6, 7.5: channels, tracks, true-peak limit
        loudness,      // 7.6
        tabs,          // 7.8
        job,           // 7.8, 8: MEASURE FILE progress
        drop,          // 7.10
        settings,      // 7.12
        settings_open, // 7.12
    } = testing::faulty_file();
    let _ = (
        session,
        top_bar,
        faults,
        picture,
        transport,
        marks,
        video_in,
        mode,
        audio_in,
        live_wait,
        audio,
        loudness,
        tabs,
        job,
        drop,
        settings,
        settings_open,
    );

    let Tabs {
        file,
        video,
        audio,
        color,
        metadata,
    } = Tabs::default();
    let _ = (file, video, audio, color, metadata);
    let Settings {
        play_on_open,
        hardware_decode,
        display_color_correction,
        audio_output,
    } = Settings::default();
    let _ = (
        play_on_open,
        hardware_decode,
        display_color_correction,
        audio_output,
    );
    let Transport {
        playing,
        speed,
        position,
        duration,
        timecode,
        drop_frame,
        frame_number,
        frame_approximate,
        frame_rate,
    } = Transport::default();
    let _ = (
        playing,
        speed,
        position,
        duration,
        timecode,
        drop_frame,
        frame_number,
        frame_approximate,
        frame_rate,
    );
    let Channel {
        number,
        peak_dbfs,
        rms_dbfs,
        hold_dbfs,
        highest_dbfs,
        true_peak_dbtp,
        silent,
        clipped,
        muted,
        soloed,
        monitor,
    } = Channel::new(1);
    let _ = (
        number,
        peak_dbfs,
        rms_dbfs,
        hold_dbfs,
        highest_dbfs,
        true_peak_dbtp,
        silent,
        clipped,
        muted,
        soloed,
        monitor,
    );
    let Loudness {
        source,
        momentary_lufs,
        short_term_lufs,
        integrated_lufs,
        true_peak_dbtp,
    } = Loudness::default();
    let _ = (
        source,
        momentary_lufs,
        short_term_lufs,
        integrated_lufs,
        true_peak_dbtp,
    );

    // Every state of SPEC 9 with an annunciator. No wildcard: a new state breaks the build.
    // The rows without one live elsewhere: true-peak limit in `Audio`, HDR in `Badge`, VFR in `VideoTrack`.
    let kinds = [
        FaultKind::ChNoSignal(1),
        FaultKind::ChClip(1),
        FaultKind::TruePeak,
        FaultKind::ColorAssumed,
        FaultKind::DroppedFrames,
        FaultKind::DecodeError,
        FaultKind::CannotPlayThisFile,
        FaultKind::FileNotFound,
        FaultKind::CannotReadFile,
        FaultKind::StatsNotAvailable,
        FaultKind::MeasurementFailed,
        FaultKind::CameraDisconnected,
        FaultKind::NoCameraPermission,
        FaultKind::NoAudioInputPermission,
        FaultKind::NoAudioOutput,
        FaultKind::MoreThan32Channels,
        FaultKind::OneFileOnly,
    ];
    assert_eq!(kinds.len(), 17, "SPEC 9 lists 17 rows with an annunciator");
    for kind in kinds {
        match kind {
            FaultKind::ChNoSignal(_)
            | FaultKind::ChClip(_)
            | FaultKind::TruePeak
            | FaultKind::ColorAssumed
            | FaultKind::DroppedFrames
            | FaultKind::DecodeError
            | FaultKind::CannotPlayThisFile
            | FaultKind::FileNotFound
            | FaultKind::CannotReadFile
            | FaultKind::StatsNotAvailable
            | FaultKind::MeasurementFailed
            | FaultKind::CameraDisconnected
            | FaultKind::NoCameraPermission
            | FaultKind::NoAudioInputPermission
            | FaultKind::NoAudioOutput
            | FaultKind::MoreThan32Channels
            | FaultKind::OneFileOnly => {}
        }
        let fault = Fault::new(kind);
        assert!(!fault.label().is_empty());
        let _ = fault.level();
    }
}

#[test]
fn fault_levels_and_evidence_follow_spec_9_and_7_4() {
    use FaultKind::*;
    let warnings = [
        ChClip(1),
        TruePeak,
        DecodeError,
        CannotPlayThisFile,
        FileNotFound,
        CannotReadFile,
        MeasurementFailed,
        CameraDisconnected,
        NoCameraPermission,
        NoAudioInputPermission,
    ];
    let cautions = [
        ChNoSignal(1),
        ColorAssumed,
        DroppedFrames,
        StatsNotAvailable,
        NoAudioOutput,
        MoreThan32Channels,
        OneFileOnly,
    ];
    for k in warnings {
        assert_eq!(Fault::new(k).level(), Level::Warning);
    }
    for k in cautions {
        assert_eq!(Fault::new(k).level(), Level::Caution);
    }
    assert_eq!(Fault::at(ChClip(2), 3.0).evidence(), Evidence::Time(3.0));
    assert_eq!(
        Fault::new(ColorAssumed).evidence(),
        Evidence::Tab(Tab::Color)
    );
    assert_eq!(Fault::new(ChNoSignal(7)).evidence(), Evidence::Nothing);
    assert_eq!(
        Fault::new(DroppedFrames).evidence(),
        Evidence::Tab(Tab::Video)
    );
    assert_eq!(Fault::new(ChClip(1)).label(), "CH 1 CLIP");
}

#[test]
fn disabled_region_disables_its_buttons() {
    use anyplay_ui::widgets::button::Button;
    let mut h = Harness::builder()
        .with_size([300.0, 200.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, presses: &mut u32| {
                let rect = ui.ctx().content_rect();
                let mut child = anyplay_ui::shell::child_ui(ui, rect, false);
                *presses += u32::from(Button::new(labels::PLAY).show(&mut child).pressed);
            },
            0u32,
        );
    h.get_by_label(labels::PLAY).click();
    h.run();
    assert_eq!(*h.state(), 0);
}

/// A file without audio is a normal file, so no state of SPEC 9 names it. No wildcard: the match
/// stops compiling if the variant comes back.
#[test]
fn no_audio_is_not_a_fault_kind() {
    fn is_audio_alarm(kind: &FaultKind) -> bool {
        match kind {
            FaultKind::ChNoSignal(_)
            | FaultKind::ChClip(_)
            | FaultKind::TruePeak
            | FaultKind::NoAudioOutput
            | FaultKind::MoreThan32Channels => true,
            FaultKind::ColorAssumed
            | FaultKind::DroppedFrames
            | FaultKind::DecodeError
            | FaultKind::CannotPlayThisFile
            | FaultKind::FileNotFound
            | FaultKind::CannotReadFile
            | FaultKind::StatsNotAvailable
            | FaultKind::MeasurementFailed
            | FaultKind::CameraDisconnected
            | FaultKind::NoCameraPermission
            | FaultKind::NoAudioInputPermission
            | FaultKind::OneFileOnly => false,
        }
    }
    assert!(!is_audio_alarm(&FaultKind::OneFileOnly));
    let vm = testing::no_audio_file();
    assert!(vm.faults.is_empty(), "no audio raises no alarm");
    assert!(!format!("{:?}", vm.faults).contains("NoAudio"));
}

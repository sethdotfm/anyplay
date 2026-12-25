mod common;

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
    harness_stepped(vm, size, 0.25)
}

/// `step_dt` in seconds, for tests that depend on time between presses.
pub fn harness_stepped<'a>(vm: ViewModel, size: [f32; 2], step_dt: f32) -> Harness<'a, App> {
    Harness::builder()
        .with_size(size)
        .with_step_dt(step_dt)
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
            Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, 48.0)),
            "{size:?}"
        );
        let right = if w >= 1440.0 { 560.0 } else { 480.0 };
        assert_eq!(r.right.width(), right, "{size:?}");
        assert_eq!(r.right.top(), 96.0);
        assert_eq!(r.right.bottom(), ht);
        assert_eq!(r.right.right(), w);
        assert_eq!(r.transport.height(), 80.0);
        assert_eq!(r.timeline.height(), theme::TIMELINE_BAND_HEIGHT);
        assert_eq!(r.timeline.height(), 60.0);
        assert_eq!(r.transport.bottom(), ht);
        assert_eq!(r.timeline.bottom(), r.transport.top());
        assert_eq!(r.picture.bottom(), r.timeline.top());
        assert_eq!(r.picture.top(), 96.0);
        for left in [r.timeline, r.transport] {
            assert_eq!(left.left(), 0.0);
            assert_eq!(left.right(), w - right);
        }
        assert_eq!(r.picture.left(), theme::ALARM_SIDEBAR_WIDTH);
        assert_eq!(r.picture.right(), w - right);
        // The picture keeps room for a 16:9 picture at the smallest window.
        assert!(
            r.picture.height() >= r.picture.width() * 9.0 / 16.0,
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
        assert_eq!(r.fact_strip.top(), r.top_bar.bottom(), "{size:?}");
        assert_eq!(r.fact_strip.width(), size[0], "{size:?}");
        assert_eq!(r.alarms.top(), r.fact_strip.bottom(), "{size:?}");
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
            let row = h.get_by_label_contains(label).rect();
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
        for label in [labels::OPEN_FILE, labels::OPEN_CAMERA, labels::OPEN_STREAM] {
            let r = h.get_by_label(label).rect();
            assert!(picture.contains_rect(r), "{label} outside the picture area");
            assert_eq!(r.height(), theme::AP_TRANSPORT_H);
        }
        // Centered as a row.
        let a = h.get_by_label(labels::OPEN_FILE).rect();
        let b = h.get_by_label(labels::OPEN_STREAM).rect();
        let row_center = (a.left() + b.right()) / 2.0;
        assert!((row_center - picture.center().x).abs() < 1.0);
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
fn shell_empty_open_stream_shows_the_panel() {
    let mut h = harness(testing::empty(), SIZES[1]);
    h.get_by_label(labels::OPEN_STREAM).click();
    h.run();
    h.run();
    assert!(h.state().shell.view.stream_form.open);
    assert!(h.state().actions.is_empty());
    let url = h.get_by_role(egui::accesskit::Role::TextInput);
    assert!(url.is_focused(), "the URL field has the keyboard");
}

#[test]
fn shell_empty_buttons_fit_the_narrowest_picture() {
    let mut h = harness(testing::empty(), SIZES[1]);
    h.state_mut().shell.view.right_width = Some(f32::MAX);
    h.run();
    let picture = regions(&h).picture;
    let rects = [labels::OPEN_FILE, labels::OPEN_CAMERA, labels::OPEN_STREAM]
        .map(|l| h.get_by_label(l).rect());
    for r in rects {
        assert!(picture.contains_rect(r), "{rects:?} outside {picture:?}");
    }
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
        Rect::from_min_max(egui::pos2(168.0, 96.0), egui::pos2(880.0, 760.0))
    );
    // 16:9 in a 712 x 664 area: full width, letterboxed in height.
    assert_eq!(out.video_rect.width(), 712.0);
    assert!((out.video_rect.height() - 400.5).abs() < 0.01);
    assert_eq!(out.video_rect.center(), out.picture_rect.center());
    assert!(out.picture_rect.contains_rect(out.video_rect));

    let h = harness(testing::normal_file(), SIZES[1]);
    let out = h.state().last.as_ref().unwrap();
    // 632 x 484: the width decides.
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
    let picture = regions(&h).picture;
    for want in [labels::CANNOT_PLAY_THIS_FILE, "Codec is not supported."] {
        let (_, r) = common::text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == want)
            .unwrap_or_else(|| panic!("{want} is not painted"));
        assert!(picture.contains_rect(r), "{want} at {r:?} in {picture:?}");
    }
}

/// Compile-time list. Adding a field to a model struct breaks this test until the new field is
/// matched to a SPEC item here.
#[test]
fn view_model_covers_spec() {
    let ViewModel {
        open_count: _,   // 7.1: an open sets the zoom back to fit
        session,         // 3, 5.3: Empty, File, Live
        slow_decode,     // 2, 9: the DECODE IS SLOW line of PLAYER DROPPED FRAMES
        no_decode: _,    // 5.7: an NDI source gives no HARDWARE DECODE advice
        fullscreen,      // 7.1: the picture, the transport band and the meter overlay
        top_bar,         // 7.3: name, path on hover, summary
        faults,          // 7.4, 9: the alarm sidebar
        events,          // 9: faults with a start and an optional end
        occurrences,     // 9: events grouped by kind and channel set
        fact_strip,      // 7.9: the eight header facts
        picture,         // 7.14 picture error, aspect, alpha
        transport,       // 4.3, 4.4, 7.7: buttons, timecode, speed
        range,           // 4.3, 7.7: IN and OUT points and the loop
        marks,           // 7.7: fault marks on the timeline
        sources,         // 7.11: the CAMERA panel and the live bar
        live_wait,       // 5.4: waiting for the system prompt
        audio,           // 6, 7.5: channels, tracks, true-peak limit
        loudness,        // 7.6
        tabs,            // 7.8
        job,             // 7.8, 8: ANALYZE FILE progress
        analyzed_range,  // 7.8: IN and OUT of the run that the tabs show
        analyzed_track,  // 7.8: the audio track of the run that the tabs show
        drop,            // 7.10
        settings,        // 7.12
        settings_open,   // 7.12
        shortcuts,       // 7.12: the rows of the shortcuts panel
        scopes,          // 7.16: the scope of the displayed picture
        loudness_target, // 6.2: the target in use, with its cautions
        stream,          // 5.5: a network stream and its status
        recent_streams,  // 5.5: OPEN STREAM's recent URLs
        recent_files,    // 7.3: the OPEN menu's recent files
    } = testing::faulty_file();
    let _ = (
        session,
        slow_decode,
        fullscreen,
        top_bar,
        fact_strip,
        faults,
        events,
        occurrences,
        picture,
        transport,
        range,
        marks,
        sources,
        live_wait,
        audio,
        loudness,
        tabs,
        job,
        analyzed_range,
        analyzed_track,
        drop,
        settings,
        settings_open,
        shortcuts,
        scopes,
        loudness_target,
        stream,
        recent_streams,
        recent_files,
    );

    let Tabs {
        file,
        video,
        audio,
        color,
        metadata,
        captions,
    } = Tabs::default();
    let _ = (file, video, audio, color, metadata, captions);
    let Settings {
        play_on_open,
        hardware_decode,
        audio_output,
        alpha_background, // 7.12
        ballistics,       // 6.2
        scrub,            // 7.12
        smoothing,        // 8: the analyze graphs
        lut,              // 7.7, 7.12: the LUT in use and the last fault
        theme,            // 7.12
        decklink,
        output,
        ndi,
        loudness_target, // 6.2, 7.12: NONE is the default
        custom_target,   // 6.2, 7.12: the values of CUSTOM
        portable: _,     // 7.12, 13.1: the portable folder
        captions,        // 7.12: the CAPTIONS group
        color_picker: _, // of this system, not a setting
    } = Settings::default();
    let _ = (
        play_on_open,
        hardware_decode,
        audio_output,
        alpha_background,
        ballistics,
        scrub,
        smoothing,
        lut,
        theme,
        decklink,
        output,
        ndi,
        loudness_target,
        custom_target,
        captions,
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
        first_frame,
        timecode_not_set,
        clock_time,
        still,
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
        first_frame,
        timecode_not_set,
        clock_time,
        still,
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
        route,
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
        route,
    );
    let Loudness {
        source,
        momentary_lufs,
        short_term_lufs,
        integrated_lufs,
        true_peak_dbtp,
        counted_from,
    } = Loudness::default();
    let _ = (
        source,
        momentary_lufs,
        short_term_lufs,
        integrated_lufs,
        true_peak_dbtp,
        counted_from,
    );

    // Every state of SPEC 9 with an annunciator. No wildcard: a new state breaks the build.
    // The rows without one live elsewhere: true-peak limit in `Audio`, HDR in `Badge`, VFR in `VideoTrack`.
    let kinds = [
        FaultKind::ChNoSignal(1),
        FaultKind::ChClip(1),
        FaultKind::TruePeak,
        FaultKind::ColorAssumed,
        FaultKind::ColorConflict,
        FaultKind::ColorOverride,
        FaultKind::FramesMissingInFile,
        FaultKind::DecodeError,
        FaultKind::CannotPlayThisFile,
        FaultKind::FileNotFound,
        FaultKind::CannotReadFile,
        FaultKind::CannotOpenMode(String::new()),
        FaultKind::StatsNotAvailable,
        FaultKind::AnalysisFailed,
        FaultKind::CameraDisconnected,
        FaultKind::NoSignal,
        FaultKind::NoCameraPermission,
        FaultKind::NoAudioInputPermission,
        FaultKind::NoAudioOutput,
        FaultKind::MoreThan32Channels(1),
        FaultKind::OneFileOnly,
        FaultKind::AlphaNotDecoded,
        FaultKind::SettingsNotSaved,
    ];
    assert_eq!(kinds.len(), 23, "SPEC 9 lists 23 rows with an annunciator");
    for kind in kinds {
        match kind {
            FaultKind::ChNoSignal(_)
            | FaultKind::ChClip(_)
            | FaultKind::TruePeak
            | FaultKind::ColorAssumed
            | FaultKind::ColorConflict
            | FaultKind::ColorOverride
            | FaultKind::FramesMissingInFile
            | FaultKind::DecodeError
            | FaultKind::CannotPlayThisFile
            | FaultKind::FileNotFound
            | FaultKind::CannotReadFile
            | FaultKind::CannotOpenMode(_)
            | FaultKind::StatsNotAvailable
            | FaultKind::AnalysisFailed
            | FaultKind::CameraDisconnected
            | FaultKind::NoSignal
            | FaultKind::NoCameraPermission
            | FaultKind::NoAudioInputPermission
            | FaultKind::NoAudioOutput
            | FaultKind::MoreThan32Channels(_)
            | FaultKind::OneFileOnly
            | FaultKind::AlphaNotDecoded
            | FaultKind::SettingsNotSaved => {}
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
        CannotOpenMode(String::new()),
        AnalysisFailed,
        CameraDisconnected,
        NoSignal,
        NoCameraPermission,
        NoAudioInputPermission,
    ];
    let cautions = [
        ChNoSignal(1),
        ColorAssumed,
        ColorConflict,
        ColorOverride,
        FramesMissingInFile,
        StatsNotAvailable,
        NoAudioOutput,
        MoreThan32Channels(1),
        OneFileOnly,
        AlphaNotDecoded,
        SettingsNotSaved,
    ];
    for k in warnings {
        assert_eq!(Fault::new(k).level(), Level::Warning);
    }
    for k in cautions {
        assert_eq!(Fault::new(k).level(), Level::Caution);
    }
    assert_eq!(Fault::at(ChClip(2), 3.0).evidence(), Evidence::Time(3.0));
    for k in [ColorAssumed, ColorConflict, ColorOverride] {
        assert_eq!(Fault::new(k).evidence(), Evidence::Tab(Tab::Color));
    }
    assert_eq!(Fault::new(ChNoSignal(7)).evidence(), Evidence::Nothing);
    assert_eq!(
        Fault::new(FramesMissingInFile).evidence(),
        Evidence::Tab(Tab::Video)
    );
    assert_eq!(
        Fault::new(AlphaNotDecoded).evidence(),
        Evidence::Tab(Tab::Video)
    );
    assert_eq!(Fault::new(ChClip(1)).label(), "CH 1 CLIP");
    for k in [TruePeak, DecodeError, FramesMissingInFile] {
        assert_eq!(Fault::at(k, 4.0).evidence(), Evidence::Time(4.0));
    }
    for k in [StatsNotAvailable, AnalysisFailed] {
        assert_eq!(Fault::new(k).evidence(), Evidence::Tab(Tab::File));
    }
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
            | FaultKind::MoreThan32Channels(_) => true,
            FaultKind::ColorAssumed
            | FaultKind::ColorConflict
            | FaultKind::ColorOverride
            | FaultKind::FramesMissingInFile
            | FaultKind::DecodeError
            | FaultKind::CannotPlayThisFile
            | FaultKind::FileNotFound
            | FaultKind::CannotReadFile
            | FaultKind::CannotOpenMode(_)
            | FaultKind::StatsNotAvailable
            | FaultKind::AnalysisFailed
            | FaultKind::CameraDisconnected
            | FaultKind::NoSignal
            | FaultKind::NoCameraPermission
            | FaultKind::NoAudioInputPermission
            | FaultKind::OneFileOnly
            | FaultKind::AlphaNotDecoded
            | FaultKind::SettingsNotSaved => false,
        }
    }
    assert!(!is_audio_alarm(&FaultKind::OneFileOnly));
    let vm = testing::no_audio_file();
    assert!(vm.faults.is_empty(), "no audio raises no alarm");
    assert!(!format!("{:?}", vm.faults).contains("NoAudio"));
}

/// A press on `from`, a move to `to` with the button held, and the release there.
fn drag(h: &mut Harness<App>, from: egui::Pos2, to: egui::Pos2) {
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    h.hover_at(to);
    h.run();
    h.drop_at(to);
    h.run();
}

fn handle_point(h: &Harness<App>) -> egui::Pos2 {
    // In the picture's band, away from the timeline and transport controls.
    egui::pos2(regions(h).right.left(), 300.0)
}

fn width_actions(h: &Harness<App>) -> Vec<f32> {
    h.state()
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::SetRightWidth(w) => Some(*w),
            _ => None,
        })
        .collect()
}

#[test]
fn right_column_default_width() {
    assert_eq!(theme::RIGHT_COLUMN_WIDTH, 560.0);
    assert_eq!(anyplay_ui::shell::ViewState::default().right_width, None);
    // At the minimum window the left column's minimum holds the column at 480 px.
    for (size, width) in SIZES.into_iter().zip([theme::RIGHT_COLUMN_WIDTH, 480.0]) {
        let mut h = harness(testing::normal_file(), size);
        h.run();
        let r = regions(&h);
        assert_eq!(r.right.width(), width, "{size:?}");
        assert_eq!(r.picture.right(), r.right.left(), "{size:?}");
        assert!(
            r.transport.width() >= theme::LEFT_COLUMN_MIN_WIDTH,
            "{size:?}"
        );
        assert!(
            width_actions(&h).is_empty(),
            "nothing to save before a drag"
        );
    }
    // The same in the Empty state, so open does not move the layout.
    let h = harness(testing::empty(), SIZES[0]);
    assert_eq!(regions(&h).right.width(), theme::RIGHT_COLUMN_WIDTH);
}

#[test]
fn right_column_drag_changes_width_within_limits() {
    let [w, _] = SIZES[0];
    let mut h = harness(testing::normal_file(), SIZES[0]);
    h.run();

    // 60 px to the left gives 60 px more.
    let start = handle_point(&h);
    h.hover_at(start);
    h.run();
    h.drag_at(start);
    h.run();
    h.hover_at(start - egui::vec2(60.0, 0.0));
    h.run();
    h.run();
    assert_eq!(
        regions(&h).right.width(),
        620.0,
        "the column follows the drag"
    );
    assert!(
        width_actions(&h).is_empty(),
        "the file is written at the end of the drag, not on each frame"
    );
    h.drop_at(start - egui::vec2(60.0, 0.0));
    h.run();
    h.run();
    assert_eq!(width_actions(&h), [620.0]);
    let r = regions(&h);
    assert_eq!(r.right.width(), 620.0);
    for left in [r.picture, r.timeline, r.transport] {
        assert_eq!(left.right(), w - 620.0);
    }
    assert!(
        !h.state()
            .actions
            .iter()
            .any(|a| matches!(a, Action::SeekTo(_) | Action::Scrub(_))),
        "the drag reached the regions under the handle: {:?}",
        h.state().actions
    );

    // Far to the left stops where the left column keeps its minimum: 640 px, under half of 1440.
    h.state_mut().actions.clear();
    let start = handle_point(&h);
    drag(&mut h, start, egui::pos2(50.0, 300.0));
    h.run();
    let max = w - theme::LEFT_COLUMN_MIN_WIDTH;
    assert!(max <= w / 2.0);
    assert_eq!(regions(&h).right.width(), max);
    assert_eq!(width_actions(&h), [max]);

    // Far to the right stops at the minimum.
    h.state_mut().actions.clear();
    let start = handle_point(&h);
    drag(&mut h, start, egui::pos2(w - 10.0, 300.0));
    h.run();
    assert_eq!(regions(&h).right.width(), theme::RIGHT_COLUMN_MIN_WIDTH);
    assert_eq!(theme::RIGHT_COLUMN_MIN_WIDTH, 440.0);
    assert_eq!(width_actions(&h), [440.0]);

    // A press away from the handle does not resize.
    h.state_mut().actions.clear();
    // egui gives a press to the nearest widget within a few pixels, so go well clear.
    let away = handle_point(&h) - egui::vec2(3.0 * theme::COLUMN_HANDLE_WIDTH, 0.0);
    drag(&mut h, away, away - egui::vec2(200.0, 0.0));
    h.run();
    assert_eq!(regions(&h).right.width(), 440.0);
    assert!(width_actions(&h).is_empty());
}

#[test]
fn right_column_width_limits_follow_the_window() {
    use anyplay_ui::shell::clamp_right_width;
    // The saved width can come from a wider window: a smaller window holds it in its limits.
    assert_eq!(clamp_right_width(700.0, 1280.0), 480.0);
    assert_eq!(clamp_right_width(700.0, 1920.0), 700.0);
    // Half the window is the limit when the window is wide.
    assert_eq!(clamp_right_width(1500.0, 2560.0), 1280.0);
    assert_eq!(clamp_right_width(10.0, 1920.0), 440.0);
    // The minimum wins over the left column's minimum in a window under 1200 px.
    assert_eq!(clamp_right_width(560.0, 1000.0), 440.0);
    // A damaged value is the default.
    assert_eq!(clamp_right_width(f32::NAN, 1440.0), 560.0);
    assert_eq!(clamp_right_width(f32::INFINITY, 1440.0), 560.0);
    // Below the minimum window the column never passes the window.
    assert_eq!(clamp_right_width(560.0, 300.0), 300.0);

    let window = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    assert_eq!(Regions::layout(window, 900.0).right.width(), 480.0);

    let mut h = harness(testing::normal_file(), SIZES[1]);
    h.state_mut().shell.view.right_width = Some(700.0);
    h.run();
    assert_eq!(regions(&h).right.width(), 480.0);
}

#[test]
fn right_column_double_click_resets_width() {
    let mut h = harness_stepped(testing::normal_file(), SIZES[0], 0.02);
    h.run();
    let start = handle_point(&h);
    drag(&mut h, start, start - egui::vec2(60.0, 0.0));
    h.run();
    assert_eq!(regions(&h).right.width(), 620.0);
    h.state_mut().actions.clear();

    let p = handle_point(&h);
    h.hover_at(p);
    h.run();
    // One frame for each press and release: 80 ms in all, inside egui's 0.3 s double click limit.
    for _ in 0..2 {
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.step();
    }
    h.run();
    assert_eq!(regions(&h).right.width(), theme::RIGHT_COLUMN_WIDTH);
    assert_eq!(h.state().shell.view.right_width, None);
    assert_eq!(width_actions(&h), [theme::RIGHT_COLUMN_WIDTH]);
}

#[test]
fn spare_height_is_shared_between_bars_and_tabs() {
    for size in SIZES {
        let h = harness(testing::normal_file(), size);
        let r = regions(&h);
        let meters_min = anyplay_ui::panels::meters::section_height(theme::METER_BAR_MIN_HEIGHT);
        assert!(
            r.tabs.height() >= anyplay_ui::shell::TABS_MIN_HEIGHT,
            "{size:?}: tabs {}",
            r.tabs.height()
        );
        // Spare height is shared equally between the bars and the tab content.
        assert!(
            ((r.meters.height() - meters_min)
                - (r.tabs.height() - anyplay_ui::shell::TABS_MIN_HEIGHT))
                .abs()
                < 0.01,
            "{size:?}: meters {} tabs {}",
            r.meters.height(),
            r.tabs.height()
        );
        // The three sections tile the column, top to bottom.
        assert_eq!(r.meters.top(), r.right.top());
        assert_eq!(r.loudness.top(), r.meters.bottom());
        assert_eq!(r.tabs.top(), r.loudness.bottom());
        assert_eq!(r.tabs.bottom(), r.right.bottom());
        // The loudness section stays one row.
        assert_eq!(
            r.loudness.height(),
            anyplay_ui::theme::LOUDNESS_SECTION_HEIGHT
        );
    }
}

#[test]
fn no_settings_sheet() {
    // SETTINGS is one button that opens a panel under it, never a sheet over the window, and
    // Cmd/Ctrl+, does nothing.
    assert_eq!(
        labels::all()
            .filter(|(_, text)| *text == "SETTINGS")
            .count(),
        1
    );
    for size in SIZES {
        let mut vm = testing::normal_file();
        vm.settings_open = true;
        let mut h = harness(vm, size);
        h.run();
        let r = regions(&h);
        assert_eq!(h.query_all_by_label("SETTINGS").count(), 1);
        // Nothing covers the window: the regions under a sheet still take presses.
        h.get_by_label(labels::STOP).click();
        h.run();
        assert_eq!(h.state().actions, [Action::Pause]);
        assert!(r.top_bar.height() > 0.0);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        h.run();
        assert_eq!(h.state().actions, [Action::Pause], "{size:?}");
    }
}

fn meter_handle_point(h: &Harness<App>) -> egui::Pos2 {
    let r = regions(h);
    // Over the loudness caption side of the divider, in the middle of the column.
    egui::pos2(r.right.center().x, r.meters.bottom())
}

fn meter_actions(h: &Harness<App>) -> Vec<Option<f32>> {
    h.state()
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::SetMeterHeight(v) => Some(*v),
            _ => None,
        })
        .collect()
}

fn tab_content(r: &Regions) -> f32 {
    r.tabs.height() - theme::TAB_H - 2.0 * theme::SPACE_2
}

#[test]
fn meter_split_drag_changes_height() {
    let mut h = harness(testing::normal_file(), [1440.0, 900.0]);
    h.run();
    let before = regions(&h);
    assert_eq!(anyplay_ui::shell::ViewState::default().meter_height, None);
    let start = meter_handle_point(&h);
    drag(&mut h, start, start + egui::vec2(0.0, 40.0));
    h.run();
    let after = regions(&h);
    assert_eq!(after.meters.height(), before.meters.height() + 40.0);
    // The tabs give the height back, and the loudness band keeps its size.
    assert_eq!(after.tabs.height(), before.tabs.height() - 40.0);
    assert_eq!(after.loudness.height(), before.loudness.height());
    assert_eq!(meter_actions(&h), [Some(after.meters.height())]);
    // A drag up gives the meters less.
    h.state_mut().actions.clear();
    let start = meter_handle_point(&h);
    drag(&mut h, start, start - egui::vec2(0.0, 25.0));
    h.run();
    assert_eq!(regions(&h).meters.height(), after.meters.height() - 25.0);
    // A press away from the handle does not move the split.
    h.state_mut().actions.clear();
    let away = meter_handle_point(&h) + egui::vec2(0.0, 6.0 * theme::METER_HANDLE_HEIGHT);
    let kept = regions(&h).meters.height();
    drag(&mut h, away, away + egui::vec2(0.0, 30.0));
    h.run();
    assert_eq!(regions(&h).meters.height(), kept);
    assert!(meter_actions(&h).is_empty());
}

#[test]
fn meter_height_respects_both_minimums() {
    use anyplay_ui::panels::meters::section_height;
    for size in SIZES {
        let mut h = harness(testing::normal_file(), size);
        h.run();
        let start = meter_handle_point(&h);
        // Far up: the bars keep 120 px. Where the equal share is within the snap of the
        // minimum (1280 x 720), the drag lands on the share.
        drag(&mut h, start, egui::pos2(start.x, 0.0));
        h.run();
        let r = regions(&h);
        let min = section_height(theme::METER_BAR_MIN_HEIGHT);
        assert!(
            r.meters.height() >= min && r.meters.height() - min <= anyplay_ui::shell::METER_SNAP,
            "{size:?}: {}",
            r.meters.height()
        );
        // Far down: the tab content keeps 160 px.
        let start = meter_handle_point(&h);
        drag(&mut h, start, egui::pos2(start.x, size[1]));
        h.run();
        let r = regions(&h);
        assert_eq!(
            tab_content(&r),
            theme::TABS_CONTENT_DRAG_MIN_HEIGHT,
            "{size:?}"
        );
        assert_eq!(r.loudness.height(), theme::LOUDNESS_SECTION_HEIGHT);
        assert_eq!(r.tabs.bottom(), r.right.bottom());
    }
    assert_eq!(theme::METER_BAR_MIN_HEIGHT, 120.0);
    assert_eq!(theme::TABS_CONTENT_DRAG_MIN_HEIGHT, 160.0);
    // A saved height that no longer fits the window is clamped, and a bad one is the minimum.
    let right = 700.0;
    let max = right
        - theme::LOUDNESS_SECTION_HEIGHT
        - (theme::TAB_H + theme::TABS_CONTENT_DRAG_MIN_HEIGHT + 2.0 * theme::SPACE_2);
    use anyplay_ui::shell::clamp_meter_height;
    assert_eq!(clamp_meter_height(10_000.0, right), max);
    assert_eq!(
        clamp_meter_height(f32::NAN, right),
        section_height(theme::METER_BAR_MIN_HEIGHT)
    );
    // A window too short for both minimums keeps the meters' minimum.
    assert_eq!(
        clamp_meter_height(300.0, 200.0),
        section_height(theme::METER_BAR_MIN_HEIGHT)
    );
}

#[test]
fn meter_split_double_click_resets() {
    let mut h = harness_stepped(testing::normal_file(), [1440.0, 900.0], 0.02);
    h.run();
    let default = regions(&h).meters.height();
    let start = meter_handle_point(&h);
    drag(&mut h, start, start + egui::vec2(0.0, 50.0));
    h.run();
    assert_ne!(regions(&h).meters.height(), default);
    h.state_mut().actions.clear();
    let p = meter_handle_point(&h);
    h.hover_at(p);
    h.run();
    // One frame for each press and release, inside egui's double click limit.
    for _ in 0..2 {
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.step();
    }
    h.run();
    assert_eq!(regions(&h).meters.height(), default);
    assert_eq!(h.state().shell.view.meter_height, None);
    assert_eq!(meter_actions(&h), [None]);
}

/// A live mode that fails names the mode. It never says "file" or "format", which belong to a file.
#[test]
fn failed_mode_uses_live_wording() {
    let fault = Fault::new(FaultKind::CannotOpenMode("1920x1080 30 FPS".into()));
    assert_eq!(fault.label(), "CANNOT OPEN 1920x1080 30 FPS");
    assert_eq!(fault.level(), Level::Warning);
    let text = fault.label().to_lowercase();
    assert!(!text.contains("file") && !text.contains("format"), "{text}");
    assert_ne!(
        fault.label(),
        Fault::new(FaultKind::CannotPlayThisFile).label()
    );
}

#[test]
fn light_theme_reaches_the_panels() {
    // The panels draw with `theme::now()`, so the shell must set the theme on screen each frame.
    let mut h = harness(ViewModel::default(), [1280.0, 720.0]);
    h.run();
    assert_eq!(theme::now(), theme::DARK);
    h.ctx.set_theme(egui::ThemePreference::Light);
    h.run();
    assert_eq!(theme::now(), theme::LIGHT);
    assert_ne!(
        theme::now().text,
        theme::TEXT,
        "light text is not the dark token"
    );
}

#[test]
fn a_scrub_does_not_go_on_in_the_next_file() {
    use anyplay_ui::action::Action;
    use anyplay_ui::shell::Scrub;
    struct App {
        shell: Shell,
        vm: ViewModel,
        actions: Vec<Action>,
    }
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions);
            },
            App {
                shell: Shell::default(),
                vm: testing::normal_file(),
                actions: Vec::new(),
            },
        );
    h.run();
    // The pointer moved in a scrub, and the lift came while no file was open.
    h.state_mut().shell.view.scrub = Some(Scrub {
        last: 7.0,
        moved: true,
    });
    h.state_mut().vm.open_count += 1;
    h.state_mut().actions.clear();
    h.run();
    let sent = &h.state().actions;
    assert!(
        !sent.iter().any(|a| matches!(a, Action::SeekTo(_))),
        "{sent:?}"
    );
    assert!(h.state().shell.view.scrub.is_none());
}

#[test]
fn more_than_32_channels_gives_the_number_not_shown() {
    let fault = Fault::new(FaultKind::MoreThan32Channels(4));
    assert_eq!(fault.label(), "MORE THAN 32 CHANNELS. 4 NOT SHOWN");
}

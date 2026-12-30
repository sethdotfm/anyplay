use anyplay_app::audio::{AudioCmd, AudioSnapshot, AudioState, MeterSink, TrackInfo, step_meters};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_meters::graph::{Monitor, Route, af_string};
use anyplay_meters::model::{ChannelMeter, MeterEvent, MeterEventKind};
use anyplay_meters::parse::{Loudness, LoudnessSource};
use anyplay_ui::model::{Fault, FaultKind, Side};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;

fn quiet() -> ChannelMeter {
    ChannelMeter {
        bar_db: -20.0,
        rms_db: -23.0,
        hold_db: -18.0,
        highest_db: -18.0,
        no_signal: false,
        clip_pts: None,
        no_signal_pts: None,
    }
}

fn snapshot(channels: usize) -> AudioSnapshot {
    AudioSnapshot {
        tracks: (0..channels)
            .map(|_| TrackInfo {
                channels: 1,
                layout: "mono".into(),
            })
            .collect(),
        channels: vec![quiet(); channels],
        channels_not_shown: 0,
        events: Vec::new(),
        uncounted_events: Vec::new(),
        loudness: None,
        source: LoudnessSource::Pair,
    }
}

fn af(m: &Monitor, channels: u32) -> String {
    af_string(m, channels, None)
}

#[test]
fn solo_mute_monitor_state() {
    let mut st = AudioState::default();
    let _ = st.view(&snapshot(4), -1.0, 0.0);
    let default = st.monitor().unwrap().clone();
    assert_eq!(default.pair(), Some((1, 2)));
    let base = af(&default, 4);

    let solo3 = st.toggle_solo(3).unwrap();
    assert_eq!(solo3.solo.iter().copied().collect::<Vec<_>>(), vec![3]);
    assert_ne!(af(&solo3, 4), base, "solo changes the mix");
    // Solo replaces the routes: other routes give the same mix while the set is not empty.
    let other = st.cycle_route(3).unwrap();
    assert_eq!(other.route(3), Route::Left);
    let mut same = other.clone();
    same.routes = default.routes.clone();
    assert_eq!(af(&other, 4), af(&same, 4));
    // A second channel joins the set, a repeat press takes one out.
    let solo34 = st.toggle_solo(4).unwrap();
    assert_eq!(solo34.solo.len(), 2);
    st.toggle_solo(3);
    let back = st.toggle_solo(4).unwrap();
    assert!(back.solo.is_empty());
    assert_eq!(
        back.routes, other.routes,
        "the routes play again once the set is empty"
    );
    assert_ne!(af(&back, 4), af(&same, 4));

    // Mute removes a channel from the mix and toggles back.
    let muted = st.toggle_mute(3).unwrap();
    assert!(muted.mute.contains(&3));
    assert_ne!(af(&muted, 4), af(&back, 4));
    let unmuted = st.toggle_mute(3).unwrap();
    assert_eq!(af(&unmuted, 4), af(&back, 4));

    // Channels outside the file do nothing.
    assert!(st.toggle_solo(0).is_none());
    assert!(st.toggle_mute(5).is_none());
    assert!(st.cycle_route(5).is_none());
    assert!(st.cycle_route(0).is_none());

    // The view shows the sets and the routes.
    st.toggle_solo(2);
    st.toggle_mute(1);
    let v = st.view(&snapshot(4), -1.0, 0.0);
    let ch = &v.audio.channels;
    assert!(ch[1].soloed && !ch[0].soloed);
    assert!(ch[0].muted);
    let tags: Vec<_> = ch.iter().map(|c| c.route).collect();
    assert_eq!(
        tags,
        [Some(Side::Left), Some(Side::Right), Some(Side::Left), None]
    );
}

#[derive(Default)]
struct Counter {
    updates: u32,
}

impl MeterSink for Counter {
    fn update(&mut self, _now: f64, _pts: Option<f64>) -> bool {
        self.updates += 1;
        true
    }
}

/// Meters that move only while `moving` says so, as a tap with no new data stays still.
struct Still {
    moving: Vec<bool>,
}

impl MeterSink for Still {
    fn update(&mut self, _now: f64, _pts: Option<f64>) -> bool {
        self.moving.remove(0)
    }
}

#[test]
fn meters_wake_only_on_change() {
    let mut s = Still {
        moving: vec![true, true, false, false, true],
    };
    let wakes: Vec<bool> = (0..5)
        .map(|i| step_meters(&mut s, true, f64::from(i), Some(0.0)))
        .collect();
    // Playing with meters at rest and no new tap data: no wake.
    assert_eq!(wakes, [true, true, false, false, true]);
    // A stopped file never wakes, whatever the sink says.
    let mut s = Still { moving: vec![true] };
    assert!(!step_meters(&mut s, false, 0.0, None));
    assert_eq!(s.moving, [true], "not updated while stopped");
}

#[test]
fn meters_update_only_when_playing() {
    let mut c = Counter::default();
    assert!(
        !step_meters(&mut c, false, 1.0, Some(0.0)),
        "stopped asks for no repaint"
    );
    assert!(!step_meters(&mut c, false, 2.0, None));
    assert_eq!(c.updates, 0, "the model does not advance while stopped");
    assert!(step_meters(&mut c, true, 3.0, Some(0.1)));
    assert_eq!(c.updates, 1);
}

#[test]
fn faults_from_meter_model() {
    let mut snap = snapshot(3);
    snap.channels[1].clip_pts = Some(4.5);
    snap.channels[2].no_signal = true;
    snap.channels[2].no_signal_pts = Some(1.0);
    let mut st = AudioState::default();
    let v = st.view(&snap, -1.0, 6.0);
    // In order of first occurrence.
    // A silent channel is a meter state, not a fault.
    assert_eq!(v.faults, vec![Fault::at(FaultKind::ChClip(2), 4.5)]);
    assert!(v.audio.channels[1].clipped);
    // The highest peak does not follow the falling bar.
    assert_eq!(v.audio.channels[0].highest_dbfs, -18.0);
    assert!(v.audio.channels[0].hold_dbfs <= v.audio.channels[0].highest_dbfs);
    assert!(v.audio.channels[2].silent);
}

#[test]
fn each_meter_reading_goes_to_its_own_place() {
    let mut snap = snapshot(1);
    snap.channels[0] = ChannelMeter {
        bar_db: -20.0,
        rms_db: -23.0,
        hold_db: -18.0,
        highest_db: -9.0,
        ..quiet()
    };
    let v = AudioState::default().view(&snap, -1.0, 0.0);
    let c = &v.audio.channels[0];
    assert_eq!(
        (c.peak_dbfs, c.rms_dbfs, c.hold_dbfs, c.highest_dbfs),
        (-20.0, -23.0, -18.0, -9.0)
    );
    assert!(v.faults.is_empty());
    snap.channels_not_shown = 1;
    let v = AudioState::default().view(&snap, -1.0, 0.0);
    assert_eq!(v.faults[0].kind, FaultKind::MoreThan32Channels(1));
}

#[test]
fn the_true_peak_event_keeps_the_highest_value() {
    let mut snap = snapshot(2);
    let mut st = AudioState::default();
    let mut peak = None;
    for tp in [0.4, 1.2, 0.1] {
        snap.loudness = Some(Loudness {
            momentary_lufs: -20.0,
            short_term_lufs: -21.0,
            integrated_lufs: -22.0,
            range_lu: 3.0,
            true_peak_dbtp: tp,
        });
        peak = st.view(&snap, -1.0, 7.0).events[0].data.peak_db;
    }
    assert_eq!(peak, Some(1.2));
}

#[test]
fn true_peak_above_zero_latches_until_reset() {
    let mut snap = snapshot(2);
    let loud = |tp: f32| Loudness {
        momentary_lufs: -20.0,
        short_term_lufs: -21.0,
        integrated_lufs: -22.0,
        range_lu: 3.0,
        true_peak_dbtp: tp,
    };
    snap.loudness = Some(loud(0.4));
    let mut st = AudioState::default();
    let v = st.view(&snap, -1.0, 7.0);
    assert_eq!(v.faults, vec![Fault::at(FaultKind::TruePeak, 7.0)]);
    // The value falls, the warning stays and keeps its first time.
    snap.loudness = Some(loud(-3.0));
    assert_eq!(
        st.view(&snap, -1.0, 9.0).faults,
        vec![Fault::at(FaultKind::TruePeak, 7.0)]
    );
    st.reset();
    assert!(st.view(&snap, -1.0, 10.0).faults.is_empty());
    // Under the limit is no fault. Silence (-inf) shows no value.
    snap.loudness = Some(loud(f32::NEG_INFINITY));
    let v = st.view(&snap, -1.0, 11.0);
    assert!(v.faults.is_empty() && v.loudness.true_peak_dbtp.is_none());
}

#[test]
fn view_names_the_loudness_source_and_flags_odd_files() {
    let mut st = AudioState::default();
    let v = st.view(&snapshot(2), -1.0, 0.0);
    assert_eq!(v.loudness.source, "CH 1+2");
    assert_eq!(v.audio.tracks.len(), 2);

    let mut surround = snapshot(1);
    surround.tracks = vec![TrackInfo {
        channels: 6,
        layout: "5.1".into(),
    }];
    surround.channels = vec![quiet(); 6];
    surround.source = LoudnessSource::Track(0);
    let mut st = AudioState::default();
    assert_eq!(
        st.view(&surround, -1.0, 0.0).loudness.source,
        "TRACK 1  \u{2009}  5.1"
    );

    let mut many = snapshot(32);
    many.tracks.push(TrackInfo {
        channels: 2,
        layout: "stereo".into(),
    });
    many.channels_not_shown = 2;
    let v = AudioState::default().view(&many, -1.0, 0.0);
    assert!(
        v.faults
            .contains(&Fault::new(FaultKind::MoreThan32Channels(2)))
    );
    assert_eq!(v.audio.channels.len(), 32);
}

// A fake player that keeps a snapshot, so that the session's RESET path is tested.
struct Fake {
    snap: Rc<RefCell<AudioSnapshot>>,
    commands: Rc<RefCell<Vec<AudioCmd>>>,
}

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        vec![PlayerEvent::FirstFrame]
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn audio(&self) -> Option<AudioSnapshot> {
        Some(self.snap.borrow().clone())
    }
    fn audio_command(&mut self, cmd: AudioCmd) {
        if cmd == AudioCmd::Reset {
            for c in &mut self.snap.borrow_mut().channels {
                c.clip_pts = None;
                c.no_signal_pts = None;
                c.no_signal = false;
            }
        }
        if let AudioCmd::ClearClip(ch) = cmd {
            let mut snap = self.snap.borrow_mut();
            for (i, c) in snap.channels.iter_mut().enumerate() {
                if ch.is_none_or(|n| n as usize == i + 1) {
                    c.clip_pts = None;
                }
            }
            snap.events
                .retain(|e| e.kind != MeterEventKind::Clip || ch.is_some_and(|n| n != e.channel));
        }
        self.commands.borrow_mut().push(cmd);
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

/// A track with no channel count is in the file but not in the meters.
#[test]
fn a_track_with_no_channel_count_does_not_move_the_names() {
    let mut snap = snapshot(2);
    let track = |channels, layout: &str| TrackInfo {
        channels,
        layout: layout.into(),
    };
    snap.tracks = vec![track(0, ""), track(2, "stereo")];
    snap.source = LoudnessSource::Track(1);
    let v = AudioState::default().view(&snap, -1.0, 0.0);
    assert_eq!(v.audio.channels.len(), 2);
    assert_eq!(v.loudness.source, "TRACK 2  \u{2009}  STEREO");
    let shown: Vec<_> = v
        .audio
        .tracks
        .iter()
        .map(|t| (t.number, t.channel_count))
        .collect();
    assert_eq!(shown, [(2, 2)]);
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-audio-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

#[test]
fn the_next_file_starts_with_no_fault_and_the_default_routes() {
    let snap = Rc::new(RefCell::new(snapshot(4)));
    let loud = |tp: f32| Loudness {
        momentary_lufs: -20.0,
        short_term_lufs: -21.0,
        integrated_lufs: -22.0,
        range_lu: 3.0,
        true_peak_dbtp: tp,
    };
    snap.borrow_mut().loudness = Some(loud(0.4));
    let s2 = snap.clone();
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            snap: s2.clone(),
            commands: Rc::default(),
        }) as Box<dyn Player>)
    }));
    s.open(&temp_file("first"));
    s.poll();
    s.audio_view(-1.0);
    s.toggle_solo(3);
    let v = s.audio_view(-1.0);
    assert_eq!(v.faults[0].kind, FaultKind::TruePeak);
    assert!(v.audio.channels[2].soloed);

    // A peak that latched in the first file is not a fault of the second one.
    snap.borrow_mut().loudness = Some(loud(-9.0));
    s.open(&temp_file("second"));
    s.poll();
    let v = s.audio_view(-1.0);
    assert!(v.faults.is_empty(), "{:?}", v.faults);
    assert!(v.events.is_empty(), "{:?}", v.events);
    assert!(!v.audio.channels[2].soloed);
}

#[test]
fn the_clock_of_live_events_is_the_local_time_of_day() {
    use anyplay_app::audio::{SystemTimeOfDay, TimeOfDay};
    let utc = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
    };
    let before = utc();
    let local = SystemTimeOfDay.seconds();
    let after = utc();
    assert!((0.0..86_401.0).contains(&local), "{local}");
    // Every time zone is a whole number of quarter hours from UTC. The Windows clock moves in ticks
    // of about 16 ms, so it can be a little behind.
    let tick = 0.1;
    let since = (local - before + tick).rem_euclid(900.0);
    assert!(
        since <= after - before + 2.0 * tick,
        "{local} local, {before} UTC"
    );
}

#[test]
fn reset_clears_audio_faults() {
    let snap = Rc::new(RefCell::new(snapshot(2)));
    snap.borrow_mut().channels[0].clip_pts = Some(2.0);
    let commands: Rc<RefCell<Vec<AudioCmd>>> = Rc::default();
    let (s2, c2) = (snap.clone(), commands.clone());
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            snap: s2.clone(),
            commands: c2.clone(),
        }) as Box<dyn Player>)
    }));
    s.open(&temp_file("reset"));
    // A session without tools has a failed header probe: a fault of another source.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !s
        .file_view()
        .faults
        .iter()
        .any(|f| f.kind == FaultKind::StatsNotAvailable)
    {
        assert!(std::time::Instant::now() < end, "no probe result");
        s.poll();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let v = s.audio_view(-1.0);
    assert_eq!(v.faults, vec![Fault::at(FaultKind::ChClip(1), 2.0)]);

    s.reset_meters();
    assert_eq!(commands.borrow().last(), Some(&AudioCmd::Reset));
    let v = s.audio_view(-1.0);
    assert!(v.faults.is_empty(), "clip fault cleared");
    assert!(
        s.file_view()
            .faults
            .iter()
            .any(|f| f.kind == FaultKind::StatsNotAvailable),
        "faults of other sources stay"
    );

    // Solo through the session reaches the player as a monitor change.
    s.toggle_solo(2);
    assert!(
        matches!(commands.borrow().last(), Some(AudioCmd::SetMonitor(m)) if m.solo.contains(&2))
    );
}

#[test]
#[ignore = "long"]
fn app_meters_show_levels() {
    use anyplay_app::app::view_model;
    use anyplay_app::mpv_player::MpvPlayer;
    use anyplay_app::session::State;
    use anyplay_app::transport::Cmd;
    use anyplay_player::Options;
    use std::time::{Duration, Instant};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media");
    let file = root.join("mono16_one_silent.mxf");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).unwrap())
            .unwrap();
    let want = manifest["files"]["mono16_one_silent.mxf"]["expected"]
        .as_array()
        .unwrap()
        .clone();

    // No window and no sound device: vo=null and ao=null.
    let mut s = Session::with_tools(
        Box::new(|| MpvPlayer::headless(&Options::null()).map(|p| Box::new(p) as Box<dyn Player>)),
        std::sync::Arc::new(anyplay_app::measure::RealTools::locate(None)),
        None,
    );
    s.open(&file);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) {
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "no first frame: {:?}",
            s.state()
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    s.command(Cmd::Toggle, t0.elapsed().as_secs_f64());
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        s.poll();
        s.tick(t0.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(8));
    }

    let vm = view_model(&mut s, false);
    assert_eq!(vm.audio.channels.len(), 16);
    for (i, w) in want.iter().enumerate() {
        let c = &vm.audio.channels[i];
        if w["silent"].as_bool().unwrap() {
            assert!(c.silent, "channel {} should have no signal", i + 1);
            continue;
        }
        assert!(!c.silent, "channel {}", i + 1);
        assert!(
            c.highest_dbfs >= c.hold_dbfs - 0.01,
            "channel {} highest",
            i + 1
        );
        // The hold mark is the highest sample peak of the last 2 s. The bar follows each 21 ms
        // frame, which a low tone does not fill with a full cycle.
        let (peak, rms) = (
            w["peak_dbfs"].as_f64().unwrap(),
            w["rms_dbfs"].as_f64().unwrap(),
        );
        assert!(
            (f64::from(c.hold_dbfs) - peak).abs() < 0.2,
            "channel {} peak hold {} want {peak}",
            i + 1,
            c.hold_dbfs
        );
        assert!(
            (f64::from(c.rms_dbfs) - rms).abs() < 0.2,
            "channel {} rms {} want {rms}",
            i + 1,
            c.rms_dbfs
        );
    }
    // Channel 7 is silent on its meter only; no channel is a fault.
    assert!(vm.audio.channels[6].silent);
    assert!(vm.faults.is_empty(), "{:?}", vm.faults);
    s.close();
    s.wait_released(Duration::from_secs(2));
}

/// After a cycle the monitor mix that the tap measures is the new one: routing only the silent
/// channel gives no loudness, and a channel with a tone brings it back.
#[test]
#[ignore = "long"]
fn route_changes_reach_audio_output() {
    use anyplay_app::app::view_model;
    use anyplay_app::mpv_player::MpvPlayer;
    use anyplay_app::session::State;
    use anyplay_app::transport::Cmd;
    use anyplay_player::Options;
    use std::time::{Duration, Instant};

    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/mono16_one_silent.mxf");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let mut s = Session::with_tools(
        Box::new(|| MpvPlayer::headless(&Options::null()).map(|p| Box::new(p) as Box<dyn Player>)),
        std::sync::Arc::new(anyplay_app::measure::RealTools::locate(None)),
        None,
    );
    s.open(&file);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) {
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "no first frame: {:?}",
            s.state()
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    s.command(Cmd::Toggle, t0.elapsed().as_secs_f64());
    let run = |s: &mut Session, secs: f64| {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            s.poll();
            s.tick(t0.elapsed().as_secs_f64());
            std::thread::sleep(Duration::from_millis(8));
        }
        view_model(s, false)
    };

    // Default routes: channels 1 and 2 have tones.
    let vm = run(&mut s, 1.5);
    assert_eq!(vm.loudness.source, "CH 1+2");
    let m = vm
        .loudness
        .momentary_lufs
        .expect("loudness of channels 1 and 2");
    assert!(m > -60.0, "{m}");

    // Only channel 7, the silent one: channel 1 L to X, channel 2 R to X, channel 7 X to L.
    for (n, presses) in [(1, 3), (2, 2), (7, 1)] {
        for _ in 0..presses {
            s.cycle_route(n);
        }
    }
    let vm = run(&mut s, 1.5);
    let tags: Vec<_> = vm.audio.channels.iter().map(|c| c.route).collect();
    let mut want = vec![None; 16];
    want[6] = Some(Side::Left);
    assert_eq!(tags, want);
    assert_eq!(vm.loudness.source, "MONITOR MIX");
    assert_eq!(vm.loudness.momentary_lufs, None, "the mix is silent");

    // Channel 8, a -26 dBFS tone, to R: loudness comes back.
    s.cycle_route(8);
    s.cycle_route(8);
    let vm = run(&mut s, 1.5);
    assert_eq!(vm.audio.channels[7].route, Some(Side::Right));
    assert_eq!(vm.loudness.source, "CH 7+8");
    let m = vm.loudness.momentary_lufs.expect("loudness of channel 8");
    assert!(m > -45.0, "{m}");
    s.close();
    s.wait_released(Duration::from_secs(2));
}

#[test]
fn loudness_floors_show_no_value() {
    let mut snap = snapshot(2);
    let reading = |m: f32, s: f32, i: f32| Loudness {
        momentary_lufs: m,
        short_term_lufs: s,
        integrated_lufs: i,
        range_lu: 0.0,
        true_peak_dbtp: -13.5,
    };
    let mut st = AudioState::default();
    // 1.5 s in: momentary is valid, short-term still prints its floor, and so does integrated
    // until a block passes the gate.
    snap.loudness = Some(reading(-9.5, -120.691, -70.0));
    let l = st.view(&snap, -1.0, 1.5).loudness;
    assert_eq!(
        (l.momentary_lufs, l.short_term_lufs, l.integrated_lufs),
        (Some(-9.5), None, None)
    );
    assert_eq!(l.true_peak_dbtp, Some(-13.5));
    // Before 400 ms nothing is valid.
    snap.loudness = Some(reading(-120.691, -120.691, -70.0));
    let l = st.view(&snap, -1.0, 0.2).loudness;
    assert_eq!(
        (l.momentary_lufs, l.short_term_lufs, l.integrated_lufs),
        (None, None, None)
    );
    // All valid after 3 s.
    snap.loudness = Some(reading(-9.5, -9.6, -9.6));
    let l = st.view(&snap, -1.0, 3.2).loudness;
    assert_eq!(
        (l.momentary_lufs, l.short_term_lufs, l.integrated_lufs),
        (Some(-9.5), Some(-9.6), Some(-9.6))
    );
    // After a seek or RESET the filter starts again and prints floors again.
    snap.loudness = Some(reading(-120.691, -120.691, -70.0));
    let l = st.view(&snap, -1.0, 3.4).loudness;
    assert_eq!(
        (l.momentary_lufs, l.short_term_lufs, l.integrated_lufs),
        (None, None, None)
    );
}

#[test]
fn caption_follows_the_monitor_pair_and_hides_internal_layout_names() {
    use anyplay_meters::graph::{AudioTrack, loudness_source, monitor_source};
    let mut snap = snapshot(1);
    snap.tracks = vec![TrackInfo {
        channels: 16,
        layout: "unknown16".into(),
    }];
    snap.channels = vec![quiet(); 16];
    let tracks = [AudioTrack {
        aid: 1,
        channels: 16,
        standard_layout: false,
    }];
    let mut st = AudioState::default();
    snap.source = loudness_source((1, 2), &tracks);
    let v = st.view(&snap, -1.0, 0.0);
    assert_eq!(v.loudness.source, "CH 1+2");
    assert_eq!(v.audio.tracks[0].layout, "unknown16");
    // The routes move the caption and the source with them.
    let mut m = None;
    for (n, presses) in [(3, 1), (4, 2), (1, 3), (2, 2)] {
        for _ in 0..presses {
            m = st.cycle_route(n);
        }
    }
    let m = m.unwrap();
    assert_eq!(m.pair(), Some((3, 4)));
    snap.source = monitor_source(&m, &tracks);
    assert_eq!(snap.source, LoudnessSource::Pair);
    assert_eq!(st.view(&snap, -1.0, 0.1).loudness.source, "CH 3+4");

    // A stereo track as a whole is named with the operator word.
    let mut stereo = snapshot(1);
    stereo.tracks = vec![TrackInfo {
        channels: 2,
        layout: "stereo".into(),
    }];
    stereo.channels = vec![quiet(); 2];
    stereo.source = LoudnessSource::Track(0);
    assert_eq!(
        AudioState::default()
            .view(&stereo, -1.0, 0.0)
            .loudness
            .source,
        "TRACK 1  \u{2009}  STEREO"
    );
}

#[test]
fn no_audio_file_raises_no_fault() {
    let mut none = snapshot(0);
    none.tracks.clear();
    let mut st = AudioState::default();
    for position in [0.0, 1.0, 5.0] {
        let v = st.view(&none, -1.0, position);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        assert!(v.audio.channels.is_empty());
        assert!(v.audio.tracks.is_empty());
        assert_eq!(v.loudness.integrated_lufs, None);
    }
}

#[test]
fn audio_view_has_events_with_channel_peak_and_range() {
    use anyplay_ui::model::EventKind;
    let mut snap = snapshot(2);
    snap.events = vec![MeterEvent {
        kind: MeterEventKind::Clip,
        channel: 2,
        start: 31.0,
        end: Some(31.2),
        peak_db: -0.02,
        frames: 4,
    }];
    snap.loudness = Some(Loudness {
        momentary_lufs: -20.0,
        short_term_lufs: -21.0,
        integrated_lufs: -22.0,
        range_lu: 3.0,
        true_peak_dbtp: 0.3,
    });
    let mut st = AudioState::default();
    let v = st.view(&snap, -1.0, 40.0);
    assert_eq!(v.events.len(), 2, "{:?}", v.events);
    let clip = &v.events[0];
    assert_eq!(clip.kind, EventKind::Clip);
    assert_eq!(clip.data.channels, [2]);
    assert_eq!(
        (clip.data.peak_db, clip.data.frames),
        (Some(-0.02), Some(4))
    );
    assert_eq!((clip.start, clip.end), (31.0, Some(31.2)));
    let tp = &v.events[1];
    assert_eq!(tp.kind, EventKind::TruePeak);
    assert_eq!(
        (tp.start, tp.end, tp.data.channels.clone()),
        (40.0, None, vec![1, 2])
    );
    st.reset();
    snap.loudness = None;
    snap.events.clear();
    assert!(st.view(&snap, -1.0, 41.0).events.is_empty());
}

#[test]
fn view_carries_the_events_that_the_cap_dropped() {
    use anyplay_meters::model::MeterEventKind;
    use anyplay_ui::model::EventKind;
    let mut snap = snapshot(2);
    snap.uncounted_events = vec![
        (MeterEventKind::Clip, 2, 5),
        (MeterEventKind::NoSignal, 1, 3),
    ];
    let v = AudioState::default().view(&snap, -1.0, 0.0);
    // Silence makes no entry, so it has no count to keep.
    assert_eq!(v.uncounted, vec![(EventKind::Clip, 2, 5)]);
}

fn meter_event(kind: MeterEventKind, channel: u32, start: f64, end: f64) -> MeterEvent {
    MeterEvent {
        kind,
        channel,
        start,
        end: Some(end),
        peak_db: if kind == MeterEventKind::Clip {
            -0.02
        } else {
            f32::NEG_INFINITY
        },
        frames: if kind == MeterEventKind::Clip { 4 } else { 0 },
    }
}

/// Channels 1 and 2 silent from 0.44 s, as the meter model reports them.
fn silent_snapshot() -> AudioSnapshot {
    let mut snap = snapshot(3);
    for c in &mut snap.channels[..2] {
        c.no_signal = true;
        c.no_signal_pts = Some(0.44);
        c.bar_db = f32::NEG_INFINITY;
    }
    snap.events = vec![
        meter_event(MeterEventKind::NoSignal, 1, 0.44, 3.68),
        meter_event(MeterEventKind::NoSignal, 2, 0.44, 3.68),
    ];
    snap.uncounted_events = vec![(MeterEventKind::NoSignal, 1, 2)];
    snap
}

/// The view model as `app::view_model` joins it: the audio faults and the audio events.
fn vm_of(v: anyplay_app::audio::AudioView) -> anyplay_ui::model::ViewModel {
    let mut vm = anyplay_ui::testing::normal_file();
    vm.transport.timecode.clear();
    vm.faults = v.faults;
    vm.events = v.events;
    vm.occurrences = anyplay_ui::model::group_occurrences(&vm.events);
    anyplay_app::faults::count_uncounted(&mut vm.occurrences, &v.uncounted);
    vm
}

#[test]
fn silent_channel_makes_no_timeline_event() {
    let v = AudioState::default().view(&silent_snapshot(), -1.0, 4.0);
    assert!(v.events.is_empty(), "{:?}", v.events);
    assert!(v.uncounted.is_empty(), "{:?}", v.uncounted);
    // No fault either, so no timeline mark and no annunciator.
    assert!(v.faults.is_empty(), "{:?}", v.faults);
    assert!(anyplay_app::faults::marks(&v.faults, None).is_empty());
}

#[test]
fn silent_channel_makes_no_sidebar_entry() {
    use anyplay_ui::panels::alarm_sidebar::entries;
    let mut snap = silent_snapshot();
    // A clip on channel 3 still makes its entry beside the silence.
    snap.events
        .push(meter_event(MeterEventKind::Clip, 3, 2.0, 2.1));
    snap.channels[2].clip_pts = Some(2.0);
    let v = AudioState::default().view(&snap, -1.0, 4.0);
    let list = entries(&vm_of(v));
    let kinds: Vec<_> = list.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, [anyplay_ui::labels::CLIP], "{list:?}");
}

#[test]
fn silent_channel_meter_still_shows_no_signal() {
    let v = AudioState::default().view(&silent_snapshot(), -1.0, 4.0);
    let silent: Vec<_> = v.audio.channels.iter().map(|c| c.silent).collect();
    assert_eq!(silent, [true, true, false]);
}

#[test]
fn a_loop_does_not_double_the_clip_ranges() {
    use anyplay_ui::model::EventKind;
    // Each pass over the clip gives the meter model a new range with the same start.
    let mut snap = snapshot(2);
    snap.events = vec![
        meter_event(MeterEventKind::Clip, 1, 0.44, 3.68),
        meter_event(MeterEventKind::Clip, 1, 0.44, 3.76),
        meter_event(MeterEventKind::Clip, 1, 0.44, 3.72),
        meter_event(MeterEventKind::Clip, 2, 5.0, 5.5),
    ];
    let v = AudioState::default().view(&snap, -1.0, 6.0);
    let clips: Vec<_> = v
        .events
        .iter()
        .filter(|e| e.kind == EventKind::Clip)
        .map(|e| (e.data.channels.clone(), e.start, e.end))
        .collect();
    assert_eq!(
        clips,
        [(vec![1], 0.44, Some(3.76)), (vec![2], 5.0, Some(5.5))]
    );
    // One pass, one entry, and its count does not grow with each loop.
    let vm = vm_of(v);
    let ch1 = vm.occurrences.iter().find(|o| o.channels == [1]).unwrap();
    assert_eq!(ch1.count, 1);
}

#[test]
fn silent_audio_beside_a_stream_drop_leaves_only_the_stream_range() {
    use anyplay_ui::model::{EventData, EventKind, FaultEvent};
    let stream = FaultEvent {
        kind: EventKind::StreamNoSignal,
        data: EventData::default(),
        start: 2.0,
        end: Some(5.0),
    };
    let v = AudioState::default().view(&silent_snapshot(), -1.0, 6.0);
    // The live view joins the audio events and the stream events, as `view_model_for` does.
    let events = anyplay_app::faults::join_events(vec![stream.clone()], v.events);
    assert_eq!(events, [stream]);
    let mut vm = vm_of(AudioState::default().view(&silent_snapshot(), -1.0, 6.0));
    vm.events = events;
    vm.occurrences = anyplay_ui::model::group_occurrences(&vm.events);
    let kinds: Vec<_> = anyplay_ui::panels::alarm_sidebar::entries(&vm)
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(kinds, [anyplay_ui::labels::NO_SIGNAL]);
}

/// The route marker that the window draws under each meter, after the keys and the presses on tags went
/// through the shell and their actions to the session, as `App::act` sends them.
fn drawn_marks(
    ctx: &eframe::egui::Context,
    shell: &mut anyplay_ui::shell::Shell,
    s: &mut Session,
    keys: &[eframe::egui::Key],
    clicks: &[usize],
) -> Vec<String> {
    use anyplay_ui::action::Action;
    use eframe::egui::{Event, Modifiers, Pos2, RawInput, Rect, Shape, vec2};
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
    let mut frame = |events: Vec<Event>, s: &mut Session| {
        let vm = anyplay_app::app::view_model(s, false);
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut out = ctx.run_ui(input, |ui| actions = shell.show(ui, &vm).actions);
        // No renderer here takes the font atlas.
        out.textures_delta.clear();
        for a in actions {
            match a {
                Action::CycleRoute(n) => s.cycle_route(n),
                Action::ToggleSolo(n) => s.toggle_solo(n),
                Action::ToggleMute(n) => s.toggle_mute(n),
                _ => {}
            }
        }
        (vm, out)
    };
    for key in keys {
        for pressed in [true, false] {
            let ev = Event::Key {
                key: *key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::ALT,
            };
            frame(vec![ev], s);
        }
    }
    let regions = anyplay_ui::shell::Regions::of(screen);
    for &n in clicks {
        let l = anyplay_ui::panels::meters::layout(regions.meters, 4);
        let pos = l.channels[n - 1].monitor.center();
        frame(vec![Event::PointerMoved(pos)], s);
        for pressed in [true, false] {
            let ev = Event::PointerButton {
                pos,
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![ev], s);
        }
    }
    let (vm, out) = frame(Vec::new(), s);
    let _ = &regions;
    let regions = anyplay_ui::shell::Regions::of(screen);
    let l = anyplay_ui::panels::meters::layout(regions.meters, vm.audio.channels.len());
    l.channels
        .iter()
        .map(|c| {
            out.shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    Shape::Text(t) if c.monitor.contains_rect(t.visual_bounding_rect()) => {
                        Some(t.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect::<String>()
        })
        .collect()
}

/// Before routes, a pair of one channel (the mono default, or one channel pressed twice in the
/// old MONITOR mode) played on both outputs but drew only "L": one `Side` per channel could
/// not say "both". Now the tag and the pan string read the same route.
#[test]
fn monitor_marks_follow_pair() {
    let snap = Rc::new(RefCell::new(snapshot(4)));
    let commands: Rc<RefCell<Vec<AudioCmd>>> = Rc::default();
    let (s2, c2) = (snap.clone(), commands.clone());
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            snap: s2.clone(),
            commands: c2.clone(),
        }) as Box<dyn Player>)
    }));
    s.open(&temp_file("marks"));
    s.poll();
    let ctx = eframe::egui::Context::default();
    anyplay_ui::fonts::install(&ctx);
    let mut shell = anyplay_ui::shell::Shell::default();
    let tags = |s: &mut Session| -> Vec<Option<Side>> {
        s.audio_view(-1.0)
            .audio
            .channels
            .iter()
            .map(|c| c.route)
            .collect()
    };
    let sent = |c: &Rc<RefCell<Vec<AudioCmd>>>| match c.borrow().last() {
        Some(AudioCmd::SetMonitor(m)) => af(m, 4),
        other => panic!("no monitor change: {other:?}"),
    };
    use Side::*;
    assert_eq!(tags(&mut s), [Some(Left), Some(Right), None, None]);
    assert_eq!(
        drawn_marks(&ctx, &mut shell, &mut s, &[], &[]),
        ["L", "R", "", ""]
    );

    // Channels 3 and 4 become the pair: the audio and the tags move together.
    let drawn = drawn_marks(&ctx, &mut shell, &mut s, &[], &[3, 4, 4, 1, 1, 1, 2, 2]);
    assert_eq!(sent(&commands), "lavfi=[pan=stereo|c0=c2|c1=c3]");
    assert_eq!(tags(&mut s), [None, None, Some(Left), Some(Right)]);
    assert_eq!(drawn, ["", "", "L", "R"]);

    // One channel on both outputs: the audio plays it on both sides and the tag says M.
    let drawn = drawn_marks(&ctx, &mut shell, &mut s, &[], &[2, 2, 2, 3, 3, 3, 4, 4]);
    assert_eq!(sent(&commands), "lavfi=[pan=stereo|c0=c1|c1=c1]");
    assert_eq!(tags(&mut s), [None, Some(Mono), None, None]);
    assert_eq!(drawn, ["", "M", "", ""]);
    assert_eq!(s.audio_view(-1.0).loudness.source, "CH 2 MONO");

    // Alt number keys solo and leave the routes alone.
    let drawn = drawn_marks(&ctx, &mut shell, &mut s, &[eframe::egui::Key::Num1], &[]);
    assert!(
        matches!(commands.borrow().last(), Some(AudioCmd::SetMonitor(m)) if m.solo.contains(&1))
    );
    assert_eq!(drawn, ["", "M", "", ""]);
}

#[test]
fn loudness_caption_follows_routes() {
    let mut snap = snapshot(4);
    let mut st = AudioState::default();
    let caption =
        |st: &mut AudioState, snap: &AudioSnapshot| st.view(snap, -1.0, 0.0).loudness.source;
    // Four mono tracks: the loudness of the routes is measured as a mix of channels.
    snap.source = LoudnessSource::Pair;
    assert_eq!(caption(&mut st, &snap), "CH 1+2");
    // L and R swap places: the caption keeps left first.
    st.cycle_route(1); // R
    st.cycle_route(2); // M
    st.cycle_route(2); // X
    st.cycle_route(3); // L
    assert_eq!(caption(&mut st, &snap), "CH 3+1");
    // Two channels on one side: no pair, so the caption names the mix.
    st.cycle_route(4); // L
    assert_eq!(caption(&mut st, &snap), "MONITOR MIX");
    // One M channel alone.
    st.cycle_route(1); // M
    st.cycle_route(1); // X
    st.cycle_route(3); // R
    st.cycle_route(3); // M
    st.cycle_route(4); // R
    st.cycle_route(4); // M
    st.cycle_route(4); // X
    assert_eq!(st.monitor().unwrap().pair(), Some((3, 3)));
    assert_eq!(caption(&mut st, &snap), "CH 3 MONO");
    // Every channel off is a mix too.
    st.cycle_route(3); // X
    assert_eq!(caption(&mut st, &snap), "MONITOR MIX");
    // A mono file starts on M.
    let mut mono = snapshot(1);
    mono.source = LoudnessSource::Pair;
    let mut st = AudioState::default();
    assert_eq!(caption(&mut st, &mono), "CH 1 MONO");
    assert_eq!(
        st.view(&mono, -1.0, 0.0).audio.channels[0].route,
        Some(Side::Mono)
    );
    // A whole stereo track keeps its track caption.
    let mut stereo = snapshot(1);
    stereo.tracks = vec![TrackInfo {
        channels: 2,
        layout: "stereo".into(),
    }];
    stereo.channels = vec![quiet(); 2];
    stereo.source = LoudnessSource::Track(0);
    assert_eq!(
        caption(&mut AudioState::default(), &stereo),
        "TRACK 1  \u{2009}  STEREO"
    );
}

fn caption_of(st: &mut AudioState, snap: &AudioSnapshot) -> String {
    st.view(snap, -1.0, 0.0).loudness.source
}

#[test]
fn mono_source_caption_never_reads_ch_1_plus_1() {
    // A mono file starts on M.
    let mut mono = snapshot(1);
    mono.source = LoudnessSource::Pair;
    let mut st = AudioState::default();
    assert_eq!(caption_of(&mut st, &mono), "CH 1 MONO");
    // A 2 channel file: channel 1 goes L, R, M and channel 2 goes R, M, X, so channel 1 alone
    // is on both outputs.
    let mut two = snapshot(2);
    two.source = LoudnessSource::Pair;
    let mut st = AudioState::default();
    let _ = st.view(&two, -1.0, 0.0);
    st.cycle_route(1); // R
    st.cycle_route(1); // M
    st.cycle_route(2); // M
    st.cycle_route(2); // X
    assert_eq!(st.monitor().unwrap().pair(), Some((1, 1)));
    assert_eq!(caption_of(&mut st, &two), "CH 1 MONO");
    // Every route state of a 3 channel file: no caption names one channel twice.
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                let mut snap = snapshot(3);
                snap.source = LoudnessSource::Pair;
                let mut st = AudioState::default();
                let _ = st.view(&snap, -1.0, 0.0);
                for (n, presses) in [(1, a), (2, b), (3, c)] {
                    for _ in 0..presses {
                        st.cycle_route(n);
                    }
                }
                let text = caption_of(&mut st, &snap);
                for n in 1..=3 {
                    assert_ne!(text, format!("CH {n}+{n}"), "routes {a}{b}{c}");
                }
            }
        }
    }
}

#[test]
fn sidebar_names_a_mono_source_once() {
    use anyplay_ui::model::{EventKind, Occurrence, ViewModel};
    use anyplay_ui::panels::alarm_sidebar::occurrence_entry;
    let mut snap = snapshot(1);
    snap.source = LoudnessSource::Pair;
    snap.loudness = Some(Loudness {
        momentary_lufs: -20.0,
        short_term_lufs: -20.0,
        integrated_lufs: -20.0,
        range_lu: 5.0,
        true_peak_dbtp: 0.5,
    });
    let mut st = AudioState::default();
    let view = st.view(&snap, -1.0, 3.0);
    let event = view
        .events
        .iter()
        .find(|e| e.kind == EventKind::TruePeak)
        .expect("a true peak event");
    assert_eq!(event.data.channels, [1], "the mono channel is named once");
    let o = Occurrence {
        kind: EventKind::TruePeak,
        channels: event.data.channels.clone(),
        count: 1,
        first_start: event.start,
        first_end: None,
        peak_db: event.data.peak_db,
        frames: None,
    };
    let entry = occurrence_entry(&ViewModel::default(), &o);
    let data = entry.data.expect("data");
    assert!(data.starts_with("CH 1  \u{2009}  "), "{data}");
    assert!(!data.contains("1+1"), "{data}");
}

// Live clock: one clock for every live time.

use anyplay_app::audio::{LiveClock, TimeOfDay};

/// A fixed time of day, 14:32:05.
struct Fixed(f64);

impl TimeOfDay for Fixed {
    fn seconds(&self) -> f64 {
        self.0
    }
}

const NOON_ISH: f64 = 14.0 * 3600.0 + 32.0 * 60.0 + 5.0;

#[test]
fn live_clock_uses_time_of_day_without_timecode() {
    let mut clock = LiveClock::new(Box::new(Fixed(NOON_ISH)));
    assert!(!clock.is_running());
    clock.start(None);
    assert!(clock.is_running());
    assert_eq!(clock.at_position(0.0), NOON_ISH);
    assert_eq!(clock.at_position(12.5), NOON_ISH + 12.5);
    clock.stop();
    assert!(!clock.is_running());
}

#[test]
fn live_clock_uses_embedded_timecode_when_present() {
    // The source says 01:00:00:00 at the first frame, so the time of day is not used.
    let mut clock = LiveClock::new(Box::new(Fixed(NOON_ISH)));
    clock.start(Some(3600.0));
    assert_eq!(clock.at_position(0.0), 3600.0);
    assert_eq!(clock.at_position(10.0), 3610.0);
}

/// The stream time of the device is far from the time since open.
const DEVICE_START: f64 = 85_002.0;

fn clipped_snapshot(clip_at_stream: f64) -> AudioSnapshot {
    let mut snap = snapshot(1);
    snap.channels[0].clip_pts = Some(clip_at_stream);
    snap.channels[0].highest_db = 0.0;
    snap.events = vec![MeterEvent {
        kind: MeterEventKind::Clip,
        channel: 1,
        start: clip_at_stream,
        end: Some(clip_at_stream + 0.1),
        peak_db: 0.0,
        frames: 3,
    }];
    snap.loudness = Some(Loudness {
        momentary_lufs: -20.0,
        short_term_lufs: -20.0,
        integrated_lufs: -20.0,
        range_lu: 0.0,
        true_peak_dbtp: 1.5,
    });
    snap
}

#[test]
fn clip_time_and_true_peak_time_use_the_same_clock() {
    let mut clock = LiveClock::new(Box::new(Fixed(NOON_ISH)));
    clock.start(None);
    // 12.0 s after the first frame, with the clip 2.0 s after it. The stream time of the device
    // started at 85002 s, which is what put CLIP at 23:36:42 beside TRUE PEAK at 00:00:12.
    clock.anchor(DEVICE_START + 12.0, 12.0);
    let mut snap = clipped_snapshot(DEVICE_START + 2.0);
    clock.localize(&mut snap);

    let mut state = AudioState::default();
    let view = state.view(&snap, -1.0, clock.at_position(12.0));
    let at = |kind: &FaultKind| {
        view.faults
            .iter()
            .find(|f| &f.kind == kind)
            .and_then(|f| f.first_time)
            .unwrap_or_else(|| panic!("{kind:?} in {:?}", view.faults))
    };
    let clip = at(&FaultKind::ChClip(1));
    let peak = at(&FaultKind::TruePeak);
    assert_eq!(clip, NOON_ISH + 2.0);
    assert_eq!(peak, NOON_ISH + 12.0);
    // Both are a time of day, ten seconds apart, and nowhere near the stream time of the device.
    assert_eq!(peak - clip, 10.0);
    assert!(clip < 86_400.0 && peak < 86_400.0);
    // The event ranges that the sidebar lists use the same clock.
    let event = &view.events[0];
    assert_eq!(event.start, NOON_ISH + 2.0);
    assert!((event.end.unwrap() - (NOON_ISH + 2.1)).abs() < 1e-9);
}

#[test]
fn a_stream_time_before_the_anchor_is_unchanged_and_one_before_the_open_is_held() {
    let mut clock = LiveClock::new(Box::new(Fixed(100.0)));
    clock.start(None);
    // Not anchored yet: no conversion is known, so nothing is invented.
    assert_eq!(clock.at_stream(DEVICE_START), DEVICE_START);
    clock.anchor(DEVICE_START + 5.0, 5.0);
    // The first anchor holds.
    clock.anchor(DEVICE_START + 500.0, 6.0);
    assert_eq!(clock.at_stream(DEVICE_START + 1.0), 101.0);
    // A frame stamped before the first frame sits at the first frame.
    assert_eq!(clock.at_stream(DEVICE_START - 3.0), 100.0);
}

#[test]
fn a_stream_time_after_a_source_was_away_keeps_the_clock() {
    let mut clock = LiveClock::new(Box::new(Fixed(100.0)));
    clock.start(None);
    clock.anchor(10.0, 0.0);
    clock.anchor(15.0, 5.0);
    // The source is away for 4 s: the position runs on and the stream time stands still.
    clock.anchor(15.0, 7.0);
    clock.anchor(15.0, 9.0);
    clock.anchor(16.0, 10.0);
    assert_eq!(clock.at_stream(16.0), 110.0);
    // A clip from before the loss keeps its time.
    assert_eq!(clock.at_stream(14.0), 104.0);
}

/// An open session over a fake player with `channels` channels, past its first poll.
type Sent = Rc<RefCell<Vec<AudioCmd>>>;

fn open_fake(channels: usize) -> (Session, Rc<RefCell<AudioSnapshot>>, Sent) {
    let snap = Rc::new(RefCell::new(snapshot(channels)));
    let commands: Rc<RefCell<Vec<AudioCmd>>> = Rc::default();
    let (s2, c2) = (snap.clone(), commands.clone());
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            snap: s2.clone(),
            commands: c2.clone(),
        }) as Box<dyn Player>)
    }));
    s.open(&temp_file("volume"));
    s.poll();
    (s, snap, commands)
}

#[test]
fn volume_fader_sets_the_player_volume() {
    use anyplay_app::audio::volume_percent;
    let (mut s, _, commands) = open_fake(2);
    s.set_volume(-12.0);
    assert_eq!(s.volume_db(), -12.0);
    assert_eq!(commands.borrow().last(), Some(&AudioCmd::SetVolume(-12.0)));
    // mpv takes percent and cubes it into amplitude: -12 dB is 63.1 %, 0 dB is 100 %.
    assert!((volume_percent(-12.0) - 63.096).abs() < 0.01);
    assert_eq!(volume_percent(0.0), 100.0);
    assert!((volume_percent(-6.0) - 79.43).abs() < 0.01);
    assert_eq!(volume_percent(anyplay_ui::model::VOLUME_OFF_DB), 0.0);
    // The view shows the value.
    assert_eq!(s.audio_view(-1.0).audio.volume_db, -12.0);
    // A new file gets a new player at full volume, so the session sends the fader again.
    commands.borrow_mut().clear();
    s.open(&temp_file("volume-again"));
    s.poll();
    assert_eq!(commands.borrow().last(), Some(&AudioCmd::SetVolume(-12.0)));
}

#[test]
fn volume_fader_does_not_move_the_meters() {
    let (mut s, snap, _) = open_fake(2);
    snap.borrow_mut().loudness = Some(anyplay_meters::parse::Loudness {
        momentary_lufs: -23.0,
        short_term_lufs: -23.5,
        integrated_lufs: -24.0,
        true_peak_dbtp: -3.0,
        range_lu: 6.0,
    });
    let before = s.audio_view(-1.0);
    s.set_volume(-30.0);
    s.set_volume(anyplay_ui::model::VOLUME_OFF_DB);
    let after = s.audio_view(-1.0);
    assert_eq!(after.audio.channels, before.audio.channels);
    assert_eq!(after.loudness, before.loudness);
    assert_eq!(after.faults, before.faults);
    assert_ne!(after.audio.volume_db, before.audio.volume_db);
}

#[test]
fn volume_fader_stops_at_zero_db() {
    let (mut s, _, commands) = open_fake(2);
    s.set_volume(6.0);
    assert_eq!(s.volume_db(), 0.0, "no gain above 0 dB");
    assert_eq!(commands.borrow().last(), Some(&AudioCmd::SetVolume(0.0)));
    s.set_volume(-200.0);
    assert_eq!(s.volume_db(), anyplay_ui::model::VOLUME_OFF_DB);
    s.set_volume(f32::NAN);
    assert_eq!(s.volume_db(), 0.0);
    assert_eq!(anyplay_app::audio::volume_percent(12.0), 100.0);
}

#[test]
fn volume_starts_at_zero_db_and_is_not_saved() {
    use anyplay_app::live::Memory;
    use anyplay_app::settings::{Settings, Store};
    let (mut s, _, commands) = open_fake(2);
    assert_eq!(s.volume_db(), 0.0);
    assert_eq!(s.audio_view(-1.0).audio.volume_db, 0.0);
    assert_eq!(anyplay_ui::model::Audio::default().volume_db, 0.0);
    // A player at 0 dB gets no volume command.
    assert!(
        !commands
            .borrow()
            .iter()
            .any(|c| matches!(c, AudioCmd::SetVolume(_)))
    );
    s.set_volume(-20.0);
    let dir = std::env::temp_dir().join(format!("anyplay-volume-{}", std::process::id()));
    let store = Store::new(dir.join("settings.json"));
    store
        .save(&Settings::default(), &Memory::default())
        .unwrap();
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(!text.contains("volume"), "the fader is saved: {text}");
    let _ = std::fs::remove_dir_all(dir);
    // A new session starts at 0 dB again.
    let (s2, _, _) = open_fake(2);
    assert_eq!(s2.volume_db(), 0.0);
}

#[test]
fn reset_clears_solo_mute_and_routes() {
    let (mut s, _, commands) = open_fake(4);
    let start = s.audio_view(-1.0).audio.channels;
    s.toggle_solo(1);
    s.toggle_mute(2);
    s.cycle_route(3);
    let moved = s.audio_view(-1.0).audio.channels;
    assert_ne!(moved, start);
    assert!(moved[0].soloed && moved[1].muted);

    s.reset_meters();
    let back = s.audio_view(-1.0).audio.channels;
    assert!(back.iter().all(|c| !c.soloed && !c.muted));
    assert_eq!(
        back.iter().map(|c| c.route).collect::<Vec<_>>(),
        start.iter().map(|c| c.route).collect::<Vec<_>>()
    );
    // The player gets the default mix, then the meter reset.
    let sent = commands.borrow();
    let monitor = sent
        .iter()
        .rev()
        .find_map(|c| match c {
            AudioCmd::SetMonitor(m) => Some(m.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(monitor, Monitor::default_for(4));
    assert_eq!(sent.last(), Some(&AudioCmd::Reset));
}

#[test]
fn reset_keeps_the_volume() {
    let (mut s, _, commands) = open_fake(2);
    s.set_volume(-12.0);
    s.toggle_mute(1);
    s.reset_meters();
    assert_eq!(s.volume_db(), -12.0);
    assert_eq!(s.audio_view(-1.0).audio.volume_db, -12.0);
    let n = commands
        .borrow()
        .iter()
        .filter(|c| matches!(c, AudioCmd::SetVolume(_)))
        .count();
    assert_eq!(n, 1, "RESET sent a volume command");
}

fn clip_at(snap: &Rc<RefCell<AudioSnapshot>>, channel: u32, t: f64) {
    let mut snap = snap.borrow_mut();
    snap.channels[channel as usize - 1].clip_pts = Some(t);
    snap.events.push(MeterEvent {
        kind: MeterEventKind::Clip,
        channel,
        start: t,
        end: Some(t + 0.1),
        peak_db: 0.0,
        frames: 3,
    });
}

fn clip_alarms(s: &mut Session) -> Vec<FaultKind> {
    s.audio_view(-1.0)
        .faults
        .into_iter()
        .map(|f| f.kind)
        .filter(|k| matches!(k, FaultKind::ChClip(_)))
        .collect()
}

#[test]
fn clear_clip_of_one_channel_clears_its_latch_and_alarm() {
    let (mut s, snap, commands) = open_fake(3);
    clip_at(&snap, 1, 1.0);
    clip_at(&snap, 3, 2.0);
    assert_eq!(
        clip_alarms(&mut s),
        [FaultKind::ChClip(1), FaultKind::ChClip(3)]
    );
    s.clear_clip(Some(1));
    let v = s.audio_view(-1.0);
    assert!(!v.audio.channels[0].clipped && v.audio.channels[2].clipped);
    assert_eq!(clip_alarms(&mut s), [FaultKind::ChClip(3)]);
    assert_eq!(
        commands.borrow().last(),
        Some(&AudioCmd::ClearClip(Some(1)))
    );
}

#[test]
fn clear_clip_with_no_channel_clears_every_latch() {
    let (mut s, snap, commands) = open_fake(3);
    clip_at(&snap, 1, 1.0);
    clip_at(&snap, 2, 2.0);
    let _ = s.audio_view(-1.0);
    s.clear_clip(None);
    assert!(clip_alarms(&mut s).is_empty());
    assert!(s.audio_view(-1.0).audio.channels.iter().all(|c| !c.clipped));
    assert_eq!(commands.borrow().last(), Some(&AudioCmd::ClearClip(None)));
}

#[test]
fn clear_clip_keeps_solo_mute_and_routes() {
    let (mut s, snap, commands) = open_fake(4);
    s.toggle_solo(1);
    s.toggle_mute(2);
    s.cycle_route(3);
    s.set_volume(-12.0);
    clip_at(&snap, 1, 1.0);
    let before = s.audio_view(-1.0).audio.channels;
    s.clear_clip(Some(1));
    s.clear_clip(None);
    let after = s.audio_view(-1.0);
    for (b, a) in before.iter().zip(&after.audio.channels) {
        assert_eq!((b.soloed, b.muted, b.route), (a.soloed, a.muted, a.route));
    }
    assert_eq!(after.audio.volume_db, -12.0);
    // No monitor, reset or volume command goes out after the clears.
    let sent = commands.borrow();
    assert!(
        sent[sent.len() - 2..]
            .iter()
            .all(|c| matches!(c, AudioCmd::ClearClip(_)))
    );
}

#[test]
fn cleared_channel_alarm_leaves_the_sidebar() {
    let (mut s, snap, _) = open_fake(2);
    clip_at(&snap, 1, 1.0);
    clip_at(&snap, 2, 2.0);
    let _ = s.audio_view(-1.0);
    s.clear_clip(Some(2));
    let v = s.audio_view(-1.0);
    // The sidebar lists the faults and the grouped events, so both lose CH 2.
    assert_eq!(
        v.faults.iter().map(|f| f.kind.clone()).collect::<Vec<_>>(),
        [FaultKind::ChClip(1)]
    );
    assert!(v.events.iter().all(|e| e.data.channels != [2]));
    assert!(v.events.iter().any(|e| e.data.channels == [1]));
}

#[test]
fn clip_marks_on_the_timeline_stay_after_a_clear() {
    let (mut s, snap, _) = open_fake(2);
    clip_at(&snap, 1, 1.5);
    clip_at(&snap, 2, 2.5);
    assert!(s.audio_view(-1.0).cleared_clips.is_empty());
    s.clear_clip(Some(1));
    assert_eq!(s.audio_view(-1.0).cleared_clips, [1.5]);
    s.clear_clip(None);
    assert_eq!(s.audio_view(-1.0).cleared_clips, [1.5, 2.5]);
    // RESET clears the audio marks as it always did.
    s.reset_meters();
    assert!(s.audio_view(-1.0).cleared_clips.is_empty());
}

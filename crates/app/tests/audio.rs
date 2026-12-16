use anyplay_app::audio::{AudioCmd, AudioSnapshot, AudioState, MeterSink, TrackInfo, step_meters};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_meters::graph::{Monitor, af_string};
use anyplay_meters::model::ChannelMeter;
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
    assert_eq!(default.pair, (1, 2));
    let base = af(&default, 4);

    let solo3 = st.toggle_solo(3).unwrap();
    assert_eq!(solo3.solo.iter().copied().collect::<Vec<_>>(), vec![3]);
    assert_ne!(af(&solo3, 4), base, "solo changes the mix");
    // Solo replaces the pair: another pair gives the same mix while the set is not empty.
    let other_pair = st.set_pair(3, 4).unwrap();
    assert_eq!(other_pair.pair, (3, 4));
    let mut same = other_pair.clone();
    same.pair = (1, 2);
    assert_eq!(af(&other_pair, 4), af(&same, 4));
    // A second channel joins the set, a repeat press takes one out.
    let solo34 = st.toggle_solo(4).unwrap();
    assert_eq!(solo34.solo.len(), 2);
    st.toggle_solo(3);
    let back = st.toggle_solo(4).unwrap();
    assert!(back.solo.is_empty());
    assert_eq!(
        back.pair,
        (3, 4),
        "the pair plays again once the set is empty"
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
    assert!(st.set_pair(1, 9).is_none());

    // The view shows the sets and the pair.
    st.toggle_solo(2);
    st.toggle_mute(1);
    let v = st.view(&snapshot(4), -1.0, 0.0);
    let ch = &v.audio.channels;
    assert!(ch[1].soloed && !ch[0].soloed);
    assert!(ch[0].muted);
    assert_eq!(ch[2].monitor, Some(Side::Left));
    assert_eq!(ch[3].monitor, Some(Side::Right));
}

#[derive(Default)]
struct Counter {
    updates: u32,
}

impl MeterSink for Counter {
    fn update(&mut self, _now: f64, _pts: Option<f64>) {
        self.updates += 1;
    }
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
    assert_eq!(
        v.faults,
        vec![
            Fault::at(FaultKind::ChNoSignal(3), 1.0),
            Fault::at(FaultKind::ChClip(2), 4.5),
        ]
    );
    assert!(v.audio.channels[1].clipped);
    // The highest peak does not follow the falling bar.
    assert_eq!(v.audio.channels[0].highest_dbfs, -18.0);
    assert!(v.audio.channels[0].hold_dbfs <= v.audio.channels[0].highest_dbfs);
    assert!(v.audio.channels[2].silent);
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
        "TRACK 1 · 5.1"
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
            .contains(&Fault::new(FaultKind::MoreThan32Channels))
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
        self.commands.borrow_mut().push(cmd);
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-audio-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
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
        .file_view(false)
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
        s.file_view(false)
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
    assert!(vm.audio.channels[6].silent);
    assert!(
        vm.faults
            .iter()
            .any(|f| f.kind == FaultKind::ChNoSignal(7) && f.first_time.is_some()),
        "{:?}",
        vm.faults
    );
    // A runner that stalls can drop a frame of the file's video; that is not a meter fault.
    let others: Vec<_> = vm
        .faults
        .iter()
        .filter(|f| f.kind != FaultKind::DroppedFrames)
        .map(|f| f.kind.clone())
        .collect();
    assert_eq!(
        others,
        [FaultKind::ChNoSignal(7)],
        "only channel 7 is a fault: {:?}",
        vm.faults
    );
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
    use anyplay_meters::graph::{AudioTrack, loudness_source};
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
    // MONITOR mode: the new pair moves the caption and the source with it.
    let m = st.set_pair(3, 4).unwrap();
    snap.source = loudness_source(m.pair, &tracks);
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
        "TRACK 1 · STEREO"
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
    use anyplay_meters::model::{MeterEvent, MeterEventKind};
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
    assert_eq!(
        v.uncounted,
        vec![(EventKind::Clip, 2, 5), (EventKind::NoSignal, 1, 3)]
    );
}

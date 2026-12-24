//! The active audio track: the default rule, the list and key T, the track lists for the tap and
//! the scan, the reset on a change, ANALYZE on the active track and the AUDIO cell (SPEC 6.1).

use anyplay_app::audio::{AudioCmd, AudioSnapshot, AudioState, TrackInfo};
use anyplay_app::audio_track::{
    self, ActiveTracks, REFILL_SEEK, Refused, TrackFacts, choices, default_track, next,
    plan_switch, tracks_for,
};
use anyplay_app::info::{self, Facts};
use anyplay_app::keys::{self, Binding, NONE};
use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_app::transport::TransportState;
use anyplay_jobs::CancelToken;
use anyplay_meters::graph::{AudioTrack, Route, af_string};
use anyplay_meters::model::{ChannelMeter, MeterEvent, MeterEventKind};
use anyplay_meters::parse::{Loudness, LoudnessSource};
use anyplay_meters::scan::{LoudnessScan, ScanError, ScanOutcome};
use anyplay_probe::{MediaInfo, PacketScan, ProbeError, parse_ffprobe};
use anyplay_ui::action::Action;
use anyplay_ui::labels;
use anyplay_ui::model::{ActiveTrack, EventKind, FactId, FactValue, Job};
use eframe::egui::Key;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// ---------- media ----------

/// One audio stream: channels, language, title, default, forced.
fn stream(i: usize, ch: u32, lang: Option<&str>, title: Option<&str>, default: bool) -> String {
    let layout = match ch {
        1 => "\"channel_layout\":\"mono\",",
        2 => "\"channel_layout\":\"stereo\",",
        _ => "",
    };
    let mut tags = Vec::new();
    if let Some(l) = lang {
        tags.push(format!("\"language\":\"{l}\""));
    }
    if let Some(t) = title {
        tags.push(format!("\"title\":\"{t}\""));
    }
    format!(
        r#"{{"index":{i},"codec_type":"audio","codec_name":"pcm_s24le","sample_rate":"48000",
        "channels":{ch},{layout}"bits_per_sample":24,
        "disposition":{{"default":{},"forced":0}},"tags":{{{}}}}}"#,
        u8::from(default),
        tags.join(",")
    )
}

fn media_of(streams: &[String]) -> MediaInfo {
    parse_ffprobe(&format!(
        r#"{{"streams":[{}],"format":{{"format_name":"matroska,webm","duration":"100.0"}}}}"#,
        streams.join(",")
    ))
    .unwrap()
}

/// Track 1 English stereo (default), track 2 French stereo.
fn two_langs() -> MediaInfo {
    media_of(&[
        stream(0, 2, Some("eng"), Some("English"), true),
        stream(1, 2, Some("fre"), Some("Francais"), false),
    ])
}

fn monos(n: usize) -> MediaInfo {
    let s: Vec<String> = (0..n).map(|i| stream(i, 1, None, None, false)).collect();
    media_of(&s)
}

fn facts(chs: &[u32], default: &[bool]) -> Vec<TrackFacts> {
    chs.iter()
        .zip(default)
        .map(|(&channels, &default)| TrackFacts { channels, default })
        .collect()
}

fn all_tracks(chs: &[u32]) -> Vec<AudioTrack> {
    chs.iter()
        .enumerate()
        .map(|(i, &channels)| AudioTrack {
            aid: i as u32 + 1,
            channels,
            standard_layout: channels == 2,
        })
        .collect()
}

// ---------- fakes ----------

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

fn snap_of(chs: &[u32], shown: u32) -> AudioSnapshot {
    AudioSnapshot {
        tracks: chs
            .iter()
            .map(|&c| TrackInfo {
                channels: c,
                layout: if c == 2 { "stereo" } else { "mono" }.into(),
            })
            .collect(),
        channels: vec![quiet(); shown as usize],
        channels_not_shown: 0,
        events: Vec::new(),
        uncounted_events: Vec::new(),
        loudness: None,
        source: LoudnessSource::Pair,
    }
}

type Shared<T> = Rc<RefCell<T>>;

#[derive(Clone)]
struct Fake {
    snap: Shared<AudioSnapshot>,
    commands: Shared<Vec<AudioCmd>>,
    transport: Shared<TransportState>,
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
    fn transport(&self) -> TransportState {
        *self.transport.borrow()
    }
    fn audio(&self) -> Option<AudioSnapshot> {
        Some(self.snap.borrow().clone())
    }
    fn audio_command(&mut self, cmd: AudioCmd) {
        self.commands.borrow_mut().push(cmd);
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

/// The header probe gives `media`; the loudness scan records its job and, with `hold`, runs
/// until it is cancelled.
struct FakeTools {
    media: MediaInfo,
    jobs: Mutex<Vec<LoudnessJob>>,
    hold: AtomicBool,
}

impl Tools for FakeTools {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        Ok(self.media.clone())
    }
    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        Err(ProbeError::ToolNotFound { tried: Vec::new() })
    }
    fn loudness(
        &self,
        job: &LoudnessJob,
        cancel: &CancelToken,
        _: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        self.jobs.lock().unwrap().push(job.clone());
        while self.hold.load(Ordering::SeqCst) && !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(ScanOutcome::Done(LoudnessScan {
            channels: Vec::new(),
            sources: Vec::new(),
            clips: Vec::new(),
            clips_truncated: false,
            channels_not_shown: 0,
            series: Default::default(),
        }))
    }
}

struct Rig {
    s: Session,
    fake: Fake,
    tools: Arc<FakeTools>,
}

impl Rig {
    fn cmds(&self) -> Vec<AudioCmd> {
        self.fake.commands.borrow().clone()
    }
    fn tracks_sent(&self) -> Vec<ActiveTrack> {
        self.cmds()
            .into_iter()
            .filter_map(|c| match c {
                AudioCmd::SetTrack(p) => Some(p),
                _ => None,
            })
            .collect()
    }
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "anyplay-audio-tracks-{}-{name}",
        std::process::id()
    ));
    std::fs::write(&p, b"x").unwrap();
    p
}

fn open(media: MediaInfo, name: &str) -> Rig {
    let chs: Vec<u32> = media
        .audio_tracks()
        .filter_map(|t| t.audio())
        .map(|a| a.channels)
        .collect();
    let fake = Fake {
        snap: Rc::new(RefCell::new(snap_of(&chs, chs.iter().sum()))),
        commands: Rc::default(),
        transport: Rc::new(RefCell::new(TransportState {
            position: 12.5,
            duration: 100.0,
            ..TransportState::default()
        })),
    };
    let tools = Arc::new(FakeTools {
        media,
        jobs: Mutex::default(),
        hold: AtomicBool::new(false),
    });
    let f2 = fake.clone();
    let mut s = Session::with_tools(
        Box::new(move || Ok(Box::new(f2.clone()) as Box<dyn Player>)),
        tools.clone(),
        None,
    );
    s.open(&temp_file(name));
    let end = Instant::now() + Duration::from_secs(5);
    while s.media().is_none() {
        s.poll();
        assert!(Instant::now() < end, "no probe result");
        std::thread::sleep(Duration::from_millis(2));
    }
    s.poll();
    Rig { s, fake, tools }
}

/// The player restarts the tap on the new track: one stereo track of the pair.
fn play_one_stereo(rig: &Rig) {
    let mut snap = rig.fake.snap.borrow_mut();
    snap.channels = vec![quiet(); 2];
}

fn finished(s: &mut Session) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        s.poll();
        if !matches!(s.file_view(false).job, Job::Running { .. }) {
            s.poll();
            return;
        }
        assert!(Instant::now() < end, "timed out waiting for the jobs");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ---------- the rule, the list, the key ----------

#[test]
fn default_track_is_the_default_flag_else_first() {
    assert_eq!(
        default_track(&facts(&[2, 2, 2], &[false, true, true])),
        Some(ActiveTrack::Track(2)),
        "the first of several default tracks"
    );
    assert_eq!(
        default_track(&facts(&[2, 2], &[false, false])),
        Some(ActiveTrack::Track(1))
    );
    assert_eq!(
        default_track(&facts(&[6], &[false])),
        Some(ActiveTrack::Track(1))
    );
    assert_eq!(default_track(&[]), None);
    // At open the session picks it and tells the player.
    let rig = open(two_langs(), "default");
    assert_eq!(rig.s.active_track(), Some(ActiveTrack::Track(1)));
    assert_eq!(rig.tracks_sent(), [ActiveTrack::Track(1)]);
}

#[test]
fn all_mono_tracks_default_to_all_tracks() {
    assert_eq!(
        default_track(&facts(&[1, 1, 1, 1], &[true, false, false, false])),
        Some(ActiveTrack::All)
    );
    assert_eq!(
        default_track(&facts(&[1], &[false])),
        Some(ActiveTrack::Track(1)),
        "one mono track is a track"
    );
    // A stereo track among mono tracks is not the many-mono case.
    assert_eq!(
        default_track(&facts(&[1, 2, 1], &[false, false, false])),
        Some(ActiveTrack::Track(1))
    );
    let rig = open(monos(16), "mono16");
    assert_eq!(rig.s.active_track(), Some(ActiveTrack::All));
}

#[test]
fn all_tracks_exists_only_with_two_or_more_tracks() {
    assert!(choices(0).is_empty());
    assert!(choices(1).is_empty(), "one track has no list");
    assert_eq!(
        choices(2),
        [
            ActiveTrack::Track(1),
            ActiveTrack::Track(2),
            ActiveTrack::All
        ]
    );
    let mut one = ActiveTracks::for_file(&facts(&[2], &[false]));
    assert_eq!(
        one.set(ActiveTrack::All, false, false),
        Err(Refused::NotAChoice)
    );
}

#[test]
fn next_track_cycles_tracks_then_all_tracks() {
    let mut seen = Vec::new();
    let mut at = Some(ActiveTrack::Track(1));
    for _ in 0..4 {
        at = next(at, 3);
        seen.push(at.unwrap());
    }
    assert_eq!(
        seen,
        [
            ActiveTrack::Track(2),
            ActiveTrack::Track(3),
            ActiveTrack::All,
            ActiveTrack::Track(1)
        ]
    );
    assert_eq!(next(None, 1), None);
}

#[test]
fn track_list_for_the_tap_has_one_track_or_all() {
    let all = all_tracks(&[2, 2, 6]);
    assert_eq!(
        tracks_for(&all, Some(ActiveTrack::Track(2))),
        [all[1]],
        "the aid stays, so the graph's input is [aid2]"
    );
    assert_eq!(tracks_for(&all, Some(ActiveTrack::All)), all);
    assert_eq!(tracks_for(&all, None), all, "before the probe: as today");
    let plan = plan_switch(true, &all, ActiveTrack::Track(3), false);
    assert_eq!(plan.restart_tap, Some(vec![all[2]]));
    assert_eq!(plan.aid, None, "lavfi-complex picks the sound, not aid");
}

#[test]
fn track_list_for_the_scan_matches_the_active_track() {
    let mut rig = open(two_langs(), "scan");
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    rig.s.measure_file();
    finished(&mut rig.s);
    let jobs = rig.tools.jobs.lock().unwrap().clone();
    let tap = tracks_for(
        &anyplay_app::measure::audio_tracks(rig.s.media().unwrap()),
        rig.s.active_track(),
    );
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].tracks, tap);
    assert_eq!(jobs[0].tracks.len(), 1);
    assert_eq!(jobs[0].tracks[0].aid, 2);
}

// ---------- MONITOR ----------

#[test]
fn monitor_routes_cross_tracks_with_all_tracks() {
    // 16 mono tracks, ALL TRACKS: channel 14 (track 14) goes to L next to channel 1.
    let mut st = AudioState::default();
    st.set_active(Some(ActiveTrack::All));
    let snap = snap_of(&[1; 16], 16);
    let v = st.view(&snap, -1.0, 0.0);
    assert_eq!(v.audio.channels.len(), 16);
    let mut m = None;
    while st.monitor().unwrap().route(14) != Route::Left {
        m = st.cycle_route(14);
    }
    let m = m.unwrap();
    assert_eq!(m.route(1), Route::Left);
    assert_eq!(m.route(14), Route::Left);
    let af = af_string(&m, 16, None);
    assert!(af.contains("c13"), "the pan takes channel 14 (c13): {af}");
}

#[test]
fn monitor_with_one_track_routes_only_that_track() {
    let mut st = AudioState::default();
    st.set_active(Some(ActiveTrack::Track(2)));
    // The tap runs on track 2 only: two channels, numbered from 1.
    let snap = snap_of(&[2, 2], 2);
    let v = st.view(&snap, -1.0, 0.0);
    assert_eq!(v.audio.channels.len(), 2);
    assert_eq!(v.audio.tracks.len(), 1);
    assert_eq!(v.audio.tracks[0].number, 2);
    assert!(st.cycle_route(2).is_some());
    assert!(
        st.cycle_route(3).is_none(),
        "track 1's channels are not in the mix"
    );
}

// ---------- the reset on a change ----------

#[test]
fn track_change_resets_meters_peaks_and_holds() {
    let mut rig = open(two_langs(), "reset");
    play_one_stereo(&rig);
    let _ = rig.s.audio_view(-1.0);
    assert!(rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap());
    // The player gets the new track; the tap starts again, so its model is new.
    assert_eq!(
        rig.tracks_sent(),
        [ActiveTrack::Track(1), ActiveTrack::Track(2)]
    );
    // The new tap has its own meter model, with the channel count of the new track.
    {
        let mut snap = rig.fake.snap.borrow_mut();
        snap.channels = vec![
            ChannelMeter {
                bar_db: f32::NEG_INFINITY,
                rms_db: f32::NEG_INFINITY,
                hold_db: f32::NEG_INFINITY,
                highest_db: f32::NEG_INFINITY,
                ..quiet()
            };
            2
        ];
    }
    let v = rig.s.audio_view(-1.0);
    assert_eq!(v.audio.channels.len(), 2);
    assert!(
        v.audio
            .channels
            .iter()
            .all(|c| c.highest_dbfs == f32::NEG_INFINITY && !c.clipped && !c.silent)
    );
    assert_eq!(v.audio.tracks[0].number, 2);
    // A second press on the active track changes nothing.
    assert_eq!(rig.s.pick_audio_track(ActiveTrack::Track(2)), Ok(false));
    assert_eq!(rig.tracks_sent().len(), 2);
}

#[test]
fn track_change_resets_integrated_and_counts_from_the_playhead() {
    let mut rig = open(two_langs(), "integrated");
    play_one_stereo(&rig);
    rig.fake.transport.borrow_mut().position = 3.0;
    let _ = rig.s.audio_view(-1.0);
    rig.fake.transport.borrow_mut().position = 40.0;
    let _ = rig.s.audio_view(-1.0);
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    let v = rig.s.audio_view(-1.0);
    assert_eq!(v.loudness.counted_from, Some(40.0));
    assert_eq!(v.loudness.integrated_lufs, None);
}

#[test]
fn track_change_shows_no_momentary_value_until_the_window_fills() {
    let mut st = AudioState::default();
    st.set_active(Some(ActiveTrack::Track(1)));
    let mut snap = snap_of(&[2, 2], 2);
    // The new tap's first numbers can still be of the old track: none may show.
    snap.loudness = Some(Loudness {
        momentary_lufs: -20.0,
        short_term_lufs: -21.0,
        integrated_lufs: -22.0,
        range_lu: 3.0,
        true_peak_dbtp: -6.0,
    });
    st.change_track(ActiveTrack::Track(2), 10.0);
    let l = st.view(&snap, -1.0, 10.2).loudness;
    assert_eq!(
        (l.momentary_lufs, l.short_term_lufs, l.integrated_lufs),
        (None, None, None)
    );
    let l = st.view(&snap, -1.0, 10.5).loudness;
    assert_eq!(l.momentary_lufs, Some(-20.0));
    assert_eq!(l.short_term_lufs, None, "3 s window not full");
    let l = st.view(&snap, -1.0, 13.1).loudness;
    assert_eq!(l.short_term_lufs, Some(-21.0));
}

#[test]
fn track_change_resets_routes_to_the_default_for_the_new_channels() {
    let mut rig = open(
        media_of(&[
            stream(0, 2, None, None, true),
            stream(1, 1, None, None, false),
        ]),
        "routes",
    );
    play_one_stereo(&rig);
    let _ = rig.s.audio_view(-1.0);
    rig.s.cycle_route(1);
    assert_ne!(rig.s.audio.monitor().unwrap().route(1), Route::Left);
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    rig.fake.snap.borrow_mut().channels = vec![quiet(); 1];
    let _ = rig.s.audio_view(-1.0);
    let m = rig.s.audio.monitor().unwrap();
    assert_eq!(m.route(1), Route::Mono, "a mono track goes to M");
    assert_eq!(m.routes.len(), 1);
    // Back to the stereo track: L and R, not the old patch.
    rig.s.pick_audio_track(ActiveTrack::Track(1)).unwrap();
    play_one_stereo(&rig);
    let _ = rig.s.audio_view(-1.0);
    let m = rig.s.audio.monitor().unwrap();
    assert_eq!((m.route(1), m.route(2)), (Route::Left, Route::Right));
}

#[test]
fn track_change_clears_mute_and_solo_and_keeps_the_mode() {
    let mut rig = open(two_langs(), "mute");
    play_one_stereo(&rig);
    let _ = rig.s.audio_view(-1.0);
    rig.s.toggle_solo(1);
    rig.s.toggle_mute(2);
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    let v = rig.s.audio_view(-1.0);
    assert!(v.audio.channels.iter().all(|c| !c.muted && !c.soloed));
    let m = rig.s.audio.monitor().unwrap();
    assert!(m.solo.is_empty() && m.mute.is_empty());
    // RESET and the fader are the operator's: a track change sends neither.
    assert!(
        !rig.cmds()
            .iter()
            .any(|c| matches!(c, AudioCmd::Reset | AudioCmd::SetVolume(_)))
    );
}

#[test]
fn track_change_keeps_the_playhead_and_the_pause_state() {
    let mut rig = open(two_langs(), "playhead");
    let before = rig.s.transport();
    let sent = rig.cmds().len();
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    // The session sends only the track: no transport command, no seek of its own.
    assert_eq!(
        rig.cmds()[sent..],
        [AudioCmd::SetTrack(ActiveTrack::Track(2))]
    );
    assert_eq!(rig.s.transport(), before);
    // While paused the player seeks to the same time so the new audio shows at once.
    let all = all_tracks(&[2, 2]);
    assert!(plan_switch(true, &all, ActiveTrack::Track(2), true).refill_seek);
    assert!(!plan_switch(true, &all, ActiveTrack::Track(2), false).refill_seek);
    assert_eq!(REFILL_SEEK, ["seek", "0", "relative+exact"]);
}

#[test]
fn track_change_keeps_the_fault_record() {
    let mut rig = open(two_langs(), "record");
    play_one_stereo(&rig);
    rig.fake.snap.borrow_mut().events = vec![MeterEvent {
        kind: MeterEventKind::Clip,
        channel: 1,
        start: 5.0,
        end: Some(5.1),
        peak_db: 0.0,
        frames: 3,
    }];
    let v = rig.s.audio_view(-1.0);
    assert_eq!(v.events.len(), 1);
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    // The new tap has no events of its own.
    rig.fake.snap.borrow_mut().events.clear();
    let v = rig.s.audio_view(-1.0);
    assert!(
        v.events
            .iter()
            .any(|e| e.kind == EventKind::Clip && e.start == 5.0),
        "the clip of track 1 stays in the record"
    );
    // The live alarm is of the new set: no channel latch.
    assert!(v.audio.channels.iter().all(|c| !c.clipped));
}

#[test]
fn track_change_without_a_tap_sets_aid() {
    let all = all_tracks(&[2, 2]);
    let plan = plan_switch(false, &all, ActiveTrack::Track(2), false);
    assert_eq!(plan.restart_tap, None);
    assert_eq!(plan.aid.as_deref(), Some("2"));
    let plan = plan_switch(false, &all, ActiveTrack::All, false);
    assert_eq!(plan.aid.as_deref(), Some("auto"));
}

#[test]
fn track_change_is_refused_while_a_job_runs() {
    let mut rig = open(two_langs(), "job");
    rig.tools.hold.store(true, Ordering::SeqCst);
    rig.s.measure_file();
    let end = Instant::now() + Duration::from_secs(5);
    while rig.tools.jobs.lock().unwrap().is_empty() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        rig.s.pick_audio_track(ActiveTrack::Track(2)),
        Err(Refused::JobRunning)
    );
    assert_eq!(rig.s.next_audio_track(), Err(Refused::JobRunning));
    assert_eq!(rig.s.active_track(), Some(ActiveTrack::Track(1)));
    rig.tools.hold.store(false, Ordering::SeqCst);
    finished(&mut rig.s);
    assert_eq!(rig.s.pick_audio_track(ActiveTrack::Track(2)), Ok(true));
}

// ---------- ANALYZE ----------

#[test]
fn analyze_file_runs_on_the_active_track() {
    let mut rig = open(monos(4), "analyze-all");
    rig.s.measure_file();
    finished(&mut rig.s);
    assert_eq!(
        rig.tools.jobs.lock().unwrap()[0].tracks.len(),
        4,
        "ALL TRACKS"
    );
    rig.s.pick_audio_track(ActiveTrack::Track(3)).unwrap();
    rig.s.measure_file();
    finished(&mut rig.s);
    let jobs = rig.tools.jobs.lock().unwrap().clone();
    assert_eq!(jobs[1].tracks.len(), 1);
    assert_eq!(jobs[1].tracks[0].aid, 3);
}

#[test]
fn analyze_results_name_the_track() {
    let mut rig = open(two_langs(), "analyze-name");
    rig.s.measure_file();
    finished(&mut rig.s);
    assert_eq!(
        rig.s.file_view(false).analyzed_track.as_deref(),
        Some("TRACK 1")
    );
    let mut rig = open(monos(4), "analyze-name-all");
    rig.s.measure_file();
    finished(&mut rig.s);
    assert_eq!(
        rig.s.file_view(false).analyzed_track.as_deref(),
        Some(labels::ALL_TRACKS)
    );
    assert_eq!(
        labels::analyzed_track("TRACK 2", None),
        "ANALYZED  \u{2009}  TRACK 2"
    );
}

#[test]
fn analyze_range_caption_names_the_track_and_the_range() {
    assert_eq!(
        labels::analyzed_track("TRACK 2", Some(("01:10:00:00", "01:20:00:00"))),
        "ANALYZED  \u{2009}  TRACK 2  \u{2009}  IN 01:10:00:00 TO OUT 01:20:00:00"
    );
    let mut rig = open(two_langs(), "analyze-range");
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    rig.s.range_action(&Action::SetIn(20.0));
    rig.s.range_action(&Action::SetOut(50.0));
    rig.s.measure_range();
    finished(&mut rig.s);
    let fv = rig.s.file_view(false);
    assert_eq!(fv.analyzed_track.as_deref(), Some("TRACK 2"));
    assert_eq!(fv.analyzed_range, Some((20.0, 50.0)));
}

#[test]
fn old_results_keep_the_caption_of_the_analyzed_track() {
    let mut rig = open(two_langs(), "old-results");
    rig.s.measure_file();
    finished(&mut rig.s);
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    assert_eq!(
        rig.s.file_view(false).analyzed_track.as_deref(),
        Some("TRACK 1"),
        "the results are of track 1 and say so"
    );
}

#[test]
fn track_choice_is_not_saved_in_the_settings_file() {
    use anyplay_app::settings::{Settings, Store};
    let dir = std::env::temp_dir().join(format!("anyplay-tracks-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::new(dir.join("settings.json"));
    let mut rig = open(two_langs(), "settings");
    rig.s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    let (settings, memory) = store.load();
    store.save(&settings, &memory).unwrap();
    let text = std::fs::read_to_string(store.path())
        .unwrap()
        .to_lowercase();
    assert!(!text.contains("track"), "{text}");
    let _: Settings = settings;
    // A new open picks the default again.
    rig.s.open(&temp_file("settings"));
    let end = Instant::now() + Duration::from_secs(5);
    while rig.s.media().is_none() {
        rig.s.poll();
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(rig.s.active_track(), Some(ActiveTrack::Track(1)));
}

// ---------- key T ----------

#[test]
fn audio_track_key_cycles_tracks() {
    let table = keys::table();
    let bound: Vec<_> = table
        .iter()
        .filter(|(k, m, _)| *k == Key::T && *m == NONE)
        .map(|(_, _, b)| b.clone())
        .collect();
    assert_eq!(bound, [Binding::Action(Action::NextAudioTrack)]);
    assert!(
        keys::shortcut_rows()
            .iter()
            .any(|r| r.what == labels::NEXT_AUDIO_TRACK)
    );
    let mut rig = open(two_langs(), "key");
    for _ in 0..3 {
        rig.s.next_audio_track().unwrap();
    }
    assert_eq!(
        rig.tracks_sent(),
        [
            ActiveTrack::Track(1),
            ActiveTrack::Track(2),
            ActiveTrack::All,
            ActiveTrack::Track(1)
        ]
    );
}

#[test]
fn audio_track_key_does_nothing_with_one_track() {
    let mut rig = open(media_of(&[stream(0, 2, None, None, false)]), "key-one");
    let before = rig.cmds();
    assert_eq!(rig.s.next_audio_track(), Err(Refused::NotAChoice));
    assert_eq!(rig.cmds(), before);
    assert_eq!(rig.s.active_track(), Some(ActiveTrack::Track(1)));
    assert!(rig.s.audio_view(-1.0).audio.track_choices.is_empty());
}

// ---------- the AUDIO cell ----------

fn audio_cell(media: &MediaInfo, active: Option<ActiveTrack>) -> (String, Vec<String>) {
    let strip = info::fact_strip(&Facts {
        media: Some(media),
        active_track: active,
        ..Facts::default()
    });
    let cell = strip.cell(FactId::Audio);
    let value = match cell.value {
        FactValue::Text(t) => t,
        other => panic!("{other:?}"),
    };
    (value, cell.tags.into_iter().map(|t| t.text).collect())
}

#[test]
fn fact_strip_audio_tag_shows_track_count() {
    let (_, tags) = audio_cell(&two_langs(), Some(ActiveTrack::Track(1)));
    assert_eq!(tags, ["2 TRACKS"]);
    let (_, tags) = audio_cell(&monos(16), Some(ActiveTrack::All));
    assert_eq!(tags, ["16 TRACKS"]);
}

#[test]
fn fact_strip_audio_value_names_the_active_track() {
    let (value, _) = audio_cell(&two_langs(), Some(ActiveTrack::Track(2)));
    assert_eq!(value, "T2  \u{2009}  2 CH 48 kHz");
}

#[test]
fn fact_strip_audio_value_names_all_tracks() {
    let (value, _) = audio_cell(&monos(16), Some(ActiveTrack::All));
    assert_eq!(value, "ALL  \u{2009}  16 CH 48 kHz");
}

#[test]
fn fact_strip_audio_has_no_tag_with_one_track() {
    let one = media_of(&[stream(0, 2, None, None, false)]);
    let (value, tags) = audio_cell(&one, Some(ActiveTrack::Track(1)));
    assert_eq!(value, "2 CH 48 kHz 24 bit");
    assert!(tags.is_empty());
    let none = media_of(&[]);
    let (value, tags) = audio_cell(&none, None);
    assert_eq!(value, labels::NO_AUDIO);
    assert!(tags.is_empty());
}

#[test]
fn fact_strip_audio_value_fits_the_cell() {
    // The separator draws as one narrow rule, so it counts as one character.
    for (media, pick) in [
        (monos(16), ActiveTrack::All),
        (monos(16), ActiveTrack::Track(16)),
        (two_langs(), ActiveTrack::Track(2)),
    ] {
        let (value, _) = audio_cell(&media, Some(pick));
        let shown = value.replace(labels::SEPARATOR, "|");
        assert!(shown.chars().count() <= 18, "{shown:?} is too long");
    }
}

#[test]
fn loudness_caption_follows_the_active_track() {
    let mut st = AudioState::default();
    st.set_active(Some(ActiveTrack::Track(2)));
    let mut snap = snap_of(&[2, 2], 2);
    // The tap of one track names its only loudness stage 0.
    snap.source = LoudnessSource::Track(0);
    let v = st.view(&snap, -1.0, 0.0);
    assert_eq!(v.loudness.source, "TRACK 2  \u{2009}  STEREO");
    st.change_track(ActiveTrack::Track(1), 0.0);
    let v = st.view(&snap, -1.0, 0.0);
    assert_eq!(v.loudness.source, "TRACK 1  \u{2009}  STEREO");
    // The AUDIO TRACK list rows name the tracks with title and channels.
    let choices = audio_track::track_choices(&two_langs());
    let texts: Vec<_> = choices.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "TRACK 1  \u{2009}  ENGLISH  \u{2009}  2 CH",
            "TRACK 2  \u{2009}  FRANCAIS  \u{2009}  2 CH",
            "ALL TRACKS"
        ]
    );
}

// ---------- long: a real core and the generated samples ----------

fn sample(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(p.exists(), "run `cargo xtask gen-media` first: {name}");
    p
}

fn real_open(name: &str) -> Session {
    use anyplay_app::session::State;
    let mut s = Session::with_tools(
        Box::new(|| {
            anyplay_app::mpv_player::MpvPlayer::headless(&anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
        Arc::new(anyplay_app::measure::RealTools::locate(None)),
        None,
    );
    s.open(&sample(name));
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) || s.media().is_none() {
        assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", s.state());
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    s
}

/// Plays for `secs` and returns the view model.
fn play_for(s: &mut Session, secs: f64) -> anyplay_ui::model::ViewModel {
    use anyplay_app::transport::Cmd;
    let t0 = Instant::now();
    if !s.transport().playing {
        s.command(Cmd::Play, 0.0);
    }
    while t0.elapsed() < Duration::from_secs_f64(secs) {
        s.poll();
        s.tick(t0.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(8));
    }
    anyplay_app::app::view_model(s, false)
}

fn close(mut s: Session) {
    s.close();
    s.wait_released(Duration::from_secs(2));
}

#[test]
#[ignore = "long"]
fn two_language_mkv_lists_both_tracks() {
    let mut s = real_open("audio_two_langs.mkv");
    let tracks: Vec<_> = s.media().unwrap().audio_tracks().cloned().collect();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].title(), Some("English"));
    assert_eq!(tracks[1].title(), Some("Francais"));
    let vm = anyplay_app::app::view_model(&mut s, false);
    assert_eq!(vm.tabs.audio.tracks.len(), 2);
    assert_eq!(vm.audio.track_choices.len(), 3);
    close(s);
}

#[test]
#[ignore = "long"]
fn two_language_mkv_defaults_to_the_default_track() {
    let s = real_open("audio_two_langs.mkv");
    assert_eq!(s.active_track(), Some(ActiveTrack::Track(1)));
    close(s);
}

#[test]
#[ignore = "long"]
fn two_language_mkv_plays_the_chosen_track() {
    let mut s = real_open("audio_two_langs.mkv");
    let vm = play_for(&mut s, 2.0);
    let first = vm.audio.channels[0].highest_dbfs;
    assert!((first + 20.0).abs() < 1.5, "track 1 is -20 dBFS: {first}");
    s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    let vm = play_for(&mut s, 3.0);
    assert_eq!(vm.audio.channels.len(), 2);
    let second = vm.audio.channels[0].highest_dbfs;
    assert!((second + 30.0).abs() < 1.5, "track 2 is -30 dBFS: {second}");
    close(s);
}

#[test]
#[ignore = "long"]
fn untagged_mkv_reads_undefined() {
    let s = real_open("audio_untagged.mkv");
    for t in s.media().unwrap().audio_tracks() {
        assert_eq!(t.language(), anyplay_probe::Language::Undefined);
    }
    close(s);
}

#[test]
#[ignore = "long"]
fn forced_flag_is_read_from_the_file() {
    let s = real_open("audio_forced.mkv");
    let flags: Vec<_> = s
        .media()
        .unwrap()
        .audio_tracks()
        .map(|t| t.flags())
        .collect();
    assert!(flags[0].default && !flags[0].forced);
    assert!(flags[1].forced);
    close(s);
}

#[test]
#[ignore = "long"]
fn mono12_mov_lists_a_group_and_plays_all_tracks() {
    let mut s = real_open("audio_mono12.mov");
    assert_eq!(s.active_track(), Some(ActiveTrack::All));
    let vm = play_for(&mut s, 1.5);
    assert_eq!(vm.tabs.audio.groups.len(), 1);
    assert_eq!(
        (vm.tabs.audio.groups[0].first, vm.tabs.audio.groups[0].last),
        (0, 11)
    );
    assert_eq!(vm.audio.channels.len(), 12);
    assert!(vm.audio.channels.iter().all(|c| !c.silent));
    close(s);
}

#[test]
#[ignore = "long"]
fn mono16_mxf_routes_a_track_14_channel_to_l() {
    let mut s = real_open("mono16_one_silent.mxf");
    assert_eq!(s.active_track(), Some(ActiveTrack::All));
    let _ = play_for(&mut s, 0.5);
    while s.audio.monitor().unwrap().route(14) != Route::Left {
        s.cycle_route(14);
    }
    let vm = play_for(&mut s, 1.5);
    let af = s.player_ref().and_then(|p| p.audio_filter()).unwrap();
    assert!(af.contains("c13"), "mpv's af routes channel 14: {af}");
    let ch14 = &vm.audio.channels[13];
    assert!(ch14.highest_dbfs > -60.0 && !ch14.silent, "{ch14:?}");
    assert_eq!(ch14.route, Some(anyplay_ui::model::Side::Left));
    close(s);
}

#[test]
#[ignore = "long"]
fn track_change_during_a_play_resets_integrated_loudness() {
    let mut s = real_open("audio_two_langs.mkv");
    let vm = play_for(&mut s, 2.5);
    assert!(vm.loudness.integrated_lufs.is_some());
    let at = s.transport().position;
    s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    let vm = anyplay_app::app::view_model(&mut s, false);
    assert_eq!(vm.loudness.integrated_lufs, None);
    let from = vm.loudness.counted_from.unwrap();
    assert!(
        (from - at).abs() < 0.5,
        "counts from {from}, change at {at}"
    );
    let vm = play_for(&mut s, 3.5);
    let i = vm.loudness.integrated_lufs.expect("track 2 counts again");
    assert!(i < -25.0, "the -30 dBFS track: {i}");
    close(s);
}

#[test]
#[ignore = "long"]
fn analyze_names_the_track_it_analyzed() {
    let mut s = real_open("audio_two_langs.mkv");
    s.pick_audio_track(ActiveTrack::Track(2)).unwrap();
    s.measure_file();
    finished(&mut s);
    let vm = anyplay_app::app::view_model(&mut s, false);
    assert_eq!(vm.analyzed_track.as_deref(), Some("TRACK 2"));
    assert!(
        vm.tabs
            .audio
            .sources
            .iter()
            .all(|src| src.source.contains("TRACK 2") || src.source.starts_with("CH")),
        "{:?}",
        vm.tabs.audio.sources
    );
    close(s);
}

#[test]
fn a_track_with_no_channels_does_not_stop_the_scan() {
    let m = media_of(&[
        stream(0, 2, None, None, true),
        stream(1, 0, None, None, false),
        stream(2, 1, None, None, false),
    ]);
    let tracks = anyplay_app::measure::audio_tracks(&m);
    // The numbers stay those of mpv.
    assert_eq!(tracks.iter().map(|t| t.aid).collect::<Vec<_>>(), [1, 3]);
}

//! Captions in the app (SPEC 7.18): sidecars, the settings as mpv options and in the settings
//! file, the C and Shift+C keys, and with a real core the track list, OPEN CAPTION FILE and close.

use anyplay_app::captions::{self, CaptionState, TITLE_SAFE_FRACTION, mpv_options, sidecars};
use anyplay_app::keys::{self, Binding, NONE, SHIFT};
use anyplay_app::live::Memory;
use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_app::settings::{FILE_NAME, Settings, Store};
use anyplay_app::transport::Cmd;
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ScanError, ScanOutcome};
use anyplay_probe::{
    CaptionFormat, CaptionTrack, Disposition, MediaInfo, PacketScan, ProbeError, parse_ffprobe,
};
use anyplay_ui::action::Action;
use anyplay_ui::model::{CaptionColor, CaptionPosition, CaptionSettings, CaptionSize, CueList};
use eframe::egui::{self, Key, Modifiers};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

fn dir(name: &str) -> PathBuf {
    // Two tests can ask for one name at the same time.
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "anyplay-captions-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn touch(d: &Path, name: &str) -> PathBuf {
    let p = d.join(name);
    std::fs::write(&p, b"x").unwrap();
    p
}

#[test]
fn sidecar_finder_matches_same_base_name() {
    let d = dir("same");
    let media = touch(&d, "take 1.mov");
    let srt = touch(&d, "take 1.srt");
    let scc = touch(&d, "take 1.SCC");
    assert_eq!(sidecars(&media), [srt, scc]);
    // A file with no sidecar has none.
    let lone = touch(&d, "other.mp4");
    assert!(sidecars(&lone).is_empty());
}

#[test]
fn sidecar_finder_ignores_other_names_and_kinds() {
    let d = dir("other");
    let media = touch(&d, "clip.mp4");
    for name in [
        "clip2.srt",
        "clip.en.srt",
        "Clip.srt.txt",
        "clip.txt",
        "clip.sub",
        "clip.mp4.srt",
        "xclip.vtt",
    ] {
        touch(&d, name);
    }
    std::fs::create_dir_all(d.join("clip.ass")).unwrap();
    let sub = d.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    touch(&sub, "clip.srt");
    assert!(sidecars(&media).is_empty(), "{:?}", sidecars(&media));
}

#[test]
fn sidecar_finder_orders_srt_vtt_ass_scc() {
    let d = dir("order");
    let media = touch(&d, "clip.mxf");
    let names = ["clip.scc", "clip.ass", "clip.vtt", "clip.srt"];
    for n in names {
        touch(&d, n);
    }
    let found: Vec<String> = sidecars(&media)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(found, ["clip.srt", "clip.vtt", "clip.ass", "clip.scc"]);
    assert_eq!(captions::SIDECAR_EXTENSIONS, ["srt", "vtt", "ass", "scc"]);
}

fn get(o: &[(String, String)], k: &str) -> Option<String> {
    o.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.clone())
}

#[test]
fn caption_settings_map_to_mpv_options() {
    let d = mpv_options(&CaptionSettings::default(), Some(Path::new("/fonts")));
    for (k, v) in [
        ("sub-fonts-dir", "/fonts"),
        ("sub-font", captions::CAPTION_FONT),
        ("sub-scale", "1"),
        ("sub-color", "#FFFFFF"),
        ("sub-border-style", "background-box"),
        ("sub-back-color", "#BF000000"),
        ("sub-outline-size", "1.65"),
        ("sub-shadow-offset", "8"),
    ] {
        assert_eq!(get(&d, k).as_deref(), Some(v), "{k}");
    }
    let sizes: Vec<String> = CaptionSize::ALL
        .into_iter()
        .map(|size| {
            let o = mpv_options(
                &CaptionSettings {
                    size,
                    ..Default::default()
                },
                None,
            );
            get(&o, "sub-scale").unwrap()
        })
        .collect();
    assert_eq!(sizes, ["0.75", "1", "1.5", "2"]);
    let color = |text| {
        let s = CaptionSettings {
            text,
            hex: [0xff, 0x88, 0x00],
            ..Default::default()
        };
        get(&mpv_options(&s, None), "sub-color").unwrap()
    };
    assert_eq!(
        CaptionColor::ALL.map(color),
        ["#FFFFFF", "#FFFF00", "#FF8800"]
    );
    let back = |box_opacity| {
        let s = CaptionSettings {
            box_opacity,
            ..Default::default()
        };
        get(&mpv_options(&s, None), "sub-back-color").unwrap()
    };
    assert_eq!(
        [0, 50, 75, 100].map(back),
        ["#00000000", "#80000000", "#BF000000", "#FF000000"]
    );
    let plain = mpv_options(
        &CaptionSettings {
            box_on: false,
            outline: false,
            ..Default::default()
        },
        None,
    );
    assert_eq!(get(&plain, "sub-visibility"), None);
    assert_eq!(
        get(&plain, "sub-border-style").as_deref(),
        Some("outline-and-shadow")
    );
    assert_eq!(get(&plain, "sub-back-color").as_deref(), Some("#00000000"));
    assert_eq!(get(&plain, "sub-outline-size").as_deref(), Some("0"));
    // No box, so no shadow either.
    assert_eq!(get(&plain, "sub-shadow-offset").as_deref(), Some("0"));
    assert_eq!(get(&plain, "sub-fonts-dir"), None);
    // The options reach the core of the next open.
    let o = Settings::default().options(&[]);
    assert_eq!(get(&o.extra, "sub-color").as_deref(), Some("#FFFFFF"));
    assert_eq!(
        get(&o.pairs(), "sub-create-cc-track").as_deref(),
        Some("no")
    );
    assert_eq!(get(&o.pairs(), "sub-auto").as_deref(), Some("no"));
}

#[test]
fn caption_position_file_keeps_608_positions() {
    let o = mpv_options(&CaptionSettings::default(), None);
    // `force` would move every caption; FILE leaves 608 and ASS where the stream puts them.
    assert_eq!(get(&o, "sub-ass-override").as_deref(), Some("yes"));
    for position in [CaptionPosition::Bottom, CaptionPosition::Top] {
        let o = mpv_options(
            &CaptionSettings {
                position,
                ..Default::default()
            },
            None,
        );
        assert_eq!(
            get(&o, "sub-ass-override").as_deref(),
            Some("force"),
            "{position:?}"
        );
    }
}

#[test]
fn caption_position_top_and_bottom_stay_inside_title_safe() {
    for (position, align) in [
        (CaptionPosition::Top, "top"),
        (CaptionPosition::Bottom, "bottom"),
    ] {
        let o = mpv_options(
            &CaptionSettings {
                position,
                ..Default::default()
            },
            None,
        );
        assert_eq!(get(&o, "sub-align-y").as_deref(), Some(align));
        // Margins are on the picture, not the window, in mpv's 720-line scaled pixels.
        assert_eq!(get(&o, "sub-use-margins").as_deref(), Some("no"));
        let y: f64 = get(&o, "sub-margin-y").unwrap().parse().unwrap();
        let x: f64 = get(&o, "sub-margin-x").unwrap().parse().unwrap();
        assert!(y >= 720.0 * TITLE_SAFE_FRACTION, "{y}");
        assert!(x >= 1280.0 * TITLE_SAFE_FRACTION, "{x}");
        assert!(
            y < 720.0 * 0.1 && x < 1280.0 * 0.1,
            "inside action safe too"
        );
    }
}

#[test]
fn caption_settings_persist_and_reload() {
    let d = dir("persist");
    let store = Store::new(d.join(FILE_NAME));
    let mut s = Settings::default();
    assert_eq!(s.captions, CaptionSettings::default());
    s.captions = CaptionSettings {
        size: CaptionSize::Xl,
        // The hex color is kept while another color is in use.
        text: CaptionColor::Yellow,
        hex: [0x12, 0xab, 0xef],
        box_on: false,
        box_opacity: 35,
        outline: false,
        position: CaptionPosition::Top,
    };
    store.save(&s, &Memory::default()).unwrap();
    assert_eq!(store.load().0.captions, s.captions);
    // The sheet shows the saved values.
    assert_eq!(store.load().0.view(&[]).captions, s.captions);
    // A change from the panel is kept.
    let mut t = Settings::default();
    t.apply(anyplay_ui::action::Setting::Captions(s.captions), &[]);
    assert_eq!(t.captions, s.captions);
}

#[test]
fn caption_settings_damaged_value_gives_default() {
    let d = dir("damaged");
    let path = d.join(FILE_NAME);
    std::fs::write(
        &path,
        r##"{"settings_version": 1, "captions": {"on": false, "size": "huge", "text": "yellow",
            "hex": "#12", "box": false, "box_opacity": 101, "outline": null, "position": "TOP"}}"##,
    )
    .unwrap();
    let c = Store::new(path.clone()).load().0.captions;
    let d = CaptionSettings::default();
    // The good values stay; each bad one is its default.
    assert_eq!(c.text, CaptionColor::Yellow);
    assert!(!c.box_on);
    assert_eq!(
        (c.hex, c.size, c.box_opacity),
        (d.hex, d.size, d.box_opacity)
    );
    assert_eq!((c.outline, c.position), (d.outline, d.position));
    // A group that is not an object gives the defaults.
    std::fs::write(&path, r#"{"captions": [1, 2]}"#).unwrap();
    assert_eq!(Store::new(path).load().0.captions, d);
}

fn key(key: Key, modifiers: Modifiers) -> Vec<Binding> {
    let ctx = egui::Context::default();
    let mut out = Vec::new();
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    };
    let mut o = ctx.run_ui(input, |ui| out = keys::poll(ui.ctx()));
    o.textures_delta.clear();
    out
}

fn track(id: u32) -> CaptionTrack {
    CaptionTrack {
        id,
        stream: Some(id + 1),
        format: Some(CaptionFormat::Srt),
        codec: "subrip".into(),
        language: Some("eng".into()),
        title: None,
        disposition: Disposition::default(),
        channel: None,
        sidecar: None,
        path: None,
    }
}

/// A player with two caption tracks that records what the session sends.
struct Fake {
    sent: Sent,
    tracks: Rc<RefCell<Vec<CaptionTrack>>>,
}

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        Vec::new()
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn caption_tracks(&self) -> Vec<CaptionTrack> {
        self.tracks.borrow().clone()
    }
    fn set_captions(&mut self, sid: Option<u32>, visible: bool) {
        self.sent.borrow_mut().push((sid, visible));
    }
    fn add_captions(&mut self, p: &Path) -> Result<(), String> {
        let mut t = track(self.tracks.borrow().len() as u32 + 1);
        t.sidecar = p.file_name().map(|n| n.to_string_lossy().into_owned());
        t.stream = None;
        self.tracks.borrow_mut().push(t);
        Ok(())
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

type Sent = Rc<RefCell<Vec<(Option<u32>, bool)>>>;

fn open_with_tracks(n: u32) -> (Session, Sent) {
    let sent: Sent = Rc::default();
    let tracks = Rc::new(RefCell::new((1..=n).map(track).collect::<Vec<_>>()));
    let (s2, t2) = (sent.clone(), tracks.clone());
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            sent: s2.clone(),
            tracks: t2.clone(),
        }) as Box<dyn Player>)
    }));
    let d = dir(&format!("open-{n}"));
    s.open(&touch(&d, "clip.mkv"));
    let _ = s.caption_view(&|t| t.to_string());
    (s, sent)
}

fn last(sent: &Sent) -> (Option<u32>, bool) {
    *sent.borrow().last().expect("the session sent the captions")
}

#[test]
fn captions_key_c_toggles_show() {
    assert_eq!(key(Key::C, NONE), [Binding::Action(Action::ToggleCaptions)]);
    let (mut s, sent) = open_with_tracks(2);
    assert_eq!(last(&sent), (Some(1), true), "ON at open shows track 1");
    s.toggle_captions();
    assert_eq!(last(&sent), (Some(1), false));
    assert!(!s.caption_state().show);
    s.toggle_captions();
    assert_eq!(last(&sent), (Some(1), true));
    // The shortcuts panel names the keys.
    let rows = keys::shortcut_rows();
    assert!(
        rows.iter()
            .any(|r| r.what == anyplay_ui::labels::SHOW_OR_HIDE_CAPTIONS)
    );
    assert!(
        rows.iter()
            .any(|r| r.what == anyplay_ui::labels::NEXT_CAPTION_TRACK)
    );
}

/// A SIZE change sends these options to a running player, so SHOW must stay out of them.
#[test]
fn caption_style_options_never_set_the_visibility() {
    let o = mpv_options(&CaptionSettings::default(), None);
    assert_eq!(get(&o, "sub-visibility"), None);
}

#[test]
fn captions_key_shift_c_cycles_tracks_then_off() {
    assert_eq!(
        key(Key::C, SHIFT),
        [Binding::Action(Action::NextCaptionTrack)]
    );
    let (mut s, sent) = open_with_tracks(3);
    let mut seen = vec![last(&sent)];
    for _ in 0..4 {
        s.next_caption_track();
        seen.push(last(&sent));
    }
    assert_eq!(
        seen,
        [
            (Some(1), true),
            (Some(2), true),
            (Some(3), true),
            (Some(3), false),
            (Some(1), true)
        ]
    );
    // No tracks: nothing to pick.
    let mut st = CaptionState::default();
    st.next(false);
    assert_eq!(st.mpv(), (None, false));
}

#[test]
fn caption_keys_do_nothing_in_live_mode() {
    let mut st = CaptionState::default();
    st.set_tracks(vec![1, 2]);
    let before = st.clone();
    st.toggle(true);
    st.next(true);
    st.set_show(false, true);
    st.select(2, true);
    assert_eq!(st, before);
    // A live session has no caption tracks and no CC tag.
    assert_eq!(captions::cc_tag(&[track(1)], true), None);
    let view = captions::view(&before, &[track(1)], None, true, &|t| t.to_string());
    assert!(view.tracks.is_empty() && !view.enabled);
}

#[test]
fn selecting_a_track_while_off_turns_captions_on() {
    let (mut s, sent) = open_with_tracks(2);
    s.toggle_captions();
    assert_eq!(last(&sent), (Some(1), false));
    s.select_caption_track(2);
    assert_eq!(last(&sent), (Some(2), true));
    assert!(s.caption_state().show);
    // A track that is not there changes nothing.
    s.show_captions(false);
    s.select_caption_track(9);
    assert_eq!(last(&sent), (Some(2), false));
    // OPEN CAPTION FILE adds a track and shows it.
    let d = dir("open-captions");
    s.add_captions(&touch(&d, "extra.srt")).unwrap();
    assert_eq!(last(&sent), (Some(3), true));
    let (view, tag) = s.caption_view(&|t| t.to_string());
    assert_eq!(view.tracks.len(), 3);
    assert_eq!(tag.unwrap().text, "CC 3");
    assert!(
        view.tracks[2]
            .rows
            .iter()
            .any(|r| r.name == anyplay_ui::labels::SOURCE)
    );
}

fn media(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(p.exists(), "run `cargo xtask gen-media` first: {name}");
    p
}

fn real_session() -> Session {
    Session::with_tools(
        Box::new(|| {
            anyplay_app::mpv_player::MpvPlayer::headless(&anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
        std::sync::Arc::new(anyplay_app::measure::RealTools::locate(None)),
        None,
    )
}

/// Polls until `f` holds, for at most 10 s.
fn poll_until(s: &mut Session, what: &str, f: impl Fn(&Session) -> bool) {
    let t0 = std::time::Instant::now();
    while !f(s) {
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(10),
            "timed out: {what}"
        );
        s.poll();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
#[ignore = "long"]
fn open_captions_adds_a_track() {
    let mut s = real_session();
    s.open(&media("captions_srt.mkv"));
    poll_until(&mut s, "the embedded track", |s| {
        s.caption_tracks().len() == 1
    });
    s.add_captions(&media("captions_vtt.vtt")).unwrap();
    poll_until(&mut s, "the added track", |s| s.caption_tracks().len() == 2);
    let tracks = s.caption_tracks();
    let added = &tracks[1];
    assert_eq!(added.format, Some(CaptionFormat::WebVtt));
    assert_eq!(added.sidecar.as_deref(), Some("captions_vtt.vtt"));
    // The file the operator picked is the one that shows.
    assert_eq!(s.caption_state().selected, Some(added.id));
    assert!(s.caption_state().show);
    s.close();
    s.wait_released(std::time::Duration::from_secs(2));
}

#[test]
#[ignore = "long"]
fn a_sidecar_loads_with_its_file() {
    let mut s = real_session();
    s.open(&media("captions_vtt.mp4"));
    poll_until(&mut s, "the sidecar track", |s| {
        s.caption_tracks().len() == 1
    });
    assert_eq!(
        s.caption_tracks()[0].sidecar.as_deref(),
        Some("captions_vtt.vtt")
    );
    s.close();
    s.wait_released(std::time::Duration::from_secs(2));
}

/// Polls as the window does, which picks the caption track in its first pass, until `cue` shows.
fn poll_until_cue(s: &mut Session, what: &str, cue: &str) {
    let t0 = Instant::now();
    while s.caption_text().as_deref() != Some(cue) {
        assert!(t0.elapsed() < Duration::from_secs(10), "timed out: {what}");
        s.poll();
        let _ = s.caption_view(&|t| t.to_string());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "long"]
fn captions_stay_on_when_the_audio_tap_starts() {
    let mut s = real_session();
    s.open(&media("captions_sound.mkv"));
    let t0 = Instant::now();
    // The tap starts some moments after the first frame, with the caption track on.
    while t0.elapsed() < Duration::from_secs(2) {
        s.poll();
        let _ = s.caption_view(&|t| t.to_string());
        std::thread::sleep(Duration::from_millis(5));
    }
    s.command(Cmd::SeekTo(26.0), t0.elapsed().as_secs_f64());
    poll_until_cue(&mut s, "a cue after the tap started", "FAR CUE");
    // A change of the audio track starts the tap again, here while paused in a cue.
    s.command(Cmd::SeekTo(2.0), t0.elapsed().as_secs_f64());
    poll_until_cue(&mut s, "the first cue", "NEAR CUE");
    s.pick_audio_track(anyplay_ui::model::ActiveTrack::Track(1))
        .unwrap();
    s.command(Cmd::SeekTo(26.0), t0.elapsed().as_secs_f64());
    poll_until_cue(&mut s, "a cue after a new audio track", "FAR CUE");
    s.close();
    s.wait_released(Duration::from_secs(2));
}

#[test]
#[ignore = "long"]
fn a_track_picked_while_paused_in_a_cue_shows_at_once() {
    let mut s = real_session();
    s.open(&media("captions_two.mkv"));
    poll_until(&mut s, "both tracks", |s| {
        matches!(s.state(), State::Ready { .. }) && s.caption_tracks().len() == 2
    });
    // Inside the first cue, 0.5 to 1.5 s.
    s.command(anyplay_app::transport::Cmd::SeekTo(1.0), 0.0);
    // mpv alone misses the cue now and then, so one pick proves little.
    for round in 0..8 {
        for id in [2, 1] {
            s.select_caption_track(id);
            poll_until(&mut s, &format!("the cue of track {id}, {round}"), |s| {
                s.caption_text().is_some_and(|t| !t.is_empty())
            });
        }
    }
    assert!(!s.transport().playing);
    s.close();
    s.wait_released(std::time::Duration::from_secs(2));
}

/// Counts the cue jobs, and can hold one until it is cancelled.
#[derive(Default)]
struct CueTools {
    read: Mutex<Vec<(PathBuf, Option<u32>)>>,
    hold: AtomicBool,
    fail: AtomicBool,
    cancelled: AtomicBool,
}

impl Tools for CueTools {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        Ok(parse_ffprobe(r#"{"format":{"start_time":"10.000000"},"streams":[]}"#).unwrap())
    }
    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        Err(ProbeError::Cancelled)
    }
    fn loudness(
        &self,
        _: &LoudnessJob,
        _: &CancelToken,
        _: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        Err(ScanError::Failed { last_error: None })
    }
    fn cues(
        &self,
        file: &Path,
        stream: Option<u32>,
        _: CaptionFormat,
        cancel: &CancelToken,
    ) -> Result<Vec<anyplay_probe::Cue>, ProbeError> {
        self.read.lock().unwrap().push((file.to_path_buf(), stream));
        while self.hold.load(Ordering::SeqCst) {
            if cancel.is_cancelled() {
                self.cancelled.store(true, Ordering::SeqCst);
                return Err(ProbeError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if self.fail.load(Ordering::SeqCst) {
            return Err(ProbeError::Failed {
                code: Some(1),
                stderr: Some("moov atom not found".into()),
            });
        }
        Ok(vec![anyplay_probe::Cue {
            start: 11.0,
            end: 12.0,
            text: "one".into(),
        }])
    }
}

impl CueTools {
    fn streams(&self) -> Vec<Option<u32>> {
        self.read.lock().unwrap().iter().map(|r| r.1).collect()
    }
}

fn open_with_cues(tools: &Arc<CueTools>, tracks: Vec<CaptionTrack>) -> (Session, PathBuf) {
    let tracks = Rc::new(RefCell::new(tracks));
    let mut s = Session::with_tools(
        Box::new(move || {
            Ok(Box::new(Fake {
                sent: Sent::default(),
                tracks: tracks.clone(),
            }) as Box<dyn Player>)
        }),
        tools.clone(),
        None,
    );
    let file = touch(&dir("cues"), "clip.mkv");
    s.open(&file);
    wait(&mut s, |s| s.media().is_some());
    (s, file)
}

fn wait(s: &mut Session, mut done: impl FnMut(&mut Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done(s) {
        assert!(Instant::now() < end, "timed out");
        s.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The cue start the tab gets once the job ends.
fn listed_start(s: &mut Session) -> f64 {
    wait(s, |s| matches!(s.cue_list(true), CueList::Ready(_)));
    let CueList::Ready(cues) = s.cue_list(true) else {
        unreachable!()
    };
    cues[0].start
}

#[test]
fn cue_job_waits_for_the_operator_for_a_track_in_the_file() {
    let tools = Arc::new(CueTools::default());
    let (mut s, file) = open_with_cues(&tools, vec![track(1)]);
    // The tab already shows as the file opens: nothing reads the container.
    assert_eq!(s.cue_list(true), CueList::NotRead);
    assert!(tools.streams().is_empty());
    s.ask_cues();
    // Times in the file count from its start at 10 s.
    assert_eq!(listed_start(&mut s), 1.0);
    assert_eq!(*tools.read.lock().unwrap(), [(file.clone(), Some(2))]);
    // Read once, then kept.
    s.cue_list(true);
    assert_eq!(tools.streams().len(), 1);
    // The next open asks again.
    s.open(&file);
    wait(&mut s, |s| s.media().is_some());
    assert_eq!(s.cue_list(true), CueList::NotRead);
}

#[test]
fn cue_job_reads_a_sidecar_as_the_tab_shows() {
    let tools = Arc::new(CueTools::default());
    let mut sidecar = track(1);
    sidecar.stream = None;
    sidecar.sidecar = Some("clip.srt".into());
    sidecar.path = Some("/x/clip.srt".into());
    let (mut s, _) = open_with_cues(&tools, vec![sidecar]);
    assert_eq!(s.cue_list(false), CueList::NotRead, "not while hidden");
    // A sidecar counts from its own zero.
    assert_eq!(listed_start(&mut s), 11.0);
    assert_eq!(*tools.read.lock().unwrap(), [("/x/clip.srt".into(), None)]);
}

#[test]
fn cue_list_follows_the_track_pick_also_while_off() {
    let tools = Arc::new(CueTools::default());
    let (mut s, _) = open_with_cues(&tools, vec![track(1), track(2)]);
    s.ask_cues();
    listed_start(&mut s);
    s.show_captions(false);
    assert!(
        matches!(s.cue_list(true), CueList::Ready(_)),
        "OFF still reads"
    );
    s.select_caption_track(2);
    listed_start(&mut s);
    assert_eq!(tools.streams(), [Some(2), Some(3)]);
}

#[test]
fn cue_list_states_with_no_text() {
    let tools = Arc::new(CueTools::default());
    let with = |format: Option<CaptionFormat>| {
        let mut t = track(1);
        t.format = format;
        let (mut s, _) = open_with_cues(&tools, vec![t]);
        s.ask_cues();
        s.cue_list(true)
    };
    assert_eq!(with(Some(CaptionFormat::PgsBitmap)), CueList::Bitmap);
    assert_eq!(with(Some(CaptionFormat::Cea608)), CueList::Embedded);
    assert_eq!(with(None), CueList::NotSupported);
    let (mut s, _) = open_with_cues(&tools, Vec::new());
    assert_eq!(s.cue_list(true), CueList::NoCaptions);
    assert!(tools.streams().is_empty());
}

#[test]
fn closing_the_file_cancels_the_cue_job() {
    let tools = Arc::new(CueTools::default());
    tools.hold.store(true, Ordering::SeqCst);
    let (mut s, _) = open_with_cues(&tools, vec![track(1)]);
    s.ask_cues();
    assert_eq!(s.cue_list(true), CueList::Reading);
    wait(&mut s, |_| !tools.streams().is_empty());
    s.close();
    s.wait_released(Duration::from_secs(10));
    assert!(tools.cancelled.load(Ordering::SeqCst));
}

#[test]
fn cancel_ends_the_cue_job_until_the_next_ask() {
    let tools = Arc::new(CueTools::default());
    tools.hold.store(true, Ordering::SeqCst);
    let (mut s, _) = open_with_cues(&tools, vec![track(1)]);
    s.ask_cues();
    s.cue_list(true);
    wait(&mut s, |_| !tools.streams().is_empty());
    s.cancel_cues();
    assert!(tools.cancelled.load(Ordering::SeqCst));
    assert_eq!(s.cue_list(true), CueList::NotRead);
    tools.hold.store(false, Ordering::SeqCst);
    s.ask_cues();
    listed_start(&mut s);
}

#[test]
fn a_failed_cue_read_gives_its_reason_and_the_next_ask_reads_again() {
    let tools = Arc::new(CueTools::default());
    tools.fail.store(true, Ordering::SeqCst);
    let (mut s, _) = open_with_cues(&tools, vec![track(1)]);
    s.ask_cues();
    wait(&mut s, |s| s.cue_list(true) != CueList::Reading);
    // The line of the tool. The tab stays on it and does not read again on its own.
    let failed = CueList::Failed("moov atom not found".into());
    assert_eq!(s.cue_list(true), failed);
    assert_eq!(s.cue_list(true), failed);
    assert_eq!(tools.streams().len(), 1);
    tools.fail.store(false, Ordering::SeqCst);
    s.ask_cues();
    listed_start(&mut s);
    assert_eq!(tools.streams().len(), 2);
}

#[test]
fn analyze_fills_the_cue_rows_of_each_track() {
    use anyplay_probe::{CueScan, ScanKind, TrackScan};
    use anyplay_ui::labels;
    use anyplay_ui::model::Field;
    let scan = PacketScan {
        tracks: vec![TrackScan {
            stream_index: 2,
            kind: ScanKind::Subtitle,
            packets: 3,
            corrupt_packets: 0,
            bytes: 0,
            bits_per_second: Vec::new(),
            bitrate: None,
            video: None,
            cues: Some(CueScan {
                count: 3,
                first_secs: Some(1.5),
                last_secs: Some(9.0),
            }),
        }],
        bad_lines: 0,
        mean_bps: None,
    };
    let mut embedded = track(3);
    embedded.format = Some(CaptionFormat::Cea608);
    // Stream 2 has cues, stream 3 has no packet, and 608 is in the video packets.
    let tracks = [track(1), track(2), embedded];
    let rows = |scan| {
        let state = CaptionState::default();
        captions::view(&state, &tracks, scan, false, &|t| format!("TC {t}"))
            .tracks
            .into_iter()
            .map(|t| t.cue_rows.into_iter().map(|r| (r.name, r.value, r.tag)))
            .map(Iterator::collect::<Vec<_>>)
            .collect::<Vec<_>>()
    };
    let three = |a, b, c, tag| {
        vec![
            (labels::CUES, a, tag),
            (labels::FIRST_CUE, b, None),
            (labels::LAST_CUE, c, None),
        ]
    };
    let measured = |t: &str| Field::Measured(t.into());
    let not_read = three(
        Field::NotInHeader,
        Field::NotInHeader,
        Field::NotInHeader,
        None,
    );
    assert_eq!(
        rows(Some(&scan)),
        [
            three(measured("3"), measured("TC 1.5"), measured("TC 9"), None),
            three(
                measured("0"),
                Field::None,
                Field::None,
                Some(labels::NO_CUES)
            ),
            not_read.clone(),
        ]
    );
    assert_eq!(rows(None), vec![not_read; 3]);
}

#[test]
fn header_tracks_take_the_numbers_that_mpv_will_give() {
    // The header counts streams, mpv counts caption tracks from 1.
    let ids: Vec<_> = captions::header_as_mpv(vec![track(7), track(9)])
        .iter()
        .map(|t| (t.id, t.stream))
        .collect();
    assert_eq!(ids, [(1, Some(8)), (2, Some(10))]);
}

#[test]
fn a_track_pick_cancels_the_job_of_the_other_track() {
    let tools = Arc::new(CueTools::default());
    tools.hold.store(true, Ordering::SeqCst);
    let (mut s, _) = open_with_cues(&tools, vec![track(1), track(2)]);
    s.ask_cues();
    s.cue_list(true);
    wait(&mut s, |_| !tools.streams().is_empty());
    s.select_caption_track(2);
    assert_eq!(s.cue_list(true), CueList::Reading);
    assert!(tools.cancelled.load(Ordering::SeqCst), "the drop joins it");
    tools.hold.store(false, Ordering::SeqCst);
    listed_start(&mut s);
}

/// Seeks as a press on each listed cue does, and waits for that cue on screen. The tab's times
/// must be the player's times.
fn each_cue_shows_on_a_press(file: &Path, sid: u32) {
    let mut s = real_session();
    s.open(file);
    poll_until(&mut s, "the track", |s| {
        matches!(s.state(), State::Ready { .. }) && s.caption_tracks().len() >= sid as usize
    });
    poll_until(&mut s, "the header", |s| s.media().is_some());
    let _ = s.caption_view(&|t| t.to_string());
    s.select_caption_track(sid);
    s.ask_cues();
    wait(&mut s, |s| !matches!(s.cue_list(true), CueList::Reading));
    let CueList::Ready(cues) = s.cue_list(true) else {
        panic!("{file:?}: {:?}", s.cue_list(true));
    };
    let ui = anyplay_app::app::view_model(&mut s, false).transport;
    let started = Instant::now();
    // Backward too, so that a cue is not on screen only because it was the next one.
    for cue in cues.iter().chain(cues.iter().rev()) {
        let to = anyplay_ui::panels::captions_tab::seek_time(cue.start, &ui);
        s.command(Cmd::SeekTo(to), started.elapsed().as_secs_f64());
        let want = cue.text.clone();
        let t0 = Instant::now();
        loop {
            s.poll();
            s.tick(started.elapsed().as_secs_f64());
            let got = s.caption_text().unwrap_or_default();
            let at = s.transport().position;
            // mpv keeps markup in `sub-text` for some formats.
            if got.contains(&want) && (at - to).abs() < 0.05 {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(10),
                "{file:?}: press on {want:?} at {to} gives {got:?} at {at}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    s.close();
    s.wait_released(Duration::from_secs(2));
}

#[test]
#[ignore = "long"]
fn pressing_a_listed_cue_shows_that_cue() {
    for name in [
        "captions_srt.mkv",
        "captions_two.mkv",
        "captions_ass.mkv",
        "captions_movtext.mp4",
        "captions_vtt.mp4",
        "captions_scc.mp4",
    ] {
        each_cue_shows_on_a_press(&media(name), 1);
    }
}

/// A container that starts at 10 s plays from 0, and so does a sidecar's own clock.
#[test]
#[ignore = "long"]
fn cue_times_match_the_player_when_the_file_does_not_start_at_zero() {
    let d = dir("offset");
    let file = d.join("offset.mkv");
    let ffmpeg = std::env::var_os("ANYPLAY_REF_FFMPEG")
        .map_or_else(|| PathBuf::from("ffmpeg"), PathBuf::from);
    let made = std::process::Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-i"])
        .arg(media("captions_srt.mkv"))
        .args([
            "-map",
            "0",
            "-c",
            "copy",
            "-output_ts_offset",
            "10",
            "-t",
            "30",
        ])
        .arg(&file)
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::copy(media("captions_vtt.vtt"), d.join("offset.vtt")).unwrap();
    each_cue_shows_on_a_press(&file, 1);
    each_cue_shows_on_a_press(&file, 2);
}

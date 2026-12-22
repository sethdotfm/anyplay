//! Captions in the app (SPEC 7.18): sidecars, the settings as mpv options and in the settings
//! file, the C and Shift+C keys, and with a real core the track list, OPEN CAPTION FILE and close.

use anyplay_app::captions::{self, CaptionState, TITLE_SAFE_FRACTION, mpv_options, sidecars};
use anyplay_app::keys::{self, Binding, NONE, SHIFT};
use anyplay_app::live::Memory;
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_app::settings::{FILE_NAME, Settings, Store};
use anyplay_probe::{CaptionFormat, CaptionTrack, Disposition};
use anyplay_ui::action::Action;
use anyplay_ui::model::{BoxOpacity, CaptionColor, CaptionPosition, CaptionSettings, CaptionSize};
use eframe::egui::{self, Key, Modifiers};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;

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
    let colors: Vec<String> = CaptionColor::ALL
        .into_iter()
        .map(|text| {
            let o = mpv_options(
                &CaptionSettings {
                    text,
                    ..Default::default()
                },
                None,
            );
            get(&o, "sub-color").unwrap()
        })
        .collect();
    assert_eq!(colors, ["#FFFFFF", "#FFFF00", "#00FF00", "#00FFFF"]);
    let boxes: Vec<String> = BoxOpacity::ALL
        .into_iter()
        .map(|box_opacity| {
            let o = mpv_options(
                &CaptionSettings {
                    box_opacity,
                    ..Default::default()
                },
                None,
            );
            get(&o, "sub-back-color").unwrap()
        })
        .collect();
    assert_eq!(boxes, ["#40000000", "#80000000", "#BF000000", "#FF000000"]);
    let plain = mpv_options(
        &CaptionSettings {
            on: false,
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
        on: false,
        size: CaptionSize::Xl,
        text: CaptionColor::Cyan,
        box_on: false,
        box_opacity: BoxOpacity::P25,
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
        r#"{"settings_version": 1, "captions": {"on": "yes", "size": "huge", "text": "cyan",
            "box": false, "box_opacity": 12, "outline": null, "position": "TOP"}}"#,
    )
    .unwrap();
    let c = Store::new(path.clone()).load().0.captions;
    let d = CaptionSettings::default();
    // The good values stay; each bad one is its default.
    assert_eq!(c.text, CaptionColor::Cyan);
    assert!(!c.box_on);
    assert_eq!((c.on, c.size, c.box_opacity), (d.on, d.size, d.box_opacity));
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

fn open_with_tracks(n: u32, captions_on: bool) -> (Session, Sent) {
    let sent: Sent = Rc::default();
    let tracks = Rc::new(RefCell::new((1..=n).map(track).collect::<Vec<_>>()));
    let (s2, t2) = (sent.clone(), tracks.clone());
    let mut s = Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            sent: s2.clone(),
            tracks: t2.clone(),
        }) as Box<dyn Player>)
    }));
    s.set_captions_default(captions_on);
    let d = dir(&format!("open-{n}-{captions_on}"));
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
    let (mut s, sent) = open_with_tracks(2, true);
    assert_eq!(last(&sent), (Some(1), true), "ON at open shows track 1");
    s.toggle_captions();
    assert_eq!(last(&sent), (Some(1), false));
    assert!(!s.caption_state().show);
    s.toggle_captions();
    assert_eq!(last(&sent), (Some(1), true));
    // The setting OFF opens with the captions hidden.
    let (_, sent) = open_with_tracks(2, false);
    assert_eq!(last(&sent), (Some(1), false));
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

#[test]
fn caption_style_change_keeps_the_c_key_choice() {
    let (mut s, sent) = open_with_tracks(2, true);
    s.toggle_captions();
    assert_eq!(last(&sent), (Some(1), false));
    // SIZE or STYLE sends the same ON: the captions stay hidden.
    s.change_captions_setting(true);
    assert_eq!(last(&sent), (Some(1), false));
    assert!(!s.caption_state().show);
    // OFF and then ON is a change: SHOW follows it.
    s.change_captions_setting(false);
    s.change_captions_setting(true);
    assert_eq!(last(&sent), (Some(1), true));
}

/// A SIZE change sends these options to a running player, so SHOW must stay out of them.
#[test]
fn caption_style_options_never_set_the_visibility() {
    for on in [false, true] {
        let s = CaptionSettings {
            on,
            ..CaptionSettings::default()
        };
        assert_eq!(get(&mpv_options(&s, None), "sub-visibility"), None);
    }
}

#[test]
fn captions_key_shift_c_cycles_tracks_then_off() {
    assert_eq!(
        key(Key::C, SHIFT),
        [Binding::Action(Action::NextCaptionTrack)]
    );
    let (mut s, sent) = open_with_tracks(3, true);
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
    let mut st = CaptionState::new(true);
    st.next(false);
    assert_eq!(st.mpv(), (None, false));
}

#[test]
fn caption_keys_do_nothing_in_live_mode() {
    let mut st = CaptionState::new(true);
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
    let (mut s, sent) = open_with_tracks(2, false);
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

use anyplay_app::live::{Memory, choose};
use anyplay_app::lut::Slot;
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_app::settings::{
    AudioDevice, DATA_DIR, FILE_NAME, LUTS_DIR, OutputChoice, Persist, RECENT_FILES, Settings,
    Store, config_dir, factory, new_portable_dir, parse_audio_devices, portable_dir,
    portable_target, push_recent_file,
};
use anyplay_capture::{AudioInput, Camera, Devices, Mode, Permission};
use anyplay_player::Options;
use anyplay_probe::Transform;
use anyplay_ui::action::Setting;
use anyplay_ui::labels;
use anyplay_ui::model::{
    AlphaBackground, AlphaView, Ballistics, CaptionSettings, CaptionSize, CustomTarget, Decklink,
    LoudnessTargetKind, PortableState, ScrubMode, Smoothing,
};
use anyplay_ui::theme::ThemeSetting;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anyplay-settings-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn dev(name: &str) -> AudioDevice {
    AudioDevice {
        name: name.into(),
        description: format!("{name} (description)"),
    }
}

fn devices() -> Devices {
    Devices {
        cameras: vec![Camera {
            name: "Alpha".into(),
            unique_id: "id-alpha".into(),
            modes: vec![
                Mode {
                    width: 1920,
                    height: 1080,
                    fps: 30.0,
                    format: None,
                },
                Mode {
                    width: 1280,
                    height: 720,
                    fps: 59.94,
                    format: None,
                },
            ],
        }],
        audio_inputs: vec![AudioInput {
            name: "Mic".into(),
            unique_id: "id-mic".into(),
        }],
        camera_permission: Permission::Granted,
        audio_permission: Permission::Granted,
        busy: Vec::new(),
    }
}

#[test]
fn settings_defaults() {
    let d = dir("defaults");
    let store = Store::new(d.join(FILE_NAME));
    let (s, m) = store.load();
    // SPEC 7.12: everything off, the system device.
    assert_eq!(s, Settings::default());
    assert!(!s.play_on_open && !s.hardware_decode);
    assert_eq!(s.audio_output, None);
    assert_eq!(m.last_camera(), None);
    // Loading does not create the file.
    assert!(!store.path().exists());
}

#[test]
fn settings_damaged_file() {
    let d = dir("damaged");
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join(FILE_NAME);
    let store = Store::new(path.clone());
    for text in [
        "",
        "{",
        "not json at all",
        "[1,2,3]",
        "null",
        "\u{0}\u{1}\u{2}",
    ] {
        std::fs::write(&path, text).unwrap();
        let (s, m) = store.load();
        assert_eq!(s, Settings::default(), "{text:?}");
        assert_eq!(m.last_camera(), None);
    }
    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
    assert_eq!(store.load().0, Settings::default());

    // A field of the wrong type keeps its default, the others stay.
    std::fs::write(
        &path,
        r#"{"play_on_open": "yes", "hardware_decode": true, "audio_output": 7,
            "live": {"last_camera": 3, "cameras": {"a": {"mode": [1, "x"], "audio": 5}}}}"#,
    )
    .unwrap();
    let (s, m) = store.load();
    assert!(!s.play_on_open && s.hardware_decode);
    assert_eq!(s.audio_output, None);
    assert_eq!(m.last_camera(), None);

    // The next save replaces the damaged file.
    std::fs::write(&path, "{ broken").unwrap();
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    p.set(Setting::PlayOnOpen(true), &[]);
    p.sheet_closed(&memory);
    assert!(
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap()).is_ok()
    );
    assert!(Store::new(path).load().0.play_on_open);
}

#[test]
fn settings_round_trip() {
    let d = dir("round");
    let store = Store::new(d.join("deep/er").join(FILE_NAME));
    let s = Settings {
        play_on_open: true,
        hardware_decode: true,
        audio_output: Some("coreaudio/Built-in \"Out\"\n\u{e9}".into()),
        right_width: Some(612),
        alpha_background: AlphaBackground::Gray,
        ballistics: Ballistics::PpmII,
        meter_height: Some(310),
        workspace: Some(serde_json::json!({"away": [], "left": {"size": 240, "groups": []}})),
        scrub: ScrubMode::Quality,
        smoothing: Smoothing::High,
        alpha_view: AlphaView::Split,
        theme: ThemeSetting::Light,
        decklink: true,
        output: Some("card0/HD1080p2997".into()),
        ndi: true,
        loudness_target: LoudnessTargetKind::Custom,
        custom_target: CustomTarget {
            integrated_tenths: -180,
            tolerance_tenths: 5,
            true_peak_tenths: -30,
        },
        recent_streams: vec![
            "srt://10.0.0.2:9000".into(),
            "rtsp://10.0.0.3:554/live".into(),
        ],
        recent_files: vec!["/Volumes/share/a.mov".into(), "C:\\media\\b.mxf".into()],
        lut_slots: [
            None,
            Some("Show.cube".into()),
            None,
            Some("/luts/B.cube".into()),
        ],
        lut_slot_builtins: [Some(Transform::VLog), None, None, None],
        captions: CaptionSettings {
            size: CaptionSize::Xl,
            hex: [1, 2, 3],
            ..CaptionSettings::default()
        },
    };
    let dv = devices();
    let mut m = Memory::default();
    m.remember_choice(
        &dv.cameras[0],
        Some(dv.cameras[0].modes[1]),
        Some(&dv.audio_inputs[0]),
    );
    store.save(&s, &m).unwrap();
    let (s2, m2) = store.load();
    assert_eq!(s2, s);
    assert_eq!(m2.last_camera(), Some("id-alpha"));
    // The pairing and the mode, read back through the choice that they drive.
    let sel = choose(&dv, &m2).unwrap();
    assert_eq!((sel.camera, sel.mode, sel.audio), (0, 1, Some(0)));
    assert_eq!(m2.to_json(), m.to_json());
    // NO AUDIO survives too.
    let mut m3 = Memory::default();
    m3.remember_choice(&dv.cameras[0], None, None);
    store.save(&s, &m3).unwrap();
    assert_eq!(choose(&dv, &store.load().1).unwrap().audio, None);
}

#[test]
fn settings_written_only_on_sheet_close() {
    let d = dir("writes");
    let path = d.join(FILE_NAME);
    let (mut p, mut memory) = Persist::new(Some(Store::new(path.clone())));
    let list = [dev("a"), dev("b")];

    // Changes in the sheet are in memory only.
    p.set(Setting::HardwareDecode(true), &list);
    p.set(Setting::AudioOutput(2), &list);
    assert!(!path.exists());
    assert!(p.settings.hardware_decode);
    assert_eq!(p.settings.audio_output.as_deref(), Some("b"));

    // The sheet closes: one write with everything.
    p.sheet_closed(&memory);
    let (s, _) = Store::new(path.clone()).load();
    assert!(s.hardware_decode);
    assert_eq!(s.audio_output.as_deref(), Some("b"));

    // Closing again with no change writes nothing.
    std::fs::remove_file(&path).unwrap();
    p.sheet_closed(&memory);
    assert!(!path.exists());
    // A value set to what it was is no change.
    p.set(Setting::HardwareDecode(true), &list);
    p.sheet_closed(&memory);
    assert!(!path.exists());

    // A pairing change writes at once, and carries the settings with it.
    let dv = devices();
    memory.remember_choice(&dv.cameras[0], None, Some(&dv.audio_inputs[0]));
    p.pairing_changed(&memory);
    let (s, m) = Store::new(path.clone()).load();
    assert!(s.hardware_decode);
    assert_eq!(m.last_camera(), Some("id-alpha"));

    // With no file store, nothing is written anywhere.
    let (mut none, memory) = Persist::new(None);
    none.set(Setting::PlayOnOpen(true), &[]);
    none.sheet_closed(&memory);
    none.pairing_changed(&memory);
    assert!(none.settings.play_on_open);
}

#[test]
fn settings_atomic_write() {
    let d = dir("atomic");
    let path = d.join(FILE_NAME);
    let store = Store::new(path.clone());
    store
        .save(&Settings::default(), &Memory::default())
        .unwrap();
    // No temporary file stays behind.
    let names: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, [FILE_NAME]);

    // A write that cannot finish leaves the target as it was and cleans up. The target is a
    // directory here, so the rename fails after the temporary file was written.
    let blocked = d.join("blocked");
    std::fs::create_dir_all(blocked.join("sub")).unwrap();
    let bad = Store::new(blocked.clone());
    assert!(bad.save(&Settings::default(), &Memory::default()).is_err());
    assert!(blocked.join("sub").is_dir());
    let left_over = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with(".tmp"));
    assert_eq!(left_over, None);

    // A reader that runs while saves go on sees a whole file every time.
    let reader_path = path.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stop.clone();
    let reader = std::thread::spawn(move || {
        let mut reads = 0;
        while !flag.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(t) = std::fs::read_to_string(&reader_path) {
                assert!(
                    serde_json::from_str::<serde_json::Value>(&t).is_ok(),
                    "partial file: {t:?}"
                );
                reads += 1;
            }
        }
        reads
    });
    for i in 0..300 {
        let s = Settings {
            audio_output: Some("x".repeat(i * 20)),
            ..Settings::default()
        };
        store.save(&s, &Memory::default()).unwrap();
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(reader.join().unwrap() > 0);
}

struct Quiet(Rc<RefCell<Vec<&'static str>>>);

impl Player for Quiet {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        Vec::new()
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.0.borrow_mut().push("release");
        None
    }
}

#[test]
fn hwdec_applies_next_open() {
    let file = std::env::temp_dir().join(format!("anyplay-hwdec-{}.bin", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    let options = Arc::new(Mutex::new(Settings::default().options(&[])));
    let seen: Rc<RefCell<Vec<bool>>> = Rc::default();
    let events: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let (s, e) = (seen.clone(), events.clone());
    let mut session = Session::new(factory(options.clone(), move |o: &Options| {
        s.borrow_mut().push(o.hwdec);
        Ok(Box::new(Quiet(e.clone())) as Box<dyn Player>)
    }));
    session.open(&file);
    assert_eq!(*seen.borrow(), [false]);

    // The sheet turns it on while the file plays: nothing runs again.
    let mut p = Persist::new(None).0;
    p.set(Setting::HardwareDecode(true), &[]);
    *options.lock().unwrap() = p.settings.options(&[]);
    assert_eq!(*seen.borrow(), [false]);
    assert!(
        events.borrow().is_empty(),
        "the running core was not touched"
    );
    assert!(session.player_ref().is_some());

    // The next open uses it, and turning it off again reaches the open after that.
    session.open(&file);
    assert_eq!(*seen.borrow(), [false, true]);
    p.set(Setting::HardwareDecode(false), &[]);
    *options.lock().unwrap() = p.settings.options(&[]);
    session.open(&file);
    assert_eq!(*seen.borrow(), [false, true, false]);
    let _ = std::fs::remove_file(file);
}

/// A file from a version that had COLOR CORRECTION still opens. The key does nothing.
#[test]
fn a_file_with_color_correction_still_loads() {
    let d = dir("color_correction");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        &path,
        r#"{"play_on_open": true, "display_color_correction": true}"#,
    )
    .unwrap();
    let (s, _) = Store::new(path).load();
    let want = Settings {
        play_on_open: true,
        ..Settings::default()
    };
    assert_eq!(s, want);
}

#[test]
fn options_follow_the_settings() {
    let list = [dev("coreaudio/a"), dev("coreaudio/b")];
    let on = Settings {
        hardware_decode: true,
        audio_output: Some("coreaudio/b".into()),
        ..Settings::default()
    };
    let o = on.options(&list);
    assert!(o.hwdec);
    assert!(
        o.extra
            .contains(&("audio-device".into(), "coreaudio/b".into()))
    );
    // A device that is gone, or a name that was never one, is the system default.
    let gone = Settings {
        audio_output: Some("coreaudio/unplugged".into()),
        ..Settings::default()
    };
    let no_device = |s: &Settings| {
        s.options(&list)
            .extra
            .iter()
            .all(|(k, _)| k != "audio-device")
    };
    assert!(no_device(&gone));
    assert!(no_device(&Settings::default()));
}

#[test]
fn audio_output_index_zero_is_the_system_device() {
    let list = [dev("a"), dev("b")];
    let mut s = Settings::default();
    s.apply(Setting::AudioOutput(2), &list);
    assert_eq!(s.audio_output.as_deref(), Some("b"));
    let v = s.view(&list);
    assert_eq!(v.audio_output.options.len(), 3);
    assert_eq!(v.audio_output.selected, Some(2));
    s.apply(Setting::AudioOutput(0), &list);
    assert_eq!(s.audio_output, None);
    assert_eq!(s.view(&list).audio_output.selected, Some(0));
    // An index outside the list is the system device too.
    s.apply(Setting::AudioOutput(9), &list);
    assert_eq!(s.audio_output, None);
    // A saved device that is not listed shows as the system device.
    s.audio_output = Some("zzz".into());
    assert_eq!(s.view(&list).audio_output.selected, Some(0));
}

#[test]
fn audio_device_list_parses() {
    let json = r#"[
        {"name": "auto", "description": "Autoselect device"},
        {"name": "coreaudio/BuiltIn", "description": "MacBook Speakers"},
        {"name": "coreaudio/NoText", "description": ""},
        {"name": "", "description": "empty"},
        {"description": "no name"},
        7
    ]"#;
    let got = parse_audio_devices(json);
    assert_eq!(
        got,
        [
            AudioDevice {
                name: "coreaudio/BuiltIn".into(),
                description: "MacBook Speakers".into()
            },
            AudioDevice {
                name: "coreaudio/NoText".into(),
                description: "coreaudio/NoText".into()
            },
        ]
    );
    assert!(parse_audio_devices("").is_empty());
    assert!(parse_audio_devices("{\"a\":1}").is_empty());
}

#[test]
#[ignore = "long"]
fn audio_devices_come_from_mpv() {
    // A machine may have no output at all, so only the shape is checked.
    for d in anyplay_app::settings::audio_devices() {
        assert!(!d.name.is_empty() && d.name != "auto" && !d.description.is_empty());
    }
}

#[test]
fn right_width_saved_and_restored() {
    let d = dir("right-width");
    let path = d.join(FILE_NAME);
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    // No saved width: the shell uses its default.
    assert_eq!(p.settings.right_width, None);
    assert_eq!(p.settings.right_width(), None);

    // The end of a drag writes at once, in whole pixels.
    p.set_right_width(660.4, &memory);
    assert_eq!(Store::new(path.clone()).load().0.right_width, Some(660));

    // The next start reads it back as the shell's width.
    let (restored, _) = Persist::new(Some(Store::new(path.clone())));
    assert_eq!(restored.settings.right_width(), Some(660.0));
    let mut shell = anyplay_ui::shell::Shell::default();
    shell.view.right_width = restored.settings.right_width();
    assert_eq!(shell.view.right_width, Some(660.0));

    // The same width again is no change and writes nothing.
    std::fs::remove_file(&path).unwrap();
    p.set_right_width(660.0, &memory);
    assert!(!path.exists());

    // A setting change from the top bar keeps the width in the file.
    anyplay_app::app::change_setting(&mut p, Setting::PlayOnOpen(true), &[], &memory);
    let (s, _) = Store::new(path.clone()).load();
    assert!(s.play_on_open);
    assert_eq!(s.right_width, Some(660));

    // The reset by double click saves the default like any width.
    p.set_right_width(560.0, &memory);
    assert_eq!(Store::new(path.clone()).load().0.right_width, Some(560));

    // A value that is not a width is no width, and the other settings stay.
    for bad in ["-5", "0", "\"wide\"", "1e12", "null", "12.5"] {
        std::fs::write(
            &path,
            format!(r#"{{"play_on_open":true,"right_width":{bad}}}"#),
        )
        .unwrap();
        let (s, _) = Store::new(path.clone()).load();
        assert_eq!(s.right_width, None, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }
    // Widths that are not finite never reach the file.
    p.set_right_width(f32::NAN, &memory);
    p.set_right_width(-1.0, &memory);
    assert_eq!(p.settings.right_width, Some(560));

    // With no file store, nothing is written anywhere.
    let (mut none, memory) = Persist::new(None);
    none.set_right_width(700.0, &memory);
    assert_eq!(none.settings.right_width(), Some(700.0));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ballistics_setting_is_saved_and_loaded() {
    // DIGITAL PEAK is the default, also for a file from before the setting.
    assert_eq!(Settings::default().ballistics, Ballistics::DigitalPeak);
    let d = dir("ballistics");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(&path, r#"{"settings_version": 1, "play_on_open": true}"#).unwrap();
    let store = Store::new(path.clone());
    assert_eq!(store.load().0.ballistics, Ballistics::DigitalPeak);

    for choice in Ballistics::ALL {
        let s = Settings {
            ballistics: choice,
            ..Settings::default()
        };
        store.save(&s, &Memory::default()).unwrap();
        assert_eq!(store.load().0, s, "{choice:?}");
    }
    // Saved as a word, so the file stays readable by a person.
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["ballistics"], "ppm_type_2");

    // An unknown word or the wrong type keeps the default, and the other values still load.
    for bad in [r#""purple""#, "3", "null", r#""VU""#] {
        std::fs::write(
            &path,
            format!(r#"{{"play_on_open": true, "ballistics": {bad}}}"#),
        )
        .unwrap();
        let (s, _) = store.load();
        assert_eq!(s.ballistics, Ballistics::DigitalPeak, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }
    // A change from the panel reaches the settings and the meter rules.
    let mut s = Settings::default();
    s.apply(anyplay_ui::action::Setting::Ballistics(Ballistics::Vu), &[]);
    assert_eq!(s.ballistics, Ballistics::Vu);
    assert_eq!(s.meter_ballistics(), anyplay_meters::model::Ballistics::Vu);
    assert_eq!(s.view(&[]).ballistics, Ballistics::Vu);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn meter_height_is_saved_and_loaded() {
    // No saved height is the shared default, also for a file from before the setting.
    assert_eq!(Settings::default().meter_height, None);
    assert_eq!(Settings::default().meter_height(), None);
    let d = dir("meter_height");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(&path, r#"{"settings_version": 1, "play_on_open": true}"#).unwrap();
    let store = Store::new(path.clone());
    assert_eq!(store.load().0.meter_height, None);

    let s = Settings {
        meter_height: Some(333),
        ..Settings::default()
    };
    store.save(&s, &Memory::default()).unwrap();
    assert_eq!(store.load().0, s);
    assert_eq!(store.load().0.meter_height(), Some(333.0));
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        v["computers"].as_object().unwrap().values().next().unwrap()["meter_height"],
        333
    );

    // Damage keeps the default and the other values still load.
    for bad in ["0", "-5", "1.5", r#""tall""#, "null", "99999999"] {
        std::fs::write(
            &path,
            format!(r#"{{"play_on_open": true, "meter_height": {bad}}}"#),
        )
        .unwrap();
        let (s, _) = store.load();
        assert_eq!(s.meter_height, None, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }

    // The drag writes at once, and the reset clears the value.
    let mut p = Persist::new(Some(Store::new(path.clone()))).0;
    p.set_meter_height(Some(280.0), &Memory::default());
    assert_eq!(Store::new(path.clone()).load().0.meter_height, Some(280));
    p.set_meter_height(None, &Memory::default());
    assert_eq!(Store::new(path.clone()).load().0.meter_height, None);
    p.set_meter_height(Some(f32::NAN), &Memory::default());
    assert_eq!(p.settings.meter_height, None);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn scrub_setting_is_saved_and_loaded() {
    let d = dir("scrub");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    let store = Store::new(path.clone());
    for mode in ScrubMode::ALL {
        let s = Settings {
            scrub: mode,
            ..Settings::default()
        };
        store.save(&s, &Memory::default()).unwrap();
        assert_eq!(store.load().0.scrub, mode, "{mode:?}");
    }
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["scrub"], "quality");
    // A file from before the setting, or a bad value, gives SPEED.
    for text in [
        r#"{"play_on_open": true}"#,
        r#"{"scrub": "SPEED"}"#,
        r#"{"scrub": 3}"#,
    ] {
        std::fs::write(&path, text).unwrap();
        assert_eq!(store.load().0.scrub, ScrubMode::Speed, "{text}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn smoothing_setting_is_saved() {
    let d = dir("smoothing");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    let store = Store::new(path.clone());
    for s in Smoothing::ALL {
        let settings = Settings {
            smoothing: s,
            ..Settings::default()
        };
        store.save(&settings, &Memory::default()).unwrap();
        assert_eq!(store.load().0.smoothing, s, "{s:?}");
    }
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["smoothing"], "high");
    // A file from before the setting, or a bad value, gives LOW.
    for text in [
        r#"{"play_on_open": true}"#,
        r#"{"smoothing": "HIGH"}"#,
        r#"{"smoothing": 2}"#,
    ] {
        std::fs::write(&path, text).unwrap();
        assert_eq!(store.load().0.smoothing, Smoothing::Low, "{text}");
    }
    // A press in a graph tab writes the file at once and reaches the UI's model.
    std::fs::remove_file(&path).unwrap();
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    anyplay_app::app::change_setting(&mut p, Setting::Smoothing(Smoothing::Off), &[], &memory);
    assert_eq!(Store::new(path.clone()).load().0.smoothing, Smoothing::Off);
    assert_eq!(p.settings.view(&[]).smoothing, Smoothing::Off);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn smoothing_defaults_to_low() {
    assert_eq!(Settings::default().smoothing, Smoothing::Low);
    assert_eq!(
        anyplay_ui::model::Settings::default().smoothing,
        Smoothing::Low
    );
    assert_eq!(Smoothing::default().window_s(), 1.0);
}

#[test]
fn scrub_setting_defaults_to_fast() {
    assert_eq!(Settings::default().scrub, ScrubMode::Speed);
}

#[test]
fn settings_alpha_background_round_trips() {
    // SPEC 7.12: the checkerboard is the default, also for a file from before the setting.
    assert_eq!(
        Settings::default().alpha_background,
        AlphaBackground::Checkerboard
    );
    let d = dir("alpha");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(&path, r#"{"settings_version": 1, "play_on_open": true}"#).unwrap();
    let store = Store::new(path.clone());
    assert_eq!(
        store.load().0.alpha_background,
        AlphaBackground::Checkerboard
    );

    for choice in AlphaBackground::ALL {
        let s = Settings {
            alpha_background: choice,
            ..Settings::default()
        };
        store.save(&s, &Memory::default()).unwrap();
        assert_eq!(store.load().0, s, "{choice:?}");
    }
    // Saved as a word, so the file stays readable by a person.
    let text = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["alpha_background"], "gray");

    // An unknown word or the wrong type keeps the default, and the other values still load.
    for bad in [r#""purple""#, "3", "null", r#""GRAY""#] {
        std::fs::write(
            &path,
            format!(r#"{{"play_on_open": true, "alpha_background": {bad}}}"#),
        )
        .unwrap();
        let s = store.load().0;
        assert_eq!(s.alpha_background, AlphaBackground::Checkerboard, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }

    // The top bar's choice reaches the settings, the top bar's view, and the file at once.
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    anyplay_app::app::change_setting(
        &mut p,
        Setting::AlphaBackground(AlphaBackground::White),
        &[],
        &memory,
    );
    assert_eq!(
        p.settings.view(&[]).alpha_background,
        AlphaBackground::White
    );
    assert_eq!(
        Store::new(path).load().0.alpha_background,
        AlphaBackground::White
    );
    // It is not a core option: a change shows on the running picture, with no new open.
    let white = Settings {
        alpha_background: AlphaBackground::White,
        ..Settings::default()
    };
    assert_eq!(
        white.options(&[]).pairs(),
        Settings::default().options(&[]).pairs()
    );
}

#[test]
fn settings_still_saved() {
    // With no sheet to close, each change from the top bar writes the file at once.
    let d = dir("top-bar");
    let path = d.join(FILE_NAME);
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    let list = [dev("a"), dev("b")];
    anyplay_app::app::change_setting(&mut p, Setting::PlayOnOpen(true), &list, &memory);
    let (s, _) = Store::new(path.clone()).load();
    assert!(s.play_on_open);
    anyplay_app::app::change_setting(&mut p, Setting::AudioOutput(2), &list, &memory);
    anyplay_app::app::change_setting(&mut p, Setting::HardwareDecode(true), &list, &memory);
    let (s, _) = Store::new(path.clone()).load();
    assert_eq!(s.audio_output.as_deref(), Some("b"));
    assert!(s.hardware_decode);
    assert!(s.play_on_open);

    // A press that changes nothing writes nothing.
    std::fs::remove_file(&path).unwrap();
    anyplay_app::app::change_setting(&mut p, Setting::HardwareDecode(true), &list, &memory);
    assert!(!path.exists());
}

#[test]
fn old_alpha_view_settings_still_load() {
    let d = dir("alpha-view");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    let store = Store::new(path.clone());
    let load = |text: &str| {
        std::fs::write(&path, text).unwrap();
        store.load().0
    };
    // No saved view, or a file from before the switch: FILL.
    assert_eq!(Settings::default().alpha_view, AlphaView::Fill);
    assert_eq!(
        load(r#"{"play_on_open": true}"#).alpha_view,
        AlphaView::Fill
    );
    // The old names map to the new ones. FILL + KEY is now SPLIT.
    assert_eq!(
        load(r#"{"alpha_view": "fill"}"#).alpha_view,
        AlphaView::Fill
    );
    assert_eq!(load(r#"{"alpha_view": "key"}"#).alpha_view, AlphaView::Key);
    assert_eq!(
        load(r#"{"alpha_view": "fill_key"}"#).alpha_view,
        AlphaView::Split
    );
    assert_eq!(
        load(r#"{"alpha_view": "split"}"#).alpha_view,
        AlphaView::Split
    );
    // A bad word or the wrong type keeps the default, and the other values still load.
    for bad in [r#""purple""#, "3", "null", r#""SPLIT""#] {
        let s = load(&format!(r#"{{"play_on_open": true, "alpha_view": {bad}}}"#));
        assert_eq!(s.alpha_view, AlphaView::Fill, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }
    // The switch saves at once, as the new word, and loads back.
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    anyplay_app::app::change_setting(&mut p, Setting::AlphaView(AlphaView::Split), &[], &memory);
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["alpha_view"], "split");
    assert_eq!(store.load().0.alpha_view, AlphaView::Split);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn theme_setting_defaults_to_system() {
    assert_eq!(Settings::default().theme, ThemeSetting::System);
    // A file from before the setting, and a damaged value, also give SYSTEM.
    let d = dir("theme-default");
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join(FILE_NAME);
    let store = Store::new(path.clone());
    std::fs::write(&path, r#"{"settings_version": 1, "play_on_open": true}"#).unwrap();
    assert_eq!(store.load().0.theme, ThemeSetting::System);
    for bad in [r#""purple""#, "3", "null", r#""LIGHT""#] {
        std::fs::write(
            &path,
            format!(r#"{{"play_on_open": true, "theme": {bad}}}"#),
        )
        .unwrap();
        let s = store.load().0;
        assert_eq!(s.theme, ThemeSetting::System, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }
    assert_eq!(
        Settings::default().view(&[]).theme,
        ThemeSetting::System,
        "the sheet shows SYSTEM"
    );
}

#[test]
fn theme_setting_is_saved_and_loaded() {
    let d = dir("theme-saved");
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join(FILE_NAME);
    let store = Store::new(path.clone());
    for choice in ThemeSetting::ALL {
        let s = Settings {
            theme: choice,
            ..Settings::default()
        };
        store.save(&s, &Memory::default()).unwrap();
        assert_eq!(store.load().0, s, "{choice:?}");
    }
    // Saved as a word, so a person can read the file.
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["theme"], "light");

    // The sheet's choice reaches the settings, the sheet's view, and the file at once.
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    anyplay_app::app::change_setting(&mut p, Setting::Theme(ThemeSetting::Dark), &[], &memory);
    assert_eq!(p.settings.theme, ThemeSetting::Dark);
    assert_eq!(p.settings.view(&[]).theme, ThemeSetting::Dark);
    assert_eq!(store.load().0.theme, ThemeSetting::Dark);
}

#[test]
fn decklink_box_and_output_default_off_and_survive_damage() {
    let d = dir("decklink-damage");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    for text in [
        r#"{"decklink": "yes", "output": 7}"#,
        r#"{"decklink": 1}"#,
        "{}",
    ] {
        std::fs::write(&path, text).unwrap();
        let (s, _) = Store::new(path.clone()).load();
        assert!(!s.decklink, "{text}");
        assert_eq!(s.output, None, "{text}");
    }
}

#[test]
fn the_box_setting_sets_the_flag_and_output_waits_for_its_list() {
    let mut s = Settings::default();
    s.apply(Setting::InstallDecklink(true), &[]);
    assert!(s.decklink);
    s.apply(Setting::InstallDecklink(false), &[]);
    assert!(!s.decklink);
    let outputs = [
        OutputChoice {
            id: "card0/Hp59".into(),
            label: "Card  \u{2009}  1080p 59.94".into(),
        },
        OutputChoice {
            id: "card0/Hp50".into(),
            label: "Card  \u{2009}  1080p 50".into(),
        },
    ];
    // Index 0 is NO OUTPUT.
    s.apply_output(2, &outputs);
    assert_eq!(s.output.as_deref(), Some("card0/Hp50"));
    s.apply_output(0, &outputs);
    assert_eq!(s.output, None);
    s.apply_output(9, &outputs);
    assert_eq!(s.output, None, "an index outside the list is NO OUTPUT");
}

#[test]
fn output_view_lists_no_output_first_and_drops_a_card_that_is_gone() {
    let outputs = [OutputChoice {
        id: "card0/Hp59".into(),
        label: "Card".into(),
    }];
    let mut s = Settings {
        output: Some("card0/Hp59".into()),
        ..Settings::default()
    };
    let v = s.view_with(&[], Decklink::default(), &outputs);
    assert_eq!(v.output.options, [labels::NO_OUTPUT, "Card"]);
    assert_eq!(v.output.selected, Some(1));
    s.output = Some("card9/gone".into());
    let v = s.view_with(&[], Decklink::default(), &outputs);
    assert_eq!(v.output.selected, Some(0));
    // The remembered choice stays in the file: the card may come back.
    assert_eq!(s.output.as_deref(), Some("card9/gone"));
}

#[test]
fn ndi_box_defaults_off_survives_damage_and_follows_the_setting() {
    let d = dir("ndi-damage");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    for text in [r#"{"ndi": "yes"}"#, r#"{"ndi": 1}"#, "{}"] {
        std::fs::write(&path, text).unwrap();
        let (s, _) = Store::new(path.clone()).load();
        assert!(!s.ndi, "{text}");
    }
    let mut s = Settings::default();
    s.apply(Setting::InstallNdi(true), &[]);
    assert!(s.ndi && !s.decklink, "one box does not set the other");
    s.apply(Setting::InstallNdi(false), &[]);
    assert!(!s.ndi);
}

#[test]
fn loudness_target_is_saved_and_loaded() {
    // NONE is the default, also for a file from before the setting.
    assert_eq!(
        Settings::default().loudness_target,
        LoudnessTargetKind::None
    );
    assert!(Settings::default().target().is_none());
    let d = dir("target");
    let path = d.join(FILE_NAME);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(&path, r#"{"settings_version": 1, "play_on_open": true}"#).unwrap();
    let store = Store::new(path.clone());
    assert_eq!(store.load().0.loudness_target, LoudnessTargetKind::None);

    for kind in LoudnessTargetKind::ALL {
        let s = Settings {
            loudness_target: kind,
            custom_target: CustomTarget {
                integrated_tenths: -160,
                tolerance_tenths: 15,
                true_peak_tenths: -20,
            },
            ..Settings::default()
        };
        store.save(&s, &Memory::default()).unwrap();
        assert_eq!(store.load().0, s, "{kind:?}");
    }
    // Saved as words and numbers, so a person can read the file.
    let text = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["loudness_target"], "custom");
    assert_eq!(v["custom_target"]["integrated_tenths"], -160);

    // An unknown word or the wrong type keeps NONE, a bad number keeps the R128 default, and the
    // other values still load.
    for bad in [r#""purple""#, "3", "null", r#""R128""#] {
        std::fs::write(
            &path,
            format!(r#"{{"play_on_open": true, "loudness_target": {bad}}}"#),
        )
        .unwrap();
        let s = store.load().0;
        assert_eq!(s.loudness_target, LoudnessTargetKind::None, "{bad}");
        assert!(s.play_on_open, "{bad}");
    }
    std::fs::write(
        &path,
        r#"{"loudness_target": "custom", "custom_target": {"integrated_tenths": 900, "tolerance_tenths": "x", "true_peak_tenths": -25}}"#,
    )
    .unwrap();
    let s = store.load().0;
    assert_eq!(s.loudness_target, LoudnessTargetKind::Custom);
    assert_eq!(s.custom_target.integrated_tenths, -230);
    assert_eq!(s.custom_target.tolerance_tenths, 10);
    assert_eq!(s.custom_target.true_peak_tenths, -25);

    // The preset values reach the check, and the choice reaches the view and the file at once.
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    anyplay_app::app::change_setting(
        &mut p,
        Setting::LoudnessTarget(LoudnessTargetKind::Atsc),
        &[],
        &memory,
    );
    let t = p.settings.target().unwrap();
    assert_eq!(
        (t.integrated_lufs, t.tolerance_lu, t.true_peak_dbtp),
        (-24.0, 2.0, -2.0)
    );
    assert_eq!(
        p.settings.view(&[]).loudness_target,
        LoudnessTargetKind::Atsc
    );
    assert_eq!(
        Store::new(path).load().0.loudness_target,
        LoudnessTargetKind::Atsc
    );
    // It is not a core option: no new open is needed.
    let atsc = Settings {
        loudness_target: LoudnessTargetKind::Atsc,
        ..Settings::default()
    };
    assert_eq!(
        atsc.options(&[]).extra,
        Settings::default().options(&[]).extra
    );
}

#[test]
fn recent_files_keep_ten_newest_first() {
    let mut list: Vec<String> = Vec::new();
    for i in 0..12 {
        list = push_recent_file(&list, &format!("/m/{i}.mov"));
    }
    assert_eq!(list.len(), RECENT_FILES);
    assert_eq!(list[0], "/m/11.mov");
    assert_eq!(list[9], "/m/2.mov");
    // A file that opens again moves to the top, once.
    let list = push_recent_file(&list, "/m/5.mov");
    assert_eq!(list[0], "/m/5.mov");
    assert_eq!(list.iter().filter(|p| *p == "/m/5.mov").count(), 1);
    assert_eq!(list.len(), RECENT_FILES);

    // Persist keeps the list in the settings file.
    let d = dir("recent_files");
    let path = d.join(FILE_NAME);
    let (mut p, memory) = Persist::new(Some(Store::new(path.clone())));
    p.file_opened(Path::new("/m/x.mov"), &memory);
    p.file_opened(Path::new("/m/y.mov"), &memory);
    let (s, _) = Store::new(path).load();
    assert_eq!(s.recent_files, ["/m/y.mov", "/m/x.mov"]);
}

#[test]
fn portable_folder_beside_the_app_wins() {
    let d = dir("portable");
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| std::ffi::OsString::from(v))
        }
    };
    // macOS: beside AnyPlay.app, never inside it.
    let exe = d.join("Tools/AnyPlay.app/Contents/MacOS/anyplay");
    assert_eq!(portable_dir(&exe), Some(d.join("Tools").join(DATA_DIR)));
    // Windows and a bare binary: beside the exe.
    let exe_win = d.join("AnyPlay/AnyPlay.exe");
    assert_eq!(
        portable_dir(&exe_win),
        Some(d.join("AnyPlay").join(DATA_DIR))
    );

    // No folder: the OS folder.
    let home = env(&[
        ("HOME", "/Users/op"),
        ("APPDATA", r"C:\Users\op\AppData\Roaming"),
    ]);
    assert_eq!(
        config_dir(Some(&exe), home, "macos"),
        Some(PathBuf::from(
            "/Users/op/Library/Application Support/AnyPlay"
        ))
    );
    assert_eq!(
        config_dir(Some(&exe_win), home, "windows"),
        Some(PathBuf::from(r"C:\Users\op\AppData\Roaming").join("AnyPlay"))
    );
    // The folder exists: it wins over the OS folder.
    std::fs::create_dir_all(d.join("Tools").join(DATA_DIR)).unwrap();
    assert_eq!(
        config_dir(Some(&exe), home, "macos"),
        Some(d.join("Tools").join(DATA_DIR))
    );
    // The test override wins over both.
    let over = env(&[("ANYPLAY_CONFIG_DIR", "/tmp/x"), ("HOME", "/Users/op")]);
    assert_eq!(
        config_dir(Some(&exe), over, "macos"),
        Some(PathBuf::from("/tmp/x"))
    );
    // The LUT folder sits beside the settings file.
    let store = Store::new(d.join("Tools").join(DATA_DIR).join(FILE_NAME));
    assert_eq!(
        store.luts_dir(),
        Some(d.join("Tools").join(DATA_DIR).join(LUTS_DIR))
    );
}

#[test]
fn lut_folder_lists_cube_files_by_name() {
    let d = dir("luts");
    std::fs::create_dir_all(d.join("sub.cube")).unwrap();
    for f in ["b.CUBE", "A.cube", "notes.txt", ".cube.bak", "._A.cube"] {
        std::fs::write(d.join(f), "").unwrap();
    }
    let names: Vec<String> = anyplay_app::lut::library(&d)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["A.cube", "b.CUBE"]);
    assert!(anyplay_app::lut::library(&d.join("missing")).is_empty());
}

fn json_of(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn two_computers_share_the_theme_and_keep_their_own_devices() {
    let d = dir("two_computers");
    let mac = || Store::for_computer(d.join(FILE_NAME), "mac".into());
    let pc = || Store::for_computer(d.join(FILE_NAME), "pc".into());

    let (mut p, mut memory) = Persist::new(Some(mac()));
    memory.remember_camera(&devices().cameras[0]);
    p.set(Setting::Theme(ThemeSetting::Light), &[]);
    p.set(Setting::HardwareDecode(true), &[]);
    p.set(Setting::AudioOutput(1), &[dev("mac-out")]);
    p.sheet_closed(&memory);
    p.set_right_width(600.0, &memory);
    p.file_opened(Path::new("/Volumes/USB/a.mov"), &memory);

    // The PC starts with the shared values and nothing of the Mac's.
    let (mut p, memory) = Persist::new(Some(pc()));
    assert_eq!(p.settings.theme, ThemeSetting::Light);
    assert_eq!(
        p.settings,
        Settings {
            theme: ThemeSetting::Light,
            ..Settings::default()
        }
    );
    assert_eq!(memory.last_camera(), None);
    p.set(Setting::Theme(ThemeSetting::Dark), &[]);
    p.set(Setting::AudioOutput(1), &[dev("pc-out")]);
    p.sheet_closed(&memory);

    let (s, m) = mac().load();
    assert_eq!(s.theme, ThemeSetting::Dark);
    assert_eq!(s.audio_output.as_deref(), Some("mac-out"));
    assert!(s.hardware_decode);
    assert_eq!(s.right_width, Some(600));
    assert_eq!(s.recent_files, ["/Volumes/USB/a.mov"]);
    assert_eq!(m.last_camera(), Some("id-alpha"));
    assert_eq!(pc().load().0.audio_output.as_deref(), Some("pc-out"));
}

#[test]
fn flat_settings_file_moves_into_the_computer_section() {
    let d = dir("flat");
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join(FILE_NAME);
    std::fs::write(
        &path,
        r#"{"settings_version": 1, "theme": "light", "hardware_decode": true,
            "audio_output": "out", "recent_files": ["/a.mov"],
            "live": {"last_camera": "cam", "cameras": {}}}"#,
    )
    .unwrap();
    let mac = Store::for_computer(path.clone(), "mac".into());
    let (s, m) = mac.load();
    assert!(s.hardware_decode && s.theme == ThemeSetting::Light);
    assert_eq!(s.audio_output.as_deref(), Some("out"));
    assert_eq!(m.last_camera(), Some("cam"));

    mac.save(&s, &m).unwrap();
    assert_eq!(mac.load().0, s);
    assert_eq!(mac.load().1.last_camera(), Some("cam"));
    let v = json_of(&path);
    for key in ["audio_output", "recent_files", "live", "hardware_decode"] {
        assert!(v.get(key).is_none(), "{key} is still at the top level");
        assert!(v["computers"]["mac"].get(key).is_some(), "{key}");
    }
    let pc = Store::for_computer(path, "pc".into()).load().0;
    assert!(pc.recent_files.is_empty() && pc.audio_output.is_none());
}

#[test]
fn save_keeps_what_a_newer_version_wrote() {
    let d = dir("newer");
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join(FILE_NAME);
    std::fs::write(
        &path,
        r#"{"settings_version": 9, "theme": "sepia", "new_pref": [1, 2],
            "captions": {"size": "huge", "new_look": 3},
            "recent_streams": ["srt://10.0.0.2:9000?passphrase=secretsecret"],
            "computers": {"mac": {"new_own": "x"}, "pc": {"audio_output": "pc-out", "new_own": 5}}}"#,
    )
    .unwrap();
    let (mut p, memory) = Persist::new(Some(Store::for_computer(path.clone(), "mac".into())));
    assert_eq!(p.settings.theme, ThemeSetting::System);
    p.set(Setting::PlayOnOpen(true), &[]);
    p.sheet_closed(&memory);
    let v = json_of(&path);
    assert_eq!(v["play_on_open"], true);
    assert_eq!(v["settings_version"], 9);
    assert_eq!(v["theme"], "sepia");
    assert_eq!(v["captions"]["size"], "huge");
    assert_eq!(v["captions"]["new_look"], 3);
    assert_eq!(v["new_pref"], serde_json::json!([1, 2]));
    assert_eq!(v["computers"]["mac"]["new_own"], "x");
    assert_eq!(
        v["computers"]["pc"],
        serde_json::json!({"audio_output": "pc-out", "new_own": 5})
    );
    assert!(!v.to_string().contains("secretsecret"));

    // The operator's own choice replaces the word.
    p.set(Setting::Theme(ThemeSetting::Dark), &[]);
    p.sheet_closed(&memory);
    assert_eq!(json_of(&path)["theme"], "dark");
}

#[test]
fn portable_folder_one_level_up_serves_both_apps() {
    let d = dir("one_up");
    let mac = d.join("AnyPlay.app/Contents/MacOS/anyplay");
    let win = d.join("AnyPlay-1.0.0-windows-x64/AnyPlay.exe");
    let up = d.join(DATA_DIR);
    let none = |_: &str| None;
    // Both apps make the folder in the same place.
    assert_eq!(new_portable_dir(&mac), Some(up.clone()));
    assert_eq!(new_portable_dir(&win), Some(up.clone()));
    assert_eq!(portable_target(Some(&win), none), Some(up.clone()));
    std::fs::create_dir_all(&up).unwrap();
    assert_eq!(config_dir(Some(&mac), none, "macos"), Some(up.clone()));
    assert_eq!(config_dir(Some(&win), none, "windows"), Some(up.clone()));
    // The folder beside the app wins over the one above.
    let beside = d.join("AnyPlay-1.0.0-windows-x64").join(DATA_DIR);
    std::fs::create_dir_all(&beside).unwrap();
    assert_eq!(config_dir(Some(&win), none, "windows"), Some(beside));
    // The test override leaves nothing to offer.
    assert_eq!(
        portable_target(Some(&win), |k| (k == "ANYPLAY_CONFIG_DIR")
            .then(|| "/tmp/x".into())),
        None
    );
}

#[test]
fn make_portable_copies_the_settings_and_luts() {
    let d = dir("make");
    let old = d.join("os");
    std::fs::create_dir_all(old.join(LUTS_DIR)).unwrap();
    std::fs::write(old.join(LUTS_DIR).join("A.cube"), "lut").unwrap();
    std::fs::write(old.join(FILE_NAME), r#"{"theme": "light", "new_pref": 1}"#).unwrap();
    let target = d.join("usb").join(DATA_DIR);
    std::fs::create_dir_all(d.join("usb")).unwrap();

    let (p, memory) = Persist::new(Some(Store::new(old.join(FILE_NAME))));
    assert_eq!(p.portable_view().state, PortableState::Hidden);
    let mut p = p.with_portable(Some(target.clone()));
    assert_eq!(p.portable_view().state, PortableState::Off);
    assert!(!target.exists(), "nothing is made before the press");

    p.make_portable(&memory).unwrap();
    assert_eq!(p.portable_view().state, PortableState::On);
    assert_eq!(p.luts_dir(), Some(target.join(LUTS_DIR)));
    assert_eq!(
        std::fs::read_to_string(target.join(LUTS_DIR).join("A.cube")).unwrap(),
        "lut"
    );
    assert_eq!(json_of(&target.join(FILE_NAME))["new_pref"], 1);
    // The next change goes to the new folder only.
    p.set(Setting::Theme(ThemeSetting::Dark), &[]);
    p.sheet_closed(&memory);
    assert_eq!(json_of(&target.join(FILE_NAME))["theme"], "dark");
    assert_eq!(json_of(&old.join(FILE_NAME))["theme"], "light");

    // A second window finds the folder made and leaves its file alone.
    let (p, memory) = Persist::new(Some(Store::new(old.join(FILE_NAME))));
    let mut p = p.with_portable(Some(target.clone()));
    p.make_portable(&memory).unwrap();
    assert_eq!(json_of(&target.join(FILE_NAME))["theme"], "dark");
}

#[test]
fn make_portable_failure_gives_its_reason() {
    let d = dir("make_reason");
    let old = d.join("os");
    std::fs::create_dir_all(&old).unwrap();
    let blocked = d.join(DATA_DIR);
    std::fs::write(&blocked, "").unwrap();
    let (p, memory) = Persist::new(Some(Store::new(old.join(FILE_NAME))));
    let mut p = p.with_portable(Some(blocked.clone()));
    assert_eq!(p.portable_view().reason, "");
    let error = p.make_portable(&memory).unwrap_err().to_string();
    assert!(!error.is_empty());
    assert_eq!(p.portable_view().reason, error);
    // The next press can work.
    std::fs::remove_file(&blocked).unwrap();
    p.make_portable(&memory).unwrap();
    assert_eq!(p.portable_view().reason, "");
}

#[test]
fn make_portable_failure_keeps_the_old_folder() {
    let d = dir("make_fails");
    let old = d.join("os");
    let usb = d.join("usb");
    std::fs::create_dir_all(&usb).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    // The place for the folder is a file, as it is refused on a read-only drive.
    let blocked = usb.join(DATA_DIR);
    std::fs::write(&blocked, "").unwrap();
    let (p, memory) = Persist::new(Some(Store::new(old.join(FILE_NAME))));
    let mut p = p.with_portable(Some(blocked.clone()));
    assert!(p.make_portable(&memory).is_err());
    assert_eq!(p.portable_view().state, PortableState::Failed);
    assert_eq!(p.luts_dir(), Some(old.join(LUTS_DIR)));
    std::fs::remove_file(&blocked).unwrap();

    // A failure after the folder was made takes the folder away again.
    std::fs::create_dir_all(old.join(FILE_NAME)).unwrap();
    std::fs::create_dir_all(old.join(LUTS_DIR)).unwrap();
    #[cfg(unix)]
    {
        let lut = old.join(LUTS_DIR).join("a.cube");
        // A file that cannot be read. Agents run as root in a container, and root reads a file
        // of mode 0, so Linux takes a file whose first byte is never readable.
        #[cfg(target_os = "linux")]
        std::os::unix::fs::symlink("/proc/self/mem", &lut).unwrap();
        #[cfg(not(target_os = "linux"))]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&lut, "x").unwrap();
            std::fs::set_permissions(&lut, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        assert!(p.make_portable(&memory).is_err());
        assert!(
            !blocked.exists(),
            "an empty folder would win at the next start"
        );
    }
}

#[test]
fn failed_save_is_reported_once() {
    let d = dir("save_fails");
    // The file is a directory, so it cannot be read or replaced.
    std::fs::create_dir_all(d.join(FILE_NAME).join("sub")).unwrap();
    let (mut p, memory) = Persist::new(Some(Store::new(d.join(FILE_NAME))));
    assert!(!p.take_save_failed());
    p.set(Setting::PlayOnOpen(true), &[]);
    p.sheet_closed(&memory);
    assert!(p.take_save_failed());
    assert!(!p.take_save_failed());
}

/// Slots that hold a file or their own factory LUT.
fn files(files: [Option<PathBuf>; 4]) -> [Slot; 4] {
    files.map(|f| f.map_or(Slot::Own, Slot::File))
}

#[test]
fn lut_slots_are_saved_and_follow_the_folder() {
    let d = dir("lut-slots");
    let outside = std::env::temp_dir().join("Elsewhere.cube");
    let store = |d: &Path| Some(Store::new(d.join("a").join(FILE_NAME)));
    let (mut p, memory) = Persist::new(store(&d));
    assert_eq!(p.lut_slots(), files([None, None, None, None]));
    let inside = p.luts_dir().unwrap().join("Show.cube");
    p.set_lut_slots(
        &files([None, Some(inside), Some(outside.clone()), None]),
        &memory,
    );
    // A file of the LUT folder is saved by name, so the folder can move to another drive.
    std::fs::rename(d.join("a"), d.join("b")).unwrap();
    let (p, _) = Persist::new(Some(Store::new(d.join("b").join(FILE_NAME))));
    assert_eq!(p.settings.lut_slots[1].as_deref(), Some("Show.cube"));
    assert_eq!(
        p.lut_slots(),
        files([
            None,
            Some(d.join("b").join(LUTS_DIR).join("Show.cube")),
            Some(outside),
            None
        ])
    );
}

#[test]
fn damaged_lut_slots_give_the_built_ins() {
    let d = dir("lut-slots-bad");
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join(FILE_NAME);
    let load = |text: &str| {
        std::fs::write(&file, text).unwrap();
        Store::new(file.clone()).load().0.lut_slots
    };
    assert_eq!(load("{}"), [None, None, None, None]);
    assert_eq!(load(r#"{"lut_slots": "A.cube"}"#), [None, None, None, None]);
    // Each good entry stays, and a fifth one has no slot.
    assert_eq!(
        load(r#"{"lut_slots": [7, "A.cube", "", null, "E.cube"]}"#),
        [None, Some("A.cube".into()), None, None]
    );
}

#[test]
fn another_window_does_not_undo_the_lut_slots() {
    let file = dir("lut-slots-windows").join(FILE_NAME);
    let window = || Persist::new(Some(Store::new(file.clone())));
    let (mut old, memory) = window();
    old.file_opened(Path::new("/m/a.mov"), &memory);
    let (mut new, _) = window();
    let slots = files([None, None, Some(std::env::temp_dir().join("B.cube")), None]);
    new.set_lut_slots(&slots, &memory);
    old.file_opened(Path::new("/m/b.mov"), &memory);
    assert_eq!(window().0.lut_slots(), slots);
    // The older window has the slots too, and its own RESET ALL still counts.
    assert_eq!(old.lut_slots(), slots);
    old.set_lut_slots(&Default::default(), &memory);
    assert_eq!(window().0.lut_slots(), <[Slot; 4]>::default());
}

#[test]
fn a_factory_lut_in_another_slot_is_saved_beside_the_files() {
    let file = dir("lut-slot-builtins").join(FILE_NAME);
    let window = || Persist::new(Some(Store::new(file.clone())));
    let (mut p, memory) = window();
    let slots = [
        Slot::Factory(Transform::VLog),
        Slot::File(std::env::temp_dir().join("A.cube")),
        Slot::Factory(Transform::SLog3),
        Slot::Own,
    ];
    p.set_lut_slots(&slots, &memory);
    assert_eq!(window().0.lut_slots(), slots);
    // An older version reads `lut_slots` alone, so it holds files and nothing else.
    let saved = json_of(&file);
    assert!(saved["lut_slots"][0].is_null() && saved["lut_slots"][2].is_null());
    assert_eq!(saved["lut_slot_builtins"][0], "vlog");
    assert_eq!(saved["lut_slot_builtins"][2], "slog3");
    p.set_lut_slots(&Default::default(), &memory);
    assert_eq!(window().0.lut_slots(), <[Slot; 4]>::default());
}

#[test]
fn a_file_wins_over_a_factory_lut_in_a_slot() {
    let d = dir("lut-slot-builtins-read");
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join(FILE_NAME);
    // As an older version leaves it after its REPLACE: its file beside the newer key.
    let text = r#"{"lut_slots": ["/l/A.cube", null, null, null],
                   "lut_slot_builtins": ["vlog", "new-log", "vlog", 7]}"#;
    std::fs::write(&file, text).unwrap();
    let (p, _) = Persist::new(Some(Store::new(file)));
    // The unknown word, the slot's own LUT and the number are all the slot's own.
    assert_eq!(
        p.lut_slots(),
        [
            Slot::File("/l/A.cube".into()),
            Slot::Own,
            Slot::Own,
            Slot::Own
        ]
    );
}

#[test]
fn a_factory_lut_replaces_the_file_of_another_window() {
    let file = dir("lut-slot-builtins-windows").join(FILE_NAME);
    let window = || Persist::new(Some(Store::new(file.clone())));
    let (mut stale, memory) = window();
    let (mut other, _) = window();
    let theirs = files([Some(std::env::temp_dir().join("B.cube")), None, None, None]);
    other.set_lut_slots(&theirs, &memory);
    let mine = [
        Slot::Factory(Transform::CLog3),
        Slot::Own,
        Slot::Own,
        Slot::Own,
    ];
    stale.set_lut_slots(&mine, &memory);
    assert_eq!(window().0.lut_slots(), mine);
}

#[test]
fn portable_folder_shares_the_lut_slots() {
    let d = dir("portable-lut-slots");
    let old = d.join("os");
    std::fs::create_dir_all(old.join(LUTS_DIR)).unwrap();
    std::fs::write(old.join(LUTS_DIR).join("Show.cube"), "lut").unwrap();
    std::fs::create_dir_all(d.join("usb")).unwrap();
    let target = d.join("usb").join(DATA_DIR);
    let window = || {
        let mac = Store::for_computer(old.join(FILE_NAME), "mac".into());
        let (p, memory) = Persist::new(Some(mac));
        (p.with_portable(Some(target.clone())), memory)
    };
    let (mut p, memory) = window();
    // Another window replaces a slot after this one started.
    let (mut other, _) = window();
    let slot = other.luts_dir().unwrap().join("Show.cube");
    other.set_lut_slots(&files([None, Some(slot), None, None]), &memory);
    p.make_portable(&memory).unwrap();

    let moved = target.join(LUTS_DIR).join("Show.cube");
    assert_eq!(
        p.lut_slots(),
        files([None, Some(moved.clone()), None, None])
    );
    let pc = Store::for_computer(target.join(FILE_NAME), "pc".into());
    let (p, _) = Persist::new(Some(pc));
    assert_eq!(p.lut_slots(), files([None, Some(moved), None, None]));
}

#[test]
fn a_save_keeps_what_another_window_changed() {
    let file = dir("two-windows").join(FILE_NAME);
    let window = || Persist::new(Some(Store::new(file.clone())));
    let (mut first, memory) = window();
    first.set(Setting::HardwareDecode(true), &[]);
    first.sheet_closed(&memory);

    let (mut a, mut pairing) = window();
    let (mut b, memory) = window();
    a.set(Setting::PlayOnOpen(true), &[]);
    a.sheet_closed(&pairing);
    a.set_right_width(600.0, &pairing);
    a.file_opened(Path::new("/m/a.mov"), &pairing);
    pairing.remember_choice(&devices().cameras[0], None, None);
    a.pairing_changed(&pairing);

    b.file_opened(Path::new("/m/b.mov"), &memory);
    b.set_meter_height(Some(300.0), &memory);
    b.set(Setting::Theme(ThemeSetting::Light), &[]);
    b.sheet_closed(&memory);

    let (now, live) = Store::new(file.clone()).load();
    assert!(now.play_on_open, "the other window's setting was reverted");
    assert!(now.hardware_decode);
    assert_eq!(now.right_width, Some(600));
    assert_eq!(now.recent_files, ["/m/b.mov", "/m/a.mov"]);
    assert_eq!(live.last_camera(), Some("id-alpha"));
    // What this window changed is written too.
    assert_eq!(now.meter_height, Some(300));
    assert_eq!(now.theme, ThemeSetting::Light);

    // A change back to the value from the start still counts.
    a.set(Setting::PlayOnOpen(false), &[]);
    a.sheet_closed(&pairing);
    assert!(!window().0.settings.play_on_open);
}

#[test]
fn a_save_writes_all_settings_when_the_file_is_gone() {
    let file = dir("file-gone").join(FILE_NAME);
    let (mut p, memory) = Persist::new(Some(Store::new(file.clone())));
    p.set(Setting::PlayOnOpen(true), &[]);
    p.sheet_closed(&memory);
    std::fs::remove_file(&file).unwrap();
    p.file_opened(Path::new("/m/a.mov"), &memory);
    let now = Store::new(file).load().0;
    assert!(now.play_on_open);
    assert_eq!(now.recent_files, ["/m/a.mov"]);
}

#[test]
fn a_second_window_does_not_revert_the_portable_settings() {
    let d = dir("portable-two-windows");
    let old = d.join("os").join(FILE_NAME);
    let target = d.join("usb").join(DATA_DIR);
    std::fs::create_dir_all(d.join("usb")).unwrap();
    let window = || {
        let (p, memory) = Persist::new(Some(Store::new(old.clone())));
        (p.with_portable(Some(target.clone())), memory)
    };
    let (mut a, memory) = window();
    let (mut b, _) = window();
    // A change of another window comes along into the new folder.
    b.set(Setting::Theme(ThemeSetting::Light), &[]);
    b.sheet_closed(&memory);
    a.make_portable(&memory).unwrap();
    let made = Store::new(target.join(FILE_NAME)).load().0;
    assert_eq!(made.theme, ThemeSetting::Light);
    a.set(Setting::PlayOnOpen(true), &[]);
    a.sheet_closed(&memory);
    let slot = std::env::temp_dir().join("B.cube");
    a.set_lut_slots(&files([Some(slot.clone()), None, None, None]), &memory);

    b.make_portable(&memory).unwrap();
    assert_eq!(b.lut_slots()[0], Slot::File(slot));
    b.file_opened(Path::new("/m/b.mov"), &memory);
    let now = Store::new(target.join(FILE_NAME)).load().0;
    assert!(
        now.play_on_open,
        "MAKE PORTABLE in a second window reverted it"
    );
    assert_eq!(now.recent_files, ["/m/b.mov"]);
}

#[test]
fn a_damaged_file_is_kept_as_a_copy() {
    let d = dir("damaged-copy");
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join(FILE_NAME);
    let copy = d.join("settings.json.bad");
    let damaged = r#"{"theme": "light", "computers": {"pc": {"audio_output": "pc-out"}"#;
    std::fs::write(&file, damaged).unwrap();
    let (mut p, memory) = Persist::new(Some(Store::new(file.clone())));
    assert!(file.is_file() && !copy.exists(), "a start changes nothing");
    p.file_opened(Path::new("/m/a.mov"), &memory);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), damaged);
    assert_eq!(json_of(&file)["settings_version"], 2);

    // An empty file has nothing to keep, so it does not replace the copy.
    std::fs::write(&file, "").unwrap();
    p.file_opened(Path::new("/m/b.mov"), &memory);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), damaged);
    assert!(json_of(&file).is_object());
}

#[test]
fn a_save_does_not_use_the_temporary_file_of_another_window() {
    let d = dir("temporary-name");
    // The other window writes its file now. A folder in its place makes a clash fail.
    std::fs::create_dir_all(d.join("settings.json.tmp")).unwrap();
    let (mut p, memory) = Persist::new(Some(Store::new(d.join(FILE_NAME))));
    p.file_opened(Path::new("/m/a.mov"), &memory);
    assert!(!p.take_save_failed());
}

/// A window on a settings file that it can read and cannot save, and the slots of a REPLACE in
/// it. The file has room for its own name, and none for that of the temporary file.
fn unsaved_slot(name: &str) -> (PathBuf, Persist, Memory, [Slot; 4]) {
    let d = dir(name);
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join(format!("{}.json", "s".repeat(247)));
    std::fs::write(&file, r#"{"lut_slots": ["Old.cube", null, null, null]}"#).unwrap();
    let (mut p, memory) = Persist::new(Some(Store::new(file)));
    let slots = files([
        Some(std::env::temp_dir().join("New.cube")),
        None,
        None,
        None,
    ]);
    p.set_lut_slots(&slots, &memory);
    assert!(p.take_save_failed(), "the save must fail for this test");
    (d, p, memory, slots)
}

#[test]
fn an_unsaved_lut_slot_stays_when_settings_opens() {
    let (_, mut p, _, slots) = unsaved_slot("lut-unsaved-settings");
    p.reload_lut_slots();
    assert_eq!(p.lut_slots(), slots);
}

#[test]
fn an_unsaved_lut_slot_stays_when_a_file_opens() {
    let (_, mut p, memory, slots) = unsaved_slot("lut-unsaved-open");
    p.file_opened(Path::new("/m/a.mov"), &memory);
    assert_eq!(p.lut_slots(), slots);
}

#[test]
fn an_unsaved_lut_slot_goes_into_the_portable_folder() {
    let (d, p, memory, slots) = unsaved_slot("lut-unsaved-portable");
    let target = d.join(DATA_DIR);
    let mut p = p.with_portable(Some(target.clone()));
    p.make_portable(&memory).unwrap();
    assert_eq!(p.lut_slots(), slots);
    let saved = Store::new(target.join(FILE_NAME)).load().0.lut_slots;
    assert_eq!(saved, p.settings.lut_slots);
}

#[test]
fn make_portable_failure_removes_only_its_own_copies() {
    let d = dir("make_fails_there");
    let old = d.join("os");
    std::fs::create_dir_all(old.join(LUTS_DIR)).unwrap();
    std::fs::write(old.join(LUTS_DIR).join("A.cube"), "new").unwrap();
    std::fs::write(old.join(LUTS_DIR).join("B.cube"), "new").unwrap();
    let memory = Memory::default();
    let target = d.join("usb").join(DATA_DIR);
    // A folder in the place of the settings file makes the last step fail.
    let blocked = target.join(FILE_NAME);
    let make = || {
        let (p, _) = Persist::new(Some(Store::new(old.join(FILE_NAME))));
        p.with_portable(Some(target.clone())).make_portable(&memory)
    };
    std::fs::create_dir_all(&blocked).unwrap();
    assert!(make().is_err());
    assert!(!target.join(LUTS_DIR).exists(), "the LUT folder stays");

    // What was there before stays as it was.
    std::fs::create_dir_all(target.join(LUTS_DIR)).unwrap();
    std::fs::write(target.join(LUTS_DIR).join("A.cube"), "old").unwrap();
    assert!(make().is_err());
    let read = |f: &str| std::fs::read_to_string(target.join(LUTS_DIR).join(f)).ok();
    assert_eq!(read("A.cube").as_deref(), Some("old"));
    assert_eq!(read("B.cube"), None);
    assert!(blocked.is_dir());
}

#[test]
fn the_color_of_a_camera_mode_is_remembered_and_old_files_load() {
    let mut camera = devices().cameras[0].clone();
    camera.modes[0].format = Some(anyplay_capture::url::PixelFormat::Uyvy422);
    let mut m = Memory::default();
    m.remember_choice(&camera, Some(camera.modes[0]), None);
    let saved = m.to_json();
    assert_eq!(
        Memory::from_json(&saved).mode(&camera.unique_id),
        Some(camera.modes[0])
    );
    let old = serde_json::json!({"cameras": {"a": {"mode": [1280, 720, 30.0]}}});
    let mode = Memory::from_json(&old).mode("a").expect("the mode");
    assert_eq!((mode.width, mode.format), (1280, None));
}

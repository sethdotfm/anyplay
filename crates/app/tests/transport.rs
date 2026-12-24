mod common;

use anyplay_app::keys::{self, Binding, CMD, CMD_SHIFT, NONE};
use anyplay_app::measure::{LoudnessJob, NoTools, Tools};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session, State};
use anyplay_app::transport::{self, Cmd, TimeBase, TransportState, readout, snap_rate};
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ScanError, ScanOutcome};
use anyplay_player::{Backend, Error as CoreError, Transport};
use anyplay_probe::{MediaInfo, PacketScan, ProbeError, Rational, parse_timecode};
use anyplay_ui::action::Action;
use eframe::egui::{self, Key, Modifiers};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

#[test]
fn keymap_complete() {
    let t = keys::table();
    let find = |key: Key, m: Modifiers| {
        let hits: Vec<_> = t
            .iter()
            .filter(|(k, km, _)| {
                *k == key && km.command == m.command && km.shift == m.shift && km.alt == m.alt
            })
            .collect();
        assert_eq!(hits.len(), 1, "{key:?} {m:?} has {} meanings", hits.len());
        hits[0].2.clone()
    };
    // SPEC 4.3
    assert_eq!(find(Key::Space, NONE), Binding::Transport(Cmd::Toggle));
    assert_eq!(find(Key::L, NONE), Binding::Transport(Cmd::ShuttleForward));
    assert_eq!(find(Key::K, NONE), Binding::Transport(Cmd::Pause));
    assert_eq!(find(Key::Enter, NONE), Binding::Transport(Cmd::Restart));
    assert_eq!(find(Key::J, NONE), Binding::Transport(Cmd::PlayBackward));
    assert_eq!(
        find(Key::ArrowRight, NONE),
        Binding::Transport(Cmd::StepForward)
    );
    assert_eq!(
        find(Key::ArrowLeft, NONE),
        Binding::Transport(Cmd::StepBack)
    );
    assert_eq!(find(Key::Home, NONE), Binding::Transport(Cmd::GoToStart));
    assert_eq!(find(Key::End, NONE), Binding::Transport(Cmd::GoToEnd));
    // SPEC 7.3
    assert_eq!(find(Key::O, CMD), Binding::Action(Action::OpenFileDialog));
    assert_eq!(find(Key::O, CMD_SHIFT), Binding::Action(Action::OpenCamera));
    // Window keys (SPEC 7.12): Cmd+W closes the window, and the settings and the list of keys have keys.
    assert_eq!(find(Key::W, CMD), Binding::Action(Action::Exit));
    assert_eq!(find(Key::N, CMD), Binding::Action(Action::NewWindow));
    assert_eq!(find(Key::Q, CMD), Binding::Action(Action::QuitAll));
    assert_eq!(find(Key::Comma, CMD), Binding::Action(Action::OpenSettings));
    assert_eq!(
        find(Key::Slash, CMD),
        Binding::Action(Action::ToggleShortcuts)
    );
    // SPEC 7.15: the alpha view key. The picture control reads it, as the meters read 1 to 0.
    assert_eq!(find(Key::A, NONE), Binding::AlphaView);
    // SPEC 4.3: the range keys. Shift+L is the loop and plain L is still the shuttle.
    assert_eq!(find(Key::I, NONE), Binding::Action(Action::MarkIn));
    assert_eq!(find(Key::O, NONE), Binding::Action(Action::MarkOut));
    assert_eq!(find(Key::X, NONE), Binding::Action(Action::ClearRange));
    assert_eq!(
        find(Key::L, keys::SHIFT),
        Binding::Action(Action::ToggleLoop)
    );
    // SPEC 4.3 and 7.5: 1 to 9 jump to a tenth, 0 to the start, and Alt keeps the channels.
    let numbers = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
        Key::Num0,
    ];
    for (i, k) in numbers.into_iter().enumerate() {
        assert_eq!(find(k, NONE), Binding::Jump((i + 1) % 10));
        assert_eq!(find(k, keys::ALT), Binding::Channel(i + 1));
    }
    assert_eq!(find(Key::Num0, keys::SHIFT), Binding::ResetZoom);
    // One key, one action: no two entries share a binding either. Fullscreen is the one action
    // with three keys (F, F11 and Cmd+Ctrl+F), because each platform has its own habit.
    for (i, (_, _, a)) in t.iter().enumerate() {
        for (_, _, b) in &t[i + 1..] {
            if *a != Binding::Fullscreen {
                assert_ne!(a, b);
            }
        }
    }
}

fn key_event(key: Key, modifiers: Modifiers, repeat: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat,
        modifiers,
    }
}

/// Runs one frame with `events`. `typing` shows a focused text field after the poll, like the
/// FIND field, which the app draws after it has read the keys.
fn frame(ctx: &egui::Context, events: Vec<egui::Event>, typing: bool) -> Vec<Binding> {
    frame_in(ctx, events, typing, true)
}

/// As `frame`. `focused` is false while another window, such as a floating one, has the keyboard.
fn frame_in(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    typing: bool,
    focused: bool,
) -> Vec<Binding> {
    let mut out = Vec::new();
    let mut text = String::new();
    let input = egui::RawInput {
        events,
        focused,
        ..Default::default()
    };
    let mut o = ctx.run_ui(input, |ui| {
        out = keys::poll(ui.ctx());
        if typing {
            let r = ui.text_edit_singleline(&mut text);
            r.request_focus();
        }
    });
    o.textures_delta.clear();
    out
}

fn focused_text_field_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, vec![], true);
    }
    assert!(ctx.egui_wants_keyboard_input(), "the text field has focus");
    ctx
}

#[test]
fn keys_ignored_in_text_field() {
    let ctx = focused_text_field_ctx();
    for k in [
        Key::Space,
        Key::J,
        Key::K,
        Key::L,
        Key::ArrowLeft,
        Key::Home,
        Key::Enter,
    ] {
        assert!(
            frame(&ctx, vec![key_event(k, NONE, false)], true).is_empty(),
            "{k:?}"
        );
    }
    // The shortcuts with Cmd/Ctrl still work while typing.
    assert_eq!(
        frame(&ctx, vec![key_event(Key::W, CMD, false)], true),
        vec![Binding::Action(Action::Exit)]
    );

    let plain = egui::Context::default();
    assert_eq!(
        frame(&plain, vec![key_event(Key::Space, NONE, false)], false),
        vec![Binding::Transport(Cmd::Toggle)]
    );
}

#[test]
fn held_keys_repeat_only_for_frame_steps() {
    let ctx = egui::Context::default();
    // egui marks a press as a repeat when the key is already down, so each key is pressed twice.
    let hold = |k: Key| {
        let first = frame(&ctx, vec![key_event(k, NONE, false)], false);
        let again = frame(&ctx, vec![key_event(k, NONE, false)], false);
        (first.len(), again.len())
    };
    assert_eq!(hold(Key::Space), (1, 0));
    assert_eq!(hold(Key::L), (1, 0));
    assert_eq!(hold(Key::ArrowRight), (1, 1));
    // Cmd+Shift+O is the camera, not the file dialog.
    assert_eq!(
        frame(&ctx, vec![key_event(Key::O, CMD_SHIFT, false)], false),
        vec![Binding::Action(Action::OpenCamera)]
    );
    // Plain O is OUT (SPEC 4.3). A new context, because the O key is still down in this one.
    let fresh = egui::Context::default();
    assert_eq!(
        frame(&fresh, vec![key_event(Key::O, NONE, false)], false),
        vec![Binding::Action(Action::MarkOut)]
    );
}

#[test]
fn timecode_in_view_model() {
    // A fake player at 29.97 fps with the playhead at 60 s, and a file that starts at 10:00:00;00.
    let mut s = fake_session(Some(29.97), 60.0);
    let file = temp_file("tc");
    s.open(&file);
    s.poll();
    assert!(matches!(s.state(), State::Ready { .. }));
    assert_eq!(
        s.time.rate,
        Some(Rational {
            num: 30000,
            den: 1001
        })
    );
    s.time.start = parse_timecode("10:00:00;00");
    let r = readout(&s.time, s.transport().position);
    // 60 s is frame 1798 (60 x 29.97 = 1798.2). Drop-frame minute 1 starts at frame 1800, so
    // frame 1798 is ;28 of the last second of minute 0.
    assert_eq!(r.timecode, "10:00:59;28");
    assert_eq!(r.frame_number, Some(1798));
    assert!(r.frame_approximate, "no packet scan yet");
    assert!(r.drop_frame);
    assert!((r.frame_rate.unwrap() - 29.97).abs() < 0.001);
    // Two frames later the minute turns over and the timecode skips ;00 and ;01.
    let r = readout(&s.time, 60.0 + 2.0 / 29.97);
    assert_eq!(r.timecode, "10:01:00;02");
}

#[test]
fn timecode_without_start_tag_and_with_vfr() {
    let tb = TimeBase {
        rate: Some(Rational { num: 25, den: 1 }),
        ..TimeBase::default()
    };
    let r = readout(&tb, 1.0);
    assert_eq!(r.timecode, "00:00:01:00");
    assert!(!r.drop_frame);
    let vfr = TimeBase {
        vfr: true,
        ..tb.clone()
    };
    assert_eq!(readout(&vfr, 1.0).timecode, "~00:00:01:00");
    // No rate, no readout.
    let none = readout(&TimeBase::default(), 5.0);
    assert!(none.timecode.is_empty() && none.frame_number.is_none());
    // A playhead before the first frame does not go below frame 0.
    assert_eq!(readout(&tb, -3.0).frame_number, Some(0));
    // A drop-frame tag at 25 fps counts as non-drop.
    let odd = TimeBase {
        start: parse_timecode("01:00:00;00"),
        ..tb
    };
    assert!(!readout(&odd, 0.0).drop_frame);
}

#[test]
fn frame_number_exact_after_scan() {
    // Irregular frame times: the rate formula would say frame 25 at 1.0 s.
    let tb = TimeBase {
        rate: Some(Rational { num: 25, den: 1 }),
        vfr: true,
        scan_times: Some(Arc::new(vec![0.0, 0.5, 0.6, 2.0])),
        ..TimeBase::default()
    };
    let r = readout(&tb, 1.0);
    assert_eq!(r.frame_number, Some(2));
    assert!(!r.frame_approximate);
    assert_eq!(
        r.timecode, "00:00:00:02",
        "the mark goes away with the scan"
    );
    assert_eq!(readout(&tb, 2.0).frame_number, Some(3));
    assert_eq!(readout(&tb, 0.0).frame_number, Some(0));
    // An empty scan falls back to the estimate.
    let empty = TimeBase {
        scan_times: Some(Arc::new(vec![])),
        ..tb
    };
    assert!(readout(&empty, 1.0).frame_approximate);
}

#[test]
fn click_never_shows_another_frame_than_the_target() {
    let rate = Rational { num: 25, den: 1 };
    let times: Vec<f64> = (0..100).map(|i| i as f64 * 0.04).collect();
    let tb = TimeBase {
        rate: Some(rate),
        scan_times: Some(Arc::new(times)),
        ..TimeBase::default()
    };
    let mut t = Transport::new();
    t.file_loaded(&FakeCore::default());
    for target in [1.48, 1.5, 1.5199, 0.0, 3.2] {
        // mpv reports the aim time until the first frame after the seek lands.
        let shown = readout(&tb, t.aim(target));
        let want = (target / 0.04 + 1e-3).floor() as u64;
        assert_eq!(shown.frame_number, Some(want), "{target}");
    }
}

#[test]
fn frame_count_and_timecode_agree_after_a_click() {
    let tb = TimeBase {
        rate: Some(Rational { num: 25, den: 1 }),
        scan_times: Some(Arc::new((0..100).map(|i| i as f64 * 0.04).collect())),
        ..TimeBase::default()
    };
    let mut t = Transport::new();
    t.file_loaded(&FakeCore::default());
    let r = readout(&tb, t.aim(2.0));
    assert_eq!(r.frame_number, Some(50));
    assert_eq!(r.timecode, "00:00:02:00");
}

#[test]
fn snap_rate_keeps_ntsc_exact() {
    assert_eq!(
        snap_rate(29.97),
        Some(Rational {
            num: 30000,
            den: 1001
        })
    );
    assert_eq!(snap_rate(25.0), Some(Rational { num: 25, den: 1 }));
    assert_eq!(
        snap_rate(119.88),
        Some(Rational {
            num: 120_000,
            den: 1001
        })
    );
    // Close to 29.97 is another rate.
    assert_eq!(
        snap_rate(29.99),
        Some(Rational {
            num: 29_990,
            den: 1000
        })
    );
}

#[test]
fn a_non_drop_start_at_ntsc_rate_counts_non_drop() {
    let tb = TimeBase {
        rate: snap_rate(29.97),
        start: parse_timecode("10:00:59:28"),
        ..TimeBase::default()
    };
    // Drop-frame counting would skip :00 and :01 at the minute.
    let r = readout(&tb, 2.0 / 29.97);
    assert_eq!(r.timecode, "10:01:00:00");
    assert!(!r.drop_frame);
}

// A fake player that records what the session sends.
type Log = Rc<RefCell<Vec<Cmd>>>;

struct Fake {
    fps: Option<f64>,
    position: f64,
    log: Log,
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
    fn command(&mut self, cmd: Cmd, _now: f64) {
        self.log.borrow_mut().push(cmd);
    }
    fn transport(&self) -> TransportState {
        TransportState {
            position: self.position,
            duration: 100.0,
            ..TransportState::default()
        }
    }
    fn frame_rate(&self) -> Option<f64> {
        self.fps
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

fn fake_session(fps: Option<f64>, position: f64) -> Session {
    fake_session_logged(fps, position, Rc::default())
}

fn fake_session_logged(fps: Option<f64>, position: f64, log: Log) -> Session {
    Session::new(Box::new(move || {
        Ok(Box::new(Fake {
            fps,
            position,
            log: log.clone(),
        }) as Box<dyn Player>)
    }))
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-transport-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

/// A 29.97 drop-frame file. Lost frames move only the average rate.
struct LostFrames;

impl Tools for LostFrames {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        anyplay_probe::parse_ffprobe(
            r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264",
                "width":320,"height":180,"r_frame_rate":"30000/1001",
                "avg_frame_rate":"1945000/64983","tags":{"timecode":"01:00:00;00"}}],
                "format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2"}}"#,
        )
        .map_err(ProbeError::Parse)
    }
    fn packets(
        &self,
        f: &Path,
        d: Option<f64>,
        r: Option<(f64, f64)>,
        c: &CancelToken,
        p: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        NoTools.packets(f, d, r, c, p)
    }
    fn loudness(
        &self,
        j: &LoudnessJob,
        c: &CancelToken,
        p: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        NoTools.loudness(j, c, p)
    }
}

/// The player answers `FirstFrame` only when the test lets it.
struct Late(Fake, Rc<std::cell::Cell<bool>>);

impl Player for Late {
    fn load(&mut self, p: &Path) -> Result<(), String> {
        self.0.load(p)
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        if self.1.get() { self.0.poll() } else { vec![] }
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn transport(&self) -> TransportState {
        self.0.transport()
    }
    fn frame_rate(&self) -> Option<f64> {
        self.0.frame_rate().filter(|_| self.1.get())
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

#[test]
fn lost_frames_keep_drop_frame_in_either_order() {
    let file = temp_file("lost");
    for header_first in [true, false] {
        let shown = Rc::new(std::cell::Cell::new(!header_first));
        let player_shown = shown.clone();
        let mut s = Session::with_tools(
            Box::new(move || {
                let fake = Fake {
                    fps: Some(29.93158),
                    // Frame 5400 at 30000/1001.
                    position: 180.18,
                    log: Rc::default(),
                };
                Ok(Box::new(Late(fake, player_shown.clone())) as Box<dyn Player>)
            }),
            Arc::new(LostFrames),
            None,
        );
        s.open(&file);
        if !header_first {
            s.poll();
        }
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while s.media().is_none() {
            assert!(std::time::Instant::now() < end, "no header");
            s.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        shown.set(true);
        s.poll();
        assert!(matches!(s.state(), State::Ready { .. }));
        let r = readout(&s.time, s.transport().position);
        // The lost frames also make the file look like variable frame rate, hence the "~".
        assert_eq!(r.timecode, "~01:03:00;06", "header first: {header_first}");
        assert!(r.drop_frame);
    }
}

#[test]
fn commands_reach_the_player_only_when_ready() {
    let log: Log = Rc::default();
    let mut s = fake_session_logged(None, 0.0, log.clone());
    s.command(Cmd::Toggle, 0.0);
    assert!(log.borrow().is_empty(), "Empty takes no command");
    s.open(&temp_file("cmd"));
    s.command(Cmd::Toggle, 0.0);
    assert!(log.borrow().is_empty(), "Opening takes no command");
    s.poll();
    s.command(Cmd::Toggle, 0.0);
    s.command(Cmd::SeekTo(3.0), 0.1);
    assert_eq!(*log.borrow(), vec![Cmd::Toggle, Cmd::SeekTo(3.0)]);
    s.close();
    s.command(Cmd::Toggle, 0.2);
    assert_eq!(log.borrow().len(), 2, "closed takes no command");
    assert_eq!(s.transport(), TransportState::default());
}

#[test]
#[ignore = "long"]
fn app_play_and_stop() {
    let f = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/h264_709.mp4");
    assert!(f.exists(), "run `cargo xtask gen-media` first");
    let mut child = Command::new(env!("CARGO_BIN_EXE_anyplay"))
        .arg(&f)
        .arg("--check-play")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if common::no_opengl_skip("app_play_and_stop", out.status.code(), &text) {
        return;
    }
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("play check: position"), "{text}");
}

/// A fake mpv core that records each property set and command.
#[derive(Default)]
struct FakeCore(RefCell<Vec<String>>);

impl Backend for FakeCore {
    fn command(&self, args: &[&str]) -> Result<(), CoreError> {
        self.0.borrow_mut().push(args.join(" "));
        Ok(())
    }
    fn set_property(&self, name: &str, value: &str) -> Result<(), CoreError> {
        self.0.borrow_mut().push(format!("set {name} {value}"));
        Ok(())
    }
    fn property_f64(&self, name: &str) -> Option<f64> {
        (name == "container-fps").then_some(25.0)
    }
}

impl FakeCore {
    fn last(&self, name: &str) -> Option<String> {
        let p = format!("set {name} ");
        self.0
            .borrow()
            .iter()
            .rev()
            .find_map(|l| l.strip_prefix(&p).map(str::to_string))
    }
}

#[test]
fn set_speed_action_sets_core_speed() {
    // The session hands the command to the player as it came.
    let log: Log = Rc::default();
    let mut s = fake_session_logged(None, 0.0, log.clone());
    s.open(&temp_file("speed"));
    s.poll();
    s.command(Cmd::SetSpeed(0.5), 0.0);
    assert_eq!(*log.borrow(), vec![Cmd::SetSpeed(0.5)]);

    // The player sets `speed` on the core, and the view model reads it back.
    let core = FakeCore::default();
    let mut t = Transport::new();
    t.file_loaded(&core);
    transport::apply(&mut t, &core, Cmd::Play, 0.0).unwrap();
    assert_eq!(core.last("speed").as_deref(), Some("1"));
    for (speed, mpv, mute) in [(0.5, "0.5", "no"), (1.75, "1.75", "no"), (4.0, "4", "yes")] {
        transport::apply(&mut t, &core, Cmd::SetSpeed(speed), 1.0).unwrap();
        assert_eq!(core.last("speed").as_deref(), Some(mpv), "{speed}");
        assert_eq!(
            core.last("mute").as_deref(),
            Some(mute),
            "{speed}: audio above 2x is off"
        );
        assert_eq!(core.last("pause").as_deref(), Some("no"));
        let st = transport::state_of(&t, 3.0, 10.0);
        assert_eq!((st.playing, st.speed), (true, speed));
    }
    // L goes on from the set speed in its own steps, and the readout follows.
    transport::apply(&mut t, &core, Cmd::ShuttleForward, 2.0).unwrap();
    assert_eq!(transport::state_of(&t, 0.0, 0.0).speed, 8.0);
    transport::apply(&mut t, &core, Cmd::Stop, 3.0).unwrap();
    // While stopped the speed waits for PLAY.
    transport::apply(&mut t, &core, Cmd::SetSpeed(0.25), 4.0).unwrap();
    assert_eq!(core.last("pause").as_deref(), Some("yes"));
    let st = transport::state_of(&t, 0.0, 0.0);
    assert_eq!((st.playing, st.speed), (false, 0.25));
    transport::apply(&mut t, &core, Cmd::Play, 5.0).unwrap();
    assert_eq!(core.last("speed").as_deref(), Some("0.25"));
    assert_eq!(core.last("pause").as_deref(), Some("no"));
}

#[test]
fn each_button_sends_its_own_command_to_the_core() {
    for (action, want) in [
        (Action::StepForward, "frame-step"),
        (Action::StepBack, "frame-back-step"),
        (Action::GoToStart, "seek 0 absolute+exact"),
        (Action::GoToEnd, "seek 100 absolute-percent+exact"),
    ] {
        let core = FakeCore::default();
        let mut t = Transport::new();
        t.file_loaded(&core);
        core.0.borrow_mut().clear();
        let cmd = transport::cmd_for(&action).expect("a transport button");
        transport::apply(&mut t, &core, cmd, 0.0).unwrap();
        let sent = core.0.borrow();
        let commands: Vec<_> = sent.iter().filter(|l| !l.starts_with("set ")).collect();
        assert_eq!(commands, [want], "{action:?}");
    }
}

#[test]
fn the_loop_and_the_scrub_setting_reach_the_core() {
    use anyplay_ui::model::ScrubMode as Setting;
    let core = FakeCore::default();
    let mut t = Transport::new();
    t.file_loaded(&core);
    transport::apply(&mut t, &core, Cmd::SetLoop(Some((1.0, 2.5))), 0.0).unwrap();
    assert_eq!(core.last("ab-loop-a").as_deref(), Some("1.000000"));
    assert_eq!(core.last("ab-loop-b").as_deref(), Some("2.500000"));
    transport::apply(&mut t, &core, Cmd::SetLoop(None), 0.0).unwrap();
    assert_eq!(core.last("ab-loop-b").as_deref(), Some("no"));

    // SPEED goes to key frames, QUALITY to the exact frame.
    for (setting, exact) in [(Setting::Speed, false), (Setting::Quality, true)] {
        let core = FakeCore::default();
        let mut t = Transport::new();
        t.file_loaded(&core);
        let mode = Cmd::SetScrub(transport::scrub_mode(setting));
        transport::apply(&mut t, &core, mode, 0.0).unwrap();
        transport::apply(&mut t, &core, Cmd::Scrub(4.0), 1.0).unwrap();
        let sent = core.0.borrow();
        let seek = sent
            .iter()
            .find(|l| l.starts_with("seek "))
            .expect("a seek");
        assert_eq!(seek.contains("exact"), exact, "{setting:?}: {seek}");
    }
}

/// Presses a key through the key table, as `keys::poll` would, and sends what it is bound to.
fn key_cmd(key: Key) -> Cmd {
    keys::table()
        .into_iter()
        .find_map(|(k, m, b)| match b {
            Binding::Transport(cmd) if k == key && m == NONE => Some(cmd),
            _ => None,
        })
        .expect("a transport key")
}

#[test]
fn keys_follow_the_same_speed_ladder() {
    // The same press script by key and by button gives the same speed after every press.
    let by_key = [
        Key::L,
        Key::L,
        Key::L,
        Key::J,
        Key::J,
        Key::J,
        Key::J,
        Key::J,
        Key::J,
    ];
    let by_button = [
        Action::ShuttleForward,
        Action::ShuttleForward,
        Action::ShuttleForward,
        Action::PlayBackward,
        Action::PlayBackward,
        Action::PlayBackward,
        Action::PlayBackward,
        Action::PlayBackward,
        Action::PlayBackward,
    ];
    let run = |cmds: Vec<Cmd>| {
        let core = FakeCore::default();
        let mut t = Transport::new();
        t.file_loaded(&core);
        cmds.into_iter()
            .enumerate()
            .map(|(i, cmd)| {
                transport::apply(&mut t, &core, cmd, i as f64).unwrap();
                let st = transport::state_of(&t, 0.0, 0.0);
                (st.playing, st.speed)
            })
            .collect::<Vec<_>>()
    };
    let keys = run(by_key.iter().map(|k| key_cmd(*k)).collect());
    let buttons = run(by_button
        .iter()
        .map(|a| transport::cmd_for(a).expect("a transport button"))
        .collect());
    assert_eq!(keys, buttons);
    // 1x, 2x, 4x forward; then slower, stop, and the next press goes backward at 1x.
    let want = [
        (true, 1.0),
        (true, 2.0),
        (true, 4.0),
        (true, 2.0),
        (true, 1.0),
        (false, 1.0),
        (true, -1.0),
        (true, -2.0),
        (true, -4.0),
    ];
    assert_eq!(keys, want);
    // K only pauses; the PAUSE button also stops at the first frame when pressed while paused.
    assert_eq!(transport::cmd_for(&Action::Pause), Some(Cmd::Stop));
    assert_eq!(key_cmd(Key::K), Cmd::Pause);
    assert_eq!(key_cmd(Key::Space), Cmd::Toggle);
    // A click on the picture pauses and plays as Space does.
    assert_eq!(transport::cmd_for(&Action::PlayPause), Some(Cmd::Toggle));
}

/// One frame of a window with a button that has the focus, as after the Tab key.
fn frame_with_button(ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<Binding> {
    let mut out = Vec::new();
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut o = ctx.run_ui(input, |ui| {
        out = keys::poll(ui.ctx());
        ui.button("OPEN").request_focus();
    });
    o.textures_delta.clear();
    out
}

#[test]
fn player_keys_work_while_a_button_has_the_focus() {
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame_with_button(&ctx, vec![]);
    }
    assert!(
        ctx.memory(|m| m.focused()).is_some(),
        "the button has focus"
    );
    for (k, want) in [
        (Key::K, Binding::Transport(Cmd::Pause)),
        (Key::Num5, Binding::Jump(5)),
        (Key::I, Binding::Action(Action::MarkIn)),
        (Key::Home, Binding::Transport(Cmd::GoToStart)),
    ] {
        let got = frame_with_button(&ctx, vec![key_event(k, NONE, false)]);
        assert_eq!(got, [want], "{k:?}");
    }
    // These four are for the widget itself: a press of the button, a step of a fader.
    for k in [Key::Space, Key::Enter, Key::ArrowLeft, Key::ArrowRight] {
        let got = frame_with_button(&ctx, vec![key_event(k, NONE, false)]);
        assert!(got.is_empty(), "{k:?}: {got:?}");
    }
}

/// The main window keeps the focus of its text field while a floating window is in front. The
/// keys that come then are from the floating window.
#[test]
fn keys_of_a_floating_window_pass_a_text_field_of_the_main_one() {
    let ctx = focused_text_field_ctx();
    for (k, want) in [
        (Key::Space, Cmd::Toggle),
        (Key::K, Cmd::Pause),
        (Key::ArrowRight, Cmd::StepForward),
    ] {
        let got = frame_in(&ctx, vec![key_event(k, NONE, false)], true, false);
        assert_eq!(got, [Binding::Transport(want)], "{k:?}");
    }
    assert!(ctx.text_edit_focused(), "the field keeps its focus");
    assert!(frame(&ctx, vec![key_event(Key::J, NONE, false)], true).is_empty());
}

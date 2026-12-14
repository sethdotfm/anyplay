mod common;

use anyplay_app::drop::{HOVER_FRAME, hover};
use anyplay_app::pointer;
use anyplay_app::session::{Player, PlayerEvent, Session, State};
use anyplay_ui::action::Action;
use anyplay_ui::model::{FaultKind, Session as UiSession};
use anyplay_ui::panels::drop_overlay::{drop_actions, zones};
use eframe::egui::{self, Context, HoveredFile, Pos2, RawInput, Rect, vec2};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn frame(ctx: &Context, hovered: bool) -> Duration {
    let mut input = RawInput::default();
    if hovered {
        input.hovered_files.push(HoveredFile::default());
    }
    let mut out = ctx.run_ui(input, |_| {});
    out.textures_delta.clear();
    out.viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.repaint_delay)
        .unwrap()
}

#[test]
fn hover_repaints_while_dragging() {
    let ctx = Context::default();
    // The first frames of a context ask for a repaint on their own.
    for _ in 0..3 {
        frame(&ctx, false);
    }
    // Hovering: a frame is asked for soon, and the pointer comes from the native call.
    let mut seen = None;
    let mut input = RawInput::default();
    input.hovered_files.push(HoveredFile::default());
    let mut out = ctx.run_ui(input, |_| {
        seen = hover(&ctx, || Some(Pos2::new(10.0, 20.0)));
    });
    out.textures_delta.clear();
    assert_eq!(seen.unwrap().pointer, Some(Pos2::new(10.0, 20.0)));
    // egui turns a delay under one frame into an immediate repaint.
    assert!(out.viewport_output[&egui::ViewportId::ROOT].repaint_delay <= HOVER_FRAME);

    // The hover ends. egui settles for a frame or two, then nothing asks for a repaint.
    for _ in 0..3 {
        frame(&ctx, false);
    }
    // No hover: no hover state, no native call, and no repaint request.
    let mut called = false;
    let mut none = None;
    let mut out = ctx.run_ui(RawInput::default(), |_| {
        none = hover(&ctx, || {
            called = true;
            None
        });
    });
    out.textures_delta.clear();
    assert!(none.is_none() && !called);
    assert!(
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay > Duration::from_secs(1),
        "an idle window asks for no frames"
    );

    // Hovering with an unknown pointer still draws the overlay.
    let mut input = RawInput::default();
    input.hovered_files.push(HoveredFile::default());
    let mut h = None;
    let mut out = ctx.run_ui(input, |_| h = hover(&ctx, || None));
    out.textures_delta.clear();
    assert_eq!(h.unwrap().pointer, None);
}

#[test]
fn pointer_in_window_follows_the_inner_rect() {
    let inner = Rect::from_min_size(Pos2::new(100.0, 50.0), vec2(800.0, 600.0));
    let p = pointer::in_window(Pos2::new(150.0, 80.0), inner, 1.0);
    assert_eq!(p, Pos2::new(50.0, 30.0));
}

#[test]
fn drop_on_empty_opens_here() {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
    let file = PathBuf::from("/media/a.mov");
    let right_zone = zones(window, true)[1].center();
    // Empty window: one zone, so the file opens here wherever the pointer is, or is not.
    for pointer in [
        None,
        Some(Pos2::new(5.0, 5.0)),
        Some(right_zone),
        Some(Pos2::new(-50.0, 9000.0)),
    ] {
        assert_eq!(
            drop_actions(
                std::slice::from_ref(&file),
                UiSession::Empty,
                window,
                pointer
            ),
            vec![Action::OpenFile(file.clone())],
            "{pointer:?}"
        );
    }
    // With a file open the zones differ: the left replaces the file in this window, the right
    // opens a new window. An unknown pointer keeps the current file, so it opens a new window.
    let left_zone = zones(window, true)[0].center();
    assert_eq!(
        drop_actions(
            std::slice::from_ref(&file),
            UiSession::File,
            window,
            Some(left_zone)
        ),
        vec![Action::OpenFile(file.clone())]
    );
    assert_eq!(
        drop_actions(
            std::slice::from_ref(&file),
            UiSession::File,
            window,
            Some(right_zone)
        ),
        vec![Action::OpenInNewWindow(file.clone())]
    );
    assert_eq!(
        drop_actions(std::slice::from_ref(&file), UiSession::File, window, None),
        vec![Action::OpenInNewWindow(file.clone())]
    );
}

struct Quiet;

impl Player for Quiet {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        Vec::new()
    }
    fn picture(&self) -> Option<anyplay_app::session::PictureInfo> {
        None
    }
    fn release(self: Box<Self>) -> Option<std::thread::JoinHandle<()>> {
        None
    }
}

#[test]
fn one_file_only_leaves_after_ten_seconds_or_the_next_open() {
    let mut s = Session::new(Box::new(|| Ok(Box::new(Quiet) as Box<dyn Player>)));
    let t0 = Instant::now();
    s.note_fault(FaultKind::OneFileOnly, t0);
    assert_eq!(s.transient_faults(t0).len(), 1);
    assert_eq!(s.transient_faults(t0 + Duration::from_secs(9)).len(), 1);
    assert!(s.transient_faults(t0 + Duration::from_secs(11)).is_empty());
    // Noted again: one entry, restarted.
    s.note_fault(FaultKind::OneFileOnly, t0);
    s.note_fault(FaultKind::OneFileOnly, t0 + Duration::from_secs(5));
    assert_eq!(s.transient_faults(t0 + Duration::from_secs(12)).len(), 1);
    // The next open clears it.
    s.open(Path::new("/definitely/missing.mov"));
    assert!(matches!(s.state(), State::Failed { .. }));
    assert!(s.transient_faults(t0 + Duration::from_secs(12)).is_empty());
    // A drop of several files opens the first and notes the fault, in that order.
    let window = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
    let a = PathBuf::from("/m/a.mov");
    let actions = drop_actions(
        &[a.clone(), PathBuf::from("/m/b.mov")],
        UiSession::Empty,
        window,
        None,
    );
    assert_eq!(
        actions,
        vec![Action::OpenFile(a), Action::Fault(FaultKind::OneFileOnly)]
    );
}

#[test]
#[ignore = "long"]
fn pointer_position_native() {
    let cursor = pointer::cursor_native().expect("the OS gives a cursor position");
    let screens = pointer::screens_native();
    assert!(!screens.is_empty(), "no displays");
    // The cursor can sit on the edge, so the box grows by one unit.
    assert!(
        screens.iter().any(|s| s.expand(1.0).contains(cursor)),
        "{cursor:?} is outside {screens:?}"
    );
}

#[test]
fn spawn_command_line_is_the_executable_and_the_path() {
    let cmd = anyplay_app::spawn::command(
        Path::new("/opt/anyplay/anyplay"),
        Path::new("-odd name.mov"),
    );
    assert_eq!(cmd.get_program(), "/opt/anyplay/anyplay");
    let args: Vec<_> = cmd.get_args().collect();
    // After `--`, so a path that starts with a dash is not a flag.
    assert_eq!(args, ["--", "-odd name.mov"]);
}

#[test]
fn cli_takes_a_path_after_two_dashes() {
    use anyplay_app::cli::Cli;
    let cli = Cli::parse(["--", "-odd.mov"]).unwrap();
    assert_eq!(cli.open, Some(PathBuf::from("-odd.mov")));
    assert!(Cli::parse(["--", "a.mov", "b.mov"]).is_err());
    assert!(Cli::parse(["-odd.mov"]).is_err());
}

#[test]
#[ignore = "long"]
fn spawn_new_window() {
    // The real binary with a real file: it starts, stays up, and is killed here.
    let exe = Path::new(env!("CARGO_BIN_EXE_anyplay"));
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/h264_709.mp4");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    let mut cmd = anyplay_app::spawn::command(exe, &file);
    // The real command shares no stdio; the test needs the exit message.
    let mut child = cmd
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("starts");
    std::thread::sleep(Duration::from_millis(1500));
    let exited = child.try_wait().unwrap();
    let _ = child.kill();
    let out = child.wait_with_output().unwrap();
    if let Some(status) = exited {
        let err = String::from_utf8_lossy(&out.stderr);
        if common::no_opengl_skip("spawn_new_window", status.code(), &err) {
            return;
        }
        panic!("the new window exited: {status} {err}");
    }
}

/// The new process must not hold what this one has open.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "long"]
fn spawn_does_not_inherit_handles() {
    use anyplay_app::mpv_player::MpvPlayer;
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/h264_709.mp4");
    assert!(file.exists(), "run `cargo xtask gen-media` first");
    // A CI runner starts this process with extra descriptors that a child may inherit by design.
    let before = fds(std::process::id() as i32);
    let mut s = Session::new(Box::new(|| {
        MpvPlayer::headless(&anyplay_player::Options::null())
            .map(|p| Box::new(p) as Box<dyn Player>)
    }));
    s.open(&file);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) {
        assert!(t0.elapsed() < Duration::from_secs(10));
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    let mine = fds(std::process::id() as i32);
    let mut child = anyplay_app::spawn::command_with_args(Path::new("/bin/sleep"), &["5".as_ref()])
        .spawn()
        .unwrap();
    // Until exec, the child is a copy of this process and shows every descriptor.
    let t0 = Instant::now();
    while !exe_path(child.id() as i32).ends_with("sleep") {
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "the child did not exec"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let theirs = fds(child.id() as i32);
    child.kill().unwrap();
    child.wait().unwrap();
    s.close();
    s.wait_released(Duration::from_secs(2));
    // The session opened the file, the sockets and the pipes of mpv after `before`. The child may
    // hold only descriptors that existed before them.
    assert!(
        mine.iter().any(|fd| !before.contains(fd)),
        "the session opened no descriptor"
    );
    let leaked: Vec<_> = theirs.iter().filter(|fd| !before.contains(fd)).collect();
    assert!(
        leaked.is_empty(),
        "the child holds {leaked:?}; before the session: {before:?}"
    );
}

#[cfg(target_os = "macos")]
fn exe_path(pid: i32) -> String {
    let mut buf = vec![0u8; 4096];
    // SAFETY: the buffer is as large as the size that is passed.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    String::from_utf8_lossy(&buf[..n.max(0) as usize]).into_owned()
}

#[cfg(target_os = "macos")]
fn fds(pid: i32) -> Vec<i32> {
    // SAFETY: the buffer is as large as the size that is passed.
    let mut list = vec![
        libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0
        };
        4096
    ];
    // The call fills the list and returns the bytes of the descriptors that are open.
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            list.as_mut_ptr().cast(),
            (list.len() * std::mem::size_of::<libc::proc_fdinfo>()) as i32,
        )
    };
    assert!(bytes >= 0, "proc_pidinfo failed");
    let n = bytes as usize / std::mem::size_of::<libc::proc_fdinfo>();
    list[..n].iter().map(|f| f.proc_fd).collect()
}

/// Windows: the file can be renamed once the first window has closed its session.
#[cfg(windows)]
#[test]
#[ignore = "long"]
fn spawn_does_not_inherit_handles() {
    use anyplay_app::mpv_player::MpvPlayer;
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-media/h264_709.mp4");
    assert!(src.exists(), "run `cargo xtask gen-media` first");
    let file = std::env::temp_dir().join(format!("anyplay-spawn-{}.mp4", std::process::id()));
    std::fs::copy(&src, &file).unwrap();
    let mut s = Session::new(Box::new(|| {
        MpvPlayer::headless(&anyplay_player::Options::null())
            .map(|p| Box::new(p) as Box<dyn Player>)
    }));
    s.open(&file);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) {
        assert!(t0.elapsed() < Duration::from_secs(10));
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    let cmd = std::env::var_os("ComSpec").unwrap();
    let mut child = anyplay_app::spawn::command_with_args(
        Path::new(&cmd),
        &["/C".as_ref(), "ping -n 6 127.0.0.1 > NUL".as_ref()],
    )
    .spawn()
    .unwrap();
    s.close();
    s.wait_released(Duration::from_secs(2));
    let moved = file.with_extension("moved.mp4");
    let renamed = std::fs::rename(&file, &moved);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_file(&moved);
    renamed.expect("the new process holds the file open");
}

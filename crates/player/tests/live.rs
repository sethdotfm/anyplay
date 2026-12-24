//! Live open. CI has no camera: the failure paths use a device that does not exist, a server that
//! never answers, and a short `lavfi` source that ends like a lost device.
//!
//! `live_options` and `live_error_classification` are unit tests in `src/live.rs`.

mod common;

use anyplay_capture::Permission;
use anyplay_player::Closed;
use anyplay_player::live::{LiveError, LiveEvent, LiveRequest, LiveSession, Permissions, Wanted};
use common::*;
use std::time::{Duration, Instant};

const GRANTED: Permissions = Permissions {
    camera: Permission::Granted,
    audio: Permission::Granted,
};

fn request(url: &str) -> LiveRequest {
    LiveRequest {
        url: url.into(),
        lavf_options: vec![],
        wanted: Wanted {
            video: true,
            audio: false,
        },
    }
}

fn headless(r: &LiveRequest) -> anyplay_player::Options {
    let mut o = r.options();
    o.video_out = anyplay_player::VideoOut::Null;
    o.audio_out = anyplay_player::AudioOut::Null;
    o
}

fn open_headless(url: &str, perms: Permissions, timeout: Duration) -> LiveSession {
    let r = request(url);
    let o = headless(&r);
    LiveSession::open_with(r, o, perms, timeout).unwrap()
}

/// A named pipe with no writer: mpv blocks in open(2), as a camera does while the system waits for
/// an answer to a permission prompt.
#[cfg(unix)]
fn blocking_fifo(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-live-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    p
}

/// Lets a blocked reader through, if there still is one. Never blocks itself.
#[cfg(unix)]
fn unblock(fifo: &std::path::Path) {
    use std::os::unix::fs::OpenOptionsExt;
    for _ in 0..20 {
        if std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(fifo)
            .is_ok()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Polls until `f` finds an event or `timeout` passes.
fn wait_event(
    s: &mut LiveSession,
    timeout: Duration,
    f: impl Fn(&LiveEvent) -> bool,
) -> Option<(LiveEvent, Duration)> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        for ev in s.poll() {
            if f(&ev) {
                return Some((ev, start.elapsed()));
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

#[test]
fn live_denied_permission_fails_before_any_core() {
    let r = request("av://avfoundation:0");
    let denied = Permissions {
        camera: Permission::Denied,
        audio: Permission::Granted,
    };
    assert_eq!(
        LiveSession::open(r.clone(), denied, Duration::from_secs(3)).err(),
        Some(LiveError::NoCameraPermission)
    );
    let mic = LiveRequest {
        wanted: Wanted {
            video: false,
            audio: true,
        },
        ..r
    };
    let denied_mic = Permissions {
        camera: Permission::Granted,
        audio: Permission::Denied,
    };
    assert_eq!(
        LiveSession::open(mic, denied_mic, Duration::from_secs(3)).err(),
        Some(LiveError::NoAudioInputPermission)
    );
}

#[test]
#[ignore = "long"]
fn live_open_missing_device_fails_fast() {
    let _g = serial();
    let url = if cfg!(windows) {
        "av://dshow:video=anyplay no such camera"
    } else {
        "av://avfoundation:99"
    };
    let mut s = LiveSession::open(request(url), GRANTED, Duration::from_secs(3)).unwrap();
    let (ev, took) = wait_event(&mut s, Duration::from_secs(4), |e| {
        matches!(e, LiveEvent::Failed(_))
    })
    .expect("no failure event");
    assert!(took < Duration::from_secs(3), "failed after {took:?}");
    assert_eq!(
        ev,
        LiveEvent::Failed(LiveError::CameraDisconnected),
        "{ev:?}"
    );
    assert!(s.is_failed());
    // The core is destroyable, and quickly.
    let t = Instant::now();
    match s.close() {
        Closed::Destroyed(d) => assert!(d < Duration::from_millis(500), "{d:?}"),
        Closed::Detached(h) => {
            h.join().unwrap();
        }
    }
    assert!(t.elapsed() < Duration::from_secs(1));
}

/// A short file stands in for a device that stops delivering, as when it is unplugged.
#[test]
#[ignore = "long"]
fn live_device_loss_after_open() {
    let _g = serial();
    let mut s = open_headless(
        &media("h264_709.mp4").to_string_lossy(),
        GRANTED,
        Duration::from_secs(5),
    );
    wait_event(&mut s, Duration::from_secs(5), |e| *e == LiveEvent::Opened).expect("opened");
    assert!(s.is_open());
    let (ev, _) = wait_event(&mut s, Duration::from_secs(15), |e| {
        matches!(e, LiveEvent::Failed(_))
    })
    .expect("no loss event");
    assert_eq!(ev, LiveEvent::Failed(LiveError::CameraDisconnected));
    s.close();
}

#[test]
#[ignore = "long"]
fn live_refuses_seek_commands() {
    let _g = serial();
    let mut s = open_headless(
        &media("gop_30.mp4").to_string_lossy(),
        GRANTED,
        Duration::from_secs(5),
    );
    wait_event(&mut s, Duration::from_secs(5), |e| *e == LiveEvent::Opened).expect("opened");
    for c in [
        &["seek", "1", "absolute"][..],
        &["frame-step"],
        &["frame-back-step"],
    ] {
        assert!(s.command(c).is_err(), "{c:?} must be refused");
    }
    assert!(s.command(&["set", "mute", "yes"]).is_ok());
    // Live starts playing, not paused.
    assert_eq!(s.core().unwrap().property_bool("pause"), Some(false));
    s.close();
}

/// A core stuck in its open must not freeze the caller, and must still end.
#[test]
#[ignore = "long"]
#[cfg(unix)]
fn live_open_that_never_answers_is_abandoned() {
    let _g = serial();
    let fifo = blocking_fifo("hang");
    let mut s = open_headless(
        &fifo.to_string_lossy(),
        Permissions {
            camera: Permission::NotDetermined,
            audio: Permission::Granted,
        },
        Duration::from_secs(2),
    );
    let (ev, took) = wait_event(&mut s, Duration::from_secs(4), |e| {
        matches!(e, LiveEvent::Failed(_))
    })
    .expect("deadline did not fire");
    assert!((1.9..3.0).contains(&took.as_secs_f64()), "{took:?}");
    // Camera access was undecided: the wait is reported as a permission problem.
    assert_eq!(ev, LiveEvent::Failed(LiveError::NoCameraPermission));

    let t = Instant::now();
    let Closed::Detached(handle) = s.close() else {
        panic!("a timed-out open must be destroyed off the caller's thread");
    };
    assert!(
        t.elapsed() < Duration::from_millis(100),
        "close blocked for {:?}",
        t.elapsed()
    );
    // The core ends once the blocked open returns (a writer appears), and not before.
    std::thread::sleep(Duration::from_millis(300));
    unblock(&fifo);
    let end = Instant::now() + Duration::from_secs(8);
    while !handle.is_finished() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let finished = handle.is_finished();
    let _ = std::fs::remove_file(&fifo);
    assert!(finished, "the core was never destroyed");
    handle.join().unwrap();
}

#[test]
#[ignore = "long"]
#[cfg(unix)]
fn live_waiting_for_permission_notice() {
    let _g = serial();
    let fifo = blocking_fifo("notice");
    let mut s = open_headless(
        &fifo.to_string_lossy(),
        Permissions {
            camera: Permission::NotDetermined,
            audio: Permission::Granted,
        },
        Duration::from_secs(3),
    );
    let (_, took) = wait_event(&mut s, Duration::from_secs(3), |e| {
        *e == LiveEvent::WaitingForPermission
    })
    .expect("no waiting notice");
    assert!(took < Duration::from_secs(2));
    let _ = s.close();
    unblock(&fifo);
    let _ = std::fs::remove_file(&fifo);
}

/// The microphone, when the system lets this process use it. Never asks for permission.
#[test]
#[ignore = "long"]
#[cfg(target_os = "macos")]
fn live_open_microphone() {
    let _g = serial();
    let devices = anyplay_capture::list_devices().unwrap();
    if devices.audio_permission != Permission::Granted {
        skip(
            "live_open_microphone",
            &format!("audio permission is {:?}", devices.audio_permission),
        );
        return;
    }
    let Some((i, mic)) = devices
        .audio_inputs
        .iter()
        .enumerate()
        .find(|(_, a)| a.name.contains("Microphone"))
    else {
        skip("live_open_microphone", "no microphone");
        return;
    };
    let r = LiveRequest::new(
        anyplay_capture::url::Platform::MacOs,
        None,
        Some((mic, i)),
        None,
        None,
    )
    .unwrap();
    let mut s = LiveSession::open(
        r,
        Permissions {
            camera: devices.camera_permission,
            audio: devices.audio_permission,
        },
        Duration::from_secs(3),
    )
    .unwrap();
    let (ev, _) = wait_event(&mut s, Duration::from_secs(4), |e| {
        matches!(e, LiveEvent::Opened | LiveEvent::Failed(_))
    })
    .expect("no result");
    assert_eq!(ev, LiveEvent::Opened);
    std::thread::sleep(Duration::from_millis(500));
    match s.close() {
        Closed::Destroyed(d) => assert!(d < Duration::from_millis(500), "{d:?}"),
        Closed::Detached(h) => h.join().unwrap(),
    }
}

#[test]
#[ignore = "long"]
fn live_close_frees_threads_and_handles() {
    let _g = serial();
    let cycle = || {
        let mut s = open_headless(
            &media("gop_30.mp4").to_string_lossy(),
            GRANTED,
            Duration::from_secs(5),
        );
        wait_event(&mut s, Duration::from_secs(5), |e| *e == LiveEvent::Opened).expect("opened");
        match s.close() {
            Closed::Destroyed(_) => {}
            Closed::Detached(h) => h.join().unwrap(),
        }
    };
    cycle();
    let threads = settled(thread_count);
    let handles = settled(handle_count);
    for _ in 0..8 {
        cycle();
    }
    assert_eq!(
        settled(thread_count),
        threads,
        "threads after open and close cycles"
    );
    assert_eq!(
        settled(handle_count),
        handles,
        "handles after open and close cycles"
    );
}

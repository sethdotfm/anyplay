//! Manual check: opens the built-in camera, prints the measured frame rate for 5 s, and closes.
//!
//!   live_camera              refuses to open while the camera permission is not granted, because
//!                            an unanswered system prompt hangs the open
//!   live_camera --prompt     opens anyway, so that the system can ask. Run it from the packaged
//!                            app, not from a terminal
use anyplay_capture::url::{PixelFormat, Platform};
use anyplay_capture::{Permission, list_devices};
use anyplay_player::live::{LiveEvent, LiveRequest, LiveSession, OPEN_TIMEOUT, Permissions};
use std::time::{Duration, Instant};

fn main() {
    let allow_prompt = std::env::args().any(|a| a == "--prompt");
    let devices = match list_devices() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("cannot list devices: {e}");
            std::process::exit(2);
        }
    };
    println!("camera permission: {:?}", devices.camera_permission);
    println!("audio permission:  {:?}", devices.audio_permission);
    for (i, c) in devices.cameras.iter().enumerate() {
        println!("camera {i}: {} ({} modes)", c.name, c.modes.len());
    }
    let Some(camera) = devices.cameras.first() else {
        eprintln!("no camera");
        std::process::exit(2);
    };
    if devices.camera_permission != Permission::Granted && !allow_prompt {
        eprintln!(
            "not opening: the camera permission is {:?}. Grant it to this program's host app, or pass --prompt.",
            devices.camera_permission
        );
        std::process::exit(3);
    }
    let mode = camera.modes.first();
    let request = LiveRequest::new(
        Platform::current(),
        Some((camera, 0)),
        None,
        mode,
        if cfg!(target_os = "macos") {
            Some(PixelFormat::Uyvy422)
        } else {
            None
        },
    )
    .expect("device URL");
    println!("opening {} with {:?}", request.url, request.lavf_options);
    let perms = Permissions {
        camera: devices.camera_permission,
        audio: devices.audio_permission,
    };
    let timeout = if allow_prompt {
        Duration::from_secs(60)
    } else {
        OPEN_TIMEOUT
    };
    let mut session = match LiveSession::open(request, perms, timeout) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("open refused: {e}");
            std::process::exit(1);
        }
    };
    let start = Instant::now();
    loop {
        let mut opened = false;
        for ev in session.poll() {
            println!("{:>5.2}s {ev:?}", start.elapsed().as_secs_f64());
            match ev {
                LiveEvent::Opened => opened = true,
                LiveEvent::Failed(_) => {
                    let _ = session.close();
                    std::process::exit(1);
                }
                LiveEvent::WaitingForPermission => {}
            }
        }
        if opened {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let t = Instant::now();
    let mut last_frames = None;
    while t.elapsed() < Duration::from_secs(5) {
        session.poll();
        std::thread::sleep(Duration::from_secs(1));
        let core = session.core().expect("core");
        let fps = core.property_f64("estimated-vf-fps");
        let size = (core.property_i64("width"), core.property_i64("height"));
        last_frames = fps;
        println!(
            "{:>4.1}s fps {:?} size {:?} drops {:?}",
            t.elapsed().as_secs_f64(),
            fps,
            size,
            core.property_i64("frame-drop-count")
        );
    }
    println!("measured frame rate at 5 s: {last_frames:?}");
    println!("close: {:?}", session.close());
}

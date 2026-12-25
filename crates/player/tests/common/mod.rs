//! Shared helpers for the long tests: media paths, a process-wide lock, thread and handle counts.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::{Duration, Instant};

/// Records a skip for the job summary of `cargo xtask test-long`.
pub fn skip(test: &str, reason: &str) {
    eprintln!("skipped {test}: {reason}");
    if let Some(path) = std::env::var_os("ANYPLAY_SKIP_FILE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = f.write_all(format!("{test}: {reason}\n").as_bytes());
    }
}

/// Thread and handle counts cover the whole process, so tests take turns.
pub fn serial() -> MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn media(name: &str) -> PathBuf {
    let p = root().join("target/test-media").join(name);
    assert!(
        p.exists(),
        "{} is missing: run `cargo xtask gen-media`",
        p.display()
    );
    p
}

pub fn manifest() -> serde_json::Value {
    let p = root().join("target/test-media/manifest.json");
    serde_json::from_str(&std::fs::read_to_string(&p).expect("manifest.json: run gen-media"))
        .unwrap()
}

#[cfg(target_os = "macos")]
pub fn thread_count() -> Option<usize> {
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_threads(task: u32, list: *mut *mut u32, count: *mut u32) -> i32;
        fn vm_deallocate(task: u32, addr: usize, size: usize) -> i32;
    }
    unsafe {
        let mut list: *mut u32 = std::ptr::null_mut();
        let mut n: u32 = 0;
        if task_threads(mach_task_self_, &mut list, &mut n) != 0 {
            return None;
        }
        vm_deallocate(mach_task_self_, list as usize, n as usize * 4);
        Some(n as usize)
    }
}

#[cfg(target_os = "linux")]
pub fn thread_count() -> Option<usize> {
    Some(std::fs::read_dir("/proc/self/task").ok()?.count())
}

#[cfg(windows)]
pub fn thread_count() -> Option<usize> {
    None
}

#[cfg(unix)]
pub fn handle_count() -> Option<usize> {
    // One of the entries is the directory handle itself, the same every time.
    let dir = if cfg!(target_os = "macos") {
        "/dev/fd"
    } else {
        "/proc/self/fd"
    };
    Some(std::fs::read_dir(dir).ok()?.count())
}

#[cfg(windows)]
pub fn handle_count() -> Option<usize> {
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessHandleCount(h: isize, count: *mut u32) -> i32;
    }
    let mut n = 0u32;
    (unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) } != 0).then_some(n as usize)
}

/// True when this process holds an open descriptor for `path`.
#[cfg(target_os = "macos")]
pub fn has_open_descriptor(path: &Path) -> bool {
    let want = std::fs::canonicalize(path).unwrap();
    let mut buf = [0 as libc::c_char; libc::PATH_MAX as usize];
    (0..4096).any(|fd| unsafe {
        libc::fcntl(fd, libc::F_GETPATH, buf.as_mut_ptr()) == 0
            && Path::new(&*std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy()) == want
    })
}

#[cfg(not(target_os = "macos"))]
pub fn has_open_descriptor(_path: &Path) -> bool {
    false
}

/// Waits until `f` returns the same value on three samples in a row. Threads that just ended
/// need a moment to leave the count.
pub fn settled(mut f: impl FnMut() -> Option<usize>) -> Option<usize> {
    let end = Instant::now() + Duration::from_secs(5);
    let mut last = f()?;
    let mut same = 0;
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(40));
        let now = f()?;
        if now == last {
            same += 1;
            if same >= 3 {
                return Some(now);
            }
        } else {
            same = 0;
            last = now;
        }
    }
    Some(last)
}

/// Headless video: a core with a software render context. The test media burns the frame number
/// into 16 cells at the top left of the picture (manifest `burn_in`), so a rendered frame says
/// which frame it is.
pub mod sw {
    use super::media;
    use anyplay_player::{Core, Event, Options, RenderContext, SwFormat};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    pub struct Harness {
        // Field order is the release order: the render context goes before the core.
        pub rc: RenderContext,
        pub core: Core,
        pub wakes: Arc<AtomicUsize>,
        pub w: usize,
        pub h: usize,
        buf: Vec<u8>,
    }

    impl Harness {
        pub fn open(name: &str) -> Harness {
            Self::open_with(name, Options::headless())
        }

        pub fn open_with(name: &str, options: Options) -> Harness {
            let core = Core::create(&options).unwrap();
            let wakes = Arc::new(AtomicUsize::new(0));
            let w2 = wakes.clone();
            let rc = RenderContext::new_sw(
                &core,
                Arc::new(move || {
                    w2.fetch_add(1, Ordering::SeqCst);
                }),
            )
            .unwrap();
            core.load(&media(name)).unwrap();
            core.wait_for(Duration::from_secs(10), |e| match e {
                Event::FileLoaded => Some(()),
                Event::LoadFailed { reason, .. } => panic!("load failed: {reason}"),
                _ => None,
            })
            .expect("file loaded");
            // Audio-only files have no picture: a small target keeps the buffer valid.
            let w = core.property_i64("width").unwrap_or(16) as usize;
            let h = core.property_i64("height").unwrap_or(16) as usize;
            Harness {
                rc,
                core,
                wakes,
                w,
                h,
                buf: vec![0; w * h * 4],
            }
        }

        /// What the UI does on each update: take mpv's state, and draw when a frame is due. mpv
        /// waits for the draw before it finishes a seek, so a test that never draws runs slowly.
        /// True when it drew a new frame.
        pub fn service(&mut self) -> bool {
            self.service_new().0
        }

        /// `service`, and whether the frame it drew is new: a redraw of the last one is not.
        /// Asked between the update and the render, as the app does.
        pub fn service_new(&mut self) -> (bool, bool) {
            let due = self.rc.update();
            let new = due && !self.rc.next_is_redraw();
            if due {
                self.rc
                    .render_sw(&mut self.buf, self.w, self.h, self.w * 4, SwFormat::Rgb0)
                    .unwrap();
            }
            (due, new)
        }

        /// The bytes of the last picture drawn.
        pub fn last_picture(&self) -> &[u8] {
            &self.buf
        }

        /// The RGB0 bytes of the last picture that `service` drew.
        pub fn picture(&self) -> &[u8] {
            &self.buf
        }

        /// The number in the last picture that `service` drew. `None` while nothing was drawn.
        pub fn shown_frame(&self) -> Option<u32> {
            self.buf
                .iter()
                .any(|b| *b != 0)
                .then(|| read_burn_in(&self.buf, self.w * 4))
        }

        /// Renders the current frame and gives its RGB0 bytes, `w * 4` to a row.
        pub fn pixels(&mut self) -> &[u8] {
            self.rc.update();
            self.rc
                .render_sw(&mut self.buf, self.w, self.h, self.w * 4, SwFormat::Rgb0)
                .unwrap();
            &self.buf
        }

        /// Renders the current frame and reads its burned-in number.
        pub fn frame_number(&mut self) -> u32 {
            self.rc.update();
            self.rc
                .render_sw(&mut self.buf, self.w, self.h, self.w * 4, SwFormat::Rgb0)
                .unwrap();
            read_burn_in(&self.buf, self.w * 4)
        }

        /// Renders until the burned-in number is `want`, or `timeout` passes. Returns the last
        /// number read.
        pub fn wait_frame(&mut self, want: u32, timeout: Duration) -> u32 {
            let end = Instant::now() + timeout;
            loop {
                // Events must be drained, or mpv queues them up.
                while self.core.next_event(Duration::ZERO).is_some() {}
                let n = self.frame_number();
                if n == want || Instant::now() >= end {
                    return n;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
        }

        /// The number of the frame now shown, once it has been stable for 120 ms.
        pub fn settled_frame(&mut self) -> u32 {
            let mut last = self.frame_number();
            let mut since = Instant::now();
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                while self.core.next_event(Duration::ZERO).is_some() {}
                std::thread::sleep(Duration::from_millis(15));
                let n = self.frame_number();
                if n != last {
                    last = n;
                    since = Instant::now();
                } else if since.elapsed() > Duration::from_millis(120) {
                    break;
                }
            }
            last
        }
    }

    /// 16 cells of 16 px, most significant bit first. A cell is white for 1 and black for 0.
    pub fn read_burn_in(rgb0: &[u8], stride: usize) -> u32 {
        (0..16).fold(0u32, |acc, i| {
            let (x, y) = (i * 16 + 8, 8);
            let g = rgb0[y * stride + x * 4 + 1];
            (acc << 1) | u32::from(g > 128)
        })
    }
}

/// A `.cube` file that changes no color.
pub fn identity_cube(tag: &str) -> PathBuf {
    let mut cube = String::from("LUT_3D_SIZE 2\n");
    for i in 0..8 {
        cube += &format!("{} {} {}\n", i & 1, i >> 1 & 1, i >> 2 & 1);
    }
    let p = std::env::temp_dir().join(format!("anyplay-{tag}-{}.cube", std::process::id()));
    std::fs::write(&p, cube).unwrap();
    p
}

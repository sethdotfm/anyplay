//! SPEC 10.3: what a session leaves behind after close. The loops run the real session code and
//! a real mpv core with no window (`vo=null`, `ao=null`), and one loop runs the real window.
//! Each test takes the lock: handle, thread and memory counts are those of this whole process.

// The same measuring code that `cargo xtask` can use.
#[path = "../../../xtask/src/proc_stats.rs"]
#[allow(dead_code)]
mod proc_stats;

use anyplay_app::measure::RealTools;
use anyplay_app::mpv_player::MpvPlayer;
use anyplay_app::session::{Player, Session, State};
use anyplay_app::transport::Cmd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn media(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-media")
        .join(name);
    assert!(p.exists(), "run `cargo xtask gen-media` first: {name}");
    p
}

/// MXF with 16 tracks, ProRes, HEVC, AVI, MKV, and a file that stops in the middle.
const FILES: [&str; 6] = [
    "mono16_one_silent.mxf",
    "prores422hq.mov",
    "hevc10_hdr10.mp4",
    "h264.avi",
    "vfr.mkv",
    "truncated.mp4",
];

fn session() -> Session {
    Session::with_tools(
        Box::new(|| {
            MpvPlayer::headless(&anyplay_player::Options::null())
                .map(|p| Box::new(p) as Box<dyn Player>)
        }),
        Arc::new(RealTools::locate(None)),
        None,
    )
}

/// One line to the file that the long-test runner names, if it names one.
fn append_line(var: &str, line: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os(var)
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

#[cfg(target_os = "macos")]
fn skip(test: &str, reason: &str) {
    eprintln!("skipped {test}: {reason}");
    append_line("ANYPLAY_SKIP_FILE", &format!("{test}: {reason}"));
}

fn metric(line: &str) {
    append_line("ANYPLAY_METRICS_FILE", line);
}

fn me() -> u32 {
    std::process::id()
}

/// Opens `file` and waits for the first frame or for the failure.
fn open_and_wait(s: &mut Session, file: &Path) {
    s.open(file);
    let t0 = Instant::now();
    while matches!(s.state(), State::Opening { .. }) {
        assert!(
            t0.elapsed() < Duration::from_secs(15),
            "no first frame: {file:?}"
        );
        s.poll();
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn run_for(s: &mut Session, dur: Duration) {
    let t0 = Instant::now();
    while t0.elapsed() < dur {
        s.poll();
        s.tick(t0.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// What a closed session may leave, from the first cycles on.
struct Baseline {
    handles: usize,
    threads: usize,
}

/// Close, then the limits of SPEC 10.3.
fn close_and_check(s: &mut Session, file: &Path, base: Option<&Baseline>, what: &str) {
    let t0 = Instant::now();
    s.close();
    // Step 1 ends before close returns: no child at all, not "within 200 ms".
    assert_eq!(
        anyplay_jobs::live_children(),
        0,
        "{what}: a job is still counted"
    );
    let mut kids = proc_stats::children(me());
    while !kids.is_empty() && t0.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(Duration::from_millis(10));
        kids = proc_stats::children(me());
    }
    assert!(
        kids.is_empty(),
        "{what}: children {kids:?} 200 ms after close"
    );
    // The file goes with the core, on the release thread.
    while proc_stats::file_open(me(), file) {
        assert!(
            t0.elapsed() < Duration::from_millis(500),
            "{what}: {file:?} is still open 500 ms after close"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // Not `wait_released`: it gives up its handles at the limit, and nothing is pending after it.
    let t1 = Instant::now();
    while s.release_pending() {
        assert!(
            t1.elapsed() < Duration::from_secs(2),
            "{what}: the release thread is still running"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    if let Some(b) = base {
        let h = proc_stats::handle_count(me());
        assert!(
            h <= b.handles + 4,
            "{what}: {h} handles, baseline {}",
            b.handles
        );
        // The tap reader thread and the release thread are gone. Threads of the test harness and
        // of the allocator come and go a little.
        let t = proc_stats::thread_count(me());
        assert!(
            t <= b.threads + 2,
            "{what}: {t} threads, baseline {}",
            b.threads
        );
    }
}

fn baseline() -> Baseline {
    let b = Baseline {
        handles: proc_stats::handle_count(me()),
        threads: proc_stats::thread_count(me()),
    };
    // A tool that is missing or fails reads as 0, and every limit then holds.
    assert!(b.handles > 0 && b.threads > 0, "nothing was measured");
    b
}

struct LoopStats {
    handles_5: usize,
    handles_50: usize,
    rss_kb: Vec<(u32, u64)>,
}

const CYCLES: u32 = 50;

fn loop_stats() -> &'static Result<LoopStats, String> {
    static STATS: OnceLock<Result<LoopStats, String>> = OnceLock::new();
    STATS.get_or_init(|| {
        std::panic::catch_unwind(run_loop).map_err(|e| {
            e.downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "panic".into())
        })
    })
}

fn run_loop() -> LoopStats {
    let mut s = session();
    let mut base: Option<Baseline> = None;
    let mut stats = LoopStats {
        handles_5: 0,
        handles_50: 0,
        rss_kb: Vec::new(),
    };
    let mut measured = 0;
    for i in 1..=CYCLES {
        let file = media(FILES[(i as usize - 1) % FILES.len()]);
        open_and_wait(&mut s, &file);
        if i % 2 == 0 {
            // The header probe has to answer first: the jobs need the track list.
            let t0 = Instant::now();
            while s.media().is_none() && t0.elapsed() < Duration::from_secs(3) {
                s.poll();
                std::thread::sleep(Duration::from_millis(5));
            }
            s.measure_file();
            measured += u32::from(s.measure_job_count() > 0);
        }
        if i % 3 == 0 {
            s.command(Cmd::Play, 0.0);
            run_for(&mut s, Duration::from_millis(300));
        }
        close_and_check(&mut s, &file, base.as_ref(), &format!("cycle {i} {file:?}"));
        if i == 5 {
            base = Some(baseline());
            stats.handles_5 = base.as_ref().map_or(0, |b| b.handles);
        }
        if i == CYCLES {
            stats.handles_50 = proc_stats::handle_count(me());
        }
        stats.rss_kb.push((i, proc_stats::rss_kb(me())));
    }
    assert!(measured > 0, "no cycle closed over a running job");
    assert!(stats.rss_kb.iter().all(|(_, kb)| *kb > 0), "no RSS reading");
    stats
}

#[test]
#[ignore = "long"]
fn the_release_checks_see_what_a_process_holds() {
    let _g = lock();
    // A child that waits on its stdin. `sort` is on every OS.
    let mut child = std::process::Command::new("sort")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let seen = proc_stats::children(me());
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(seen.contains(&child.id()), "{seen:?}");
    assert!(!proc_stats::children(me()).contains(&child.id()));

    let file = std::env::temp_dir().join(format!("anyplay-held-{}.bin", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    assert!(!proc_stats::file_open(me(), &file));
    let before = baseline();
    let held: Vec<_> = (0..20)
        .map(|_| std::fs::File::open(&file).unwrap())
        .collect();
    assert!(proc_stats::file_open(me(), &file));
    // Half of what was added: the harness may close a handle or end a thread meanwhile.
    let handles = proc_stats::handle_count(me());
    assert!(handles >= before.handles + 10, "{handles} handles");
    drop(held);
    std::fs::remove_file(&file).unwrap();

    let (stop, wait) = std::sync::mpsc::channel::<()>();
    let wait = Arc::new(Mutex::new(wait));
    let parked: Vec<_> = (0..10)
        .map(|_| {
            let wait = wait.clone();
            std::thread::spawn(move || wait.lock().unwrap().recv().is_err())
        })
        .collect();
    let threads = proc_stats::thread_count(me());
    drop(stop);
    parked.into_iter().for_each(|t| assert!(t.join().unwrap()));
    assert!(threads >= before.threads + 5, "{threads} threads");

    let rss = proc_stats::rss_kb(me());
    let block = std::hint::black_box(vec![1u8; 64 << 20]);
    let grown = proc_stats::rss_kb(me());
    drop(block);
    assert!(grown >= rss + (32 << 10), "{rss} kB, then {grown} kB");
}

#[test]
#[ignore = "long"]
fn release_loop() {
    let _g = lock();
    // Every cycle was checked inside the loop: children, the file, handles and threads.
    if let Err(e) = loop_stats() {
        panic!("{e}");
    }
}

#[test]
#[ignore = "long"]
fn release_loop_handles_flat() {
    let _g = lock();
    let s = loop_stats().as_ref().unwrap_or_else(|e| panic!("{e}"));
    metric(&format!(
        "release_loop handles_after_5={} handles_after_50={}",
        s.handles_5, s.handles_50
    ));
    assert!(
        s.handles_50 <= s.handles_5 + 4,
        "{} handles after cycle 50, {} after cycle 5",
        s.handles_50,
        s.handles_5
    );
}

#[test]
#[ignore = "long"]
fn release_loop_rss_flat() {
    let _g = lock();
    let s = loop_stats().as_ref().unwrap_or_else(|e| panic!("{e}"));
    // The low point of each block of 5 cycles. Windows keeps freed pages in the working set for
    // a while, so a measure cycle can read several MB high and fall back later; a leak lifts
    // the low points too.
    let floors = rss_floors_mb(&s.rss_kb, 10..=50, 5);
    let growth = floors.last().unwrap().1 - floors[0].1;
    metric(&format!(
        "release_loop rss_floor_mb_first={:.1} rss_floor_mb_last={:.1}",
        floors[0].1,
        floors.last().unwrap().1
    ));
    assert!(
        growth < 15.0,
        "RSS floor grew {growth:.1} MB from cycle 10 to 50"
    );
    let slope = slope_of(&floors);
    metric(&format!("release_loop rss_slope_mb_per_cycle={slope:.3}"));
    // Every sample, so a slope can be traced to the cycles that measure (even) or play (each third).
    let samples: Vec<String> = s.rss_kb.iter().map(|(i, kb)| format!("{i}:{kb}")).collect();
    metric(&format!("release_loop rss_kb {}", samples.join(" ")));
    assert!(slope < 0.1, "RSS slope {slope:.3} MB for each cycle");
}

/// The lowest sample of each block of `block` cycles in `range`, at the block's middle cycle, in MB.
fn rss_floors_mb(
    rss_kb: &[(u32, u64)],
    range: std::ops::RangeInclusive<u32>,
    block: u32,
) -> Vec<(f64, f64)> {
    let mut floors = Vec::new();
    let mut start = *range.start();
    while start + block - 1 <= *range.end() {
        let low = rss_kb
            .iter()
            .filter(|(i, _)| (start..start + block).contains(i))
            .map(|(_, kb)| *kb)
            .min();
        if let Some(kb) = low {
            floors.push((start as f64 + (block - 1) as f64 / 2.0, kb as f64 / 1024.0));
        }
        start += block;
    }
    floors
}

/// Least squares slope of `pts`, in y units for each x unit.
fn slope_of(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (sx / n, sy / n);
    pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
        / pts.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>()
}

#[test]
fn rss_floor_ignores_spikes_and_sees_a_leak() {
    // Windows CI, cycles 40 to 49: measure cycles spike and fall back.
    let spiky: Vec<(u32, u64)> = [
        19836, 24084, 24368, 20408, 32236, 32308, 19696, 23836, 23876, 24704,
    ]
    .iter()
    .zip(40..)
    .map(|(kb, i)| (i, *kb))
    .chain((10..40).map(|i| (i, 19600)))
    .collect();
    assert!(slope_of(&rss_floors_mb(&spiky, 10..=49, 5)) < 0.1);
    // 0.2 MB a cycle that stays is a leak.
    let leak: Vec<(u32, u64)> = (10..=50).map(|i| (i, 19600 + 205 * u64::from(i))).collect();
    assert!(slope_of(&rss_floors_mb(&leak, 10..=50, 5)) > 0.1);
}

#[test]
#[ignore = "long"]
fn release_after_immediate_close() {
    let _g = lock();
    let mut s = session();
    // Warm up once so that the baseline has the libraries loaded.
    let warm = media(FILES[0]);
    open_and_wait(&mut s, &warm);
    close_and_check(&mut s, &warm, None, "warm up");
    let base = baseline();
    for delay_ms in [0u64, 10, 100] {
        for n in 0..20 {
            let file = media(FILES[n % FILES.len()]);
            s.open(&file);
            if n % 2 == 0 {
                // The probe may still be running, and a job may have started.
                let t0 = Instant::now();
                while t0.elapsed() < Duration::from_millis(delay_ms) {
                    s.poll();
                    std::thread::sleep(Duration::from_millis(1));
                }
                s.measure_file();
            } else {
                std::thread::sleep(Duration::from_millis(delay_ms));
            }
            close_and_check(
                &mut s,
                &file,
                Some(&base),
                &format!("{delay_ms} ms, cycle {n}"),
            );
        }
    }
}

#[test]
#[ignore = "long"]
fn release_on_open_over() {
    let _g = lock();
    let mut s = session();
    let (a, b) = (media(FILES[0]), media(FILES[1]));
    open_and_wait(&mut s, &a);
    let t0 = Instant::now();
    while s.media().is_none() {
        assert!(t0.elapsed() < Duration::from_secs(10));
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    s.command(Cmd::Play, 0.0);
    s.measure_file();
    assert!(s.measure_job_count() > 0, "no job started");

    // B's header probe is a child too, so A's are told apart by their pids.
    let a_kids = proc_stats::children(me());
    s.open(&b);
    let now = proc_stats::children(me());
    assert!(
        a_kids.iter().all(|p| !now.contains(p)),
        "children of A {a_kids:?} are still there: {now:?}"
    );
    assert_eq!(s.measure_job_count(), 0);
    let t0 = Instant::now();
    while !matches!(s.state(), State::Ready { .. }) {
        assert!(t0.elapsed() < Duration::from_secs(10), "B did not show");
        s.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
    // B shows its first frame, and A's file is free by then. Reading the open files takes a few
    // tens of milliseconds, which only favors a slow release.
    assert!(
        !proc_stats::file_open(me(), &a),
        "A's file was still open at B's first frame"
    );
    close_and_check(&mut s, &b, None, "B");
}

#[test]
#[ignore = "long"]
fn release_after_failure() {
    let _g = lock();
    let mut s = session();
    let warm = media(FILES[0]);
    open_and_wait(&mut s, &warm);
    close_and_check(&mut s, &warm, None, "warm up");
    let base = baseline();
    for name in ["not_media.txt", "truncated.mp4"] {
        for n in 0..5 {
            let file = media(name);
            open_and_wait(&mut s, &file);
            if name == "truncated.mp4" {
                // Played to the error, or to the end of what the file has.
                s.command(Cmd::Play, 0.0);
                let t0 = Instant::now();
                while matches!(s.state(), State::Ready { .. })
                    && t0.elapsed() < Duration::from_secs(3)
                {
                    s.poll();
                    s.tick(t0.elapsed().as_secs_f64());
                    std::thread::sleep(Duration::from_millis(8));
                }
            } else {
                assert!(matches!(s.state(), State::Failed { .. }), "{:?}", s.state());
            }
            close_and_check(&mut s, &file, Some(&base), &format!("{name} #{n}"));
        }
    }
}

#[test]
#[ignore = "long"]
#[cfg(target_os = "macos")]
fn release_loop_window() {
    window_cycles("release_loop_window", &[]);
}

/// Each close is in a backward play from kept pictures: their textures, the pause of mpv in a
/// chunk and the seek that still runs all end with the file.
#[test]
#[ignore = "long"]
#[cfg(target_os = "macos")]
fn release_loop_window_in_backward_play() {
    window_cycles("release_loop_window_in_backward_play", &["--play-backward"]);
}

#[cfg(target_os = "macos")]
fn window_cycles(test: &str, more: &[&str]) {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    let _g = lock();
    let file = media("h264_709.mp4");
    let mut child = Command::new(env!("CARGO_BIN_EXE_anyplay"))
        .arg("--release-cycles")
        .arg("20")
        .args(more)
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("starts");
    let pid = child.id();
    // A run that hangs ends here, whatever the app does.
    let guard = {
        let pid = pid as i32;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(180));
            // SAFETY: a signal to the child of this test, which is still ours to end.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        })
    };
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut base: Option<(usize, usize)> = None;
    let mut rss = Vec::new();
    let mut seen = 0;
    while let Some(Ok(line)) = lines.next() {
        let Some(n) = line
            .strip_prefix("cycle-closed ")
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        seen = n;
        let kids = proc_stats::children(pid);
        assert!(kids.is_empty(), "cycle {n}: children {kids:?}");
        assert!(
            !proc_stats::file_open(pid, &file),
            "cycle {n}: the file is still open"
        );
        let (h, t) = (proc_stats::handle_count(pid), proc_stats::thread_count(pid));
        rss.push(proc_stats::rss_kb(pid) as f64 / 1024.0);
        match base {
            None if n == 3 => base = Some((h, t)),
            Some((bh, bt)) => {
                assert!(h <= bh + 4, "cycle {n}: {h} handles, baseline {bh}");
                assert!(t <= bt + 2, "cycle {n}: {t} threads, baseline {bt}");
            }
            None => {}
        }
        writeln!(stdin).unwrap();
        stdin.flush().unwrap();
    }
    let status = child.wait().unwrap();
    drop(guard);
    if seen == 0 && !status.success() {
        // No display or no GL context: the window never showed a picture.
        return skip(test, "the window did not start");
    }
    assert_eq!(seen, 20, "the window ran {seen} cycles");
    assert!(status.success(), "the window ended with {status}");
    let growth = rss.last().unwrap() - rss[4];
    assert!(growth < 15.0, "RSS grew {growth:.1} MB from cycle 5 to 20");
}

/// Sidecars that load with the file, a track that OPEN CAPTION FILE adds and the 608 track mpv makes
/// all leave with the core: no caption file stays open after close.
#[test]
#[ignore = "long"]
fn release_loop_with_captions_frees_everything() {
    let _g = lock();
    let mut s = session();
    let files = ["captions_vtt.mp4", "captions_scc.mp4", "captions_srt.mkv"];
    let sidecars = ["captions_vtt.vtt", "captions_scc.scc"];
    let warm = media(files[0]);
    open_and_wait(&mut s, &warm);
    close_and_check(&mut s, &warm, None, "warm up");
    let base = baseline();
    for i in 0..12 {
        let file = media(files[i % files.len()]);
        open_and_wait(&mut s, &file);
        s.add_captions(&media(sidecars[i % sidecars.len()]))
            .unwrap();
        s.toggle_captions();
        s.next_caption_track();
        if i % 2 == 0 {
            s.command(Cmd::Play, 0.0);
            run_for(&mut s, Duration::from_millis(300));
        }
        close_and_check(&mut s, &file, Some(&base), &format!("captions cycle {i}"));
        for name in sidecars {
            assert!(
                !proc_stats::file_open(me(), &media(name)),
                "captions cycle {i}: {name} is still open"
            );
        }
    }
}

/// Changes of the audio track restart the tap: each old reader and its socket must go with it,
/// and close frees the rest.
#[test]
#[ignore = "long"]
fn release_loop_with_track_changes_frees_everything() {
    use anyplay_ui::model::ActiveTrack;
    let _g = lock();
    let mut s = session();
    let files = ["audio_two_langs.mkv", "audio_mono12.mov"];
    let warm = media(files[0]);
    open_and_wait(&mut s, &warm);
    close_and_check(&mut s, &warm, None, "warm up");
    let base = baseline();
    for i in 0..12 {
        let file = media(files[i % files.len()]);
        open_and_wait(&mut s, &file);
        s.command(Cmd::Play, 0.0);
        for pick in [
            ActiveTrack::Track(2),
            ActiveTrack::All,
            ActiveTrack::Track(1),
        ] {
            let _ = s.pick_audio_track(pick);
            run_for(&mut s, Duration::from_millis(150));
        }
        close_and_check(&mut s, &file, Some(&base), &format!("track cycle {i}"));
    }
}

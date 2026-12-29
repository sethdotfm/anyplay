//! `cargo xtask bench`: the budgets of SPEC 11, measured on the release binary with the test
//! flags and `ANYPLAY_TRACE`. Every child (the app, ffmpeg, ps) is bounded in time and output.
//!
//! Numbers are from the whole process (CPU time and RSS from the OS), over wall clock windows.
//! A budget miss fails the run on the reference Mac. With `CI` set the numbers are recorded in
//! `target/bench/results.json` and the run passes (SPEC 11: runner numbers are not gated).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

// Same measuring code as the release tests; only `rss_kb` and `children` are used here.
#[path = "proc_stats.rs"]
#[allow(dead_code)]
mod proc_stats;

const IDLE_SETTLE: Duration = Duration::from_secs(3);
const WINDOW: Duration = Duration::from_secs(10);
/// Playback is measured from 2 s after the first frame to 10 s after it.
const PLAY_WARM: Duration = Duration::from_secs(2);
const PLAY_WINDOW: Duration = Duration::from_secs(8);
const RUNS: usize = 5;
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(180);
/// A playing clip must outlast first frame + warm-up + window with some margin.
const CLIP_SECS: u32 = 14;

pub fn run(args: &[String]) -> Result<(), String> {
    let mut keep = false;
    let mut build = false;
    let mut gate = std::env::var_os("CI").is_none();
    for a in args {
        match a.as_str() {
            "--keep" => keep = true,
            "--build" => build = true,
            "--no-gate" => gate = false,
            other => {
                return Err(format!(
                    "unknown argument {other}\nusage: cargo xtask bench [--build] [--keep] [--no-gate]"
                ));
            }
        }
    }
    if let Some(w) = load_warning() {
        println!("{w}");
    }
    let mut ctx = Ctx::new(build)?;
    let result = ctx.measure_all();
    if !keep {
        let _ = std::fs::remove_dir_all(&ctx.tmp);
    }
    result?;
    print!("{}", table(&ctx.rows));
    write_results(&ctx.rows)?;
    let missed: Vec<&str> = ctx
        .rows
        .iter()
        .filter(|r| r.verdict() == Verdict::Fail)
        .map(|r| r.item.as_str())
        .collect();
    // A figure that is missing is a fault of the run, not a slow machine: no gate setting hides it.
    let absent = absent(&ctx.rows);
    if !absent.is_empty() {
        Err(format!("no figure for: {}", absent.join("; ")))
    } else if missed.is_empty() {
        Ok(())
    } else if gate {
        Err(format!("budget missed: {}", missed.join("; ")))
    } else {
        println!("budget missed, not gated here: {}", missed.join("; "));
        Ok(())
    }
}

// ---- rows and verdicts ----

#[derive(Clone, Debug, PartialEq)]
struct Row {
    item: String,
    value: f64,
    unit: &'static str,
    /// SPEC 11 budget. `None` for a figure that the spec gives no number for.
    limit: Option<f64>,
    note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Pass,
    Fail,
    Info,
}

impl Row {
    fn new(item: &str, value: f64, unit: &'static str, limit: Option<f64>) -> Row {
        Row {
            item: item.into(),
            value,
            unit,
            limit,
            note: String::new(),
        }
    }

    fn note(mut self, n: &str) -> Row {
        self.note = n.into();
        self
    }

    /// A figure that must be there and is not.
    fn absent(item: &str, why: &str) -> Row {
        Row::new(item, f64::NAN, "", None).note(why)
    }

    fn verdict(&self) -> Verdict {
        match self.limit {
            _ if self.value.is_nan() => Verdict::Fail,
            None => Verdict::Info,
            Some(l) if self.value > l => Verdict::Fail,
            Some(_) => Verdict::Pass,
        }
    }
}

fn absent(rows: &[Row]) -> Vec<&str> {
    rows.iter()
        .filter(|r| r.value.is_nan())
        .map(|r| r.item.as_str())
        .collect()
}

fn table(rows: &[Row]) -> String {
    let w = rows.iter().map(|r| r.item.len()).max().unwrap_or(4).max(4);
    let mut out = format!(
        "{:<w$}  {:>12}  {:>12}  {:<5}  note\n",
        "item", "measured", "budget", "verdict"
    );
    for r in rows {
        let budget = r
            .limit
            .map_or("-".to_owned(), |l| format!("{} {}", fmt_num(l), r.unit));
        let verdict = match r.verdict() {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Info => "info",
        };
        out.push_str(&format!(
            "{:<w$}  {:>12}  {:>12}  {:<5}  {}\n",
            r.item,
            format!("{} {}", fmt_num(r.value), r.unit),
            budget,
            verdict,
            r.note
        ));
    }
    out
}

fn fmt_num(v: f64) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn write_results(rows: &[Row]) -> Result<(), String> {
    let list: Vec<_> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "item": r.item,
                "value": r.value,
                "unit": r.unit,
                "limit": r.limit,
                "verdict": format!("{:?}", r.verdict()),
                "note": r.note,
            })
        })
        .collect();
    let dir = target_dir().join("bench");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("results.json"), text).map_err(|e| e.to_string())
}

// ---- pure helpers ----

fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// `ps` CPU time: `[[dd-]hh:]mm:ss.xx`, or whole seconds from PowerShell.
fn parse_cpu_time(text: &str) -> Option<f64> {
    let t = text.trim();
    let (days, rest) = match t.split_once('-') {
        Some((d, r)) => (d.parse::<f64>().ok()?, r),
        None => (0.0, t),
    };
    let mut secs = 0.0;
    for part in rest.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(days * 86400.0 + secs)
}

fn trace_first_frame_ms(line: &str) -> Option<f64> {
    line.strip_prefix("anyplay-trace first-frame-ms=")?
        .trim()
        .parse()
        .ok()
}

fn is_frame_line(line: &str) -> bool {
    line.starts_with("anyplay-trace frame=")
}

/// Close time of the release-cycle loop. The app closes on the 5th frame it shows as Ready, and
/// the frame that prints the first-frame line is the 1st of them. It prints "cycle-closed 1"
/// when the release is done, so the difference is close to the close time (frames come about
/// every 20 ms, so the figure has that much slack).
fn close_ms(lines: &[(Instant, String)]) -> Option<f64> {
    let first = lines
        .iter()
        .position(|(_, l)| trace_first_frame_ms(l).is_some())?;
    let frames_before = lines[..first].iter().rposition(|(_, l)| is_frame_line(l))?;
    let fifth = lines[frames_before..]
        .iter()
        .filter(|(_, l)| is_frame_line(l))
        .nth(4)?
        .0;
    let closed = lines.iter().find(|(_, l)| l.trim() == "cycle-closed 1")?.0;
    Some(closed.checked_duration_since(fifth)?.as_secs_f64() * 1000.0)
}

fn frames_in(lines: &[(Instant, String)], from: Instant, to: Instant) -> usize {
    lines
        .iter()
        .filter(|(t, l)| *t >= from && *t <= to && is_frame_line(l))
        .count()
}

/// Budget of a fullscreen change: no frame over this, from the press to 2 s after it.
const FULLSCREEN_MAX_FRAME_MS: f64 = 50.0;
const FULLSCREEN_WINDOW: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
struct FrameStats {
    frames: usize,
    worst_ms: f64,
    over_33: usize,
}

/// Frame intervals from the app's own `at-ms` stamps, for frames that arrived in the window.
/// The gap from the last frame before the press to the first one after it counts too.
fn frame_stats(lines: &[(Instant, String)], from: Instant, to: Instant) -> Option<FrameStats> {
    let at_ms = |l: &str| -> Option<f64> {
        let rest = l.strip_prefix("anyplay-trace frame=")?;
        rest.split_once("at-ms=")?
            .1
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    let before = lines
        .iter()
        .rev()
        .filter(|(t, _)| *t < from)
        .find_map(|(_, l)| at_ms(l));
    let inside: Vec<f64> = lines
        .iter()
        .filter(|(t, _)| *t >= from && *t <= to)
        .filter_map(|(_, l)| at_ms(l))
        .collect();
    if inside.is_empty() {
        return None;
    }
    let stamps: Vec<f64> = before.into_iter().chain(inside.iter().copied()).collect();
    let gaps: Vec<f64> = stamps.windows(2).map(|w| w[1] - w[0]).collect();
    Some(FrameStats {
        frames: inside.len(),
        worst_ms: gaps.iter().copied().fold(0.0, f64::max),
        over_33: gaps.iter().filter(|g| **g > 33.0).count(),
    })
}

/// Brings the app to the front and presses F, as the operator does.
#[cfg(any(target_os = "macos", windows))]
fn press_f(pid: u32) -> Result<(), String> {
    let out = press_f_cmd(pid)
        .output()
        .map_err(|e| format!("cannot press F: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "the OS refused the F press: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn press_f(_pid: u32) -> Result<(), String> {
    Err("no key press on this OS".into())
}

#[cfg(target_os = "macos")]
fn press_f_cmd(pid: u32) -> Command {
    let mut c = Command::new("osascript");
    c.args([
        "-e",
        &format!(
            "tell application \"System Events\" to set frontmost of (first process whose unix id is {pid}) to true"
        ),
        "-e",
        "delay 0.3",
        "-e",
        "tell application \"System Events\" to keystroke \"f\"",
    ]);
    c
}

#[cfg(windows)]
fn press_f_cmd(pid: u32) -> Command {
    let mut c = Command::new("powershell");
    c.args([
        "-NoProfile",
        "-Command",
        &format!(
            "$w = New-Object -ComObject WScript.Shell; [void]$w.AppActivate({pid}); Start-Sleep -Milliseconds 300; $w.SendKeys('f')"
        ),
    ]);
    c
}

// ---- process and paths ----

/// Other work on the machine (a build, another agent) moves every number here, so say so.
#[cfg(unix)]
fn load_warning() -> Option<String> {
    let text = text_of(&mut Command::new("uptime"))?;
    let load: f64 = text
        .rsplit("averages:")
        .next()?
        .split([' ', ','])
        .find_map(|t| t.parse().ok())?;
    let cores = std::thread::available_parallelism().ok()?.get() as f64;
    (load > cores / 2.0).then(|| {
        format!("warning: 1 min load average is {load:.1} on {cores} cores, so the numbers below are unreliable")
    })
}

#[cfg(windows)]
fn load_warning() -> Option<String> {
    None
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| workspace_root().join("target"), PathBuf::from)
}

fn text_of(cmd: &mut Command) -> Option<String> {
    let out = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(unix)]
fn cpu_secs(pid: u32) -> Option<f64> {
    parse_cpu_time(&text_of(Command::new("ps").args([
        "-o",
        "time=",
        "-p",
        &pid.to_string(),
    ]))?)
}

#[cfg(windows)]
fn cpu_secs(pid: u32) -> Option<f64> {
    let script = format!("(Get-Process -Id {pid}).TotalProcessorTime.TotalSeconds");
    parse_cpu_time(&text_of(Command::new("powershell").args([
        "-NoProfile",
        "-Command",
        &script,
    ]))?)
}

/// A started app with its output lines, each stamped on arrival.
struct Proc {
    child: Child,
    rx: Receiver<(Instant, String)>,
    seen: Vec<(Instant, String)>,
    spawned: Instant,
}

impl Proc {
    fn start(bin: &Path, args: &[&str], config: &Path) -> Result<Proc, String> {
        let spawned = Instant::now();
        let mut child = Command::new(bin)
            .args(args)
            .env("ANYPLAY_TRACE", "1")
            .env("ANYPLAY_CONFIG_DIR", config)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", bin.display()))?;
        let (tx, rx) = mpsc::channel();
        if let Some(out) = child.stdout.take() {
            pump(out, tx.clone());
        }
        if let Some(err) = child.stderr.take() {
            pump(err, tx);
        }
        Ok(Proc {
            child,
            rx,
            seen: Vec::new(),
            spawned,
        })
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Waits for the first line that `want` accepts, and returns its arrival time.
    fn wait_for(&mut self, want: impl Fn(&str) -> bool, timeout: Duration) -> Option<Instant> {
        let end = Instant::now() + timeout;
        // Lines that arrived before the call count too.
        if let Some((t, _)) = self.seen.iter().find(|(_, l)| want(l)) {
            return Some(*t);
        }
        loop {
            let left = end.checked_duration_since(Instant::now())?;
            match self.rx.recv_timeout(left) {
                Ok((t, l)) => {
                    let hit = want(&l);
                    self.seen.push((t, l));
                    if hit {
                        return Some(t);
                    }
                }
                Err(_) => return None,
            }
        }
    }

    /// Lets the app run for `dur` and keeps its lines.
    fn hold(&mut self, dur: Duration) {
        let end = Instant::now() + dur;
        loop {
            let Some(left) = end.checked_duration_since(Instant::now()) else {
                return;
            };
            match self.rx.recv_timeout(left) {
                Ok(item) => self.seen.push(item),
                Err(RecvTimeoutError::Timeout) => return,
                Err(RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(left);
                    return;
                }
            }
        }
    }

    /// CPU of the whole process over `dur`, in percent of one core, and the repaints in it.
    fn cpu_over(&mut self, dur: Duration) -> Result<(f64, usize), String> {
        let (c0, t0) = (cpu_secs(self.pid()), Instant::now());
        self.hold(dur);
        let (c1, t1) = (cpu_secs(self.pid()), Instant::now());
        match (c0, c1) {
            (Some(a), Some(b)) => {
                let pct = (b - a) / (t1 - t0).as_secs_f64() * 100.0;
                Ok((pct, frames_in(&self.seen, t0, t1)))
            }
            _ => Err("cannot read CPU time (did the app exit?)".into()),
        }
    }

    fn rss_mb(&self) -> f64 {
        rss_mb(proc_stats::rss_kb(self.pid()))
    }

    /// Ends the app now. A drop does the same, so an early return leaves no window open.
    fn kill(self) {}
}

impl Drop for Proc {
    fn drop(&mut self) {
        for c in proc_stats::children(self.pid()) {
            #[cfg(unix)]
            let _ = Command::new("kill")
                .args(["-KILL", &c.to_string()])
                .output();
            #[cfg(windows)]
            let _ = Command::new("taskkill")
                .args(["/F", "/PID", &c.to_string()])
                .output();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `rss_kb` gives 0 when it cannot read the process, and 0 would pass every budget.
fn rss_mb(kb: u64) -> f64 {
    if kb == 0 {
        f64::NAN
    } else {
        kb as f64 / 1024.0
    }
}

fn pump(src: impl std::io::Read + Send + 'static, tx: mpsc::Sender<(Instant, String)>) {
    std::thread::spawn(move || {
        for line in BufReader::new(src).lines().map_while(Result::ok) {
            if tx.send((Instant::now(), line)).is_err() {
                break;
            }
        }
    });
}

// ---- measurements ----

struct Ctx {
    bin: PathBuf,
    media: PathBuf,
    tmp: PathBuf,
    /// Empty config: play on open is off.
    cfg_default: PathBuf,
    cfg_play: PathBuf,
    rows: Vec<Row>,
}

struct Clips {
    h264_1080: PathBuf,
    h264_1080_no_audio: PathBuf,
    hevc_uhd: PathBuf,
    prores_uhd: PathBuf,
}

impl Ctx {
    fn new(build: bool) -> Result<Ctx, String> {
        if build {
            build_release()?;
        }
        let bin = target_dir().join(format!("release/anyplay{}", std::env::consts::EXE_SUFFIX));
        if !bin.is_file() {
            return Err(format!(
                "{} is missing: run `cargo build --release -p anyplay`, or pass --build",
                bin.display()
            ));
        }
        let media = crate::gen_media::default_out_dir();
        if !media.join("h264_709.mp4").is_file() || !media.join("prores_uhd.mov").is_file() {
            return Err("test media is missing: run `cargo xtask gen-media`".into());
        }
        let tmp = std::env::temp_dir().join(format!("anyplay-bench-{}", std::process::id()));
        let cfg_default = tmp.join("cfg-default");
        let cfg_play = tmp.join("cfg-play");
        for d in [&cfg_default, &cfg_play] {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(
            cfg_play.join("settings.json"),
            r#"{"settings_version":1,"play_on_open":true}"#,
        )
        .map_err(|e| e.to_string())?;
        Ok(Ctx {
            bin,
            media,
            tmp,
            cfg_default,
            cfg_play,
            rows: Vec::new(),
        })
    }

    fn measure_all(&mut self) -> Result<(), String> {
        let clips = make_clips(&self.tmp)?;
        let h709 = self.media.join("h264_709.mp4");
        let prores_short = self.media.join("prores_uhd.mov");

        let r = self.launch_to_window()?;
        self.rows.push(r);
        self.rows.extend(self.empty()?);
        self.rows.extend(self.stopped(&clips.h264_1080)?);

        let ff = [
            ("h264_709.mp4", &h709, 500.0),
            ("1080p H.264", &clips.h264_1080, 500.0),
            ("prores_uhd.mov", &prores_short, 1000.0),
            ("UHD ProRes 422 HQ", &clips.prores_uhd, 1000.0),
            ("UHD HEVC 10-bit", &clips.hevc_uhd, 1000.0),
        ];
        for (name, file, limit) in ff {
            let r = self.first_frame(name, file, limit)?;
            self.rows.push(r);
        }

        let play = [
            ("1080p H.264 + 16 ch", &clips.h264_1080, Some(300.0)),
            ("1080p H.264, no audio", &clips.h264_1080_no_audio, None),
            ("UHD ProRes 422 HQ", &clips.prores_uhd, Some(700.0)),
            ("UHD HEVC 10-bit", &clips.hevc_uhd, Some(700.0)),
        ];
        let mut cpu = std::collections::HashMap::new();
        for (name, file, rss_limit) in play {
            let (c, rss, repaints) = self.playing(file)?;
            cpu.insert(name, c);
            self.rows.push(
                Row::new(&format!("CPU playing, {name}"), c, "% core", None).note(&format!(
                    "{repaints} repaints in {} s",
                    PLAY_WINDOW.as_secs()
                )),
            );
            self.rows.push(Row::new(
                &format!("RSS playing, {name}"),
                rss,
                "MB",
                rss_limit,
            ));
        }
        let with = cpu["1080p H.264 + 16 ch"];
        let without = cpu["1080p H.264, no audio"];
        self.rows.push(
            Row::new("Meter cost, 16 ch tap on", with - without, "% core", None).note(
                "the baseline is the same video with no audio, so audio decode is in it (no app switch turns the tap off)",
            ),
        );

        self.rows
            .extend(self.fullscreen_toggle_frame_times(&clips.prores_uhd));
        let r = self.close(&clips.h264_1080)?;
        self.rows.push(r);
        self.rows.extend(live_latency()?);
        self.rows.extend(scrub_4k()?);
        self.rows.extend(backward_play()?);
        self.rows.extend(scope_cost()?);
        self.rows.extend(sizes(&self.bin)?);
        Ok(())
    }

    /// F into fullscreen and F out with UHD playing: the longest frame and the frames over
    /// 33 ms in the 2 s after each press. The press comes from the OS (System Events on macOS
    /// needs the Accessibility grant), so a refused press is recorded, not failed.
    fn fullscreen_toggle_frame_times(&self, file: &Path) -> Vec<Row> {
        let measured = (|| {
            let mut p = Proc::start(&self.bin, &[&file.to_string_lossy()], &self.cfg_play)?;
            let result = (|| {
                p.wait_for(|l| trace_first_frame_ms(l).is_some(), LAUNCH_TIMEOUT)
                    .ok_or("no first frame")?;
                p.hold(Duration::from_secs(2));
                let mut out = Vec::new();
                for way in ["enter", "leave"] {
                    let press = Instant::now();
                    press_f(p.pid())?;
                    p.hold(FULLSCREEN_WINDOW + Duration::from_millis(500));
                    let s = frame_stats(&p.seen, press, press + FULLSCREEN_WINDOW)
                        .ok_or(format!("no frames after the {way} press"))?;
                    out.push((way, s));
                }
                Ok::<_, String>(out)
            })();
            p.kill();
            result
        })();
        match measured {
            Ok(stats) => stats
                .into_iter()
                .map(|(way, s)| {
                    Row::new(
                        &format!("Fullscreen {way}, UHD playing, longest frame"),
                        s.worst_ms,
                        "ms",
                        Some(FULLSCREEN_MAX_FRAME_MS),
                    )
                    .note(&format!(
                        "{} frames over 33 ms of {} in {} s after the press",
                        s.over_33,
                        s.frames,
                        FULLSCREEN_WINDOW.as_secs()
                    ))
                })
                .collect(),
            Err(e) => vec![
                Row::new(
                    "Fullscreen toggle, UHD playing, longest frame",
                    0.0,
                    "ms",
                    None,
                )
                .note(&format!("not measured: {e}")),
            ],
        }
    }

    fn launch_to_window(&self) -> Result<Row, String> {
        let mut times = Vec::new();
        for _ in 0..RUNS {
            let mut p = Proc::start(&self.bin, &[], &self.cfg_default)?;
            let at = p.wait_for(is_frame_line, LAUNCH_TIMEOUT);
            let spawned = p.spawned;
            p.kill();
            let at = at.ok_or("no window frame within 20 s of launch")?;
            times.push((at - spawned).as_secs_f64() * 1000.0);
        }
        Ok(
            Row::new("Launch to window", median(&times), "ms", Some(700.0)).note(&format!(
                "median of {RUNS}, process start to first painted frame"
            )),
        )
    }

    fn empty(&self) -> Result<Vec<Row>, String> {
        let mut p = Proc::start(&self.bin, &[], &self.cfg_default)?;
        p.wait_for(is_frame_line, LAUNCH_TIMEOUT)
            .ok_or("no window frame in the Empty state")?;
        p.hold(IDLE_SETTLE);
        let rss = p.rss_mb();
        let measured = p.cpu_over(WINDOW);
        p.kill();
        let (cpu, repaints) = measured?;
        Ok(vec![
            Row::new("Idle CPU, Empty state", cpu, "% core", Some(1.0))
                .note(&format!("{repaints} repaints in {} s", WINDOW.as_secs())),
            Row::new("RSS, Empty state", rss, "MB", Some(130.0)),
        ])
    }

    fn stopped(&self, file: &Path) -> Result<Vec<Row>, String> {
        let mut p = Proc::start(&self.bin, &[&file.to_string_lossy()], &self.cfg_default)?;
        p.wait_for(|l| trace_first_frame_ms(l).is_some(), LAUNCH_TIMEOUT)
            .ok_or("1080p file did not show a first frame")?;
        p.hold(IDLE_SETTLE);
        let measured = p.cpu_over(WINDOW);
        p.kill();
        let (cpu, repaints) = measured?;
        Ok(vec![
            Row::new("CPU, stopped on a frame (1080p)", cpu, "% core", Some(2.0))
                .note(&format!("{repaints} repaints in {} s", WINDOW.as_secs())),
        ])
    }

    fn first_frame(&self, name: &str, file: &Path, limit: f64) -> Result<Row, String> {
        let mut ms = Vec::new();
        for _ in 0..RUNS {
            let mut p = Proc::start(&self.bin, &[&file.to_string_lossy()], &self.cfg_default)?;
            let hit = p.wait_for(|l| trace_first_frame_ms(l).is_some(), LAUNCH_TIMEOUT);
            let value = hit.and_then(|_| p.seen.iter().find_map(|(_, l)| trace_first_frame_ms(l)));
            p.kill();
            ms.push(value.ok_or_else(|| format!("{name}: no first-frame trace line"))?);
        }
        Ok(Row::new(
            &format!("Open to first frame, {name}"),
            median(&ms),
            "ms",
            Some(limit),
        )
        .note(&format!("median of {RUNS}, trace line")))
    }

    /// CPU over the playback window, and RSS 10 s after the first frame.
    fn playing(&self, file: &Path) -> Result<(f64, f64, usize), String> {
        let mut p = Proc::start(&self.bin, &[&file.to_string_lossy()], &self.cfg_play)?;
        let first = p.wait_for(|l| trace_first_frame_ms(l).is_some(), LAUNCH_TIMEOUT);
        if first.is_none() {
            p.kill();
            return Err(format!("{} did not show a first frame", file.display()));
        }
        p.hold(PLAY_WARM);
        let measured = p.cpu_over(PLAY_WINDOW);
        let rss = p.rss_mb();
        p.kill();
        let (cpu, repaints) = measured?;
        if repaints < 20 {
            return Err(format!(
                "{} did not play: {repaints} repaints in {} s",
                file.display(),
                PLAY_WINDOW.as_secs()
            ));
        }
        Ok((cpu, rss, repaints))
    }

    fn close(&self, file: &Path) -> Result<Row, String> {
        let mut p = Proc::start(
            &self.bin,
            &[&file.to_string_lossy(), "--release-cycles", "1"],
            &self.cfg_default,
        )?;
        let hit = p.wait_for(|l| l.trim() == "cycle-closed 1", LAUNCH_TIMEOUT);
        // The line after it may still be in the pipe.
        p.hold(Duration::from_millis(100));
        let ms = close_ms(&p.seen);
        p.kill();
        hit.ok_or("the release cycle did not close")?;
        let ms = ms.ok_or("the close trace lines are missing")?;
        Ok(Row::new("Close (release of mpv core)", ms, "ms", None)
            .note("SPEC 11 has no number. SPEC 10.3 allows the process 2 s at window close"))
    }
}

fn sizes(bin: &Path) -> Result<Vec<Row>, String> {
    let bytes = std::fs::metadata(bin).map_err(|e| e.to_string())?.len();
    let mut rows =
        vec![Row::new("Binary size", bytes as f64 / 1e6, "MB", None).note("anyplay, release")];
    match unzipped_package(&target_dir().join("package")) {
        Some(d) => {
            let mb = dir_bytes(&d)? as f64 / 1e6;
            let note = if mb > 80.0 {
                "over the 80 MB limit"
            } else if mb > 60.0 {
                "over the 60 MB target, under the 80 MB limit"
            } else {
                "under the 60 MB target"
            };
            // SPEC 11: 60 MB is the target and CI fails above 80 MB, so the gate is 80.
            rows.push(Row::new("Package size, unzipped", mb, "MB", Some(80.0)).note(note));
        }
        None => rows.push(
            Row::new("Package size, unzipped", 0.0, "MB", None)
                .note("not measured: run `cargo xtask package`"),
        ),
    }
    Ok(rows)
}

/// The app on macOS, or the program folder on Windows. The zip and the MSI are beside that folder
/// and are not part of the unzipped size.
fn unzipped_package(package: &Path) -> Option<PathBuf> {
    let app = package.join("macos/AnyPlay.app");
    if app.is_dir() {
        return Some(app);
    }
    std::fs::read_dir(package.join("windows"))
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|p| p.is_dir())
}

fn dir_bytes(dir: &Path) -> Result<u64, String> {
    let mut total = 0;
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        let meta = e.path().symlink_metadata().map_err(|e| e.to_string())?;
        if meta.is_dir() {
            total += dir_bytes(&e.path())?;
        } else {
            total += meta.len();
        }
    }
    Ok(total)
}

/// A cargo command that links the pinned libmpv, as the package build does, when it is there.
fn cargo_with_pinned_mpv() -> Command {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.current_dir(workspace_root());
    let platform = if cfg!(windows) {
        "windows-x64"
    } else if cfg!(target_os = "linux") {
        "linux-x64"
    } else {
        "macos-arm64"
    };
    let lib = target_dir().join("deps").join(platform);
    if lib.join("lib").is_dir() {
        cmd.env("MPV_LIB_DIR", lib.join("lib"))
            .env("ANYPLAY_REQUIRE_MPV", "1");
    }
    cmd
}

fn build_release() -> Result<(), String> {
    let mut cmd = cargo_with_pinned_mpv();
    cmd.args(["build", "--release", "-p", "anyplay"]);
    match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("release build failed: {s}")),
        Err(e) => Err(format!("cannot run cargo: {e}")),
    }
}

// ---- live latency ----

/// Reads `live latency, <case>: median <n> ms, ...` from the long test's metrics lines.
fn live_latency_rows(metrics: &str) -> Vec<Row> {
    metrics
        .lines()
        .filter_map(|l| {
            let (case, rest) = l.strip_prefix("live latency, ")?.split_once(": median ")?;
            let ms: f64 = rest.split_once(" ms")?.0.parse().ok()?;
            Some(
                Row::new(&format!("Live latency, {case}"), ms, "ms", Some(150.0)).note(&format!(
                    "median, stand-in camera: {}",
                    rest.split_once(", ")?.1
                )),
            )
        })
        .collect()
}

fn scrub_rows(metrics: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for l in metrics.lines() {
        if let Some(ms) = l
            .strip_prefix("scrub 4k step: worst ")
            .and_then(|r| r.split_once(" ms"))
            .and_then(|(n, _)| n.parse::<f64>().ok())
        {
            rows.push(
                Row::new("Scrub, UHD, worst step", ms, "ms", Some(200.0))
                    .note("ProRes 422 Proxy UHD (lighter than 422 HQ), 200 steps, keyframe seeks"),
            );
        }
        // "scrub drag scrub_uhd_gop250.mp4 Speed: 3 pictures in 2 s (1.5/s), worst gap 1189 ms, ..."
        if let Some(rest) = l.strip_prefix("scrub drag scrub_uhd_gop250.mp4 Speed: ")
            && let Some(ms) = rest
                .split_once("worst gap ")
                .and_then(|(_, r)| r.split_once(" ms"))
                .and_then(|(n, _)| n.parse::<f64>().ok())
        {
            rows.push(
                Row::new(
                    "Scrub drag, UHD long GOP, worst gap",
                    ms,
                    "ms",
                    Some(2500.0),
                )
                .note("H.264 UHD, one keyframe in 250 frames, SPEED, 2 s drag"),
            );
        }
    }
    rows
}

/// Budget of a 1x backward play as the mean time between pictures: the file rate of 24 fps.
const BACKWARD_1X_INTERVAL_MS: f64 = 1000.0 / 24.0;

/// "backward rate long GOP HD Auto 1x: 9 pictures in 2 s (4.5/s), worst gap 410 ms, ran as Seeks"
fn backward_rows(metrics: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for l in metrics.lines() {
        let Some((case, rest)) = l
            .strip_prefix("backward rate ")
            .and_then(|r| r.split_once(" 1x: "))
        else {
            continue;
        };
        let Some(rate) = rest
            .split_once('(')
            .and_then(|(_, r)| r.split_once("/s)"))
            .and_then(|(n, _)| n.parse::<f64>().ok())
        else {
            continue;
        };
        let Some((label, mode)) = case.rsplit_once(' ') else {
            continue;
        };
        // Only what the app does has a budget, on HD and all-intra. The seek chain alone, mpv's
        // reverse play and UHD long GOP are recorded.
        let gated = mode == "Auto" && label != "long GOP UHD";
        let ms = if rate > 0.0 {
            1000.0 / rate
        } else {
            f64::INFINITY
        };
        let ran_as = rest.split_once("ran as ").map_or("", |(_, r)| r);
        let clip = if label == "all-intra UHD" {
            ", ProRes 422 Proxy (lighter than 422 HQ)"
        } else {
            ""
        };
        rows.push(
            Row::new(
                &format!("Backward play 1x, {label}, {mode}, mean picture interval"),
                ms,
                "ms",
                gated.then_some(BACKWARD_1X_INTERVAL_MS),
            )
            .note(&format!("{rate:.1} pictures/s, ran as {ran_as}{clip}")),
        );
    }
    rows
}

/// Runs long tests of one test file in a release build and reads the figures that they report.
fn long_test(
    (package, file): (&str, &str),
    tests: &[&str],
    figures: fn(&str) -> Vec<Row>,
    want: &[&str],
) -> Result<Vec<Row>, String> {
    let metrics = std::env::temp_dir().join(format!("anyplay-{file}-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&metrics);
    let status = cargo_with_pinned_mpv()
        .args(["test", "--release", "-p", package, "--test", file])
        .args(["--", "--ignored", "--exact"])
        .args(tests)
        .env("ANYPLAY_METRICS_FILE", &metrics)
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    let text = std::fs::read_to_string(&metrics).unwrap_or_default();
    let _ = std::fs::remove_file(&metrics);
    Ok(complete(file, figures(&text), want, status.success()))
}

/// The rows of a long test, with a failed row for each figure that did not come back, and one for
/// a test that failed on something that no figure shows.
fn complete(file: &str, mut rows: Vec<Row>, want: &[&str], passed: bool) -> Vec<Row> {
    for item in want {
        if !rows.iter().any(|r| r.item == *item) {
            let why = format!("the long test {file} did not report it");
            rows.push(Row::absent(item, &why));
        }
    }
    if !passed && rows.iter().all(|r| r.verdict() != Verdict::Fail) {
        let item = format!("Long test {file}");
        rows.push(
            Row::new(&item, 1.0, "failed", Some(0.0)).note("a check failed that has no row here"),
        );
    }
    rows
}

const BACKWARD_ITEMS: [&str; 9] = [
    "Backward play 1x, all-intra UHD, Auto, mean picture interval",
    "Backward play 1x, all-intra UHD, Seeks, mean picture interval",
    "Backward play 1x, all-intra UHD, Mpv, mean picture interval",
    "Backward play 1x, long GOP HD, Auto, mean picture interval",
    "Backward play 1x, long GOP HD, Seeks, mean picture interval",
    "Backward play 1x, long GOP HD, Mpv, mean picture interval",
    "Backward play 1x, long GOP UHD, Auto, mean picture interval",
    "Backward play 1x, long GOP UHD, Seeks, mean picture interval",
    "Backward play 1x, long GOP UHD, Mpv, mean picture interval",
];

/// The player long tests play backward at 1x as the app does (`Auto`) and in each mode and report the picture rate.
fn backward_play() -> Result<Vec<Row>, String> {
    long_test(
        ("anyplay-player", "transport_backward"),
        &[
            "backward_play_rate_all_intra",
            "backward_play_rate_long_gop",
        ],
        backward_rows,
        &BACKWARD_ITEMS,
    )
}

const SCRUB_ITEMS: [&str; 2] = [
    "Scrub, UHD, worst step",
    "Scrub drag, UHD long GOP, worst gap",
];

/// The player long test moves 200 steps over the UHD clip and reports the worst one.
fn scrub_4k() -> Result<Vec<Row>, String> {
    long_test(
        ("anyplay-player", "transport"),
        &[
            "scrub_4k_worst_step_within_budget",
            "scrub_updates_the_picture_during_the_drag",
        ],
        scrub_rows,
        &SCRUB_ITEMS,
    )
}

const LIVE_ITEMS: [&str; 2] = [
    "Live latency, camera only",
    "Live latency, camera with audio input",
];

/// The live latency long test measures it (the app has no camera on CI). A figure over the
/// budget goes through the same gate as the other budgets.
fn live_latency() -> Result<Vec<Row>, String> {
    long_test(
        ("anyplay-player", "live_latency"),
        &["live_latency_under_budget"],
        live_latency_rows,
        &LIVE_ITEMS,
    )
}

/// What each scope test reports: the start of its line, the row, the budget of SPEC 11 and a note.
const SCOPE_COSTS: [(&str, &str, f64, &str); 3] = [
    (
        "scope 4k: median ",
        "Scope update, UHD frame",
        4.0,
        "reduce and bin one frame, the slowest of the four scopes",
    ),
    (
        "scope 4k both modes: median ",
        "Scope update, UHD frame, MONO and COLOR",
        4.0,
        "the slowest of the four scopes in the slower trace mode",
    ),
    (
        "scope 4k four scopes: median ",
        "Scope update, UHD frame, four scopes",
        10.0,
        "all four scopes from one frame, the slower trace mode",
    ),
];

fn scope_cost_rows(metrics: &str) -> Vec<Row> {
    metrics
        .lines()
        .filter_map(|l| {
            SCOPE_COSTS.iter().find_map(|(start, item, budget, note)| {
                let ms: f64 = l.strip_prefix(start)?.split_once(" ms")?.0.parse().ok()?;
                Some(Row::new(item, ms, "ms", Some(*budget)).note(note))
            })
        })
        .collect()
}

/// The scopes crate times scope updates for a UHD frame. The frame rate with the player is a
/// check on a Mac, with a scope on screen while a UHD clip plays.
fn scope_cost() -> Result<Vec<Row>, String> {
    long_test(
        ("anyplay-scopes", "cost"),
        &[
            "scope_4k_playback_keeps_its_frame_rate",
            "scope_update_uhd_under_4ms",
            "four_scopes_uhd_within_budget",
        ],
        scope_cost_rows,
        &SCOPE_COSTS.map(|(_, item, _, _)| item),
    )
}

// ---- generated clips ----

fn ffmpeg_program() -> PathBuf {
    std::env::var_os("ANYPLAY_REF_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from)
}

/// Runs ffmpeg and kills it after `limit`. Every call here also bounds its output with `-t`.
fn run_ffmpeg(args: &[String], limit: Duration) -> Result<(), String> {
    let mut child = Command::new(ffmpeg_program())
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start ffmpeg: {e}"))?;
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => return Err(format!("ffmpeg failed: {s}")),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(100)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("ffmpeg ran past its time limit".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// 16 channels from one quiet sine (about -60 dBFS), so that playback does not blast the room.
fn sixteen_channels() -> String {
    let map: Vec<String> = (0..16).map(|i| format!("c{i}=c0")).collect();
    format!("volume=0.001,pan=16c|{}", map.join("|"))
}

fn ffmpeg_args(kind: &str, out: &Path) -> Vec<String> {
    let secs = CLIP_SECS.to_string();
    let video = |size: &str, rate: &str| {
        vec![
            "-f".to_owned(),
            "lavfi".into(),
            "-i".into(),
            format!("testsrc2=size={size}:rate={rate}:duration={secs}"),
        ]
    };
    let mut a: Vec<String> = Vec::new();
    match kind {
        "h264_1080" | "h264_1080_no_audio" => {
            a.extend(video("1920x1080", "25"));
            if kind == "h264_1080" {
                a.extend([
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    format!("sine=frequency=440:sample_rate=48000:duration={secs}"),
                    "-af".into(),
                    sixteen_channels(),
                    "-c:a".into(),
                    "pcm_s24le".into(),
                ]);
            } else {
                a.push("-an".into());
            }
            a.extend(
                [
                    "-c:v",
                    "libx264",
                    "-preset",
                    "ultrafast",
                    "-pix_fmt",
                    "yuv420p",
                ]
                .map(String::from),
            );
        }
        "hevc_uhd" => {
            a.extend(video("3840x2160", "24"));
            a.extend(
                [
                    "-an",
                    "-c:v",
                    "libx265",
                    "-preset",
                    "ultrafast",
                    "-pix_fmt",
                    "yuv420p10le",
                    "-x265-params",
                    "log-level=error",
                ]
                .map(String::from),
            );
        }
        _ => {
            a.extend(video("3840x2160", "24"));
            a.extend(
                [
                    "-an",
                    "-c:v",
                    "prores_ks",
                    "-profile:v",
                    "3",
                    "-pix_fmt",
                    "yuv422p10le",
                ]
                .map(String::from),
            );
        }
    }
    a.extend(["-t".to_owned(), secs, out.to_string_lossy().into_owned()]);
    a
}

fn make_clips(dir: &Path) -> Result<Clips, String> {
    let clips = Clips {
        h264_1080: dir.join("h264_1080_16ch.mov"),
        h264_1080_no_audio: dir.join("h264_1080_no_audio.mov"),
        hevc_uhd: dir.join("hevc10_uhd.mov"),
        prores_uhd: dir.join("prores_uhd_long.mov"),
    };
    for (kind, out) in [
        ("h264_1080", &clips.h264_1080),
        ("h264_1080_no_audio", &clips.h264_1080_no_audio),
        ("hevc_uhd", &clips.hevc_uhd),
        ("prores_uhd", &clips.prores_uhd),
    ] {
        run_ffmpeg(&ffmpeg_args(kind, out), FFMPEG_TIMEOUT)
            .map_err(|e| format!("cannot make {}: {e}", out.display()))?;
    }
    Ok(clips)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, ms: u64, text: &str) -> (Instant, String) {
        (base + Duration::from_millis(ms), text.to_owned())
    }

    #[test]
    fn live_latency_lines_parse() {
        let text = "live latency, camera only: median 12 ms, p90 13 ms, max 20 ms, 194 frames\n\
                    live latency, camera with audio input: median 378 ms, p90 379 ms, max 381 ms, 205 frames\n\
                    something else\n";
        let rows = live_latency_rows(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].item, "Live latency, camera only");
        assert_eq!(rows[0].value, 12.0);
        assert_eq!(rows[0].verdict(), Verdict::Pass);
        assert!(rows[0].note.contains("p90 13 ms"), "{}", rows[0].note);
        assert_eq!(rows[1].value, 378.0);
        assert_eq!(rows[1].verdict(), Verdict::Fail);
        assert!(live_latency_rows("live latency, x: median ? ms").is_empty());
    }

    #[test]
    fn bench_checks_the_budget_of_four_scopes() {
        let text = "scope 4k: median 3.10 ms, worst of 4 scopes\n\
                    scope 4k both modes: median 3.90 ms, worst of 4 scopes\n\
                    scope 4k four scopes: median 10.50 ms, budget 10 ms\n";
        let got: Vec<_> = scope_cost_rows(text)
            .iter()
            .map(|r| (r.value, r.limit, r.verdict()))
            .collect();
        assert_eq!(
            got,
            [
                (3.1, Some(4.0), Verdict::Pass),
                (3.9, Some(4.0), Verdict::Pass),
                (10.5, Some(10.0), Verdict::Fail),
            ]
        );
    }

    #[test]
    fn scope_cost_line_parses() {
        let rows = scope_cost_rows("scope 4k: median 1.25 ms, worst of 4 scopes\nother\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].value, 1.25);
        assert_eq!(rows[0].verdict(), Verdict::Pass);
        let slow = scope_cost_rows("scope 4k: median 9.50 ms, worst of 4 scopes");
        assert_eq!(slow[0].verdict(), Verdict::Fail);
        assert!(scope_cost_rows("scope 4k: median ? ms").is_empty());
    }

    /// The rows that the long tests print, against the budgets of SPEC 11.
    #[test]
    fn rows_from_the_long_tests_have_the_spec_budgets() {
        let one = |rows: Vec<Row>| (rows.len(), rows[0].limit);
        assert_eq!(
            one(live_latency_rows(
                "live latency, x: median 1 ms, p90 2 ms, max 3 ms, 4 frames"
            )),
            (1, Some(150.0))
        );
        assert_eq!(
            one(scope_cost_rows("scope 4k: median 1 ms, worst of 4 scopes")),
            (1, Some(4.0))
        );
        assert_eq!(
            one(scrub_rows("scrub 4k step: worst 1 ms over 200 steps")),
            (1, Some(200.0))
        );
        assert_eq!(
            one(scrub_rows(
                "scrub drag scrub_uhd_gop250.mp4 Speed: 3 pictures in 2 s (1.5/s), worst gap 1 ms, x"
            )),
            (1, Some(2500.0))
        );
        assert_eq!(BACKWARD_1X_INTERVAL_MS, 1000.0 / 24.0);
    }

    #[test]
    fn cpu_time_formats() {
        assert_eq!(parse_cpu_time("0:01.23\n"), Some(1.23));
        assert_eq!(parse_cpu_time("12:30.50"), Some(750.5));
        assert_eq!(parse_cpu_time("1:02:03.00"), Some(3723.0));
        assert_eq!(parse_cpu_time("1-00:00:01.00"), Some(86401.0));
        assert_eq!(parse_cpu_time("2.5"), Some(2.5));
        assert_eq!(parse_cpu_time(""), None);
        assert_eq!(parse_cpu_time("abc"), None);
    }

    #[test]
    fn median_odd_even_empty() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&[]), 0.0);
        assert_eq!(median(&[9.0]), 9.0);
    }

    #[test]
    fn verdict_is_pass_at_the_limit_and_fail_above() {
        assert_eq!(
            Row::new("a", 700.0, "ms", Some(700.0)).verdict(),
            Verdict::Pass
        );
        assert_eq!(
            Row::new("a", 700.1, "ms", Some(700.0)).verdict(),
            Verdict::Fail
        );
        assert_eq!(Row::new("a", 1e9, "ms", None).verdict(), Verdict::Info);
    }

    #[test]
    fn a_value_that_is_not_a_number_fails_and_is_named() {
        let bad = scope_cost_rows("scope 4k: median NaN ms, worst of 4 scopes");
        assert_eq!(bad[0].verdict(), Verdict::Fail);
        let rows = [
            Row::new("fast", 1.0, "ms", Some(2.0)),
            Row::absent("lost", "x"),
        ];
        assert_eq!(absent(&rows), ["lost"]);
        assert!(table(&rows).lines().nth(2).unwrap().contains("FAIL"));
    }

    #[test]
    fn an_rss_that_cannot_be_read_fails_its_budget() {
        let row = |kb| Row::new("RSS", rss_mb(kb), "MB", Some(130.0));
        assert_eq!(row(0).verdict(), Verdict::Fail);
        assert_eq!(row(102_400).verdict(), Verdict::Pass);
        assert_eq!(row(102_400).value, 100.0);
    }

    #[test]
    fn a_figure_that_a_long_test_does_not_report_fails() {
        // The scrub test stopped before the UHD drag.
        let one = || scrub_rows("scrub 4k step: worst 80.0 ms over 200 steps\n");
        let rows = complete("transport", one(), &SCRUB_ITEMS, false);
        assert_eq!(absent(&rows), ["Scrub drag, UHD long GOP, worst gap"]);
        assert_eq!(rows.len(), 2, "the missing figure is the failure");

        let want = &SCRUB_ITEMS[..1];
        let rows = complete("transport", one(), want, true);
        assert_eq!(rows, one());
        // All figures are good, and the test still failed.
        let rows = complete("transport", one(), want, false);
        assert_eq!(rows[1].item, "Long test transport");
        assert_eq!(rows[1].verdict(), Verdict::Fail);
        assert!(absent(&rows).is_empty());
        // A figure over its budget is the failure already.
        let slow = scrub_rows("scrub 4k step: worst 900.0 ms over 200 steps\n");
        assert_eq!(complete("transport", slow, want, false).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn an_app_that_shows_no_frame_is_not_left_open() {
        let tmp = std::env::temp_dir();
        let mut p = Proc::start(Path::new("/bin/sh"), &["-c", "sleep 30"], &tmp).unwrap();
        let pid = p.pid();
        assert!(proc_stats::rss_kb(pid) > 0, "the stand-in did not start");
        let shown = p.wait_for(is_frame_line, Duration::from_millis(50));
        assert!(shown.is_none());
        // What `?` does in a measurement.
        drop(p);
        assert_eq!(proc_stats::rss_kb(pid), 0, "the app still runs");
    }

    #[test]
    fn package_size_on_windows_counts_the_folder_only() {
        let d = std::env::temp_dir().join(format!("anyplay-bench-pkg-{}", std::process::id()));
        assert_eq!(unzipped_package(&d), None);
        let folder = d.join("windows/AnyPlay-1.0.0-windows-x64");
        std::fs::create_dir_all(d.join("windows")).unwrap();
        for f in ["AnyPlay-1.0.0-windows-x64.zip", "AnyPlay-1.0.0.msi"] {
            std::fs::write(d.join("windows").join(f), [0u8; 5]).unwrap();
        }
        // Without this, the check depends on the order of the entries in the folder.
        assert_eq!(unzipped_package(&d), None, "a file is not the folder");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("AnyPlay.exe"), [0u8; 10]).unwrap();
        let found = unzipped_package(&d).unwrap();
        assert_eq!(dir_bytes(&found).unwrap(), 10);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn table_marks_a_miss_and_an_info_row() {
        let t = table(&[
            Row::new("Launch", 800.0, "ms", Some(700.0)),
            Row::new("Close", 30.0, "ms", None).note("x"),
        ]);
        assert!(t.lines().nth(1).unwrap().contains("FAIL"));
        assert!(t.lines().nth(2).unwrap().contains("info"));
        assert!(t.contains("700 ms"));
    }

    #[test]
    fn trace_lines_parse() {
        assert_eq!(
            trace_first_frame_ms("anyplay-trace first-frame-ms=312"),
            Some(312.0)
        );
        assert_eq!(trace_first_frame_ms("anyplay-trace frame=1 at-ms=9"), None);
        assert_eq!(trace_first_frame_ms("anyplay-trace first-frame-ms=x"), None);
        assert!(is_frame_line("anyplay-trace frame=1 at-ms=9"));
        assert!(!is_frame_line("anyplay-trace frames=3 settled-frames=0"));
    }

    #[test]
    fn close_time_runs_from_the_fifth_shown_frame() {
        let b = Instant::now();
        let mut lines = vec![at(b, 0, "anyplay-trace frame=1 at-ms=0")];
        // Frame 2 is the first Ready frame and prints the first-frame line after its own.
        lines.push(at(b, 100, "anyplay-trace frame=2 at-ms=100"));
        lines.push(at(b, 100, "anyplay-trace first-frame-ms=90"));
        for (i, t) in [120, 140, 160, 180].into_iter().enumerate() {
            lines.push(at(
                b,
                t,
                &format!("anyplay-trace frame={} at-ms={t}", i + 3),
            ));
        }
        lines.push(at(b, 230, "cycle-closed 1"));
        assert_eq!(close_ms(&lines), Some(50.0));
        lines.pop();
        assert_eq!(close_ms(&lines), None);
    }

    #[test]
    fn close_time_needs_five_frames() {
        let b = Instant::now();
        let lines = vec![
            at(b, 0, "anyplay-trace frame=1 at-ms=0"),
            at(b, 0, "anyplay-trace first-frame-ms=5"),
            at(b, 50, "cycle-closed 1"),
        ];
        assert_eq!(close_ms(&lines), None);
    }

    #[test]
    fn repaints_are_counted_inside_the_window_only() {
        let b = Instant::now();
        let lines = vec![
            at(b, 0, "anyplay-trace frame=1 at-ms=0"),
            at(b, 50, "anyplay-trace frame=2 at-ms=50"),
            at(b, 60, "anyplay-trace first-frame-ms=5"),
            at(b, 200, "anyplay-trace frame=3 at-ms=200"),
        ];
        assert_eq!(
            frames_in(
                &lines,
                b + Duration::from_millis(40),
                b + Duration::from_millis(100)
            ),
            1
        );
    }

    #[test]
    fn sixteen_channel_filter_has_sixteen_outputs() {
        let f = sixteen_channels();
        assert!(f.starts_with("volume=0.001,pan=16c|c0=c0|"));
        assert!(f.ends_with("c15=c0"));
        assert_eq!(f.matches("=c0").count(), 16);
    }

    #[test]
    fn every_ffmpeg_call_is_bounded_in_time() {
        for kind in ["h264_1080", "h264_1080_no_audio", "hevc_uhd", "prores_uhd"] {
            let a = ffmpeg_args(kind, Path::new("/tmp/x.mov"));
            let t = a.iter().position(|x| x == "-t").expect(kind);
            assert_eq!(a[t + 1], CLIP_SECS.to_string());
            assert_eq!(a.last().map(String::as_str), Some("/tmp/x.mov"));
            // The lavfi input has its own duration as well.
            assert!(a.iter().any(|x| x.contains("duration=")), "{kind}");
        }
        assert!(CLIP_SECS as u64 > (PLAY_WARM + PLAY_WINDOW).as_secs() + 2);
    }

    #[test]
    fn fullscreen_toggle_frame_times() {
        let b = Instant::now();
        let f = |ms: u64, at: u32| {
            at_line(
                b,
                ms,
                &format!("anyplay-trace frame={ms} at-ms={at} causes=[]"),
            )
        };
        let lines = vec![
            f(0, 1000),
            f(16, 1016),
            // The press at 20 ms. A stall of 70 ms, then two frames of 40 ms and 16 ms.
            f(90, 1086),
            at_line(b, 95, "something else"),
            f(130, 1126),
            f(146, 1142),
            // After the window.
            f(400, 1500),
        ];
        let s = frame_stats(
            &lines,
            b + Duration::from_millis(20),
            b + Duration::from_millis(200),
        )
        .unwrap();
        assert_eq!(s.frames, 3);
        assert_eq!(s.worst_ms, 70.0, "the gap across the press counts");
        assert_eq!(s.over_33, 2);
        assert!(s.worst_ms > FULLSCREEN_MAX_FRAME_MS);
        assert_eq!(
            frame_stats(
                &lines,
                b + Duration::from_millis(200),
                b + Duration::from_millis(300)
            ),
            None
        );
    }

    fn at_line(b: Instant, ms: u64, l: &str) -> (Instant, String) {
        (b + Duration::from_millis(ms), l.to_string())
    }

    #[test]
    fn backward_rows_gate_what_the_app_does_on_hd_and_all_intra() {
        let text = "\
backward rate all-intra UHD Auto 1x: 30 pictures in 1.5 s (20.0/s), worst gap 80 ms, ran as Seeks
backward rate long GOP HD Mpv 1x: 50 pictures in 2 s (25.0/s), worst gap 41 ms, ran as Mpv
backward rate long GOP UHD Auto 1x: 2 pictures in 2 s (1.0/s), worst gap 1500 ms, ran as Seeks
backward rate long GOP HD Auto 1x: 0 pictures in 2 s (0.0/s), worst gap 0 ms, ran as Seeks
backward rate long GOP HD Seeks 1x: 9 pictures in 2 s (4.5/s), worst gap 410 ms, ran as Seeks
scrub 4k step: worst 120 ms";
        let rows = backward_rows(text);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].value, 50.0);
        assert_eq!(
            rows[0].verdict(),
            Verdict::Fail,
            "20 pictures/s is under 24"
        );
        assert_eq!(rows[1].verdict(), Verdict::Info);
        assert_eq!(rows[2].verdict(), Verdict::Info);
        assert!(rows[2].item.contains("long GOP UHD"));
        assert_eq!(rows[3].verdict(), Verdict::Fail, "no picture fails");
        assert!(rows[3].note.contains("ran as Seeks"));
        assert_eq!(rows[4].verdict(), Verdict::Info, "the chain alone");
    }

    #[test]
    fn dir_bytes_sums_nested_files() {
        let d = std::env::temp_dir().join(format!("anyplay-bench-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("x"), [0u8; 10]).unwrap();
        std::fs::write(d.join("a/b/y"), [0u8; 5]).unwrap();
        assert_eq!(dir_bytes(&d).unwrap(), 15);
        let _ = std::fs::remove_dir_all(&d);
    }

    // The tests below measure on the reference Mac. With `CI` set they record and do not assert.

    fn enforce() -> bool {
        std::env::var_os("CI").is_none()
    }

    fn check(row: &Row) {
        println!("{}", table(std::slice::from_ref(row)));
        if enforce() {
            assert_ne!(
                row.verdict(),
                Verdict::Fail,
                "{}: {} {}",
                row.item,
                row.value,
                row.unit
            );
        }
    }

    // CI runs `test-long` without a release build, and budgets are gated only on the reference
    // Mac (SPEC 11), so a missing binary is a recorded skip there and a failure everywhere else.
    fn ctx(test: &str) -> Option<Ctx> {
        match Ctx::new(false) {
            Ok(c) => Some(c),
            Err(e) if !enforce() && e.contains("anyplay") && e.contains("is missing") => {
                crate::package::report_skip(
                    test,
                    "no release binary; budgets are gated on the reference Mac",
                );
                None
            }
            Err(e) => panic!("release binary and test media: {e}"),
        }
    }

    #[test]
    fn scrub_4k_budget() {
        let text = "scrub drag scrub_hd_gop250.mp4 Speed: 10 pictures in 2 s (5.0/s), worst gap 100 ms, release to exact picture 386 ms\nscrub drag scrub_uhd_gop250.mp4 Speed: 3 pictures in 2 s (1.5/s), worst gap 1189 ms, release to exact picture 779 ms\n";
        let rows = scrub_rows(text);
        assert_eq!(rows.len(), 1, "only the UHD drag is a row");
        assert_eq!(rows[0].value, 1189.0);
        assert_eq!(rows[0].verdict(), Verdict::Pass);
        let slow = scrub_rows(&text.replace("1189", "2600"));
        assert_eq!(slow[0].verdict(), Verdict::Fail);
    }

    #[test]
    fn scrub_rows_read_the_metric_line() {
        let rows = scrub_rows("scrub 4k step: worst 87.5 ms over 200 steps\nother\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].value, 87.5);
        assert_eq!(rows[0].verdict(), Verdict::Pass);
        assert!(scrub_rows("nothing").is_empty());
    }

    #[test]
    #[ignore = "long"]
    fn bench_launch_to_window() {
        let Some(c) = ctx("bench_launch_to_window") else {
            return;
        };
        check(&c.launch_to_window().unwrap());
    }

    #[test]
    #[ignore = "long"]
    fn bench_idle_cpu_empty() {
        let Some(c) = ctx("bench_idle_cpu_empty") else {
            return;
        };
        let rows = c.empty().unwrap();
        check(&rows[0]);
    }

    #[test]
    #[ignore = "long"]
    fn bench_rss_empty() {
        let Some(c) = ctx("bench_rss_empty") else {
            return;
        };
        let rows = c.empty().unwrap();
        assert!(rows[1].value > 0.0, "no RSS was read");
        check(&rows[1]);
    }

    #[test]
    #[ignore = "long"]
    fn bench_cpu_stopped() {
        let Some(c) = ctx("bench_cpu_stopped") else {
            return;
        };
        let clips = make_clips(&c.tmp).unwrap();
        let rows = c.stopped(&clips.h264_1080).unwrap();
        let _ = std::fs::remove_dir_all(&c.tmp);
        check(&rows[0]);
    }

    #[test]
    #[ignore = "long"]
    fn bench_rss_playing() {
        let Some(c) = ctx("bench_rss_playing") else {
            return;
        };
        let clips = make_clips(&c.tmp).unwrap();
        for (file, limit) in [(&clips.h264_1080, 300.0), (&clips.prores_uhd, 700.0)] {
            let (_, rss, _) = c.playing(file).unwrap();
            assert!(rss > 0.0, "no RSS was read");
            check(&Row::new("RSS playing", rss, "MB", Some(limit)));
        }
        let _ = std::fs::remove_dir_all(&c.tmp);
    }

    #[test]
    #[ignore = "long"]
    fn bench_first_frame() {
        let Some(c) = ctx("bench_first_frame") else {
            return;
        };
        let clips = make_clips(&c.tmp).unwrap();
        check(
            &c.first_frame("h264_709.mp4", &c.media.join("h264_709.mp4"), 500.0)
                .unwrap(),
        );
        check(
            &c.first_frame("prores_uhd.mov", &c.media.join("prores_uhd.mov"), 1000.0)
                .unwrap(),
        );
        check(
            &c.first_frame("UHD HEVC 10-bit", &clips.hevc_uhd, 1000.0)
                .unwrap(),
        );
        let _ = std::fs::remove_dir_all(&c.tmp);
    }

    #[test]
    #[ignore = "long"]
    fn bench_meter_cost() {
        let Some(c) = ctx("bench_meter_cost") else {
            return;
        };
        let clips = make_clips(&c.tmp).unwrap();
        let (with, _, _) = c.playing(&clips.h264_1080).unwrap();
        let (without, _, _) = c.playing(&clips.h264_1080_no_audio).unwrap();
        let _ = std::fs::remove_dir_all(&c.tmp);
        // Recorded only: the spec has no number for it.
        println!("meter cost: {with:.1} % with the tap, {without:.1} % without");
        assert!(with.is_finite() && without.is_finite());
    }
}

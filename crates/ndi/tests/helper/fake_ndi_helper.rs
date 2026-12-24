//! A stand-in for `anyplay-ndi` that speaks the NDI messages without a network.
//! Flags: `--major N`, `--no-runtime`, `--no-hello`, `--no-sources`, `--timecode`, `--hx`,
//! `--noise`, `--error`, `--format-change`, `--sources-on-open`,
//! `--change-before-sources`. It answers nothing until AnyPlay says hello.
//!
//! A source on the computer `LIVE-PC` sends pictures and audio into shared memory, so that the
//! app needs no flags: `(Bars)` runs, `(Offline)` is never there, `(Silent)` has no audio,
//! `(Resize)` changes its size, `(Loss)` goes away and comes back and `(Alpha)` has an alpha plane.

use anyplay_ndi_client::protocol::*;
use anyplay_ndi_client::shm::{FLAG_ALPHA, FLAG_GAP, Writer};
use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const SAMPLE_RATE: u32 = 48_000;

fn memory(width: u32, height: u32, fps: u32, channels: u32) -> (Writer, Shm) {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let k = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("/apnf-{:x}-{k:x}", std::process::id());
    let audio = SAMPLE_RATE / fps * channels * 4;
    Writer::create(&name, 4, width * height * 4, audio, channels).expect("shared memory")
}

/// Sends pictures until `stop`: B is 10, G counts the pictures, R is 200. The audio is a square
/// wave of 1 kHz at -20 dBFS. The timecode starts at 10:00:00:00.
fn send_pictures(source: &str, bandwidth: Bandwidth, stop: &AtomicBool) {
    let mut out = std::io::stdout();
    let (mut width, mut height, fps) = (64u32, 36u32, 25u32);
    let channels = if source == "(Silent)" { 0 } else { 2 };
    let format = |width, height| Format {
        codec: Codec::Full,
        width,
        height,
        fps_num: fps,
        fps_den: 1,
        progressive: true,
        audio_channels: channels,
        sample_rate: if channels == 0 { 0 } else { SAMPLE_RATE },
        bandwidth,
    };
    if source == "(Offline)" {
        std::thread::sleep(Duration::from_millis(200));
        let state = State::NoSignal;
        return send(&mut out, &Message::Status { state, dropped: 0 });
    }
    let (mut writer, shm) = memory(width, height, fps, channels);
    send(
        &mut out,
        &Message::Opened {
            shm,
            format: format(width, height),
        },
    );
    let start = Instant::now();
    let mut n = 0u32;
    let mut gap = 0;
    while !stop.load(Ordering::Relaxed) {
        if n == 25 && source == "(Resize)" {
            (width, height) = (96, 54);
            let (next, shm) = memory(width, height, fps, channels);
            writer = next;
            let format = format(width, height);
            send(
                &mut out,
                &Message::Format {
                    format,
                    shm: Some(shm),
                },
            );
        }
        if n == 25 && source == "(Loss)" {
            let state = State::NoSignal;
            send(&mut out, &Message::Status { state, dropped: 0 });
            std::thread::sleep(Duration::from_millis(1000));
            let state = State::Running;
            send(&mut out, &Message::Status { state, dropped: 0 });
            gap = FLAG_GAP;
        }
        let picture: Vec<u8> = [10, n as u8, 200, 255].repeat((width * height) as usize);
        let samples = if channels == 0 { 0 } else { SAMPLE_RATE / fps };
        let audio: Vec<u8> = (0..samples)
            .flat_map(|i| {
                let v: i32 = if i % 48 < 24 { 1 } else { -1 } * (i32::MAX / 10);
                v.to_le_bytes().repeat(channels as usize)
            })
            .collect();
        let ticks = 360_000_000_000 + i64::from(n) * 10_000_000 / i64::from(fps);
        let alpha = if source == "(Alpha)" { FLAG_ALPHA } else { 0 };
        writer.write(&picture, &audio, ticks, alpha | gap);
        gap = 0;
        send(&mut out, &Message::Timecode { ticks });
        n += 1;
        let due = start + Duration::from_secs(1) * n / fps;
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

fn send(out: &mut impl Write, m: &Message) {
    // A closed pipe ends the process, as the real helper does after a crash of AnyPlay.
    if out
        .write_all(encode(m).as_bytes())
        .and_then(|_| out.flush())
        .is_err()
    {
        std::process::exit(1);
    }
}

/// Deliberately unsorted, two computers, as discovery may report them.
fn sources() -> Vec<SourceInfo> {
    let s = |name: &str| SourceInfo {
        name: name.into(),
        url: None,
    };
    vec![
        s("STUDIO-PC (Camera 2)"),
        s("EDIT-MAC (Program)"),
        s("STUDIO-PC (Camera 1)"),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let major = args
        .iter()
        .position(|a| a == "--major")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(PROTOCOL_VERSION.major);
    let mut out = std::io::stdout();
    let mut live: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)> = None;
    let stop = |live: &mut Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>| {
        if let Some((flag, thread)) = live.take() {
            flag.store(true, Ordering::Relaxed);
            let _ = thread.join();
        }
    };
    if !has("--no-hello") {
        send(
            &mut out,
            &Message::Hello {
                version: Version { major, minor: 0 },
                helper: Some("fake ndi 1.0".into()),
                app: None,
                runtime: Some(!has("--no-runtime")),
            },
        );
    }
    let format = Format {
        codec: if has("--hx") { Codec::Hx } else { Codec::Full },
        width: 1920,
        height: 1080,
        fps_num: 25,
        fps_den: 1,
        progressive: true,
        audio_channels: 2,
        sample_rate: 48000,
        bandwidth: Bandwidth::Highest,
    };
    let mut greeted = false;
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(message) = decode(&line) else { continue };
        match message {
            Message::Hello { app, .. } => greeted = app.is_some(),
            _ if !greeted => {}
            Message::ListSources if has("--sources-on-open") => {}
            Message::ListSources if has("--change-before-sources") => {
                // 10:00:00 and a half second, at the new rate of 50 fps.
                let format = Format {
                    fps_num: 50,
                    ..format
                };
                send(&mut out, &Message::Format { format, shm: None });
                let ticks = 360_005_000_000;
                send(&mut out, &Message::Timecode { ticks });
                send(&mut out, &Message::Sources { sources: sources() });
            }
            Message::OpenSource { .. } if has("--error") => send(
                &mut out,
                &Message::Error {
                    code: ErrorCode::NoDevice,
                    reason: "The NDI source did not open.".into(),
                },
            ),
            Message::ListSources => {
                if has("--noise") {
                    // A damaged line, a type of a newer minor version, and a message that no
                    // call waits for.
                    let _ = out.write_all(b"{damaged\n{\"type\":\"from_the_future\"}\n");
                    send(
                        &mut out,
                        &Message::Status {
                            state: State::NoSignal,
                            dropped: 1,
                        },
                    );
                }
                let sources = if has("--no-sources") {
                    vec![]
                } else {
                    sources()
                };
                send(&mut out, &Message::Sources { sources });
            }
            Message::OpenSource { name, bandwidth } if name.starts_with("LIVE-PC ") => {
                stop(&mut live);
                let flag = Arc::new(AtomicBool::new(false));
                let source = name.trim_start_matches("LIVE-PC ").to_owned();
                let thread = std::thread::spawn({
                    let flag = flag.clone();
                    move || send_pictures(&source, bandwidth, &flag)
                });
                live = Some((flag, thread));
            }
            Message::OpenSource { bandwidth, .. } => {
                send(
                    &mut out,
                    &Message::Opened {
                        shm: Shm {
                            name: "/fake-ndi".into(),
                            size: 4096,
                        },
                        format: Format {
                            bandwidth,
                            ..format
                        },
                    },
                );
                if has("--sources-on-open") {
                    send(&mut out, &Message::Sources { sources: sources() });
                }
                if has("--format-change") {
                    // 10:00:00 and a half second, before and after the source goes to 50 fps.
                    let ticks = 360_005_000_000;
                    send(&mut out, &Message::Timecode { ticks });
                    let format = Format {
                        fps_num: 50,
                        ..format
                    };
                    send(&mut out, &Message::Format { format, shm: None });
                    send(&mut out, &Message::Timecode { ticks });
                }
                if has("--timecode") {
                    // 10:00:00:00, 10:00:00:01, then the "no timecode" value.
                    for ticks in [360_000_000_000, 360_000_400_000, i64::MAX] {
                        send(&mut out, &Message::Timecode { ticks });
                    }
                }
            }
            Message::Close => {
                stop(&mut live);
                send(
                    &mut out,
                    &Message::Status {
                        state: State::Idle,
                        dropped: 0,
                    },
                );
            }
            Message::Bye => break,
            _ => {}
        }
    }
    // The writer drops here, and its name goes with it.
    stop(&mut live);
}

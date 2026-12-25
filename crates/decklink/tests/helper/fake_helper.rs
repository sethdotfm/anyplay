//! A stand-in for `anyplay-decklink` that speaks the protocol without a card.
//! Flags: `--major N`, `--no-driver`, `--no-hello`, `--no-devices`, `--timecode`, `--noise`,
//! `--error`, `--devices-on-start`, `--ansi-log`,
//! `--timecode-before-devices`. It logs AnyPlay's hello to stderr.

use anyplay_decklink_client::protocol::*;
use std::io::{BufRead, Write};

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

fn card() -> DeviceInfo {
    let mode = |id: &str, w, h, num, den| ModeInfo {
        id: id.into(),
        width: w,
        height: h,
        fps_num: num,
        fps_den: den,
        interlaced: false,
    };
    DeviceInfo {
        id: "fake0".into(),
        name: "Fake DeckLink".into(),
        input: true,
        output: true,
        key_fill: true,
        // Deliberately unsorted, as a card may report them.
        modes: vec![
            mode("HD720p50", 1280, 720, 50, 1),
            mode("HD1080p2997", 1920, 1080, 30000, 1001),
            mode("HD1080p25", 1920, 1080, 25, 1),
            mode("HD1080p2997", 1920, 1080, 30000, 1001),
        ],
        audio_channels: 16,
    }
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
    if has("--ansi-log") {
        // Windows gives a system message in the ANSI code page.
        let _ = std::io::stderr().write_all(b"Ger\xe4t\nlast\n");
    }
    let mut out = std::io::stdout().lock();
    if !has("--no-hello") {
        send(
            &mut out,
            &Message::Hello {
                version: Version { major, minor: 0 },
                helper: Some("fake 1.0".into()),
                app: None,
                driver: Some(!has("--no-driver")),
            },
        );
    }
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { return };
        let Ok(message) = decode(&line) else { continue };
        match message {
            // It would replace the line that the test waits for.
            Message::Hello { .. } if has("--ansi-log") => {}
            Message::Hello { app, .. } => eprintln!("first line\nhello from {app:?}\n"),
            Message::ListDevices if has("--devices-on-start") => {}
            Message::ListDevices if has("--timecode-before-devices") => {
                send(
                    &mut out,
                    &Message::Timecode {
                        hours: 1,
                        minutes: 2,
                        seconds: 3,
                        frames: 4,
                        drop_frame: false,
                    },
                );
                send(
                    &mut out,
                    &Message::Devices {
                        devices: vec![card()],
                    },
                );
            }
            Message::ListDevices if has("--error") => send(
                &mut out,
                &Message::Error {
                    code: ErrorCode::NoDriver,
                    reason: "Desktop Video is not installed.".into(),
                },
            ),
            Message::ListDevices => {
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
                let devices = if has("--no-devices") {
                    vec![]
                } else {
                    vec![card()]
                };
                send(&mut out, &Message::Devices { devices });
            }
            Message::OpenInput { .. } | Message::OpenOutput { .. } => send(
                &mut out,
                &Message::Opened {
                    role: Role::Input,
                    shm: Shm {
                        name: "/fake".into(),
                        size: 4096,
                    },
                    width: 1920,
                    height: 1080,
                    fps_num: 30000,
                    fps_den: 1001,
                    audio_channels: 8,
                    sample_rate: 48000,
                },
            ),
            Message::Start => {
                send(
                    &mut out,
                    &Message::Status {
                        state: State::Running,
                        dropped: 0,
                    },
                );
                if has("--devices-on-start") {
                    send(
                        &mut out,
                        &Message::Devices {
                            devices: vec![card()],
                        },
                    );
                }
                if has("--timecode") {
                    for frames in 0..3 {
                        send(
                            &mut out,
                            &Message::Timecode {
                                hours: 1,
                                minutes: 2,
                                seconds: 3,
                                frames,
                                drop_frame: true,
                            },
                        );
                    }
                }
            }
            Message::Stop => send(
                &mut out,
                &Message::Status {
                    state: State::Idle,
                    dropped: 0,
                },
            ),
            Message::Bye => return,
            _ => {}
        }
    }
}

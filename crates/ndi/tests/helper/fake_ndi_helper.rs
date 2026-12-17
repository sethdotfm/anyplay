//! A stand-in for `anyplay-ndi` that speaks the NDI messages without a network.
//! Flags: `--major N`, `--no-runtime`, `--no-hello`, `--no-sources`, `--timecode`, `--hx`.

use anyplay_ndi_client::protocol::*;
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
    let mut out = std::io::stdout().lock();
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
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { return };
        let Ok(message) = decode(&line) else { continue };
        match message {
            Message::ListSources => {
                let sources = if has("--no-sources") {
                    vec![]
                } else {
                    sources()
                };
                send(&mut out, &Message::Sources { sources });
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
                if has("--timecode") {
                    // 10:00:00:00, 10:00:00:01, then the "no timecode" value.
                    for ticks in [360_000_000_000, 360_000_400_000, i64::MAX] {
                        send(&mut out, &Message::Timecode { ticks });
                    }
                }
            }
            Message::Close => send(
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

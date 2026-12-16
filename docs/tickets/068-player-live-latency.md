# 068 Cut live input latency

## Goal

A camera picture reaches the screen in under 150 ms on macOS and Windows (target 100 ms), down from more than 1 s today.

## Problem

Operators see a delay of 1 s or more between the camera and the picture on both platforms. The live core already sets `profile=low-latency` and `cache=no` (`crates/player/src/live.rs`). Leads:

1. Audio sync: with an audio device paired (SPEC 5.2), mpv's default `video-sync=audio` holds video to the audio clock, and the audio output buffer and the device's own buffer add to it. Try `audio-buffer` small, and a video-only clock when audio is a separate device.
2. Demuxer buffering and probing: `demuxer-lavf-analyzeduration`, `demuxer-lavf-probesize`, `demuxer-lavf-o=fflags=+nobuffer`, `demuxer-readahead-secs=0`, `untimed`, `video-latency-hacks=yes`.
3. The device buffer: avfoundation and dshow queue frames (dshow `rtbufsize`, avfoundation `capture_raw_data`/pixel format). A pixel format that needs conversion can also add a frame or two.
4. The meter tap or the render loop waits for a vsync or a repaint request.

## Owns

- `crates/player/src/live.rs`, `crates/player/src/options.rs`
- `crates/capture/src/url.rs` (device options only)
- `crates/player/tests/live_latency.rs` (new)
- `docs/SPEC.md` section 5.3 and 11 (the latency budget)
- `xtask/src/bench.rs` (a latency benchmark)

## Depends on

Nothing.

## Parallel with

All tickets.

## Acceptance tests

- `live_options_for_low_latency`: the live core options include the chosen latency options, in the order that lets them win over the profile.
- `live_audio_pairing_keeps_video_clock`: with a paired audio device the options do not make video wait on audio.
- Long `live_latency_under_budget`: feed a live source with a wall-clock timestamp (a lavfi `testsrc2` with `drawtext`-free timestamp in the frame's `pts` through a `udp` or pipe input that the live path opens with the same options as a device) and measure the time from frame creation to the render context's frame; assert the median is under 150 ms.
- Bench `live_latency`: the same measure, reported in `cargo xtask bench`.
- Manual (ticket 054 list): point a camera at a stopwatch on the screen and photograph both. Record the result for macOS and Windows in the commit body.

## Notes

- Measure first and record the baseline in the commit body, then change one option at a time.
- Do not break live audio meters: the tap must still get every sample.

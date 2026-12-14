# 022 Player: audio tap integration

> Transport update from spike 001 (ADR 0004): the tap uses UDP on 127.0.0.1, not a FIFO or named pipe. Read every "pipe" in this ticket as that UDP socket. Exact option strings: `spike/RESULTS.md`.

## Goal

Wire the tap into a session: after mpv reports the tracks, set the graph from ticket 017, connect the reader from ticket 018, and expose meter frames aligned to `audio-pts`. Apply monitor, solo and mute changes.

## Owns

- `crates/player/src/tap.rs`
- `crates/player/tests/tap.rs`

## Depends on

006, 017, 018, 019

## Parallel with

020, 021, 023.

## Acceptance tests

- `tap_16_mono_levels`: Long. Playing `mono16_one_silent.mxf` with `ao=null` gives, for each channel, peak and RMS within 0.1 dB of the manifest, and no signal on channel 7.
- `tap_multichannel_16_levels`: Long. The same for `multichannel_16.mov`.
- `tap_32_channels`: Long. `ch32.mov` gives 32 channels.
- `tap_loudness_matches_reference`: Long. Playing `surround_51.mov` from start to end gives integrated loudness and true peak within 0.1 of the manifest reference.
- `tap_clip_detected`: Long. `clipped.wav` sets clip on the right channel.
- `tap_monitor_change_keeps_track_loudness`: Long. A solo change in the middle does not reset the per-track integrated value.
- `tap_seek_resyncs`: Long. After a seek, frames older than the new position do not reach the model.
- `tap_no_audio_file`: Long. `no_audio.mp4` plays with no pipe, no reader thread and the no-audio state.
- `tap_alignment_under_50ms`: Long. With a real audio device on macOS, the displayed frame's pts is within 50 ms of `audio-pts`.

## Notes

- This is the ticket that the spike result changes most. If the tap was rejected, this ticket starts the fallback ffmpeg child through `anyplay-jobs` and restarts it on seek, and the same tests apply except the live ones.

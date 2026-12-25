# libmpv for playback and live input

Status: accepted, pending spike 001 for live input

## Context

AnyPlay needs frame-accurate seek, frame step, many audio tracks, correct colour handling and tone mapping for H.264, HEVC and ProRes in five containers, and it needs to show a UVC camera. Writing a player on FFmpeg directly would take months and would need its own A/V sync, seek logic and colour pipeline.

## Decision

Playback and live input both go through libmpv with its OpenGL render API. A camera opens as an mpv URL (`av://avfoundation:...` on macOS, `av://dshow:...` on Windows), so file mode and live mode share one video path and one audio tap.

The `player` crate uses the `libmpv2` crate. If the spike finds a blocker in its render API, `player` uses a small hand-written FFI module in its place.

Decode is software by default. A setting turns on `hwdec=auto-copy`.

## Consequences

- mpv's colour pipeline decides what the operator sees. The COLOR tab reports mpv's values so that the readout and the picture agree.
- libmpv needs libass and libplacebo even though AnyPlay shows no subtitles. They count against the size target.
- The OpenGL render API ties AnyPlay to OpenGL, which macOS has deprecated. It still works on macOS 13 to 15. If Apple removes it, the render path must change (ADR 0003 fallback does not help with that).
- libmpv is built with `-Dgpl=true`, so the AnyPlay packages are GPL 3. That is accepted for an internal tool. AnyPlay's own source is MIT (`LICENSE`).
- Backward play is repeated seeks, not real reverse decode. Where the machine is fast enough, the app keeps the pictures of a run of frames and shows them in reverse (SPEC 7.12).

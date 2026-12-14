# Product

<!-- impeccable:product-schema 1 -->

Facts marked (inferred) come from the user's written brief, not an interview. The user asked for best-option defaults because they could not answer every question.

## Platform

desktop

Native desktop app for macOS and Windows. None of the web, iOS or Android references apply; native desktop conventions do.

## Stack

Rust, egui/eframe (glow backend), libmpv for playback and camera input, ffmpeg tools for probing. See `docs/adr/`.

## Users

Broadcast and post-production operators (editors, DITs, engineers, QC staff). They have just recorded or received a file and must confirm it is good before they move on. (inferred: exact roles)

## Product Purpose

AnyPlay opens a media file or a live UVC camera and shows what an operator needs to accept or reject it: picture, audio meters, file statistics, colorimetry and metadata. Success: in under a minute the operator knows if the audio is present and correct, the levels are right, the bitrate is as expected and the colour tags are correct.

## Positioning

A verification instrument, not a media player. It shows abnormal conditions first (silent channel, clipping, missing colour tags) and stays quiet when the file is normal.

## Operating Context

- Dim edit bays, grading suites, on-set DIT carts. The operator judges picture colour on the same screen, so the UI must not tint or brighten the room. (inferred)
- Files: H.264, HEVC and ProRes in MOV, MP4, MKV, MXF and AVI. Up to 32 audio channels across one or many tracks.
- Files can be on a local disk or a network share and can be large. The operator may close a file seconds after opening it.
- Single-window work, sometimes two files side by side in two windows.

## Capabilities and Constraints

- v1: play, scrub, frame step, J/K/L; per-channel peak, RMS, peak hold, LUFS (M/S/I), true peak; solo, mute, monitor pair; header statistics; read-only colorimetry; metadata tree; file open by picker or drag and drop; live UVC input.
- v1.1 candidates: colour tag mismatch warning, manual matrix/range override, spec presets with pass/fail, in/out/take/star metadata.
- Hard constraints: very light; no heavy work on open; free all resources on close; very tested.

## Brand Commitments

- Dark cockpit: the normal state is quiet and grey. Colour appears only for abnormal or operator-selected states.
- Labels follow ASD-STE100 Simplified Technical English.
- Controls are big, tactile and ergonomic. The operator has direct control.
- No embellishment. "This is for pros who need information and reliability, not flashy UI." (user's words)

## Evidence on Hand

No real media files, screenshots or users' data yet. All values in mocks are synthetic and labelled so.

## Product Principles

1. Quiet when normal, loud when not.
2. Every number has a unit and a source.
3. Nothing expensive happens unless the operator asks for it.
4. One meaning per word, one word per meaning.
5. A control the operator needs during playback is never smaller than a fingertip.

## Accessibility & Inclusion

Never use colour as the only signal: every abnormal state also has a text label. Text contrast at least 4.5:1. All controls work from the keyboard.

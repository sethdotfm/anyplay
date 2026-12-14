# 026 Capture: device URL and pairing rule

## Goal

Build the mpv URL and options for a camera, a mode and an audio input on each platform, and select the default audio input for a camera.

## Owns

- `crates/capture/src/url.rs`, `crates/capture/src/pairing.rs`

## Depends on

001, 024

## Parallel with

025 and all pure-logic tickets.

## Acceptance tests

- `url_macos_video_and_audio`: Camera and audio input give the avfoundation URL form that the spike recorded.
- `url_macos_no_audio`: "NO AUDIO" gives the video-only form.
- `url_windows_dshow`: The dshow form with `video=` and `audio=`.
- `url_escapes_reserved_characters`: Names with colons, quotes and non-ASCII characters are escaped, or the builder falls back to the index and says so.
- `mode_options`: A mode gives the frame size, frame rate and pixel format options.
- `pairing_by_name`: Camera "Cam Link 4K" selects audio input "Cam Link 4K" over "MacBook Pro Microphone".
- `pairing_none`: No name match selects NO AUDIO.
- `pairing_remembered_wins`: A remembered pairing for the camera name wins over the name rule, if that audio input is present.

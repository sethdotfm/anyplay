# 142 Start the meters tap without losing video frames

## Goal

Opening a Matroska or WebM file shows and plays every frame. Today the picture of such a file freezes, and the file gets a false DECODE ERROR at 0:00.

## Cause

Found while fixing the long tests on the review PR; reproduced with the CI-built libraries (deps run of head 29af9e4).

- The app starts the audio tap on the first `PlaybackRestart` after a load (`crates/app/src/mpv_player.rs`, `start_tap`). The tap sets `lavfi-complex` (`crates/player/src/tap.rs`).
- mpv then deselects and reselects the audio track. mpv's own Matroska demuxer does a refresh seek for that track. After it, the video decoder gets packets after the keyframe: `vp8: Discarding interframe without a prior keyframe!` for each one, then `Error while decoding frame!`.
- With one keyframe in the file (`vp8.webm`, `vp9.webm` of the codec set), all 74 frames go, and mpv reports `video=eof (paused)`. A file with a keyframe each second loses frames up to the next keyframe.
- MP4 and MOV open through FFmpeg's demuxer and do not show it. `hevc10.mkv` passes only because the HEVC decoder words its errors in a way the classifier does not match.
- Starting the tap at `FileLoaded` instead fails the same way. A seek to the current position (`seek <time-pos> absolute+exact`) right after `start_tap` brings the video back, but the warnings are logged first, so the fault stays.

## Design

- The tap must not reselect a track after decoding has started, or the app must restart decoding cleanly after it and not count what mpv logs during that restart.
- Look first at setting `lavfi-complex` before the file starts decoding (as an option for the `loadfile`, or before `loadfile` from the header probe's audio tracks), so mpv never refreshes a track.
- If the graph cannot be known before load, seek to the current position after the tap starts, and ignore decode log faults that come between the tap start and the `PlaybackRestart` of that seek. Only those, with a comment saying why. Decode faults at any other time still count. Do not change `classify_log`.
- The paused first frame, the meters, the loudness and the first-frame and drop logic must stay as they are. A LUT toggled while paused on a WebM should be checked the same way; report what you find.

Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/mpv_player.rs`, `crates/player/src/tap.rs`
- `crates/player/src/core.rs` only if a load option needs it
- Tests: `crates/app/tests/codecs.rs`, a new test in `crates/app/tests/` or `crates/player/tests/tap.rs`

## Depends on

The review branch (all of wave 11 and batches 2 and 3).

## Acceptance tests

- `vp8_webm_probes_and_plays` and `vp9_webm_probes_and_plays` pass (they fail today and catch this bug).
- `mkv_with_one_keyframe_plays_every_frame`: a Matroska file with one keyframe plays 1 s and the frame number moves past 20.
- The tap and meter long tests still pass (`crates/player/tests/tap.rs`, `crates/app/tests/codecs.rs`).

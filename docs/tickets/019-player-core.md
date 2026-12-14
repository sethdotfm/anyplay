# 019 Player: core lifecycle

## Goal

Wrap libmpv: create a core with AnyPlay's fixed options, load a file, deliver events and property changes, and destroy the core. No window.

## Owns

- `crates/player/src/lib.rs`, `crates/player/src/core.rs`, `crates/player/src/events.rs`, `crates/player/src/options.rs`
- `crates/player/tests/core.rs`

## Depends on

003

## Parallel with

011, 013, 014, 018, UI tickets.

## Acceptance tests

- `core_create_destroy`: Long. 100 create and destroy cycles with no file leave thread count and handle count at baseline.
- `core_load_reports_tracks`: Long. `mono16_one_silent.mxf` loads with `vo=null` and `ao=null` and reports 1 video and 16 audio tracks.
- `core_load_fail_event`: Long. `not_media.txt` gives a load-failed event with a reason, not a hang.
- `core_cache_limits_set`: The options hold the demuxer limits of SPEC 11, no config file, no input bindings, no OSD, no scripts, no ytdl.
- `core_destroy_releases_file`: Long. After destroy, the file can be renamed (Windows CI) and has no open descriptor in this process (macOS).
- `core_destroy_under_500ms`: Long. Destroy during playback returns in under 500 ms on a local file.

## Notes

- Use the `libmpv2` crate unless the spike recorded a blocker. Then write `sys.rs` by hand for the functions that AnyPlay calls.
- mpv starts stopped on the first frame (`pause=yes`, `keep-open=yes`).

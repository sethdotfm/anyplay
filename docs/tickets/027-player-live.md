# 027 Player: live open

## Goal

Open a camera URL with the low-latency options, report device loss and permission errors as distinct events.

## Owns

- `crates/player/src/live.rs`
- `crates/player/tests/live.rs`

## Depends on

019, 026

## Parallel with

020 to 023.

## Acceptance tests

- `live_options`: The live option set has no cache, the low-latency profile, and no seek commands allowed.
- `live_open_missing_device_fails_fast`: Long. A URL for a device name that does not exist gives a load-failed event in under 3 s and the core is destroyable.
- `live_error_classification`: mpv error text samples (from the spike) map to camera-disconnected, no-permission and other.
- `live_open_real_camera`: Manual, on the dev Mac. The example opens the built-in camera and prints frames per second for 5 s. Record the output.

## Notes

- CI has no camera. The manual test is the only evidence on macOS, and Windows has none until ticket 054.

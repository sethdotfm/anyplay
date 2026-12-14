# 024 Capture: macOS device list

## Goal

List cameras with their modes, and audio inputs, through AVFoundation, and report the permission state.

## Owns

- `crates/capture/src/lib.rs` (types: `Camera`, `Mode`, `AudioInput`, `Permission`)
- `crates/capture/src/macos.rs`

## Depends on

002

## Parallel with

025, 026 and all pure-logic tickets.

## Acceptance tests

- `types_compile_on_both_platforms`: The public types build on macOS and Windows.
- `list_does_not_panic_without_devices`: On a CI runner with no camera, the list is empty and the call returns in under 1 s.
- `list_finds_builtin_camera`: Manual, on the dev Mac. `cargo run -p anyplay-capture --example list` prints the built-in camera with at least one mode. Record the output in the commit message.
- `permission_state_reported`: The call reports not-determined, denied or granted without showing a prompt.

## Notes

- Use the device names that the spike showed FFmpeg's avfoundation device accepts.

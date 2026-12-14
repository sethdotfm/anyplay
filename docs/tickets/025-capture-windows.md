# 025 Capture: Windows device list

## Goal

List cameras and audio inputs through the DirectShow device enumerator, with the friendly names that FFmpeg's dshow device accepts.

## Owns

- `crates/capture/src/windows.rs`

## Depends on

024

## Parallel with

026 and anything outside `crates/capture`.

## Acceptance tests

- `windows_list_does_not_panic_without_devices`: Windows CI. The list is empty or not, and the call returns in under 1 s.
- `windows_modes_optional`: If mode listing fails for a device, the camera still appears with an empty mode list.

## Notes

- Not tested with a real camera until a person runs ticket 054 on a PC. Say so in the commit message.

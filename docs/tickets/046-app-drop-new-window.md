# 046 App: drop and new window

## Goal

Handle file hover and drop, supply the pointer position during a drag, and start a second process for OPEN NEW WINDOW.

## Owns

- `crates/app/src/drop.rs`, `crates/app/src/pointer.rs` (native pointer position), `crates/app/src/spawn.rs`
- Edits `crates/app/src/main.rs`

## Depends on

039, 045

## Parallel with

UI and non-app tickets.

## Acceptance tests

- `pointer_position_native`: Long. The native call returns a position inside the screen bounds on macOS and Windows.
- `hover_repaints_while_dragging`: Unit. While files hover, the app requests repaints so the zone under the pointer can update, and stops when the hover ends.
- `spawn_new_window`: Long. `OpenInNewWindow(path)` starts a process whose command line is the current executable and the path, detached, and the test then kills it.
- `spawn_does_not_inherit_handles`: Long. The new process does not hold the first window's media file open (Windows: rename succeeds after the first window closes its session).
- `drop_on_empty_opens_here`: Unit. A drop on an Empty window opens in this window whatever the pointer position.

## Notes

- On macOS in a bundle, start `Contents/MacOS/anyplay` directly so that the new process keeps the bundle's camera permission.

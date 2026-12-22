# 146 Find why file drops stop on Windows after a while

## Goal

On Windows a file drag over the window shows the drop overlay and opens the file every time, for as long as the window is open.

## What the operator sees

Build 0.2.0-rc.1, Windows x64, an empty window. For a while drops work. Later, a drag from Explorer shows the Windows copy cursor (the plus badge) over AnyPlay, but no overlay comes up, and the drop opens nothing. This was reported before and is not fixed.

The copy cursor means an OLE drop target is still registered on the window and still accepts the drag. So the fault is after winit's `IDropTarget`, not before it.

## Design

Diagnose first (use the `diagnosing-bugs` skill), then fix and add a test for the cause found.

- `crates/app/src/drop.rs` shows the overlay only while `raw.hovered_files` is not empty, and `drop_overlay.rs` opens only what is in `raw.dropped_files`. If egui never gets `HoveredFile` or `DroppedFile`, nothing happens and nothing says why.
- Add a debug log line for each winit drag event (`HoveredFile`, `HoveredFileCancelled`, `DroppedFile`) and for each frame where `hovered_files` changes. Get a log from the failing state. That tells which side is at fault.
- Hypotheses to check, in this order:
  1. winit gets the drag but no frame runs: the event loop is asleep or stuck in a modal loop (for example after the OPEN dialog, a resize, or a long seek), so egui never sees the event.
  2. winit's drop target stops sending events after some other code runs COM on the UI thread in another mode (the file dialog, mpv's D3D11 or WASAPI setup). Note what ran just before drops stop.
  3. egui's `hovered_files` is stuck from a drag whose leave never came, and a later drag adds to a stale state. Commit b69db65 handled a cancelled drag's pointer, not this.
- Find a way to reproduce it on demand (a count of opens, of OPEN dialogs, or a time) before you change code. Record the steps in the commit.

Source: operator feedback of 2026-12-17, with a photo of the copy cursor over the empty window. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/drop.rs`, `crates/app/src/app.rs` (the event logging and the fix)
- `crates/app/tests/drop.rs`

## Depends on

Nothing.

## Parallel with

147, 148, 149.

## Acceptance tests

- `drop_still_opens_after_<the trigger found>` (name it for the cause; long if it needs a window)
- The existing tests in `crates/app/tests/drop.rs` still pass.
- Manual on Windows: ten drops spread over 30 minutes of normal use, with OPEN dialogs and file closes between them, each show the overlay and open the file. Record the result in the commit.

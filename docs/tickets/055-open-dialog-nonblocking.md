# 055 Open dialog without a nested event loop

## Goal

OPEN FILE shows the system file dialog without blocking the event loop, so a file drag while the dialog is up cannot abort AnyPlay on macOS.

## Problem

A crash report from an operator on macOS 26.5.1 (M1 Pro) shows `SIGABRT` after OPEN FILE in a window that already had a file. The blocking `rfd::FileDialog::pick_file` runs `NSSavePanel runModal` inside winit's event handler. A drag starts AppKit drag tracking, which spins the run loop and runs a winit closure that was queued because the handler was busy. That closure enters the handler again, winit 0.30 panics ("tried to handle event while another event is currently being handled"), and the panic cannot unwind out of the Objective-C block, so the process aborts.

## Owns

- `crates/app/src/open_dialog.rs`
- `crates/app/tests/open_dialog.rs`
- `crates/app/src/app.rs` (the `OpenFileDialog` action and the poll after the frame's actions)
- `crates/app/src/lib.rs` (the module line)

## Depends on

042

## Parallel with

Any ticket that does not edit `app.rs`.

## Acceptance tests

- `open_dialog_returns_at_once`: `open` returns while the pick is still pending, and `poll` gives nothing.
- `open_dialog_gives_path_once`: After the pick completes, `poll` gives the path on one call and nothing after.
- `open_dialog_cancel_gives_nothing`: A cancelled pick gives nothing and lets the next `open` start a new pick.
- `open_dialog_ignores_second_open`: A second `open` while a pick is pending does not start another.
- `open_dialog_wakes_ui`: Completing the pick asks egui for a repaint.
- `app_uses_no_blocking_file_dialog`: No source file in `crates/app/src` calls the blocking `rfd::FileDialog`.

## Notes

- On macOS, `rfd::AsyncFileDialog` shows the panel as a sheet on the main window and returns at once. The completion runs from the main run loop, outside winit's handler.
- On Windows, rfd runs the async dialog on its own thread, so the main window keeps working while the dialog is up. A second OPEN FILE does nothing until the first dialog closes.
- Manual check on macOS (ticket 054 list): with a file open, press Cmd+O, drag a file over the AnyPlay window and inside the panel, then pick a file. AnyPlay opens the file and does not quit.

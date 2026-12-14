# 031 UI: view model, actions and layout shell

## Goal

Define the contract between `ui` and `app` (the `ViewModel` that the UI draws and the `Action` values it returns), and draw the regions of SPEC 7.2 with the Empty state.

## Owns

- `crates/ui/src/model.rs`, `crates/ui/src/action.rs`
- `crates/ui/src/lib.rs`, `crates/ui/src/shell.rs`, `crates/ui/src/empty.rs`
- `crates/ui/src/testing.rs` (view model builders for tests: empty, normal file, faulty file, live)
- `crates/ui/tests/shell.rs`

## Depends on

008, 009, 010, 016, 024, 030

## Parallel with

non-UI tickets.

## Acceptance tests

- `shell_regions_present`: With the normal-file model, the top bar, picture, timeline band, transport band and right column exist with the sizes of DESIGN.md at 1440 x 900 and at 1280 x 720.
- `shell_empty_state`: With the empty model, OPEN FILE and OPEN CAMERA are in the picture area, and the other regions are disabled and keep their rectangles.
- `shell_empty_actions`: A press on OPEN FILE returns `Action::OpenFileDialog`. OPEN CAMERA returns `Action::OpenCamera`.
- `shell_no_repaint_when_idle`: Two frames with the same model and no input request no repaint.
- `shell_picture_rect_reported`: The shell reports the picture rectangle so that `app` can place the mpv paint callback.
- `view_model_covers_spec`: A compile-time list: the model has a field for every value of SPEC 7.3 to 7.12 and every state of section 9.

## Notes

- The view model is complete in this ticket, including fields that later panels draw. Each later UI ticket adds one file under `crates/ui/src/panels/` and one line in `shell.rs` at a marked place.
- The UI holds only view state (selected tab, selected mode, FIND text). Everything else comes in through the model.

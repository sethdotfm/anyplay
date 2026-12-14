# 032 UI: top bar and fault strip

## Goal

Draw the top bar of SPEC 7.3 and the fault strip of SPEC 7.4.

## Owns

- `crates/ui/src/panels/top_bar.rs`, `crates/ui/src/panels/fault_strip.rs`
- `crates/ui/tests/top_bar.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `fault_strip_no_faults`: The normal-file model shows one dark annunciator "NO FAULTS" and no amber or red pixel token in the strip.
- `fault_strip_order`: Warnings come before cautions, each in order of first occurrence.
- `fault_strip_labels`: Clip on channel 2 and no signal on channel 7 show "CH 2 CLIP" in the warning style and "CH 7 NO SIGNAL" in the caution style.
- `fault_strip_press_seeks`: A press on "CH 2 CLIP" returns `Action::SeekTo(first clip time)`.
- `fault_strip_press_opens_tab`: A press on "COLOR ASSUMED" returns `Action::ShowTab(Color)`.
- `fault_strip_overflow`: With more faults than fit at 1280 wide, the last annunciator is "+n MORE".
- `top_bar_open_menu`: OPEN shows FILE and CAMERA and each returns its action.
- `top_bar_close_and_settings`: CLOSE returns `Action::Close`. SETTINGS returns `Action::ShowSettings`. Both are disabled as the spec says in the Empty state (CLOSE only).
- `top_bar_summary_waits_for_probe`: With no probe result the summary is empty, not a placeholder.

# 110 Fix the live color

## Goal

The camera picture has the right colors, and the COLOR cell and tab say what the camera sends.

## Design

- The built-in camera picture is strongly blue and COLOR shows `--`. Read the camera's pixel format and color tags (range, matrix, primaries, transfer) from the device, convert correctly, and fill the COLOR cell and tab.
- Likely causes: a wrong matrix for YUV to RGB (BT.601 against BT.709), a swapped channel order for BGR formats, or an untagged stream treated as BT.2020. Find the real cause with a test.
- For an untagged camera, assume BT.709 for HD sizes and BT.601 below 720 lines, and say `ASSUMED` in the COLOR tab.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/capture/src/`
- `crates/player/src/options.rs` (live color options)
- `crates/ui/src/panels/color.rs`
- `crates/app/src/session.rs`
- `docs/SPEC.md` 7.7, 7.11

## Depends on

108, 109 (same live files).

## Parallel with

none.

## Acceptance tests

- `yuyv_frame_converts_with_the_right_matrix`
- `bgr_frame_keeps_its_channel_order`
- `untagged_hd_camera_assumes_bt709`
- `untagged_sd_camera_assumes_bt601`
- `color_cell_names_the_live_color_tags`
- `color_tab_says_assumed_for_an_untagged_camera`
- `live_test_pattern_has_the_right_colors` (long)

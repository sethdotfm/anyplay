# 037 UI: COLOR tab and video badges

## Goal

Draw the COLOR tab with its file and player columns, and the badges on the picture (SPEC 7.8, 7.9).

## Owns

- `crates/ui/src/panels/color_tab.rs`, `crates/ui/src/panels/video_badges.rs`
- `crates/ui/tests/color_tab.rs`

## Depends on

031, 035

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `color_tab_all_tags_set`: The tagged model shows four values and no amber token anywhere in the tab.
- `color_tab_not_set_and_assumed`: The untagged model shows "NOT SET" in the file column and the player value with "ASSUMED", both in the caution style.
- `color_tab_hdr_values`: Mastering display and MaxCLL show with cd/m2 units. A file with none shows "NONE".
- `color_tab_display_row`: The HDR model shows "TONE-MAPPED TO SDR". The ICC-on model shows "DISPLAY CORRECTION ON".
- `badges_normal`: The tagged SDR model shows the color space, range and SDR tags in grey.
- `badges_assumed`: The untagged model draws the assumed tags with the caution outline.
- `badges_hdr`: The HDR model shows "HDR · TONE-MAPPED".

# 130 Show where the picture ends

## Goal

The operator sees the edge of the video at a glance. Black bars in the file must not blend into black around the picture.

## Design

- The area around the video (the letterbox and pillarbox of the window, not of the file) is no longer black. It becomes a neutral mid-dark grey, clearly lighter than black and clearly darker than the panels, in both themes (for example #2a2c30 in dark and a matching grey in light; check that black file bars and white file content both stand out from it). The design owner (the operator) asked for this change, so `ap-video-surround` changes in `DESIGN.md` and `crates/ui/src/theme.rs` together, and the test `picture_surround_stays_dark_in_light_theme` is updated to the new rule. Say why in DESIGN.md: black on black hid the edge of the picture.
- A 1 px `edge` line outlines the video rect, drawn above the video layer and outside the picture pixels, so it never covers a picture pixel.
- Fullscreen keeps a black surround and no outline: the operator chose fullscreen to see only the picture.
- The picture error text and the drop overlay must still meet their contrast tests on the new surround.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/theme.rs` (only `AP_VIDEO_SURROUND`, and a light value if the token gains one), `DESIGN.md` (that token and its line)
- `crates/ui/src/shell.rs` (the picture fill and the outline only; 126 edits the minimap placement in the same file, so keep the change small)
- `crates/ui/tests/theme.rs` (the surround test)
- `docs/SPEC.md` 7.1 (one line on the surround)

## Depends on

Nothing.

## Parallel with

124, 125, 126, 128, 129.

## Acceptance tests

- `picture_surround_is_not_black`
- `picture_surround_differs_from_black_bars_and_from_the_panels`
- `video_rect_has_an_outline`
- `outline_never_covers_a_picture_pixel`
- `fullscreen_surround_stays_black_with_no_outline`

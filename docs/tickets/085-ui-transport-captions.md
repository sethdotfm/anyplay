# 085 Caption the transport and the readout

## Goal

Each transport button says what it does, and the timecode readout says where its value comes from.

## Design

- Six buttons with a glyph over a caption: START, −1 FRAME, BACKWARD, PLAY (STOP during a play), +1 FRAME, END. Sizes 56, 56, 72, 96, 56, 56 x 64 px. Hover keeps the full STE label and the key.
- The readout block has a caption: TIMECODE, TIMECODE · DF, TIMECODE NOT SET (`status-warn`), TIME SINCE OPEN in live mode. The frame line drops the frame rate (it is in the fact strip).
- The band is 80 px and fits at 1280 with no shrink rule; the narrow rules of SPEC 7.7 go away.
- Revision section C, Transport band.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/transport.rs` (buttons and readout, not speed)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`
- `crates/ui/src/theme.rs`, `DESIGN.md` (`button-transport`, `transport-caption`), `docs/SPEC.md` 4.4 and 7.7

## Depends on

081 for the caption color.

## Parallel with

084, 086.

## Acceptance tests

- `transport_buttons_have_captions`
- `play_button_reads_stop_during_a_play`
- `readout_caption_says_not_set_without_file_timecode`
- `readout_caption_says_df_for_drop_frame`
- `transport_fits_at_1280_with_no_shrink`

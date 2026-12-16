# 081 Show caution values in the warn and idle colors

## Goal

A word that stands in place of a value, such as NOT IN HEADER, reads as a caution and not as a value.

## Design

- One function classes a value word. No data (`status-idle`, purple): NOT SET, NOT IN HEADER, STATS NOT AVAILABLE, TIMECODE NOT SET. Supplied or in doubt (`status-warn`, yellow): ASSUMED, VFR LIKELY, VFR, TONE-MAPPED TO SDR, HDR · TONE-MAPPED, DISPLAY CORRECTION ON. Revision section H, rule 3; open question 11 may make them all yellow.
- NONE, NO AUDIO, real values, the "~" mark and "--" in live mode or the empty state stay as they are.
- The fact strip, the tabs and the readout caption use the function. A caution value adds no sidebar entry.
- Reword the dark cockpit rule in DESIGN.md: with a normal file no red is on screen, no warn control or mark is on screen, and colored value text appears only where the file gives no value or the player supplied it.
- Revision section C, Caution values.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/labels.rs` or a new `crates/ui/src/caution.rs` (the function)
- the tab panels and `fact_strip.rs` (color only)
- `DESIGN.md` (dark cockpit rule), `docs/SPEC.md` 9 (value color column)

## Depends on

080.

## Parallel with

082, 085.

## Acceptance tests

- `no_data_words_use_idle`
- `supplied_value_words_use_warn`
- `none_and_no_audio_are_not_colored`
- `caution_value_adds_no_sidebar_entry`
- `good_file_shows_no_error_and_no_warn_mark`

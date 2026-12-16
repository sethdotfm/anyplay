# 081 Show caution values in amber

## Goal

A word that stands in place of a value, such as NOT IN HEADER, reads as a caution and not as a value.

## Design

- One function classes a value word as a caution value: NOT SET, NOT IN HEADER, ASSUMED, VFR LIKELY, VFR, STATS NOT AVAILABLE, TONE-MAPPED TO SDR, HDR · TONE-MAPPED, DISPLAY CORRECTION ON, TIMECODE NOT SET.
- NONE, NO AUDIO, real values, the "~" mark and "--" in live mode or the empty state stay as they are.
- The fact strip, the tabs and the readout caption use the function. A caution value adds no sidebar entry.
- Reword the dark cockpit rule in DESIGN.md: with a normal file no red is on screen, no amber control or mark is on screen, and amber text appears only where the file gives no value.
- Revision section C, Caution values.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/labels.rs` or a new `crates/ui/src/caution.rs` (the function)
- the tab panels and `fact_strip.rs` (color only)
- `DESIGN.md` (dark cockpit rule), `docs/SPEC.md` 9 (amber column)

## Depends on

080.

## Parallel with

082, 085.

## Acceptance tests

- `caution_value_words_are_amber`
- `none_and_no_audio_are_not_amber`
- `caution_value_adds_no_sidebar_entry`
- `good_file_shows_no_red_and_no_amber_mark`

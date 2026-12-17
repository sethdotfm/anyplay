# 063 Give the playhead more information

## Goal

The timeline tells the operator where they are without looking at the transport band. It feels like a working tool, not a bare line.

## Design

- Playhead: a 2 px line with a cap on top. Above the track, a tag on the playhead shows the timecode (and frame number when known). The tag stays inside the band at both ends.
- Hover: a thin secondary line follows the pointer over the track, with a small tag that shows the timecode under the pointer. During a scrub the playhead tag shows the scrub time.
- Ruler: minor ticks between the labelled major ticks of `tick_step`.
- Track: played part keeps its color; the unplayed part gets a light texture of the buffered or measured part only if the model has it (otherwise plain).
- Elapsed on the left end and remaining (with a minus sign) on the right end of the band, in secondary text.
- New tokens go to `theme.rs` and `DESIGN.md` together.

## Owns

- `crates/ui/src/panels/timeline.rs`
- `crates/ui/src/theme.rs`, `DESIGN.md` (timeline section), `docs/design/mock.html`
- `docs/SPEC.md` section 7.7
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (additive)

## Depends on

Nothing. The model already has timecode, frame number and duration.

## Parallel with

All tickets.

## Acceptance tests

- `playhead_tag_shows_timecode`
- `playhead_tag_shows_frame_number_when_known`
- `playhead_tag_stays_inside_band_at_start_and_end`
- `hover_tag_shows_time_under_pointer`
- `scrub_tag_shows_scrub_time`
- `minor_ticks_between_major_ticks`
- `elapsed_and_remaining_at_band_ends`
- `theme_matches_design_md`

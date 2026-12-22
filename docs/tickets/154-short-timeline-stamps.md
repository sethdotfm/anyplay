# 154 Show only the digits a timeline stamp needs

## Goal

The tick labels under the timeline are short and easy to scan. A 13 s file does not repeat `00:00:` on every label.

## Design

- Drop the leading fields that are zero for every label on the ruler (not per label), so all labels have the same shape. The frame field shows only when the step is shorter than one second.
- The hours field shows only when the file's timecode passes an hour, and then without a leading zero.
- Proposed forms:
  - 13 s file from 00:00:00:00, 2 s steps: `0:00`, `0:02` ... `0:12` (M:SS).
  - 4 min file: `0:00`, `0:30` ... `4:00` (M:SS).
  - 1 h file from 01:00:00:00: `1:00:00`, `1:05:00` ... (H:MM:SS).
  - Steps shorter than 1 s (zoomed in): `0:02:30` would read as H:MM:SS, so a label with frames needs a form of its own, for example `0:02+30` or `2s 30f`.
- The playhead tag, the hover tag, the IN and OUT tags and the transport readout keep full `HH:MM:SS:FF`: they name one exact frame.
- The width test in `paint_ticks` (`"00:00:00:00"`) measures the real widest label instead, so more labels fit.
- Update SPEC (the timeline label rule) and DESIGN.md only if the design owner changes a token.

Open point: the form of a label that shows frames. Ask the operator before you build it.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/timeline.rs` (`ruler_label`, `paint_ticks`)
- `docs/SPEC.md` (timeline labels)

## Depends on

153 (same file, and the labels must be on whole frames first).

## Parallel with

150, 151, 152.

## Acceptance tests

- `ruler_drops_zero_leading_fields_for_a_short_file`
- `ruler_labels_share_one_shape`
- `ruler_shows_hours_only_past_an_hour`
- `ruler_shows_frames_only_below_one_second_steps`
- `playhead_tag_keeps_full_timecode`
- `more_labels_fit_with_short_stamps`

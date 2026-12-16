# 128 Show the live frame rate

## Goal

The operator sees whether the player keeps up with the file.

## Design

- The FRAME RATE cell of the fact strip shows the measured display rate next to the nominal rate while playing, for example `25 fps · 25.0`. mpv's `estimated-display-fps` and the drop counters give it; average over about one second.
- Neutral (grey) while the measured rate is within 2% of the nominal rate times the speed. Red with the text `SLOW` when it stays below that for more than one second (dark cockpit: a red state has a text label). Paused or stopped: the nominal rate only.
- Fix the fact strip bug where the DAR text (for example `16:9`) overlaps the FRAME SIZE caption.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/fact_strip.rs` and its tests
- `crates/app/src/info.rs` (the fact strip view model), `crates/player/src/video_info.rs` (the rate read)
- `crates/ui/src/model.rs` (only the fact strip fields)
- `docs/SPEC.md` 7.2 (fact strip)

## Depends on

Nothing.

## Parallel with

124, 125, 126.

## Acceptance tests

- `frame_rate_cell_shows_the_measured_rate_while_playing`
- `frame_rate_cell_is_neutral_when_the_player_keeps_up`
- `frame_rate_cell_is_red_with_slow_when_behind`
- `frame_rate_cell_shows_only_the_nominal_rate_when_paused`
- `dar_text_does_not_overlap_the_frame_size_caption`

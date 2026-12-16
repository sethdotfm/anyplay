# 124 Fix the play rules and the transport buttons

## Goal

The transport does what an operator expects at the ends of the file and when stopped.

## Design

- The FORWARD button reads PLAY, with a play glyph, when nothing plays forward. During a forward play it reads FORWARD and steps the speed as now (J, K, L rule).
- PLAY or FORWARD on the last frame, while stopped or paused, goes to the first frame and plays. With a range and LOOP on, it goes to IN.
- PAUSE while already paused is STOP: it goes to the first frame (IN when a range is set) and stays paused. Space keeps its rule (pause or play); only the button and K change.
- The LOOP glyph is a loop (a closed circular arrow), drawn with the painter like the other glyphs. The label stays LOOP.
- Hover text and the shortcuts list use the new words. Keep `labels_use_approved_words` green.

- Return goes to the first frame of the file (not IN) and keeps the play state and speed. Forward at 2x goes on at 2x from frame 1. A backward play reaches the start at once and holds there. A pause stays paused. Return does nothing while the FIND field has the keyboard. Added to the scope after the first brief, with the key row `GO TO FIRST FRAME` in the shortcuts list.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/player/src/transport.rs` (play, toggle and stop rules only; the seek path belongs to 127)
- `crates/app/src/transport.rs`, `crates/app/src/keys.rs`
- `crates/ui/src/panels/transport.rs` (buttons and glyphs; not the speed control)
- `crates/ui/src/widgets/button.rs` (the play and loop glyphs only)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `docs/SPEC.md` 4.3

## Depends on

Nothing. 127 starts after this one lands.

## Parallel with

125, 126, 128.

## Acceptance tests

- `forward_button_reads_play_when_not_playing`
- `forward_button_reads_forward_during_a_forward_play`
- `play_on_the_last_frame_restarts_from_the_first`
- `play_on_the_last_frame_with_a_loop_restarts_from_in`
- `pause_while_paused_stops_at_the_first_frame`
- `pause_while_paused_with_a_range_stops_at_in`
- `space_still_toggles_pause_and_play`
- `loop_button_draws_a_loop_glyph`
- `return_goes_to_the_first_frame_and_keeps_the_play_state`

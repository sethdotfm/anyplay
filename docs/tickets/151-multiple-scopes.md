# 151 Show more than one scope at once

## Goal

The operator can look at two or more scopes at the same time, for example WAVEFORM and VECTOR, in the SCOPES tab and in the overlay.

## Design

- The four scope names in the SCOPES tab become toggles, not a single choice. At least one stays on: the last one on cannot be turned off.
- The tab splits its area among the scopes that are on: one fills it, two stack, three or four make a 2 x 2 grid (three leaves one cell empty). VECTOR keeps its square plot and centers in its cell.
- The overlay shows the same set, side by side in one strip. Its default width grows with the count, and its smallest size (200 x 156 px, SPEC 7.1) is per scope.
- Bin each frame once for all the scopes that are on: they share the reduced frame. The budget of SPEC section 13 (4 ms for one UHD frame) becomes 4 ms for the slowest scope plus 2 ms for each other one. Check it with the bench.
- `Output::scopes_wanted` still asks for no frame when no scope is on screen.
- Update SPEC 7.8 (SCOPES tab) and 7.16. The "One scope" sentences go.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/scopes_tab.rs`, `crates/ui/src/panels/scope_overlay.rs`
- `crates/ui/src/model.rs` (`ScopesView`: a set of kinds and a data entry for each), `crates/ui/src/action.rs`
- The scope binning code in `crates/app`
- `docs/SPEC.md` 7.8, 7.16, section 13

## Depends on

150 (same files).

## Parallel with

153, 154.

## Acceptance tests

- `scope_names_toggle_and_keep_one_on`
- `two_scopes_stack_in_the_tab`
- `four_scopes_make_a_grid`
- `overlay_shows_every_scope_that_is_on`
- `one_reduced_frame_feeds_every_scope`
- `no_frame_read_with_no_scope_on_screen`
- `four_scopes_uhd_within_budget` (bench)

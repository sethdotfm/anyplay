# 163 Bring DESIGN.md up to the wave-12 UI

## Goal

`DESIGN.md` and `docs/design/mock.html` describe what wave 12 built, and `theme.rs` has no tokens nothing uses.

## What is out of date

Found while integrating wave 12 (PR #156):

- **Alpha view** (`DESIGN.md` line ~541) still puts the three-position switch at the top right of the picture. Ticket 159 moved it to the top bar, left of FULLSCREEN and SETTINGS, and fullscreen uses the A key with a notice.
- **Alpha badge** (line ~543) still describes the 88 × 36 ALPHA badge on the picture. 159 removed it. `theme::ALPHA_BADGE_WIDTH` and `ALPHA_BADGE_HEIGHT` are now used only by an old test in `crates/ui/tests/picture.rs`.
- **Ruler** (line ~536) says labels are full file timecode. Tickets 153 and 154 count in whole frames and drop leading zero fields (`0:02`; `S:FF` below one second).
- **Timeline caps**: no X icon beside each set IN or OUT flag (160), and the token it added needs a line.
- **Scopes**: no COLOR or MONO mode, scope well, several scopes at once (150, 151), or the movable windowed overlay (152).

## Design

- This is a design-owner change (AGENTS.md: tickets don't edit `DESIGN.md` unless the design owner asks). The user asked for it on 2026-12-21.
- Update each section above to match the code on `main` after PR #156 merges. Take sizes and token names from `theme.rs`.
- Remove `ALPHA_BADGE_WIDTH` and `ALPHA_BADGE_HEIGHT` from `theme.rs` and `DESIGN.md` in one commit; change the old picture test to check the badge is gone.
- Update `docs/design/mock.html` to render the moved alpha switch, the X icons and the short ruler stamps.

## Owns

- `DESIGN.md`
- `docs/design/mock.html`
- `crates/ui/src/theme.rs`
- `crates/ui/tests/picture.rs`

## Depends on

PR #156 merged into `main`.

## Parallel with

161, 162.

## Acceptance tests

- `theme_matches_design_md`
- `picture_has_no_alpha_badge`
- `no_unused_theme_tokens` (new): every `pub const` in `theme.rs` is used outside `theme.rs`.

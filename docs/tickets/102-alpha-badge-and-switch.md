# 102 Badge the alpha and switch KEY, FILL, SPLIT

## Goal

A file with alpha shows a large ALPHA badge on the picture, and one three-position switch picks FILL, KEY or SPLIT.

## Design

- Replace the test `picture_has_no_badges` (ticket 080) with `picture_has_only_the_alpha_badge`: the ALPHA badge is the one allowed badge, larger than the old tag, in the top left of the picture. It shows only for a file with an alpha channel.
- The CODEC fact cell keeps its alpha tag as well.
- KEY / FILL / SPLIT is one three-position switch in the alpha group. FILL shows the picture, KEY shows the matte, SPLIT is today's FILL + KEY. The saved setting maps the old names (`fill`, `key`, `fill_key`) to the new ones, so old settings files load.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/picture.rs`
- `crates/ui/src/model.rs` (alpha views)
- `crates/app/src/app.rs`, `crates/app/src/settings.rs`
- `crates/ui/src/labels.rs`, `approved_words.txt`, `docs/SPEC.md` 7.8

## Depends on

101.

## Parallel with

103, 104.

## Acceptance tests

- `picture_has_only_the_alpha_badge`
- `alpha_badge_is_absent_without_alpha`
- `alpha_badge_is_larger_than_the_fact_tag`
- `alpha_switch_has_three_positions`
- `split_equals_the_old_fill_plus_key`
- `old_alpha_view_settings_still_load`

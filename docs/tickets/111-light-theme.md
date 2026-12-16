# 111 Add the light theme

## Goal

AnyPlay follows the system theme, and the operator can choose DARK or LIGHT, with Belay Lab UI's light tokens.

## Design

- Belay Lab UI ships a light theme (github.com/belaylab/ui, `css/bl.tokens.css`, pinned commit `ed309eca7de6` in `docs/design/ux-revision.md` section H, which now says light mode is left out; update it).
- THEME setting with SYSTEM, DARK and LIGHT. Default SYSTEM, which follows the OS.
- Add the light token set to `DESIGN.md` and `theme.rs`. The test `theme_matches_design_md` checks both themes. Add contrast tests for both: text on surface at 4.5:1 or better; the cyan, amber and red states keep their text labels.
- The picture surround stays dark in both themes, because the operator judges video against a dark field.
- Token changes edit `DESIGN.md` and `theme.rs` in one commit (AGENTS.md rule). The design owner approved this ticket.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/theme.rs`
- `DESIGN.md`, `docs/design/ux-revision.md` (section H)
- `crates/ui/src/panels/settings.rs`
- `crates/app/src/settings.rs`
- `crates/ui/src/labels.rs`, `approved_words.txt`

## Depends on

105 (shell and settings). 090 is merged.

## Parallel with

none.

## Acceptance tests

- `theme_matches_design_md_for_dark`
- `theme_matches_design_md_for_light`
- `light_text_contrast_is_at_least_4_5`
- `dark_text_contrast_is_at_least_4_5`
- `picture_surround_stays_dark_in_light_theme`
- `theme_setting_defaults_to_system`
- `system_theme_follows_the_os`
- `theme_setting_is_saved_and_loaded`
- `state_colors_keep_their_text_labels_in_light`

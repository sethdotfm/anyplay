# 132 Animate the theme change and the menus, fast

## Goal

A theme change and a menu or panel that opens or closes read as one motion instead of a jump, with no wait for the operator.

## Design

- Theme change (LIGHT, DARK, or SYSTEM following the OS): the chrome colors cross-fade from the old palette to the new one in about 150 ms, ease-out. `theme::now()` returns the blended palette during the fade (return `Palette` by value; it is `Copy`, so `theme::now().text` call sites do not change). egui's own style blends the same way. The picture, the scopes and the `ap-` tokens do not fade.
- Menus (OPEN, ANALYZE, the settings lists), the SETTINGS panel and the shortcuts panel: open with a fade plus a short slide from their anchor (4 to 8 px) in about 120 ms, close in about 90 ms. Input goes to the menu from the first frame, and Escape and a press outside close it at once (the close animation must never block the next press).
- Request repaints only while an animation runs; when nothing moves the app stays reactive (the reactive frame test must stay green).
- Durations live in `theme.rs` as tokens and in `DESIGN.md`. The operator (design owner) asked for this; DESIGN.md already allows animation that shows a state change, so state that these are those and give the durations.
- Tests must not wait on wall-clock time: drive the time through the harness step.

Source: operator feedback of 2026-12-16 (batch 2). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/theme.rs` (`now`, `apply_setting`, the motion tokens; 130 changes only `AP_VIDEO_SURROUND`), `DESIGN.md` (a motion line)
- `crates/ui/src/widgets/menu.rs`, `crates/ui/src/panels/settings_panel.rs` (open and close only), `crates/ui/src/panels/shortcuts.rs` (open and close only)
- `crates/app/src/app.rs` (only if the theme change needs it)

## Depends on

Nothing. 130 edits one other token in `theme.rs` and `DESIGN.md`; keep both changes small.

## Parallel with

124, 125, 126, 128, 129, 130.

## Acceptance tests

- `theme_change_blends_the_palette_over_150_ms`
- `theme_change_ends_on_the_exact_new_palette`
- `picture_tokens_do_not_fade`
- `menu_opens_with_a_fade_and_takes_input_at_once`
- `escape_closes_a_menu_mid_animation`
- `no_repaint_requested_when_nothing_animates`

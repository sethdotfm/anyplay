# 028 UI: theme tokens from DESIGN.md

## Goal

`crates/ui/src/theme.rs` holds every color, type style, radius, spacing step and component size from the DESIGN.md front matter as constants, and applies them to an `egui::Style`.

## Owns

- `crates/ui/src/theme.rs`
- `crates/ui/tests/theme.rs`

## Depends on

002

## Parallel with

001, 029, and every non-UI ticket.

## Acceptance tests

- `theme_matches_design_md`: The test parses the YAML front matter of `DESIGN.md` and compares every color, font size, weight, radius, spacing value and component height with the constants. A token in one and not in the other fails.
- `theme_no_color_outside_tokens`: A scan of `crates/ui/src` finds no `Color32::from_rgb`, hex literal or named egui color outside `theme.rs`.
- `theme_state_colors_are_three`: Only select-cyan, caution-amber and warning-red have chroma. Every other token has equal R, G and B.
- `theme_contrast`: text-primary and text-secondary on window and panel have a contrast of at least 4.5 to 1.
- `theme_applies_to_egui`: After `apply(ctx)`, the egui visuals have no shadows, no rounding other than the tokens, and no animation time.

## Notes

- Do not edit `DESIGN.md`. If a token is missing for something the build needs, list it in the commit message for the design owner.

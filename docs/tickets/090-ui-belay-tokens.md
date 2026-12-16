# 090 Adopt the Belay Lab UI tokens

## Goal

AnyPlay looks like a Belay Lab UI application: the same surfaces, text colors, status colors, radii, spacing and state rules, so it reads the same as the other control-room tools.

## Design

- Replace the color, type, spacing and radius tokens in `theme.rs` and the `DESIGN.md` front matter with the dark values of revision section H (Belay Lab UI at commit `ed309eca7de6`, density 2). Keep the token names Belay uses (`surface-base`, `text-muted`, `status-warn`, `lamp-error` and so on). Meter colors and the picture surround stay as `ap-` app tokens.
- One accent: the accent is for focus and items selected to act on. Change the selected tab, selected meter mode, latched buttons and segments, the open SPEED menu and the L and R monitor marks to the neutral `current` and `latch` styles.
- Status colors: today's amber becomes `status-warn` (#f5d60a) and red becomes `status-error` (#ff7b7f). Add `status-idle`, `status-info` and the `lamp-*` colors.
- Buttons get the 1 px `edge` outline and 8 px radius. Panels and overlays get the 1 px `edge-hard` rim and 10 px radius, and overlays get the kit shadow. The scroll bar becomes 10 px with a 3 px inset.
- Controls of 40 px become 36 px (`control-h`). The 64 px controls stay as `ap-transport-h`. Spacing moves to the Belay scale as section H maps it.
- Update `docs/design/mock.html` and `docs/design/mock-revised.html` colors to the same values, and the contrast test to the new pairs.
- No region moves and no behavior change. Control heights and spacing change to the Belay sizes, and tests that assert those pixels change with them. Tickets 075 to 089 build on these tokens.

The target is revision section H in `docs/design/ux-revision.md`. Belay sources: https://raw.githubusercontent.com/belaylab/ui/refs/heads/main/llms.txt, `GUIDE.md` and `css/bl.tokens.css` in https://github.com/belaylab/ui.

## Owns

- `crates/ui/src/theme.rs`, `DESIGN.md` (front matter, Colors, Typography, Shapes, the selection and dark cockpit rules)
- `crates/ui/src/widgets/` (button, menu, scroll bar styling only), the panels that paint a selected state with the accent (style only)
- `docs/design/mock.html`, `docs/design/mock-revised.html` (color variables), `crates/ui/tests/theme.rs`
- `AGENTS.md`, the "UI text and colour" section: rewrite the cyan and amber rule to the Belay roles (accent for focus and items selected to act on, neutral location and values, warn yellow, error red)
- Any file under `crates/` for the token renames, and any test whose pixel values change with the 36 px controls and the Belay spacing. This ticket runs alone, so the wide list is safe.

## Depends on

Nothing. It lands first, before 075.

## Parallel with

Nothing. Every later ticket reads its tokens.

## Acceptance tests

- `theme_matches_design_md`
- `theme_uses_belay_dark_values`
- `text_pairs_meet_contrast_minimums`
- `selected_tab_is_neutral_not_accent`
- `latched_button_uses_latch_fill`
- `focus_ring_uses_accent`
- `controls_have_8_px_radius`
- `overlays_have_rim_and_10_px_radius`

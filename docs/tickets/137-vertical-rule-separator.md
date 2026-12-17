# 137 Use a vertical rule as the separator

## Goal

Separators read as dividers, not as bullets.

## Design

- Everywhere the UI joins parts with a middle dot (`·`, `labels::SEPARATOR`, and the literal ones in `labels.rs`, `info.rs` and the format strings), show a thin vertical rule instead. Examples: the top bar file line (`MP4 · 00:00:05 · 183.0 KB`), the live frame rate (`25 fps · 25.0`), TRACK, LOUDNESS, INTEGRATED, the HDR line, the timeline tips, the alarm list and the about line.
- Draw it as a 1 px line in `edge` (or `text-muted` if `edge` is too faint on the panels), about the cap height of the text, with 6 px of space each side, so it does not depend on a font glyph. A `widgets::rule_separated(ui, parts)` helper (or a `Separator` token in a label layout) keeps it in one place. Where text goes into a single string that cannot hold a drawn rule (hover text, copied text), use `│` (U+2502) only if the bundled font has it; check the font and record the result.
- Add a token for the rule width and spacing to `theme.rs` and `DESIGN.md` (the operator, design owner, asked for this).
- The `labels_use_approved_words` test keeps passing.

Source: operator feedback of 2026-12-16: "Swap the centered dot icon for a vert rule throughout the ui." Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/labels.rs` (the separator and the strings that hold it), `crates/ui/src/widgets/` (the helper)
- Every panel that joins with the separator: `top_bar.rs`, `fact_strip.rs`, `timeline.rs` (tips only), `video_tab.rs`, `alarm_sidebar.rs`, `loudness.rs`, `audio_tab.rs`
- `crates/app/src/info.rs` (the joined strings)
- `crates/ui/src/theme.rs`, `DESIGN.md` (the rule token only)

## Depends on

135 and 136 (they edit `labels.rs` and `timeline.rs`), 131 (fact strip and labels). Start after they land.

## Acceptance tests

- `no_middle_dot_left_in_labels_or_panels`
- `top_bar_file_line_uses_rules`
- `fact_strip_rate_uses_a_rule`
- `rule_uses_the_theme_token`
- `copied_text_has_no_middle_dot`

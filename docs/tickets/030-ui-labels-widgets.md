# 030 UI: label table and base widgets

## Goal

Put every label of SPEC sections 7 and 9 in one table, check its words, and build the button variants of DESIGN.md.

## Owns

- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt`
- `crates/ui/src/widgets/button.rs`, `crates/ui/src/widgets/mod.rs`
- `crates/ui/tests/labels.rs`, `crates/ui/tests/button.rs`

## Depends on

028, 029

## Parallel with

non-UI tickets.

## Acceptance tests

- `labels_use_approved_words`: Every word of every label is in `approved_words.txt`. Units and numbers are exempt.
- `labels_are_uppercase_and_short`: Button labels are uppercase and at most 24 characters.
- `labels_one_word_one_meaning`: No label uses a word from the "Not used for this" column of SPEC 7.13.
- `no_string_literals_in_panels`: A scan of `crates/ui/src` finds user-visible string literals only in `labels.rs`.
- `button_sizes`: Default, compact and transport buttons have the heights of the theme, measured in an egui_kittest harness.
- `button_states`: Hover, pressed, selected, focus and disabled render with the token colors. Selected uses cyan text.
- `button_acts_on_press`: The action fires on pointer down, not on release.
- `button_has_key_hint`: Hover text shows the key.

## Notes

- Write the full label table now, from the spec, so that later UI tickets do not edit `labels.rs`. A later ticket that needs a new label adds it in its own commit and updates SPEC 7 or 9 too.

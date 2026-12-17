# 075 Add the fit rule for labels and menus

## Goal

No label that AnyPlay writes is cut. Controls and menus take their width from their text.

## Design

- A helper sizes a control from its longest label, and a menu from its widest row, up to 480 px.
- Names from outside AnyPlay (device names) wrap to a second line and the row grows.
- The ellipsis path stays only for the file name in the top bar, which cuts in the middle. The FILE tab shows it in full after ticket 077.
- Revision section D, complaint 3.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/widgets/` (button, menu, the elide helper)
- `crates/ui/src/theme.rs`, `DESIGN.md` (the long-label rule and its tokens)

## Depends on

090, for the Belay Lab UI sizes and colors.

## Parallel with

076, 077, 078. Each of those uses the helper; rebase on conflicts in `widgets/`.

## Acceptance tests

- `no_label_elides_at_min_window`
- `menu_is_as_wide_as_its_longest_row`
- `device_name_wraps_in_menu`
- `file_name_cuts_in_the_middle`

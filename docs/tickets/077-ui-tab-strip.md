# 077 Draw the tabs as a strip

## Goal

FILE, VIDEO, AUDIO, COLOR and METADATA always show in full, down to the minimum right column.

## Design

- Tabs are a 40 px strip with a 1 px divider under it. Each tab is as wide as its label plus 10 px each side, and the spare width is shared. The selected tab has `current` (white) text and a 2 px `current` line on its bottom edge, not the accent (revision section H, rule 1).
- The right column minimum goes from 400 to 440 px.
- FILE is disabled in live mode. The FILE tab gains a NAME row with the full file name.
- Revision section C, Right column, Tabs.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/tabs.rs`, `crates/ui/src/panels/file_tab.rs`
- `crates/ui/src/shell.rs` (column minimum only)
- `crates/ui/src/theme.rs`, `DESIGN.md` (`tab`, `right-column-min`), `docs/SPEC.md` 7.8
- `crates/ui/src/labels.rs` (NAME)

## Depends on

075.

## Parallel with

076, 078.

## Acceptance tests

- `tab_labels_fit_at_min_column`
- `selected_tab_has_current_line`
- `file_tab_is_disabled_in_live_mode`
- `file_tab_shows_full_name`

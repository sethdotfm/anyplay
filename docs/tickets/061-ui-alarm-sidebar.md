# 061 Move the alarms to a sidebar

## Goal

Alarms (the annunciators of SPEC 7.4) show in a vertical sidebar on the left of the picture, not in a strip across the top. The operator sees every active alarm at once with no "+n MORE" list.

## Design

- The sidebar is a column between the window's left edge and the picture, under the top bar, down to the top of the timeline band. The picture area gets narrower; the timeline and transport keep the full left width.
- Width: a new token `ALARM_SIDEBAR_WIDTH` (start at 168 px). With no alarm the sidebar stays and shows "NO ALARM" in disabled text, so the picture does not jump.
- One alarm per row, newest at the top. A row has the level colour bar on its left edge, the label, and the time of the first occurrence when it has one. Amber and red keep their text labels (dark cockpit).
- A press on a row goes to its evidence, as the strip does now. When the rows do not fit, the column scrolls.

## Owns

- `crates/ui/src/panels/fault_strip.rs` (becomes the sidebar; rename to `alarm_sidebar.rs`)
- `crates/ui/src/shell.rs` (`Regions`: a new `alarms` rect)
- `crates/ui/src/panels/top_bar.rs` (remove the strip from the top bar)
- `crates/ui/src/theme.rs` and `DESIGN.md` (the sidebar tokens and section), `docs/design/mock.html`
- `docs/SPEC.md` sections 7.2 and 7.4
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (additive)

## Depends on

Nothing.

## Parallel with

062 also edits alarm code. Land 061 first or rebase.

## Acceptance tests

- `regions_have_alarm_sidebar_left_of_picture`
- `alarm_sidebar_lists_every_alarm`: 12 alarms give 12 rows and no "+n MORE".
- `alarm_sidebar_newest_first`
- `alarm_row_press_seeks_to_first_time` and `alarm_row_press_opens_tab`
- `alarm_sidebar_empty_shows_no_alarm`
- `top_bar_has_no_fault_strip`
- `theme_matches_design_md` still passes with the new tokens.

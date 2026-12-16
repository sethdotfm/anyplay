# 083 Show the alarm sidebar as a ranked record

## Goal

The sidebar lists every alarm that happened, worst first, with its data and its time, and a press goes there.

## Design

- The sidebar keeps 168 px and shows NO ALARM when nothing has happened, so the picture does not move.
- One entry for each kind and channel set, with up to five lines: kind, data, count ("3 TIMES, FIRST"), time, and "TO" for a range. An active fault reads "FROM".
- Order: warnings, then cautions; in a level, whole-file states first, then by first time.
- A press on an entry moves the playhead to the start of the first occurrence; a whole-file state opens its tab. Entries stay until RESET or the next open (NO SIGNAL and TRUE PEAK no longer clear themselves). The list scrolls.
- Revision section C, Alarm sidebar.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/panels/alarm_sidebar.rs`
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (TIMES, FIRST, FROM, TO)
- `crates/ui/src/theme.rs`, `DESIGN.md` (annunciator entry), `docs/SPEC.md` 7.4 and 9 (clear rule)

## Depends on

082.

## Parallel with

084 (hover link; both read the shared hovered-event value).

## Acceptance tests

- `sidebar_lists_only_alarms_that_happened`
- `sidebar_keeps_its_width_with_no_alarm`
- `warnings_rank_above_cautions`
- `entries_in_a_level_rank_by_first_time`
- `repeat_fault_adds_a_count_not_an_entry`
- `entry_shows_range_for_a_fault_that_spans_frames`
- `entry_press_goes_to_first_start`
- `entry_stays_after_level_returns`
- `sidebar_scrolls_when_entries_do_not_fit`

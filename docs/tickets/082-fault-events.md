# 082 Record faults as events with ranges

## Goal

Every fault is one event with a kind, its data and a time or a time range, so the sidebar and the timeline can show the same thing.

## Design

- A fault event has a kind, a level, its data (channel, peak, frame count), a start and an optional end.
- Clip, true peak, no signal, dropped frames and decode error produce events. Adjacent frames of one fault join into one range. A fault that is still active has no end.
- The view model holds occurrences grouped by kind and channel set, with a count and the first time.
- Times are file timecode, or time from zero when the file has none.
- This ticket changes the model and the producers only. 083 and 084 draw it.
- Revision section C, Alarm sidebar and Timeline band, principle 6.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/meters/src/` (clip, true peak, no signal detection)
- `crates/player/src/` (dropped frames, decode errors)
- `crates/ui/src/model.rs` (event and occurrence types), `crates/app/src/` (fault collection)
- `docs/SPEC.md` 9

## Depends on

Nothing.

## Parallel with

080, 081. 083 and 084 depend on it.

## Acceptance tests

- `clip_on_adjacent_frames_is_one_range`
- `fault_event_has_kind_data_and_time`
- `open_fault_has_no_end`
- `occurrences_group_by_kind_and_channel`

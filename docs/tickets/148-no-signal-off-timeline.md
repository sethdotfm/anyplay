# 148 Keep audio NO SIGNAL on the meters only

## Goal

A silent audio channel shows NO SIGNAL on its meter, as now, and nowhere else. The timeline and the alarm sidebar list only faults that are worth a look.

## What the operator sees

A file with silent stretches on CH 1 and CH 2 fills the timeline with a yellow NO SIGNAL bar, and the sidebar opens with two NO SIGNAL entries above the faults that matter. Silence is normal in many files (a background loop, a video-only deliverable with a bed track), so these events are noise.

The timeline hover in the same photo lists each range twice (CH 1 00:00:00:11 to 00:00:03:17, then CH 1 00:00:00:11 to 00:00:03:19). The ranges come back on each loop or seek and are not merged. Removing the events ends this, but check whether CLIP has the same doubling.

## Design

- Audio NO SIGNAL (`MeterEventKind::NoSignal`, `EventKind::NoSignal`, `FaultKind::ChNoSignal`) makes no event: no timeline mark, no sidebar entry, no annunciator.
- The meter and the AUDIO tab keep their NO SIGNAL state (SPEC section 9).
- Stream NO SIGNAL (`EventKind::StreamNoSignal`) stays. A stream that stops is a fault of the input.
- Update SPEC section 7: the fault table row for CH n NO SIGNAL, and the sentence that lists the faults with a place in time.

Open point for the operator: this ticket also takes it out of the sidebar, as "just on the meters" reads. If the sidebar should keep it, drop that part.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/audio.rs`, `crates/app/src/faults.rs` (stop making the event and the fault)
- `crates/ui/src/panels/alarm_sidebar.rs`, `crates/ui/src/panels/timeline.rs` (only if they need a change after the above)
- `docs/SPEC.md` section 7

## Depends on

Nothing.

## Parallel with

146, 149. 147 also edits `alarm_sidebar.rs`.

## Acceptance tests

- `silent_channel_makes_no_timeline_event`
- `silent_channel_makes_no_sidebar_entry`
- `silent_channel_meter_still_shows_no_signal`
- `stream_no_signal_is_still_an_event`
- `a_loop_does_not_double_the_clip_ranges`

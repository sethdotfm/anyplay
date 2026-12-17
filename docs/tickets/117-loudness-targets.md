# 117 Add loudness targets

## Goal

The operator picks a delivery target, and the meters, the readout and the graph show it and warn when the file is outside it.

## Design

- A LOUDNESS TARGET select in the SETTINGS panel: EBU R128 (-23 LUFS, -1 dBTP), ATSC A/85 (-24 LKFS, -2 dBTP), STREAMING -14 LUFS and STREAMING -16 LUFS (-1 dBTP each), and CUSTOM (integrated target, tolerance, true peak limit). Default: NONE, so nothing changes for an operator who sets nothing.
- Show the target and the limit as marks on the existing meters and loudness readout, and as reference lines on the audio-over-time plot of ticket 112.
- An integrated value outside the tolerance, or a true peak over the limit, is a caution (amber, with a text label) on the readout and an event on the timeline (ticket 082 events).
- Tolerance defaults: R128 +/- 1 LU, A/85 +/- 2 LU, streaming +/- 1 LU. No new panels.

Source: operator feedback of 2026-12-16 (spec 23). The GUI is full: this ticket adds no permanent bar, row or panel. New views go in the right-column drawer as a tab or a toggled overlay, and settings go in the SETTINGS panel. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/meters/src/targets.rs` (new, pure: presets and checks)
- `crates/ui/src/panels/loudness.rs`, `crates/ui/src/panels/meters.rs` (marks)
- `crates/ui/src/panels/settings.rs`, `crates/app/src/settings.rs`
- `crates/app/src/faults.rs` (event)
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `docs/SPEC.md` 6.2, 7.6

## Depends on

095 (settings and meters files), 112 (audio-over-time plot).

## Parallel with

116, 118, 119.

## Acceptance tests

- `target_presets_have_the_published_values`
- `custom_target_takes_integrated_tolerance_and_limit`
- `integrated_inside_tolerance_is_ok`
- `integrated_outside_tolerance_is_a_caution_with_a_label`
- `true_peak_over_the_limit_is_a_caution`
- `target_mark_shows_on_the_loudness_readout`
- `target_marks_show_on_the_meter_scale`
- `target_line_shows_on_the_audio_over_time_plot`
- `out_of_target_adds_a_timeline_event`
- `no_target_changes_nothing`
- `loudness_target_is_saved_and_loaded`

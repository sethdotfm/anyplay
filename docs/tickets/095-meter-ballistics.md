# 095 Add a meter ballistics setting

## Goal

The operator picks how the meter bars move: digital peak (today), VU, PPM Type I (DIN) or PPM Type II (BBC and EBU).

## Design

- Add a BALLISTICS select to the settings panel. Default: DIGITAL PEAK (instant rise, 20 dB/s fall, 2 s hold, as `crates/meters/src/model.rs` has now).
- VU (IEC 60268-17): 300 ms integration, reaches 99% in 300 ms, return at the same rate.
- PPM Type I DIN 45406 (IEC 60268-10 Type I): 10 ms integration time, falls 20 dB in 1.5 s.
- PPM Type II BBC and EBU (IEC 60268-10 Type IIb): 10 ms integration time, falls 24 dB in 2.8 s.
- The ballistics shape only the bar. Peak hold, CLIP and TRUE PEAK stay sample-true, and the file's recorded values do not change. Every model is a pure function of the previous value, the new peak and the time step, so a test needs no audio.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/meters/src/model.rs`
- `crates/ui/src/panels/settings.rs` (the select)
- `crates/app/src/settings.rs`
- `crates/ui/src/labels.rs`, `docs/SPEC.md` 6 and 12

## Depends on

094.

## Parallel with

096.

## Acceptance tests

- `digital_peak_rises_instantly_and_falls_20_db_per_s`
- `vu_reaches_99_percent_in_300_ms`
- `vu_returns_at_the_same_rate`
- `ppm_type_1_falls_20_db_in_1_5_s`
- `ppm_type_2_falls_24_db_in_2_8_s`
- `ppm_integrates_over_10_ms`
- `ballistics_do_not_change_hold_or_clip`
- `ballistics_setting_is_saved_and_loaded`

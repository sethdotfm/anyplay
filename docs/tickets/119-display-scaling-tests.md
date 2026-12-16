# 119 Test the layout at four display scales

## Goal

The main window has no clipped label and no control off screen at 100%, 125%, 150% and 200% display scaling.

## Design

- egui_kittest layout tests at `pixels_per_point` 1.0, 1.25, 1.5 and 2.0, for the main window at 1280x720 and at 1920x1080. For each state of the window (empty, file open, live) check: no label is cut by its rect (use the fit rule of 075), and no control lies outside the window.
- Windows CI: a check that the app starts at 150% scaling, if it can be scripted (set `ANYPLAY_TEST_SCALE` or the egui option and open the window, then close it). If it cannot be scripted on the runner, record why in the PR and keep the kittest tests.
- Fix what the tests show, in the files that own the problem, one small commit each, and list them in the PR. Old hardware is out of scope.

Source: operator feedback of 2026-12-16 (spec 23). The GUI is full: this ticket adds no permanent bar, row or panel. New views go in the right-column drawer as a tab or a toggled overlay, and settings go in the SETTINGS panel. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/tests/scaling.rs` (new)
- `crates/ui/src/` (fixes the tests show)
- `crates/app/tests/` (start at 150%), `.github/workflows/ci.yml`

## Depends on

Nothing. Best last in its area, after the layout tickets of S3, S5 and S10 merge.

## Parallel with

116, 117, 118.

## Acceptance tests

- `main_window_has_no_clipped_label_at_scale_1_0`
- `main_window_has_no_clipped_label_at_scale_1_25`
- `main_window_has_no_clipped_label_at_scale_1_5`
- `main_window_has_no_clipped_label_at_scale_2_0`
- `no_control_is_off_screen_at_1280x720_for_every_scale`
- `no_control_is_off_screen_at_1920x1080_for_every_scale`
- `live_and_empty_states_fit_at_every_scale`
- `app_starts_at_150_percent_scaling` (long)

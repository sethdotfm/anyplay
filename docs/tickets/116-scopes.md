# 116 Add the scopes in a drawer tab

## Goal

The operator sees a waveform, a vectorscope and a histogram of the displayed frame in a SCOPES tab, and can show one as a small overlay on the picture.

## Design

- A SCOPES tab in the right-column drawer. No new permanent panel. An option in the tab shows one scope as a small overlay on the picture, toggled from the tab or by a key.
- Waveform: luma, with RGB parade as a mode. Vectorscope: 75% and 100% targets and a skin tone line. Histogram.
- The scopes read the frame that is displayed. They follow the color matrix and range from the probe (and the LUT, if one is active, per ticket 104: scopes show the picture the operator sees).
- Scales: IRE and code values, with labeled axes and units on every scope.
- Cost: draw on the GPU, or downscale the frame before the scope, so that playback at 4K keeps its frame rate. The scope work runs only while the tab or the overlay is visible. Add a bench budget to SPEC section 11 and a `cargo xtask bench` case (the cloud runner cannot measure it; the PR says so).

Source: operator feedback of 2026-12-16 (spec 23). The GUI is full: this ticket adds no permanent bar, row or panel. New views go in the right-column drawer as a tab or a toggled overlay, and settings go in the SETTINGS panel. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/scopes/` (new package `anyplay-scopes`: scope math and binning, no libmpv dependency)
- `crates/player/src/` (frame readback or GPU pass)
- `crates/ui/src/panels/scopes_tab.rs`, `crates/ui/src/panels/picture.rs` (overlay)
- `crates/ui/src/labels.rs`, `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/SPEC.md`, `xtask/src/bench*`

## Depends on

101 (picture file), 104 (LUT-aware scopes).

## Parallel with

117, 118, 119 touch other files.

## Acceptance tests

- `waveform_bins_a_ramp_to_a_diagonal`
- `waveform_luma_uses_the_probe_matrix`
- `waveform_parade_splits_r_g_b`
- `vectorscope_puts_pure_red_at_the_red_target`
- `vectorscope_marks_75_and_100_percent_targets`
- `vectorscope_draws_the_skin_tone_line`
- `histogram_counts_every_pixel_once`
- `scopes_use_limited_range_scale_for_limited_input`
- `scopes_axes_have_labels_and_units`
- `scopes_tab_is_a_drawer_tab_not_a_new_panel`
- `scope_overlay_toggles_on_the_picture`
- `scopes_do_no_work_while_hidden`
- `scope_4k_playback_keeps_its_frame_rate` (long)

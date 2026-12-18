# 150 Add a color mode to the scopes and make them readable in light mode

## Goal

The operator can read every scope in both themes, and can switch the traces between COLOR and the present grey (MONO).

## What the operator sees

In light mode the scopes are near impossible to see. The scope body fills with `surface-base` (light grey in light mode), and the trace is `AP_METER_HOLD` (`#d6d6d6`) with alpha from 70 to 255 (`theme::scope_trace`). That is light grey on light grey.

## Design

- The plot area of every scope is a dark well in both themes, as on a hardware scope: a new token `ap-scope-well` (near black) with its own grid and caption colors (`ap-scope-grid`, `ap-scope-text`) that keep their contrast on it. The frame, rim and strip around it follow the theme. Add the tokens to `DESIGN.md` and `theme.rs` in one commit; the design owner asked for this change (operator feedback of 2026-12-17).
- A COLOR / MONO segment in the scope header picks the trace mode. MONO is the present grey trace. COLOR:
  - WAVEFORM: each trace point takes the mean color of the picture pixels that fell in its bin, at the bin's brightness.
  - PARADE: the R, G and B parts trace in red, green and blue.
  - VECTOR: each point takes the hue of its position (the Cb, Cr angle).
  - HISTOGRAM: the R, G and B strips fill in their color, LUMA in grey.
- The mode is one choice for all scopes and is not saved, like the scope choice (SPEC 7.16).
- COLOR needs a color sum per waveform bin. Keep the 4 ms budget of SPEC section 13 for a UHD frame (the frame is reduced to 480 x 270 first).
- The trace colors are `ap-` tokens, not the status colors: red and yellow traces must not read as a warning.
- Update SPEC 7.16.

Source: operator feedback of 2026-12-17. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/ui/src/panels/scopes_tab.rs`
- `crates/ui/src/theme.rs`, `DESIGN.md` (scope tokens only)
- The scope binning code in `crates/app` (the color sums), `crates/ui/src/model.rs` (`ScopesView` mode)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (append only)
- `docs/SPEC.md` 7.16

## Depends on

Nothing.

## Parallel with

153. Before 151 and 152, which also edit the scope panels.

## Acceptance tests

- `scope_well_is_dark_in_light_mode` (contrast of trace on well at least 4.5:1 in both themes)
- `mono_trace_is_the_present_grey`
- `color_parade_traces_red_green_blue`
- `color_waveform_bin_takes_the_mean_pixel_color`
- `color_vector_point_takes_its_hue`
- `scope_mode_is_not_saved`
- `scope_update_uhd_under_4ms` (bench, both modes)

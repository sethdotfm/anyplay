# 118 Show the picture geometry and find the active picture

## Goal

The picture has the right aspect, the operator sees the field order and the SAR and DAR, and ANALYZE finds letterbox and pillarbox bars.

## Design

- Read SAR (PAR) and DAR from the probe and display with the correct aspect, including anamorphic files.
- Show the field order (progressive, TFF, BFF) and SAR and DAR in the VIDEO tab and in the fact strip. Caution (amber, with a text label) when the container's and the stream's aspect or field order disagree.
- Letterbox and pillarbox detection: `cropdetect` over a few frames runs as part of ANALYZE (an `anyplay-jobs` job, cancellable) and reports the active picture area in the VIDEO tab. The filter goes in the FFmpeg whitelist (ticket 091 owns `versions.toml`; ask S1 through the spec issue, or the filter is already there if 091 builds in every native filter).
- Optional safe-area and aspect guides go on the picture overlay toggles. No new bar or row.

Source: operator feedback of 2026-12-16 (spec 23). The GUI is full: this ticket adds no permanent bar, row or panel. New views go in the right-column drawer as a tab or a toggled overlay, and settings go in the SETTINGS panel. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/probe/src/` (SAR, DAR, field order, cropdetect parse)
- `crates/ui/src/panels/video_tab.rs`, `crates/ui/src/panels/fact_strip.rs`
- `crates/app/src/measure.rs` (the cropdetect step)
- `crates/player/src/` (display aspect)
- `crates/ui/src/panels/picture.rs` (guides)
- `crates/ui/src/labels.rs`, `docs/SPEC.md` 7.2, 7.8

## Depends on

101 (picture file), 091 (filters).

## Parallel with

116, 117, 119.

## Acceptance tests

- `probe_reads_sar_and_dar`
- `anamorphic_file_displays_with_the_dar_aspect`
- `square_pixel_file_displays_unchanged`
- `field_order_shows_progressive_tff_or_bff`
- `video_tab_shows_sar_dar_and_field_order`
- `fact_strip_shows_dar`
- `container_and_stream_aspect_mismatch_is_a_caution`
- `container_and_stream_field_order_mismatch_is_a_caution`
- `cropdetect_output_parses_to_a_rectangle`
- `analyze_reports_the_active_picture_area`
- `safe_area_guides_toggle_on_the_picture`
- `letterboxed_sample_reports_its_bars` (long)

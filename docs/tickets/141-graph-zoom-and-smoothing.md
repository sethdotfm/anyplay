# 141 Zoom the analyze graphs and smooth their lines

## Goal

The operator can look closely at part of an analyze graph, and the lines read as a trend instead of noise.

## Design

Operator feedback of 2026-12-16: "Enable pinching/zooming on graphs, add optional smoothing, default to a mild smoothing."

Applies to every graph drawn by `widgets/graph.rs`: the bit rate graph (FILE tab), and the sample peak and momentary loudness graphs (AUDIO tab).

Zoom:
- The time axis only. The value axis keeps its fixed scale, so a level reads the same at any zoom.
- The wheel and a trackpad pinch zoom around the pointer, as on the picture (SPEC 7.1): from the whole file down to about 2 s across the graph, or 20 points, whichever is wider.
- While zoomed, a drag pans along time and stops at the ends of the file. A double click goes back to the whole file.
- The graphs of one tab share one time window, so they stay lined up under the hover cursor (112).
- A zoomed graph shows the visible time range as text in the corner (for example `00:01:10 – 00:01:40`), in `text-muted`.
- The zoom resets when a file opens or closes and is not saved.
- When zoomed in, draw the stored points, not a thinned copy. If the scan keeps only `MAX_SERIES_POINTS` (4000), the zoom stops where one point is wider than 4 px, so it never shows blocks the data doesn't have.

Smoothing:
- A segment control in each graph tab's header: OFF, LOW, HIGH. MILD is not used because the label words must be approved; pick approved words and record them in `labels.rs`. The default is the low setting.
- Smoothing is a centered moving average over a time window: low is about 1 s, high about 5 s. It skips NaN gaps and never fills across a gap.
- Smoothing changes only the drawn line. The stats box under the hover cursor, the minimum, mean and maximum rows, the peak marks, and any fault come from the raw values. A peak must never be hidden: draw the raw maximum of each pixel column as a faint line under the smoothed one, or say in the ticket report why that was not needed.
- The setting is saved in the settings file (`crates/app/src/settings.rs`) and applies to all graphs.

## Owns

- `crates/ui/src/widgets/graph.rs`
- `crates/ui/src/panels/audio_tab.rs`, `crates/ui/src/panels/file_tab.rs` (the graph headers only)
- `crates/ui/src/model.rs` (the smoothing setting and zoom state only)
- `crates/ui/src/labels.rs`, `crates/ui/approved_words.txt` (new labels only)
- `crates/app/src/settings.rs` (the smoothing setting only)
- `docs/SPEC.md` (the graph lines in 7.x and section 8)

134 is editing `panels/loudness.rs` and `panels/meters.rs`; this ticket does not touch them.

## Acceptance tests

- `graph_wheel_zooms_time_around_the_pointer`
- `graph_pinch_zooms_like_the_wheel`
- `graph_drag_pans_and_stops_at_the_file_ends`
- `graph_double_click_shows_the_whole_file`
- `graphs_in_one_tab_share_the_time_window`
- `zoomed_graph_shows_its_time_range`
- `smoothing_defaults_to_low`
- `smoothing_never_crosses_a_gap`
- `smoothing_leaves_stats_and_peaks_raw`
- `smoothing_setting_is_saved`

# 035 UI: tab bar, FILE tab and MEASURE FILE

## Goal

Draw the tab bar, the FILE tab fields, the MEASURE FILE button with progress and CANCEL, and the packet scan results with the bit rate graph (SPEC 7.8, 8).

## Owns

- `crates/ui/src/panels/tabs.rs`, `crates/ui/src/panels/file_tab.rs`, `crates/ui/src/widgets/readout_table.rs`, `crates/ui/src/widgets/graph.rs`
- `crates/ui/tests/file_tab.rs`

## Depends on

031

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `tabs_switch`: A press on each of the five tab buttons shows that tab. `Action::ShowTab` from outside does the same.
- `file_tab_fields`: Every FILE field of SPEC 7.8 is present with its unit.
- `file_tab_not_in_header`: A `None` bit rate shows "NOT IN HEADER", not 0 and not blank.
- `measure_button_starts`: MEASURE FILE returns `Action::MeasureFile`.
- `measure_progress_and_cancel`: With jobs at 40%, the button's place shows "40 %" and CANCEL, which returns `Action::CancelMeasure`.
- `measure_results_labelled`: Packet scan results show under the caption "MEASURED" with units.
- `measure_failed`: A failed job shows "MEASUREMENT FAILED" and the error line in the warning style.
- `measure_hidden_in_live`: The live model has no MEASURE FILE button.
- `graph_draws_partial_results`: The graph draws with half of the buckets present and uses grey tokens only.
- `readout_table_layout`: Field names use the secondary text token, values are right-aligned in the mono font.

## Notes

- `readout_table.rs` is shared with tickets 036, 037 and 038. They use it and do not edit it.

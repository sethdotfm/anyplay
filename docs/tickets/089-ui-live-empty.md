# 089 Clean live mode and the empty state

## Goal

Live mode and the empty state show only what is true and what works.

## Design

- Live mode draws no transport buttons, shows TIME SINCE OPEN as HH:MM:SS, has no range, and opens its lists above the band.
- The empty state keeps the regions in place: OPEN FILE and OPEN CAMERA with the help line and the version, fact cells "--" in disabled text, NO ALARM, an empty track with no caps, a disabled transport with "--:--:--:--", a blank meter area, loudness "--", disabled tab labels.
- When this ticket lands, replace `docs/design/mock.html` with `mock-revised.html` and update the meters test that reads the scale from the mock.
- Revision section C, Empty state, and SPEC 5.3.

The target is `docs/design/ux-revision.md` and its render `docs/design/mock-revised.html`. Move your part of it into `DESIGN.md`, `docs/SPEC.md`, `theme.rs` and the labels in the same commit.

## Owns

- `crates/ui/src/empty.rs`, `crates/ui/src/panels/live_bar.rs`, `crates/ui/src/panels/transport.rs` (live only)
- `docs/design/mock.html`, `docs/design/mock-revised.html`, `DESIGN.md`, `docs/SPEC.md` 5.3

## Depends on

085 and 088 (they change the same regions).

## Parallel with

Nothing; it is the last ticket.

## Acceptance tests

- `live_mode_draws_no_transport_buttons`
- `live_readout_has_no_frame_field`
- `live_list_opens_above_the_band`
- `empty_state_has_no_meter_note`
- `empty_fact_cells_show_no_value`

# 036 UI: VIDEO and AUDIO tabs

## Goal

Draw the VIDEO and AUDIO tabs (SPEC 7.8).

## Owns

- `crates/ui/src/panels/video_tab.rs`, `crates/ui/src/panels/audio_tab.rs`
- `crates/ui/tests/video_audio_tabs.rs`

## Depends on

031, 035

## Parallel with

every other UI ticket from 032 to 041, and all non-UI tickets.

## Acceptance tests

- `video_tab_fields`: Every VIDEO field is present with its unit, for one and for two video tracks.
- `video_tab_vfr_likely`: The VFR-likely model shows "VFR LIKELY" in the caution style. After a scan result it shows the measured fact.
- `video_tab_dropped_frames`: A count above 0 uses the caution style. 0 is grey.
- `audio_tab_16_tracks`: 16 mono tracks list without overlap and the tab scrolls.
- `audio_tab_measured_values`: After a loudness scan, each channel shows its whole-file peak and each source its loudness values under "MEASURED".
- `audio_tab_units`: Hz, bit, dBFS, LUFS, LU and dBTP units are present.

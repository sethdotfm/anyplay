# 001 Spike: prove the three risky designs on macOS

## Goal

Prove or reject, with throwaway code, the designs that the rest of the plan stands on. Record what happened. Nothing from the spike ships.

## Owns

- `spike/` (throwaway crate, not a workspace member)
- `docs/spikes/001-results.md`
- Status lines of ADRs 0002, 0003, 0004 and 0011

## Depends on

Nothing.

## Parallel with

002, 006, 008, 009, 010, 012, 015, 016, 024, 028, 029.

## Acceptance tests

- `spike_render`: An eframe window with the glow backend shows `spike/media/test.mov` through libmpv's render API inside an egui `PaintCallback`, with an egui button drawn over it. Record: does egui's GL state survive, frame pacing at 60 fps, CPU when stopped. If it fails, try the FBO texture fallback of ADR 0003 and record that.
- `spike_tap_16_mono`: A file with 16 mono tracks (one silent, one at -20 dBFS sine) plays with the graph of ADR 0004. The pipe gives peak and RMS for all 16 channels for every audio frame. Record the answers to every question in ADR 0004 under "What the spike must answer", and the CPU cost against plain playback.
- `spike_tap_32`: The same with `audio32.mov` (32 channels). Record CPU and any sync drift over 5 minutes.
- `spike_tap_monitor`: A change of the `af` pan filter (solo channel 5) during playback. Record the audio gap in ms and whether per-track loudness kept its state.
- `spike_uvc_open`: A UVC camera opens through libmpv on the Mac. Record the exact URL and options that work, by name and by index, with and without a paired audio input, and the picture latency by eye.
- `spike_drop_pointer`: Record whether egui reports a pointer position while a file drag hovers over the window.
- `spike_heavy_file`: UHD 60 fps 10-bit HEVC and UHD ProRes 422 HQ play with software decode. Record dropped frames and RSS.

## Notes

- The results file has one section for each test with: result (works, works with change, rejected), the exact mpv options, numbers, and what the tickets must change.
- If the tap is rejected, update ADR 0004 to the fallback and note the tickets that change (017, 018, 022, 044) in the results file.
- The spike uses a libmpv and ffmpeg from Homebrew. It does not wait for ticket 003.

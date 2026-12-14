# 016 Meters: meter model

## Goal

Turn a stream of `TapFrame` values and the current audio position into what the UI draws: peak bar with fall, RMS over 300 ms, peak hold for 2 s, highest peak, no-signal and clip states with their times.

## Owns

- `crates/meters/src/model.rs`

## Depends on

002

## Parallel with

all pure-logic tickets.

## Acceptance tests

- `model_sine_levels`: Frames of a -20 dBFS sine give peak -20.0 and RMS -23.0, within 0.1 dB.
- `model_peak_fall_rate`: After the signal stops, the bar falls 20 dB each second.
- `model_peak_hold_2s`: The hold mark stays for 2 s then follows the bar.
- `model_applies_frames_up_to_audio_pts`: Frames with pts after the audio position wait in the queue. A clip in a frame between two UI updates still sets the clip state.
- `model_no_signal_after_2s`: Below -90 dBFS for 2 s of playback sets no-signal. One frame above clears it. Stopped playback does not count toward the 2 s.
- `model_clip_at_minus_0_1`: -0.1 dBFS sets clip with the pts of the first occurrence. -0.2 does not.
- `model_reset`: Reset clears highest peaks, clips and fault times.
- `model_seek_drops_queue`: A seek drops queued frames and keeps held states.
- `model_db_to_bar_fraction`: 0, -6, -20 and -60 dBFS map to the bar positions of the scale. Below -60 maps to 0.

## Notes

- Pure code. Time comes in as an argument.

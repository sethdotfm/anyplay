# 006 Test media generator and audio files

## Goal

`cargo xtask gen-media` generates test files from lavfi sources and writes a manifest with expected values (ADR 0010). This ticket adds the generator and the audio set.

## Owns

- `xtask/src/gen_media.rs`
- `xtask/media/audio.toml` (one entry for each file: name, ffmpeg arguments, expected values)

## Depends on

002

## Parallel with

003, 005, 007 (after the generator exists), pure-logic tickets.

## Acceptance tests

- `gen_media_is_idempotent`: A second run does nothing when the manifest entry and the FFmpeg version did not change.
- `gen_media_audio_set`: The run creates: `sine_m20_stereo.mov` (1 kHz at -20 dBFS), `mono16_one_silent.mxf` (16 mono tracks, track 7 silent, each other track a different frequency and level), `multichannel_16.mov` (one 16-channel track), `surround_51.mov`, `clipped.wav` in MOV (sine driven to full scale), `ch32.mov`, `no_audio.mp4`.
- `gen_media_reference_values`: For each file the manifest in `target/test-media/manifest.json` has the per-channel peak and RMS that the generator intended, and the integrated loudness and true peak that the full FFmpeg's `ebur128` and `astats` report for the file.

## Notes

- The generator uses the full FFmpeg from the package manager (`ffmpeg` on PATH or `ANYPLAY_REF_FFMPEG`), never the trimmed build.
- Files are short (10 s) with small pictures, so the whole set stays under 300 MB and generates in under 2 minutes.

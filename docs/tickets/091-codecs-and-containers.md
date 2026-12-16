# 091 Build in every FFmpeg-native codec, container and parser

## Goal

AnyPlay plays almost any file: the build holds every decoder, demuxer and parser that FFmpeg has built in, and an unplayable stream shows a fault instead of silence.

## Design

- Replace the hand-picked allow-list in `deps/versions.toml` with "every decoder, demuxer and parser built into FFmpeg itself". Exclusions: hardware-only decoders, network protocols, devices, encoders, muxers that AnyPlay does not use, and anything that needs `--enable-nonfree`. The existing encoders and muxers for `-f null`, raw and PCM output stay.
- External libraries only where FFmpeg has no native decoder. libdav1d (AV1 software decode) is the expected one. Each external library needs a reason and a package-size check against the 45 MB deps limit and the 60 MB app target, in the commit message. If the full set is over budget, drop the rarest families and list what was dropped in the commit message and SPEC.
- `VIDEO_DECODERS` in `crates/app/src/faults.rs` follows the build. Prefer reading the decoder list from the build (`ffmpeg -decoders` at deps time, written next to `target/deps`) over a hand-kept list. Keep the test that checks they match.
- Add an audio-decoder check beside the video one: a file whose audio codec the build cannot decode raises a fault. Today a Vorbis file plays silent with no fault.
- Keep the open dialog's format list short and grouped by family (video, audio, container, still image), generated from the same build list.
- Sample matrix in `cargo xtask gen-media`, at least: VP8, VP9, AV1, MPEG-2 in TS and in PS, HEVC 10-bit, ProRes 4444, DNxHR, FFV1, HAP, Cineform, QuickTime RLE, PNG, JPEG, TIFF, DPX and EXR stills and sequences, Vorbis, Opus, DTS, TrueHD, PCM in MXF, and WAV and BWF. Cover what gen-media's FFmpeg can encode. For a decode-only format, commit a tiny fixture only if it is a few KB and freely licensed; otherwise list the format as untested in the ticket report.
- One long test plays every sample and fails if any shows CANNOT PLAY.
- Fold in the 056 DNx and 059 ProRes sets (already merged).
- One deps rebuild for the whole area. Tickets 092 and 093 change `versions.toml` too, so land all three before the deps job runs.
- DeckLink I/O is on hold: FFmpeg's decklink device needs `--enable-nonfree`, which cannot ship in a GPL build, and the operator decides the licensing first. Do not start it.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `deps/versions.toml`, `deps/` build scripts
- `crates/app/src/faults.rs`
- `crates/probe/src/` (format table)
- `crates/app/src/open_dialog.rs`
- `xtask/media/` (test media sets), `xtask/src/gen_media*`
- `docs/SPEC.md` section 2 (formats)

## Depends on

Nothing.

## Parallel with

092, 093 share `versions.toml`; do them in order in one session. Other areas are independent.

## Acceptance tests

- `video_decoders_match_versions_toml`
- `audio_decoders_match_versions_toml`
- `unsupported_audio_codec_raises_a_fault`
- `format_table_lists_only_built_decoders`
- `open_dialog_filter_follows_format_table`
- `vp9_webm_probes_and_plays` (long)
- `vp8_webm_probes_and_plays` (long)
- `av1_ivf_probes_and_plays` (long)
- `mpeg2_ts_probes_and_plays` (long)
- `mpeg2_ps_probes_and_plays` (long)
- `vorbis_ogg_has_audio_and_meters` (long)
- `dts_has_audio_and_meters` (long)
- `sample_matrix_covers_the_listed_formats`
- `every_sample_plays_without_cannot_play` (long)
- `decoder_list_is_read_from_the_build`

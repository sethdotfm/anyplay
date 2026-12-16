# 091 Add the common codecs and containers

## Goal

A recorded file in VP8, VP9, AV1, MPEG-2, Vorbis or DTS plays with picture and sound, and an unplayable stream shows a fault instead of silence.

## Design

- Add decoders vp8, vp9, av1 (see below), mpeg2video, vorbis and dts to `deps/versions.toml`. Add parsers vp9, av1, mpeg2video and vorbis, and demuxers ivf, mpegts, mpegps. WebM already opens through matroska.
- AV1: the native `av1` decoder needs a hardware decoder. Add libdav1d as the software decoder only if the package-size check allows it. The commit message gives the reason and the size change. If the size is not acceptable, ship hardware-only AV1 and say so in SPEC.
- Update `VIDEO_DECODERS` in `crates/app/src/faults.rs` to match `versions.toml` (the test `video_decoders_match_versions_toml` keeps them in step).
- Add an audio-decoder check beside the video one: a file whose audio codec the build cannot decode raises a fault. Today a Vorbis file plays silent with no fault.
- Fold in the 056 DNxHD and DNxHR set and the 059 ProRes set (already merged): add each new codec to the generated test media, one short file per codec.
- Group the supported formats in the open dialog and in SPEC by family (video, audio, container, still image) and list only what this build decodes. One source of truth: a table in `crates/probe` that the dialog filter, `faults.rs` and SPEC section 2 read.
- One deps rebuild for the whole area. Ticket 092 and 093 change `versions.toml` too, so land all three before the deps job runs.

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

# 143 Test the HAP variants and NotchLC

## Goal

The operator can open HAP, HAP Alpha, HAP Q and NotchLC files, the GPU codecs of media servers, and tests prove each one plays.

## Design

- Ticket 091 builds in every FFmpeg-native decoder, so `hap` and `notchlc` are in the build. This ticket adds what 091 lacks: a NotchLC row in the format table and samples for HAP Alpha, HAP Q and NotchLC. 091 already has `hap.mov` (plain HAP).
- HAP Alpha and HAP Q come from the reference ffmpeg's `hap` encoder, like `hap.mov`.
- FFmpeg has no NotchLC encoder. gen-media gets one file from FFmpeg's FATE sample suite (`fate-suite.ffmpeg.org`), checked by sha256. An entry with `fetch` and `sha256` takes no ffmpeg arguments and names its codec in `[file.expect]`. ADR 0010 records the exception.
- The new set joins the long test that plays every sample.
- HAP decodes to RGB. The COLOR tab shows the matrix that ffprobe reports for an RGB picture.

Source: operator request of 2026-12-17 ("Need vp9, NotchLC, and HAP support"). VP9 is in 091. Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `xtask/media/hap_notchlc.toml`
- `xtask/src/gen_media.rs` (the `fetch` entry and the new set)
- `xtask/src/deps.rs` (`sha256` visible to gen-media)
- `crates/probe/src/formats.rs` (the NotchLC row)
- `crates/app/tests/codecs.rs` (the new long tests)
- `docs/SPEC.md` section 2, `docs/adr/0010-generated-test-media-and-ci-as-windows-evidence.md`

## Depends on

091 (the wide decoder build and the format table).

## Parallel with

092, 093 after 091.

## Acceptance tests

- `gen_media_makes_hap_notchlc_set`
- `fetch_checks_the_sha256`
- `rejects_bad_video_specs`
- `format_table_lists_hap_and_notchlc`
- `gen_media_hap_notchlc_set` (long)
- `hap_alpha_mov_probes_and_plays` (long)
- `hap_q_mov_probes_and_plays` (long)
- `notchlc_mov_probes_and_plays` (long)
- `every_sample_plays_without_cannot_play` (long)

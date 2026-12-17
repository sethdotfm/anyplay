# 092 Open still images

## Goal

A PNG, JPEG, TIFF or APNG file opens as a one-frame picture with its facts, and the transport states that there is no time line.

## Design

- Add the png, apng, mjpeg (JPEG), and tiff decoders and the image2 and apng demuxers to `versions.toml`; the `image2pipe` path is not needed.
- Opening a still runs the header probe as for any file. A still has one frame, no audio and no duration: the transport band disables PLAY, scrub and the speed control, shows `STILL` in the duration slot, and the fact strip shows size, format and color tags.
- The picture area shows the still at once. Zoom (ticket 101) works on it.
- Never run a whole-file job for a still on open (hard rule of AGENTS.md).

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `deps/versions.toml`
- `crates/probe/src/` (still detection)
- `crates/player/src/` (open a still)
- `crates/ui/src/panels/transport.rs` (disabled state)
- `xtask/media/` (still files)
- `docs/SPEC.md` section 2 and 5

## Depends on

091 (same deps rebuild).

## Parallel with

093.

## Acceptance tests

- `png_probe_reports_a_single_frame`
- `jpeg_probe_reports_a_single_frame`
- `still_has_no_duration_and_no_audio`
- `transport_disables_play_and_scrub_for_a_still`
- `fact_strip_shows_size_and_format_for_a_still`
- `png_opens_and_draws_a_frame` (long)
- `apng_opens_and_draws_a_frame` (long)
- `still_close_frees_everything` (long)

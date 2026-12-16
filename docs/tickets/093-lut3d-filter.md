# 093 Allow the lut3d filter in the FFmpeg build

## Goal

The FFmpeg build contains the filters that ticket 104 needs, and nothing else.

## Design

- This ticket applies only if ticket 104 picks the FFmpeg path (`vf=lavfi=[lut3d=...]`). If 104 picks mpv's `--lut`, close this ticket with a note and change nothing.
- Add `lut3d` and `colorspace` to the filter whitelist in `deps/versions.toml`. Check the package-size change and put it in the commit message.
- Decide with 104 before you start: read mpv's `lut` option documentation and find out whether the pinned libmpv build with the render API supports it (it needs the libplacebo renderer, `gpu-next`). Record the answer in an ADR in `docs/adr/` named `0009-lut-path.md`.

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `deps/versions.toml`
- `docs/adr/0009-lut-path.md`

## Depends on

092 (same deps rebuild). Decision is shared with 104.

## Parallel with

104.

## Acceptance tests

- `filter_whitelist_has_lut3d`
- `ffmpeg_applies_a_cube_lut_to_a_frame` (long)
- `package_size_within_budget` (long)

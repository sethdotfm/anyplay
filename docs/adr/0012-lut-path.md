# LUTs go through the FFmpeg lut3d filter, not mpv's --lut

Status: accepted. Ticket 104 builds on it.

## Context

Ticket 104 lets the operator load a .cube 3D LUT and pick built-in transforms. There are two ways to apply a LUT in the picture:

1. mpv's `--lut` option.
2. The FFmpeg `lut3d` filter, set as `vf=lavfi=[lut3d=file=...]`.

## What we found (mpv 0.42.0, the pinned version)

- The manual says `--lut` is "Only for --vo=gpu-next".
- AnyPlay does not use gpu-next. It draws through the libmpv render API (`vo=libmpv`). In `video/out/vo_libmpv.c` of 0.42.0 the render backends are `render_backend_gpu` and `render_backend_sw`. The first one runs the old `gl_video` renderer (`video/out/gpu/video.c`). That renderer has no user LUT option; its only 3D LUT comes from an ICC profile.
- The render API has no gpu-next backend in this version, so no setting makes `--lut` work for us. A change to gpu-next would also change the picture path that ADR 0008 and the render tests rely on.

## Decision

Use the FFmpeg path. 104 sets `vf=lavfi=[format=rgb24,lut3d=file=<cube>]` (and the built-in transforms the same way) on the mpv core. Ticket 093 adds `lut3d` and `colorspace` to the filter whitelist of the FFmpeg build. The filters have no library behind them and add about 0.2 MB to libavfilter (the objects measure 157 KB for lut3d and 20 KB for colorspace, FFmpeg 9.1, Linux x86_64); the size gate stays at `max_mb` in `deps/versions.toml`.

## Consequences

- The LUT acts on the decoded picture before mpv's color conversion. It is a view aid: the header facts, the scans and the meters do not read the filtered picture, and the audio tap is not touched.
- The filter runs on the CPU. 104 measures its cost at UHD and says so in its report.
- `lut3d` reads RGB, so the graph starts with `format`. A bad .cube file must be refused by the parser in `anyplay-probe` before the filter sees it: a bad file in the graph stops the video filter chain.
- Clearing the LUT removes the filter from `vf`.
- If a later mpv gives the render API a gpu-next backend, this ADR can be redone: `--lut` would then run on the GPU.

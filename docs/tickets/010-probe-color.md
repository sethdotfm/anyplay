# 010 Probe: color tag mapping

## Goal

Turn the color fields of a video track into the COLOR tab rows: display name for each tag value, NOT SET detection, bit depth and chroma subsampling from the pixel format, and the merge with the player's values that gives ASSUMED.

## Owns

- `crates/probe/src/color.rs`

## Depends on

002

## Parallel with

008, 009 and all other pure-logic tickets.

## Acceptance tests

- `color_names`: bt709, smpte170m, bt470bg, bt2020nc, smpte2084, arib-std-b67, tv and pc map to the display names in the test table.
- `color_unspecified_is_not_set`: An absent field, `unknown` and `unspecified` all give NOT SET.
- `color_assumed_when_not_set`: File value NOT SET plus player value `bt709` gives a row with ASSUMED. File value set gives no ASSUMED even if the player value differs.
- `pix_fmt_depth_and_subsampling`: yuv420p, yuv422p10le, yuv444p12le, nv12, p010le, uyvy422, gbrp10le map to the right bit depth and subsampling.
- `hdr_detected`: PQ and HLG transfers set the tone-mapped flag.

# 0012 LUT path: the FFmpeg `lut3d` filter, not mpv `lut`

Status: accepted (revised twice; the first version chose mpv `lut`, which does nothing on this render path, and the second used the filter alone, which drops out on some color matrices)

## Context

Ticket 104 adds a LUT to the picture. The operator loads a `.cube` file, or picks a built-in log to Rec.709 transform. Two paths can apply it:

- mpv's own `lut` option, applied on the GPU as the last step of the picture.
- The FFmpeg `lut3d` filter in the video filter chain.

The first version of this record chose `lut`. On macOS the LUT then did nothing. In the pinned mpv (0.42.0) only `vo=gpu-next` reads `lut` (`video/out/vo_gpu_next.c`). The libmpv render API that AnyPlay draws through uses the older `gl_video` renderer, which has no `lut` option, and `vo_libmpv` cannot reach `gpu-next`. mpv still registers the option name, so setting it returns OK and nothing changes. The long test `lut_changes_the_rendered_frame` failed and proved it.

## Decision

Apply the LUT as a labelled `lut3d` filter in the video chain: `@lut:lavfi=[lut3d=file='<path>':interp=tetrahedral]`.

- `lut3d` takes RGB, and FFmpeg's scaler makes it. The scaler converts only the unknown, GBR, BT.709, FCC, BT.601, SMPTE 240M and BT.2020 NCL matrices. With any other one (YCgCo, which NotchLC decodes to, BT.2020 CL, ICtCp) the graph fails, mpv logs "Disabling filter lut" and shows the plain picture. For those AnyPlay puts the same table on as an mpv user shader (`glsl-shaders`, hook `MAIN`), which runs on mpv's own RGB for every matrix, keeps alpha, and uses the tetrahedral interpolation and input range of `lut3d`. The choice follows the matrix in use: the operator's override (ADR 0008), else `video-params/colormatrix`. The log line is the backstop. When an override gives the picture a matrix that the scaler cannot take, the shader goes on before the override, so mpv never drops the filter; back at a matrix that it takes, the filter returns.
- The filter stays for the other matrices: the shader reads mpv's chroma scaling, not the scaler's, so it would change the edges of a 4:2:0 picture by many code values.
- The status (applied, not available, fault) comes from mpv: the filter failure line, or a render error for the shader. The `vf` property is no proof, because mpv keeps a disabled filter in it.
- Changing the LUT removes `@lut` and adds the new one, so other filters in the chain (the packed 4:2:2 `@p422` filter) stay.
- The path is in single quotes with `/` separators, so a Windows drive colon stays part of the path.
- A built-in transform is written as a 65 point `.cube` file in a per-process temp folder. One path serves files and built-ins. The folder goes when the window closes. A loaded file goes to the filter as a clean copy in the same folder, because `lut3d` refuses a keyword that it does not know and reads the domain only after the size.
- The LUT is a view aid of one window. The LUT in use is not saved in the settings file. The files that the operator puts in the four LOG TO 709 slots are saved, because they are choices to pick from and change no picture on their own.
- The audio tap does not depend on the video path, so the meters do not change (`lut_does_not_change_the_meters`).

## Consequences

- The filter changes the decoded frames. The scopes, frame grabs and the picture read the LUT, which SPEC already says for the scopes. The packet scan reads packets, not frames, and does not see it.
- `lut3d` runs on the CPU for each frame. Playback and scrub must stay inside the budgets of SPEC section 11; `cargo xtask bench` checks them. If 4K misses them, the shader path above can take every picture, with the change of chroma edges.
- The software render API ignores user shaders, so the shader needs a GL context for its proof.
- Proof is the long tests `lut_reaches_every_format` (macOS, offscreen GL, each format with the LUT set at open and set late), `lut_changes_the_rendered_frame` and `lut_does_not_change_the_meters`. Windows has no CI proof for the picture, because the CI machine has no GL device for the render test; the Windows path quoting has unit tests.
- With hardware decode (`auto-copy`), frames come back to the CPU before the filter, so the LUT applies. This is not yet checked by hand on VideoToolbox.
- The built-in transforms are curve only (no gamut matrices). Their constants need a check against the maker documents.

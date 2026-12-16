# 0012 LUT path: mpv `lut`, not the FFmpeg `lut3d` filter

Status: accepted

## Context

Ticket 104 adds a LUT to the picture. The operator loads a `.cube` file, or picks a built-in log to Rec.709 transform. Two paths can apply it:

- mpv's own `lut` option. The GL renderer applies it on the GPU as the last step of the picture.
- The FFmpeg `lut3d` filter in the video filter chain (ticket 093).

## Decision

Use mpv `lut` with `lut-type=native`.

- `lut` is an option of the shared GL video renderer. It works with `vo=libmpv` through the OpenGL render API. It does not need `gpu-next`. The ticket text says it does; that is wrong.
- A filter in the video chain changes the decoded frames. Frame grabs, the packet scan and any later tool that reads frames would see the LUT. The renderer option changes only what the operator sees, and the operator checks the file, not the grade.
- `lut-type=native` gives the LUT the encoded values of the video, which a log to Rec.709 table expects.
- The audio tap does not depend on the video path, so the meters do not change.
- A built-in transform is written as a 65 point `.cube` file in a per-process temp folder. mpv reads its LUT from a file, so one path serves files and built-ins. The folder goes when the window closes.
- The LUT is a view aid of one window. It is not saved in the settings file.

## Consequences

- Ticket 093 needs no change for this ticket. It can close with a note.
- The software render API (`render_sw`) ignores `lut`. The app draws with OpenGL on both platforms, so the operator sees the LUT. A test that reads frames through the software path sees no LUT.
- The macOS build has no Vulkan, so there is no libplacebo renderer. If a later build adds one, the same option applies.
- Proof is the long test `lut_changes_the_rendered_frame` (macOS, offscreen GL) and `lut_does_not_change_the_meters`. Windows has no CI proof for the picture, because the CI machine has no GL device for the render test. If the macOS test fails, the fallback is `lut3d` in the filter chain with the frame-grab caveat above.
- The built-in transforms are curve only (no gamut matrices). Their constants need a check against the maker documents.

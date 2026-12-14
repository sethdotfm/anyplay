# egui with the glow backend, not Dear ImGui

Status: accepted, pending spike 001

## Context

The UI needs large custom controls, meters that repaint at video rate, and a GL context that libmpv can draw into. The user wants the app tested hard before a person touches it. The two candidates were Dear ImGui and egui.

## Decision

The UI uses egui with eframe and the glow backend. libmpv draws the picture through an egui `PaintCallback` into the same GL context.

egui was chosen for two reasons. egui_kittest runs UI tests with no window, so each panel has tests in the fast group on macOS and Windows CI. And there is no C++ build, which keeps the toolchain to Rust plus the native media libraries.

Fallback: if the spike shows that drawing mpv inside the paint callback breaks egui's GL state or the frame timing, mpv renders to its own FBO texture and egui shows that texture as an image.

## Consequences

- eframe must run in reactive mode so that idle CPU stays low. During playback, mpv's update callback requests the repaint.
- The glow backend means OpenGL on macOS, with the deprecation risk of ADR 0002.
- winit reports no pointer position while a file drag hovers. The drop overlay needs the pointer position from a native call (ticket 046).
- egui_kittest tests check widgets and actions, not pixels. The picture and the real window still need a run on a machine with a display.

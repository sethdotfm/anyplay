# One FFmpeg build, shared by libmpv, ffprobe and ffmpeg

Status: accepted, sizes to be confirmed by tickets 003 and 004

## Context

libmpv needs FFmpeg. The header probe and the packet scan need ffprobe, and the loudness scan needs ffmpeg. Common prebuilt libmpv binaries have FFmpeg linked in statically, so adding a stock ffprobe would ship FFmpeg twice and roughly double the package.

Options considered:

1. Probe through mpv properties only. No second tool, but mpv does not expose every tag, per-track bitrate, side data or packet lists, and probing would need a loaded core.
2. Link libavformat into the app through Rust bindings. No child process, but the app then needs its own probe and packet code, and a crash in a damaged file takes the window with it.
3. Build FFmpeg as shared libraries once, and link libmpv, ffprobe and ffmpeg to them.

## Decision

Option 3. The project builds one trimmed FFmpeg as shared libraries, builds libmpv against them, and builds `ffprobe` and `ffmpeg` as small executables that link to the same libraries. Versions and configure flags are pinned in `deps/versions.toml`. `cargo xtask deps` fetches a prebuilt archive from the repo's releases or builds from source.

The FFmpeg build includes only what section 2 of the spec needs: the listed decoders, demuxers and audio filters, plus the `avfoundation` and `dshow` input devices. It has no encoders. Test media generation uses a full FFmpeg from the developer's or CI's package manager, which never ships.

Size target for the unzipped package: 60 MB for each platform. CI fails the build above 80 MB.

## Consequences

- The project owns a native build for two platforms. This is the largest piece of build work and the Windows part cannot be tried on the dev Mac.
- On Windows the libraries are built with MinGW and the Rust binary uses the MSVC target, so the build must make an import library for `libmpv-2.dll`.
- The probe runs as a child process, so a damaged file cannot crash the window, and the 5 second timeout is a kill.
- The shipped `ffmpeg` and the test reference `ffmpeg` are different builds. Loudness tests compare against the full build, which keeps the check independent.

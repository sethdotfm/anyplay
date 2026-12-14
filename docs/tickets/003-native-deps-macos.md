# 003 Native deps for macOS

## Goal

Build the one trimmed FFmpeg as shared libraries, then libmpv, ffprobe and ffmpeg against it, for macOS arm64 (ADR 0005).

## Owns

- `deps/versions.toml` (pinned versions, source hashes, configure flags)
- `deps/build-macos.sh`
- `xtask/src/deps.rs`
- `crates/player/build.rs` (link search path only)

## Depends on

001, 002

## Parallel with

005, 006, and all pure-logic tickets.

## Acceptance tests

- `deps_macos_layout`: After `cargo xtask deps`, `target/deps/macos-arm64/` has libmpv, the FFmpeg dylibs, `ffprobe` and `ffmpeg`, and `otool -L` shows that all three link to the same FFmpeg dylibs by `@rpath`.
- `deps_macos_no_second_ffmpeg`: No file in the output contains a static copy of libavcodec (check: only one dylib exports `avcodec_version`).
- `deps_macos_formats`: The built `ffprobe -formats -codecs -filters -devices` output contains every item of SPEC section 2 and the filters amerge, astats, ebur128, ametadata, pan and aresample, and the avfoundation device.
- `deps_macos_size`: The output directory is under 45 MB. Record the number in `deps/versions.toml` comments.

## Notes

- Use the newest stable mpv and FFmpeg releases at the time of the ticket and pin them.
- libmpv needs libass and libplacebo. Build them static into libmpv with the smallest feature set. Add lcms2 for the ICC setting.
- Use the configure flags that the spike recorded. No encoders, no network protocols.
- Try an x86_64 build. If it costs more than an hour, stop and record that in the commit message.

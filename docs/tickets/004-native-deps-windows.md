# 004 Native deps for Windows

## Goal

Do the same build for Windows x64 in CI, and make libmpv linkable from the MSVC Rust target.

## Owns

- `deps/build-windows.sh` (MSYS2)
- `.github/workflows/deps.yml` (builds both platforms, uploads archives to a release)
- The Windows branch in `xtask/src/deps.rs`

## Depends on

003, 005

## Parallel with

pure-logic and UI tickets.

## Acceptance tests

- `deps_windows_layout`: The archive has `libmpv-2.dll`, the FFmpeg DLLs, `ffprobe.exe`, `ffmpeg.exe` and `mpv.lib` (import library made from the DLL's exports). `dumpbin /dependents` shows that the three link to the same FFmpeg DLLs.
- `deps_windows_formats`: Same check as `deps_macos_formats`, with the dshow device.
- `deps_windows_links_from_msvc`: A CI step builds `crates/player` for `x86_64-pc-windows-msvc` against the archive and runs a test that calls `mpv_client_api_version`.
- `deps_fetch`: `cargo xtask deps` on a clean machine downloads the release archive for the platform, checks its hash against `deps/versions.toml`, and unpacks it. `--build` builds from source.

## Notes

- This ticket cannot be tried on the dev Mac. Expect several CI rounds.
- The MinGW runtime DLLs that the libraries need go in the archive and count against the size.

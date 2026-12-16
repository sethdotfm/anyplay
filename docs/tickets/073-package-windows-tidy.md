# 073 Tidy the Windows portable folder

## Goal

An operator who opens the portable folder sees `AnyPlay.exe` and little else. The DLLs and the ffmpeg tools are out of the way.

## Design

Layout of the zip:

```
AnyPlay\
  AnyPlay.exe
  runtime\     libmpv-2.dll, FFmpeg DLLs, ffprobe.exe, ffmpeg.exe
  licenses\    GPL, LGPL, third-party notices, SOURCES.txt
```

- `AnyPlay.exe` delay-loads `libmpv-2.dll` (MSVC `/DELAYLOAD` plus `delayimp.lib`). Before the first libmpv call, `main` adds `runtime\` with `SetDefaultDllDirectories` and `AddDllDirectory`. The FFmpeg DLLs that libmpv imports resolve from the same directory.
- `ffprobe.exe` and `ffmpeg.exe` sit beside their DLLs in `runtime\`, so they need nothing extra. The code that finds them (probe, meters, jobs) looks in `runtime\` first, then next to the exe, then on PATH for development.
- If `runtime\` is missing or a DLL fails to load, AnyPlay shows a message box naming the missing file instead of the Windows loader error.
- The macOS bundle does not change.

## Owns

- `xtask/src/package_windows.rs`
- `crates/app/src/main.rs` (the DLL directory setup, Windows only), `crates/app/build.rs` or the link args in xtask
- The tool lookup function used by `anyplay-probe` and `anyplay-meters` (one shared place; name it in the commit)
- `docs/SPEC.md` 13, `docs/VERIFICATION.md`

## Depends on

Nothing.

## Parallel with

072 and 074 also edit `package_windows.rs`. 074 builds on this layout.

## Acceptance tests

- `windows_zip_layout` (xtask): the zip root holds only `AnyPlay.exe`, `runtime\` and `licenses\`.
- `exe_delay_loads_libmpv` (xtask, reads the PE import table): `libmpv-2.dll` is in the delay-load table, not the normal import table.
- `tool_lookup_prefers_runtime_dir`
- `missing_runtime_shows_message` (Windows, fast, with a fake loader)
- Long, Windows `packaged_app_opens_file`: the unzipped package opens a test file and closes cleanly.

## Notes

Why not one exe: the build is GPL, so static linking FFmpeg and libmpv into the exe is allowed, but the header probe and the jobs run `ffprobe.exe` and `ffmpeg.exe` as child processes, which would still need their own copies. A subfolder keeps one copy of each library. MSIX was considered and left out: it needs a signing certificate and its sandbox gets in the way of child processes and device access.

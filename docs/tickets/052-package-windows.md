# 052 Windows zip

## Goal

`cargo xtask package` on Windows builds the zip of SPEC 13.

## Owns

- `xtask/src/package_windows.rs`
- `packaging/windows/anyplay.rc`, `packaging/windows/anyplay.ico`, the manifest for DPI awareness

## Depends on

004, 029, 049

## Parallel with

051.

## Acceptance tests

- `zip_layout`: The zip has one folder with `anyplay.exe`, `libmpv-2.dll`, the FFmpeg DLLs, `ffprobe.exe`, `ffmpeg.exe`, the license texts and `SOURCES.txt`.
- `zip_no_missing_dlls`: A dependency walk of every exe and DLL in the folder finds each import in the folder or in the Windows system set.
- `zip_runs_from_other_path`: Windows CI. The unzipped folder in a temporary directory runs `anyplay.exe --version` and a no-window open of a test file.
- `zip_no_console_window`: The exe uses the windows subsystem, and `--version` still prints when run from a console.
- `zip_size`: The folder is under 80 MB, and the test prints the size against the 60 MB target.

## Notes

- CI is the only evidence. The window itself is unverified until ticket 054.

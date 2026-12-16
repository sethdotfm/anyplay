# 058 Write a crash log on Windows and macOS

## Goal

When AnyPlay crashes on Windows, the operator can send a file that tells us why. The same log helps on macOS.

## Owns

- `crates/app/src/crash.rs` (new)
- `crates/app/src/main.rs` (install the handler first)
- `crates/app/src/lib.rs` (the module line)
- `crates/app/src/mpv_player.rs` (the `log-file` option only)
- `crates/app/Cargo.toml` (a `windows-sys` feature if needed)
- `docs/SPEC.md` (a short section on the crash log under section 9 or 10)

## Depends on

Nothing.

## Parallel with

All tickets. 059 uses the result.

## Acceptance tests

- `crash_dir_is_in_app_data`: the crash folder is `%LOCALAPPDATA%\AnyPlay\crash` on Windows and `~/Library/Logs/AnyPlay` on macOS.
- `panic_writes_crash_log`: a panic in a test thread with the hook installed writes a file with the message, the location, a backtrace, the AnyPlay version, the OS and the open file name.
- `crash_logs_are_capped`: the folder keeps the newest 10 logs and deletes older ones.
- `mpv_log_goes_to_crash_dir`: the core options set `log-file` to `mpv-<pid>.log` in the crash folder at level `v`, and close deletes the file after a clean exit.
- Long, Windows only `native_crash_writes_minidump`: a test binary that installs the handler and dereferences null leaves a `.dmp` file and a text log.

## Notes

- A Rust panic hook does not see a crash inside FFmpeg or libmpv C code. On Windows use `SetUnhandledExceptionFilter` and `MiniDumpWriteDump` (dbghelp) in process. Do not spawn a minidump child: AGENTS.md requires every child to go through `anyplay-jobs`, and a crash handler cannot use it.
- Keep it light: `windows-sys` features over a crash reporting crate. State the package size change in the commit body.
- macOS already writes `.ips` crash reports. The panic log and the mpv log are the new parts there.
- The settings sheet gets no new control. SPEC says where the file is so the operator can find it.

# 169 Open the window maximized

## Goal

AnyPlay opens maximized on macOS and Windows, not in fullscreen.

## Design

- Each window opens maximized, also one from OPEN NEW WINDOW or Cmd+N, because it is a new process (ADR 0007). Restore gives 1440 x 900.
- A quiet run (`dialog::is_quiet`: the test flags, `ANYPLAY_TRACE`, `ANYPLAY_NO_DIALOG`, `CI`) stays at 1440 x 900, so captures and the bench memory figures do not depend on the display.
- SPEC 7.2 and 11.

Source: operator request of 2026-12-22. Follow `AGENTS.md`.

## Owns

- `crates/app/src/app.rs` (`native_options`), `crates/app/src/dialog.rs` (doc comment)
- `docs/SPEC.md`, `docs/VERIFICATION.md`

## Acceptance tests

- `window_opens_maximized_and_not_fullscreen`
- `quiet_run_opens_at_the_restored_size`
- Manual: macOS step 3 and Windows step 2 in `docs/VERIFICATION.md`.

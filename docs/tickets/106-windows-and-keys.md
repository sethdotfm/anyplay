# 106 Add the window model and the shortcuts panel

## Goal

Cmd+Q quits every AnyPlay window, Cmd+W closes this one, Cmd+N opens a new one, Cmd+, opens the settings, and Cmd+/ lists every key.

## Design

- Cmd on macOS, Ctrl on Windows.
- Cmd+W closes the current window (it closes the file today). Cmd+N starts a new window as now (`spawn.rs`, ADR 0007). Cmd+, opens the settings panel.
- Cmd+Q must quit every instance. Instances cannot find each other today: use a small local IPC (a per-user socket on macOS, a named pipe on Windows) where each instance registers, and Cmd+Q sends QUIT to the others and then closes itself. Update ADR 0007 with the IPC and why the new window is still a separate process.
- Cmd+/ shows a shortcuts panel that lists every key, built from one table in `keys.rs` that also drives the handlers, so the list cannot drift (test `shortcuts_panel_lists_every_bound_key`).

Source: operator feedback of 2026-12-16 (spec 22 follow-up). Follow `AGENTS.md` and `docs/tickets/BUILDER-BRIEF.md`.

## Owns

- `crates/app/src/keys.rs`
- `crates/app/src/spawn.rs`, `crates/app/src/ipc.rs` (new)
- `crates/ui/src/panels/shortcuts.rs` (new)
- `docs/adr/0007-*.md`, `docs/SPEC.md` 7.12
- `crates/ui/src/labels.rs`

## Depends on

105 (Escape rule for the panel).

## Parallel with

107.

## Acceptance tests

- `cmd_w_closes_the_window_not_the_file`
- `cmd_n_spawns_a_new_window`
- `cmd_comma_opens_the_settings`
- `cmd_slash_opens_the_shortcuts_panel`
- `shortcuts_panel_lists_every_bound_key`
- `instance_registers_and_unregisters_with_the_ipc`
- `quit_message_closes_every_other_instance`
- `cmd_q_quits_all_instances` (long)
- `quit_leaves_no_child_process` (long)

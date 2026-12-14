# One process for each window

Status: accepted

## Context

Operators compare files side by side, so AnyPlay needs more than one window. Several mpv cores, GL contexts and tap pipes in one process would make the release rules harder to prove and would let one bad file take down every window.

## Decision

A window is a process. "OPEN IN NEW WINDOW" starts the same executable again with the path as its argument. The processes share nothing: no IPC, no shared settings writes during a session, no single-instance check.

## Consequences

- Closing a window ends its process, and the OS reclaims anything that the release steps missed.
- Each window pays the fixed RAM cost again (the Empty budget in SPEC 11).
- The new window does not go through `anyplay-jobs`, because the job guard kills its child when the parent closes.
- On macOS a second process of the same bundle shows a second Dock icon.
- Two windows that write the settings file can overwrite each other. The last writer wins, and settings are written only when the settings sheet closes.

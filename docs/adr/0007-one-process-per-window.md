# One process for each window

Status: accepted

## Context

Operators compare files side by side, so AnyPlay needs more than one window. Several mpv cores, GL contexts and tap pipes in one process would make the release rules harder to prove and would let one bad file take down every window.

## Decision

A window is a process. "OPEN IN NEW WINDOW" starts the same executable again with the path as its argument. The processes share almost nothing: no shared state, no shared settings writes during a session, no single-instance check. The one thing that they share is a small registry of running windows, so that Cmd+Q can close all of them (see "Registry of windows").

## Registry of windows

Cmd+Q must close every AnyPlay window, and a process cannot find its peers by itself. Each window registers one endpoint when it starts and removes it when it closes: a socket file in a private (mode 0700) per-user folder on macOS, and a named pipe on Windows (`crates/app/src/ipc.rs`). The names carry the process id, so a window finds its peers by listing the folder or the pipe namespace. Cmd+Q sends the line `QUIT` to each other endpoint and then closes its own window. A window that gets QUIT closes as if the operator pressed its close button, so the release steps run. Any other message is ignored. A socket file that a killed window left behind is found stale (nothing answers) and is removed.

The new window is still a separate process, and the registry does not change that: it carries one word, it holds no session state, and a window works the same if it cannot register (Cmd+Q then closes only that window). The registry name can be set with `ANYPLAY_IPC_NAME`, so that tests that start real windows never reach the operator's windows. A run with a test flag does not register.

## Consequences

- Closing a window ends its process, and the OS reclaims anything that the release steps missed.
- Cmd+N starts an empty window the same way as OPEN NEW WINDOW starts one for a file.
- Each window pays the fixed RAM cost again (the Empty budget in SPEC 11).
- The new window does not go through `anyplay-jobs`, because the job guard kills its child when the parent closes.
- On macOS a second process of the same bundle shows a second Dock icon.
- Two windows that write the settings file can overwrite each other. The last writer wins, and settings are written only when the settings sheet closes.

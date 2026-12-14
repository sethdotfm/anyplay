# Close destroys the mpv core

Status: accepted

## Context

mpv can keep one core alive and load file after file, which makes the next open a little faster. The user's rule is that close frees every resource fast, and that tests prove it.

## Decision

Each session creates its own mpv core and close destroys it. The Empty state has no core, no reader thread and no child process. Destroy runs on a release thread so that a slow share cannot freeze the window.

## Consequences

- The Empty state is cheap, and "handles back to baseline" is a simple thing to test.
- Each open pays core creation, which is tens of milliseconds and inside the first-frame budget.
- The render context must be freed on the GL thread before the core is destroyed, so the release order in the spec is fixed.

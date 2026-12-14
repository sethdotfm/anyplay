# Rust workspace split by crate

Status: accepted

## Context

AnyPlay must be light and well tested, and several builders (people or agents) work at the same time. Two builders who edit the same file produce conflicts and commits that are hard to review.

## Decision

AnyPlay is written in Rust as one Cargo workspace with these crates: `probe`, `meters`, `jobs`, `player`, `capture`, `ui`, the `app` binary, and `xtask`. Each ticket owns named files in one crate.

`ui` does not depend on `player`. It takes a view model and returns actions, so egui_kittest can test it with no libmpv and no window. `probe` and `meters` keep their parsers and math free of I/O so that the fast test group covers them.

## Consequences

- Parallel work is safe as long as tickets respect file ownership.
- The view model in `ui` is a contract. It is written early (ticket 031) and changes to it are serial.
- Only `player` links libmpv, so a libmpv problem cannot break the tests of the other crates.
- More crates mean a little more build setup. `jobs` exists as its own crate because both `probe` and `meters` start child processes.

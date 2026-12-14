# 002 Workspace skeleton

## Goal

Create the Cargo workspace and the empty crates of the crate map in AGENTS.md, so that every later ticket only adds files inside its crate.

## Owns

- `Cargo.toml` (workspace, shared lints, shared dependency versions)
- `rust-toolchain.toml`, `rustfmt.toml`, `.cargo/config.toml` (the `xtask` alias)
- `crates/*/Cargo.toml` and an empty `src/lib.rs` or `src/main.rs` for each crate
- `xtask/Cargo.toml`, `xtask/src/main.rs` with a subcommand table and stubs

## Depends on

Nothing.

## Parallel with

001.

## Acceptance tests

- `workspace_builds`: `cargo build --workspace` passes with no native libraries present. `player` does not link libmpv yet.
- `xtask_lists_subcommands`: `cargo xtask --help` lists deps, gen-media, test-long, bench and package.

## Notes

- Pin the Rust toolchain. Set `unsafe_code = "deny"` workspace-wide and allow it only in `player`, `capture`, `jobs` and `meters` (pipe).
- Each `xtask` subcommand lives in its own file (`xtask/src/deps.rs` and so on) so later tickets do not share a file.

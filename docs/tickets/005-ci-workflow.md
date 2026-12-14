# 005 CI workflow

## Goal

Run format, lint and the fast test group on macOS and Windows for every push and pull request.

## Owns

- `.github/workflows/ci.yml`

## Depends on

002

## Parallel with

001, 003, 006 and the pure-logic tickets.

## Acceptance tests

- `ci_fast_macos`: Job on `macos-14`: fmt check, clippy with warnings as errors, `cargo test --workspace`.
- `ci_fast_windows`: The same job on `windows-latest`.
- `ci_fast_under_10_min`: Both jobs finish in under 10 minutes with a warm cache.

## Notes

- Cache the cargo registry, the target directory and `target/deps`.
- Ticket 053 adds the long group, packaging and the size check to this file.

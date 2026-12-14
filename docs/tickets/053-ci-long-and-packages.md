# 053 CI: long tests, packages and size check

## Goal

Add the long group, the release loop, packaging and the size gate to CI, and upload the packages.

## Owns

- Edits `.github/workflows/ci.yml`
- `xtask/src/test_long.rs`

## Depends on

005, 051, 052

## Parallel with

054.

## Acceptance tests

- `ci_long_macos`: Job: deps, full FFmpeg from Homebrew, gen-media, `cargo xtask test-long`. Tests that need a display run if a GL context exists and report skip if not.
- `ci_long_windows`: The same on Windows with no display tests.
- `ci_release_loop_both`: `release_loop` and its siblings run on both platforms and their numbers are in the job summary.
- `ci_packages_uploaded`: Both packages are workflow artifacts on every push to main.
- `ci_size_gate`: The job fails if a package is above 80 MB and prints the size.
- `ci_skip_report`: The job summary lists every skipped test by name, so a skip cannot pass as a pass.

## Notes

- The long jobs run on push to main and on pull requests with the `long` label, to keep feedback fast.

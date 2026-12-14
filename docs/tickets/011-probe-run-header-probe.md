# 011 Probe: run the header probe

## Goal

Run the bundled ffprobe on a path with the read limits and the 5 second timeout of SPEC 4.1, and return `MediaInfo` or an error.

## Owns

- `crates/probe/src/run.rs`
- `crates/probe/tests/header_probe.rs`

## Depends on

003, 007, 008, 012

## Parallel with

013, 019, UI tickets.

## Acceptance tests

- `header_probe_all_media`: Long. Every file in the manifest (audio and video sets) probes without error and matches the manifest's codec, track count and channel count.
- `header_probe_under_300ms`: Long. Each local probe finishes in under 300 ms.
- `header_probe_timeout_kills_child`: A fake ffprobe that sleeps is killed at the timeout and the call returns a timeout error.
- `header_probe_not_media`: `not_media.txt` and `truncated.mp4` return a result or an error and never hang.
- `header_probe_large_file`: Long. A 2 GB MOV that the test generates on demand probes in under 300 ms, which shows that the probe does not read the media data.
- `locate_tools`: The tool path resolves next to the executable in a package and in `target/deps` in a dev build.

## Notes

- The child goes through `anyplay-jobs` so that close can kill it.

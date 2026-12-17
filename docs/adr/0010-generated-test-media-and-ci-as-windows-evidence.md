# Generated test media, and CI as the only Windows evidence

Status: accepted

## Context

The tests need media with known properties: a sine at a known level, a silent channel among 16 mono tracks, clipped audio, missing and wrong colour tags, VFR, each container, HDR side data. Binary media in git makes the repo heavy and hides how a file was made. The dev machine is a Mac, and no Windows tester is named.

## Decision

`cargo xtask gen-media` generates every test file from FFmpeg's lavfi sources into `target/test-media`, with a manifest that records the command, the expected values, and the reference loudness and true peak that FFmpeg's `ebur128` reports for the file. Tests read expected values from the manifest. Only text fixtures are committed.

GitHub Actions runs the fast and long groups on macOS and Windows for `github.com/meyerproinc/anyplay`. On Windows this covers logic, the player with no window, the tap with a null audio output, jobs, and the release loop.

## Consequences

- CI needs a full FFmpeg with encoders on both runners, apart from the trimmed build that ships.
- A codec that FFmpeg cannot encode (NotchLC) gets a small sample from FFmpeg's FATE suite instead. gen-media downloads it and checks its sha256 from the set file, so it is still not in git. Generating media then needs `fate-suite.ffmpeg.org`.
- Generated files can differ between FFmpeg versions. Tests assert on manifest values and tolerances, not on file hashes.
- The Windows window, the GL picture, drag and drop, and cameras stay unverified until a person runs `docs/VERIFICATION.md`. The spec and the release notes say this.

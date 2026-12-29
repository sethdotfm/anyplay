# Performance budgets

`cargo xtask bench` measures the budgets of SPEC 11 on the release binary and prints a table.
It exits nonzero when a gated budget is missed. With `CI` set, or with `--no-gate`, it records
and passes. A figure that is missing fails the run in each case. It writes `target/bench/results.json` every run.

```
cargo xtask gen-media                 # once: target/test-media
cargo xtask package                   # optional: adds the package size
cargo xtask bench [--build] [--keep] [--no-gate]
```

- `--build` runs `cargo build --release -p anyplay` first, with the pinned libmpv if `target/deps` has it.
- `--keep` keeps the generated clips in the OS temp directory.
- A run takes about 4 minutes. Close other builds first: the run prints a warning when the load average is high.

## How it measures

The app runs with `ANYPLAY_TRACE=1`, and the bench reads the trace lines. CPU is the process CPU time that `ps`
reports over a wall clock window, in percent of one core. RSS is `ps` resident size.

| Item | Method |
| --- | --- |
| Launch to window | Process start to the first `frame=` trace line, median of 5 |
| Idle CPU, Empty | 3 s settle, then 10 s |
| CPU stopped | `h264` 1080p open, not playing, 3 s settle, then 10 s |
| First frame | `first-frame-ms` trace line, median of 5, for `h264_709.mp4`, `prores_uhd.mov` and generated 1080p H.264, UHD ProRes 422 HQ and UHD HEVC 10-bit clips |
| Playing | Play on open through a temp settings file. CPU from 2 s to 10 s after the first frame, RSS at 10 s |
| Meter cost | 1080p H.264 with 16 channels against the same video with no audio. No app switch turns the tap off, so audio decode is in the difference |
| Close | `--release-cycles 1`: the 5th shown frame to the `cycle-closed` line. It has the slack of one 20 ms frame |
| Scrub and backward play | Long tests of the player in a release build. The UHD all-intra clip is ProRes 422 Proxy, which is lighter than 422 HQ. `Auto` is what the app does, and it has the budget. `Seeks` and `Mpv` are one mode alone |
| Scope update | Long tests of the scopes in a release build: the slowest scope, both trace modes, and all four scopes |
| Sizes | `target/release/anyplay`, and the unzipped `target/package/macos/AnyPlay.app` (on Windows, the folder beside the zip and the MSI) against the 80 MB limit (60 MB is the target) |

The bench makes four clips in a temp directory (`-t 14`, bounded) because the shared media is 320x180 or 2 s long.
The 16 channel audio is a sine at about -60 dBFS.

## Last recorded numbers

Reference machine: Apple M1 Pro, macOS 26.5.1, local SSD, release build.

| Item | Measured | Budget | Verdict |
| --- | --- | --- | --- |
| Launch to window | 292 ms | 700 ms | pass |
| Idle CPU, Empty | 0.0 % | 1 % | pass |
| RSS, Empty | 115 MB | 80 MB | FAIL |
| CPU, stopped on a frame | 0.3 % | 2 % | pass |
| First frame, h264_709.mp4 | 275 ms | 500 ms | pass |
| First frame, 1080p H.264 | 385 ms | 500 ms | pass |
| First frame, prores_uhd.mov | 374 ms | 1000 ms | pass |
| First frame, UHD ProRes 422 HQ | 379 ms | 1000 ms | pass |
| First frame, UHD HEVC 10-bit | 374 ms | 1000 ms | pass |
| RSS playing, 1080p H.264 + 16 ch | 274 MB | 300 MB | pass |
| RSS playing, UHD ProRes 422 HQ | 608 MB | 700 MB | pass |
| RSS playing, UHD HEVC 10-bit | 639 MB | 700 MB | pass |
| CPU playing, 1080p H.264 + 16 ch | 11.7 % | none | info |
| CPU playing, UHD ProRes 422 HQ | 111 % | none | info |
| CPU playing, UHD HEVC 10-bit | 77.8 % | none | info |
| Close | 2.4 ms | none | info |
| Binary | 8.2 MB | none | info |
| Package, unzipped | 22.7 MB | 80 MB (target 60) | pass |

A later run with a load average near 60 (other builds) gave 4499 ms for 1080p first frame. The 16 channel clip
opened in 2.3 to 4.7 s under that load, so treat a miss on a busy machine as noise and repeat it.

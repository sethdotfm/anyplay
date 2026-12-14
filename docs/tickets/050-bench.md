# 050 Performance budget checks

## Goal

`cargo xtask bench` measures the budgets of SPEC 11 and fails on the gated ones.

## Owns

- `xtask/src/bench.rs`
- `docs/bench/README.md` (how to run, and the last recorded numbers for the reference machine)

## Depends on

049

## Parallel with

051, 052.

## Acceptance tests

- `bench_launch_to_window`: Launch to first paint under 700 ms, median of 5.
- `bench_idle_cpu_empty`: CPU over 10 s in the Empty state under 1% of one core.
- `bench_cpu_stopped`: CPU over 10 s stopped on a frame under 2%.
- `bench_rss_empty`: RSS in the Empty state under 80 MB.
- `bench_rss_playing`: RSS after 10 s of playback under 300 MB for 1080p with 16 channels, under 700 MB for `prores_uhd.mov`.
- `bench_first_frame`: Open to first frame under 500 ms for `h264_709.mp4` and under 1000 ms for the UHD files, median of 5, from the trace line of ticket 042.
- `bench_meter_cost`: CPU of playback with the tap on 16 channels is recorded against playback with no tap.

## Notes

- Gated on the reference Mac. On CI runners the numbers are recorded as an artifact and do not fail the build.
- SMB timing and scrub response are in the manual checklist of ticket 054.

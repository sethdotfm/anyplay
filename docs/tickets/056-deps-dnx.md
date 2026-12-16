# 056 Play DNxHD and DNxHR

## Goal

AnyPlay plays DNxHD and DNxHR in MOV, MXF and AVI on macOS and Windows, and the tabs show the codec and profile.

## Owns

- `deps/versions.toml` (add `dnxhd` to `--enable-decoder` and `--enable-parser`, and update `[output]` sizes)
- `xtask/src/gen_media.rs` (new clips)
- `crates/probe` tests and fixtures for DNx (new fixture files only)
- `docs/SPEC.md` section 2 (add DNxHD and DNxHR) and section 15 (remove DNxHD from out of scope)

## Depends on

Nothing.

## Parallel with

All tickets except 057, which also edits `deps/versions.toml` and `gen_media.rs`. Merge one, then rebase the other.

## Acceptance tests

- `gen_media_makes_dnx_clips` (xtask unit test): the set has `dnxhd_1080.mov`, `dnxhr_hq_uhd.mxf` and `dnxhd.avi`, each with codec `dnxhd`.
- `probe_reads_dnxhd_profile`: the header probe of a committed ffprobe JSON fixture for DNxHR HQ gives codec DNXHD and profile "DNXHR HQ" in the VIDEO tab rows.
- Long `plays_dnx_clips`: each DNx clip opens in the player, reaches the first frame and plays 1 s with no decode error.
- Long `pinned_ffmpeg_has_dnxhd`: the pinned ffmpeg in `target/deps` lists `dnxhd` in `-decoders`.

## Notes

- One FFmpeg decoder (`dnxhd`) covers DNxHD and DNxHR. Generate clips with the reference ffmpeg's `dnxhd` encoder; the pinned build has no encoders for it.
- A change under `deps/**` invalidates the CI deps cache. Expect a full native rebuild on CI. Record the size change of the libraries in the commit body (AGENTS.md hard rule).

DISCLOSURE: This was written by an LLM.

# Peer review of AnyPlay v1

This page is for a reviewer with an hour. It says what to try, what the tests prove, and what nobody has checked yet.

## Get a build

- macOS: take `AnyPlay-macos-arm64` from the latest CI run of the branch under review, or run `cargo xtask deps` and `cargo xtask package`. Clear the quarantine flag as the README says.
- Windows: take `AnyPlay-windows-x64` (zip or MSI) from the same CI run.

## A short tour

1. Open a file you know well, from local disk and from the SMB share. Check the FILE, VIDEO, AUDIO, COLOR and METADATA tabs against what you know about it.
2. Play, scrub, frame step, and use J/K/L. Check that the timecode readout matches your NLE.
3. Under the meters, use the SOLO, MUTE and MONITOR rows. Check that you hear what the buttons say and that the meters do not change.
4. Press MEASURE FILE on a long file. Compare the integrated loudness with your usual meter.
5. Open a file with no color tags. Check that the COLOR ASSUMED caution appears and that the picture matches your reference.
6. OPEN STREAM: open an SRT, RTSP or RTMP source if you have one. The panel lists the URL forms.
7. Make an `AnyPlay Data` folder with a `LUTs` folder beside the app, copy in a `.cube` file, and load it from SETTINGS.
8. Press CLOSE, then eject the share. It should eject at once.

## What the tests prove

- `cargo test --workspace`: unit and UI tests, no media, on macOS and Windows in CI.
- `cargo xtask test-long`: generated media through the real player, the release loop, and streams over loopback for every protocol, on macOS and Windows in CI.
- `cargo xtask bench`: the time budgets in `docs/SPEC.md` section 11.

## What is not verified

- **The Windows GUI.** CI has no GPU, camera or audio device. Nobody has run `docs/VERIFICATION.md` on a Windows PC yet (SPEC section 16, question 4).
- **A real camera in the packaged app,** and a real network sender (the stream table in `docs/VERIFICATION.md`).
- **The STE review of the label words.** Nobody is named for it yet (SPEC section 16, question 8).
- **Known CI failures.** On the macOS long job on `main` (2026-12-17), `render_example_shows_frame` and `scrub_4k_worst_step_within_budget` fail. The CI Mac is a VM without a hardware GPU; these need a check on a real Mac before release.
- **The design mock.** `docs/design/mock.html` still shows the old SOLO / MUTE / MONITOR mode row. `DESIGN.md` and the app have the channel strip.

## What to send back

For each problem, send the file (or a description of it), what you did, what you saw, and what you expected. A screenshot of the whole window helps, because the fault strip and the tabs show the state. Questions about scope go against `docs/SPEC.md` section 15 (out of scope for v1) and section 16 (open questions).

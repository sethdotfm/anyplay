# 122 Capture from AJA cards

## Goal

AJA cards show up as inputs in OPEN CAMERA next to cameras, with the modes that the card reports, the embedded audio, and the RP 188 timecode of the source as the live clock.

## Design

- The AJA NTV2 SDK (`libajantv2`) is MIT, so AnyPlay links it in process. No helper program and no install row: unlike DeckLink (ADR 0013), there is no license boundary to keep.
- Pin `libajantv2` by release tag and commit in `deps/versions.toml` (`[ajantv2]`). `deps/build-macos.sh` builds it as a static library with its demos, tools, tests, driver and plugin loading off, then links it with a small C++ shim (`crates/aja/shim/anyplay_aja.cpp`) into one shared library, `anyplay_aja`, that exports only a C ABI. Record the measured size in `[output]`. The MIT notice of `libajantv2` goes into `THIRD-PARTY-NOTICES.txt` and `SOURCES.txt`.
- Windows: the SDK's Windows headers assume MSVC, so the mingw cross-build of `deps/build-windows.sh` cannot compile it. A Windows build needs an MSVC step and is later. Until then the Windows build has no AJA layer and lists no AJA input.
- New package `crates/aja` (`anyplay-aja`). It owns a small seam, `CardLayer`, with three answers: the driver is missing, the list of cards (name, serial, input count, modes, embedded audio channels), and for an input the latest RP 188 timecode. Three layers sit behind it:
  - `NoDriver`: when the `anyplay_aja` library is not there. It lists nothing.
  - `Ntv2`: the real layer. It loads `anyplay_aja` at run time (`libloading`, already in the app through glutin) from the program's folder, the bundle's `Frameworks`, or the deps folder of a dev build, and checks the shim's ABI number. Nothing links it, so no build and no program start needs the SDK.
  - `Fake`: for tests. It holds cards and timecodes in memory.
- Without the AJA driver, the SDK finds no card. AnyPlay then shows no AJA input and says nothing about it: a computer without a card is the normal case.
- Device list: `anyplay_capture::aja` adds each card input as a `Camera` with the id prefix `aja:` (so the pairing memory keys on it), and its embedded audio as an `AudioInput` named `<card> · SDI AUDIO · <n> CH`. The name says the input number when a card has more than one input (`KONA 5 · IN 2`). Modes are the card's own list, progressive before interlaced, then sorted like ticket 108 (`normalize_modes`).
- Live clock: the timecode from the card feeds the same seam as DeckLink's RP 188 (ticket 113, `LiveClock`) and ticket 109's live clock. A source without RP 188 keeps the clock of ticket 109.
- KONA IP and Io IP cards receive SMPTE ST 2110 through the SDK, but only after a stream setup (`CNTV2Config2110` with SDP and multicast settings) that the operator would have to enter. That is not free, so this ticket lists ST 2110 as later and shows only the SDI and HDMI inputs of these cards.
- The picture path from the card into the player is shared with DeckLink input (ticket 113): frames go through the same shared memory layout (`ShmHeader`, ADR 0013). This ticket provides the list, the modes, the audio and the timecode; the frame path lands with 113's input wiring.

## Owns

- `crates/aja/` (new package `anyplay-aja`, with `shim/` for the C++ code)
- `crates/capture/src/aja.rs`, one `pub mod` line in `crates/capture/src/lib.rs`, `crates/capture/Cargo.toml`
- `crates/app/src/live.rs` (`SystemCapture` only: the list with the cards)
- `deps/versions.toml` (`[ajantv2]` and the `[output]` note), `deps/build-macos.sh` (the `ajantv2` step), `deps/common.sh` (`fetch_git`)
- `xtask/src/package.rs` (`SOURCES.txt` entry), `packaging/licenses/THIRD-PARTY-NOTICES.txt`
- `docs/SPEC.md` (a short section for AJA input)

## Depends on

108 (mode list rules), 109 (live clock). 113 for the `LiveClock` seam and the frame path. No settings row, so 105 is not needed.

## Parallel with

123 (NDI). This is area S12.

## Acceptance tests

- `aja_inputs_show_in_the_device_list`
- `aja_modes_are_the_cards_modes_sorted_like_cameras`
- `aja_card_with_two_inputs_shows_two_entries`
- `aja_embedded_audio_shows_as_an_audio_input`
- `no_aja_driver_shows_no_aja_inputs`
- `rp188_timecode_from_aja_feeds_the_live_clock`
- `aja_without_rp188_keeps_the_live_clock`
- `ajantv2_is_pinned_with_a_commit`
- `main_build_needs_no_ajantv2`

## Manual check with a real card

Listed in the PR, done by the operator: with the AJA driver installed and a KONA or Io connected, the card's input shows in OPEN CAMERA, a mode opens, the embedded channels meter, and the timecode of an SDI source with RP 188 runs in the top bar. Then uninstall the driver and check that the inputs are gone and nothing else changed.

## Done when

The acceptance tests exist with these names and pass in the fast group on macOS and Windows. The macOS deps script builds `libajantv2` and the shim, and the size note is in `versions.toml`. The PR lists the manual check and what is left for later (ST 2110, the Windows MSVC build, the frame path with 113).

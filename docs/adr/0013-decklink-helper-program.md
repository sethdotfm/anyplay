# DeckLink runs in a separate helper program

Status: proposed. The protocol below is version 1.0. MeyerPro must confirm the legal check below before release.

## Context

The operator wants SDI input and output through Blackmagic DeckLink cards. FFmpeg's `decklink` device needs `--enable-nonfree`, and a build with it cannot ship under the GPL. The DeckLink SDK has its own license and is not GPL. The AnyPlay packages are GPL 3 (see `README.md`).

## Decision

DeckLink support is a separate executable, `anyplay-decklink`, built against the Blackmagic DeckLink SDK (DeckLinkAPIDispatch). AnyPlay never links it. AnyPlay's FFmpeg build never gets `--enable-nonfree`.

- AnyPlay starts the helper through `anyplay-jobs`, so close kills it.
- Frames and audio travel through shared memory. A small control pipe carries commands and events (list devices, open input, open output, set mode, start, stop, status, error). The protocol has a version number. The helper and AnyPlay refuse to talk across a major version mismatch, and the settings row shows the reason.
- The helper is not part of the AnyPlay package. The operator installs it from the settings (INSTALL DECKLINK PLUGIN). It comes from a GitHub release asset on `sethdotfm/anyplay` over HTTPS, and AnyPlay checks a SHA-256 value published in the release before it installs the file in the per-user app data folder. Nothing downloads until the operator checks the box.
- AnyPlay never ships the Blackmagic Desktop Video driver. The settings row links to Blackmagic's download page when the driver is missing.
- CI builds the helper only when `DECKLINK_SDK_DIR` is set (a secret in CI, a path on a developer machine). The main build and its tests never need the SDK.

## Protocol, version 1.0

The control pipe is the helper's stdin (AnyPlay to helper) and stdout (helper to AnyPlay). Each message is one line of JSON that ends in `\n`, with a `type` field. Stderr is for the helper's log, and AnyPlay keeps its last line for the error text. A line over 64 KiB is a protocol error. The helper keeps writing events while it runs, so a closed pipe ends it after a crash of AnyPlay (see `anyplay-jobs`).

The version is `{major, minor}`. A new optional field or a new message type is a minor change, and a receiver ignores what it does not know. A change in the meaning of a field, or the removal of one, is a major change.

1. The helper writes `hello` first: `{type:"hello", version:{major,minor}, helper:"<helper build>", driver:<bool>}`. `driver` is false when Blackmagic Desktop Video is not installed.
2. AnyPlay answers with its own `hello`. If the majors differ, AnyPlay sends `bye` and ends the helper. The settings row shows FAILED with the two majors in plain words.

| Message | From | Fields | Meaning |
| --- | --- | --- | --- |
| `hello` | both | `version`, `helper` or `app`, `driver` (helper only) | Version check |
| `list_devices` | AnyPlay | none | Ask for the cards |
| `devices` | helper | `devices[]`: `id`, `name`, `input`, `output`, `key_fill`, `modes[]` (`id`, `width`, `height`, `fps_num`, `fps_den`, `interlaced`), `audio_channels` | The cards and what each card reports. Only the modes that the card reports |
| `open_input` | AnyPlay | `device`, `mode`, `audio_channels` | Start to capture. No frame flows before `start` |
| `open_output` | AnyPlay | `device`, `mode`, `key_fill` | Prepare to play out |
| `opened` | helper | `role` (`input` or `output`), `shm`, `width`, `height`, `fps_num`, `fps_den`, `audio_channels`, `sample_rate` | The open worked. `shm` names the shared memory |
| `set_mode` | AnyPlay | `mode` | Change the mode of the open device. The helper answers with `opened` |
| `start` / `stop` | AnyPlay | none | Begin or end the flow of frames |
| `status` | helper | `state` (`idle`, `running`, `no_signal`), `dropped` | Sent on each change and once a second while running |
| `timecode` | helper | `hours`, `minutes`, `seconds`, `frames`, `drop_frame` | The RP 188 timecode of the SDI source, once for each frame when present |
| `error` | helper | `code`, `reason` | Plain words for the operator. `code` is one of `no_driver`, `no_device`, `bad_mode`, `in_use`, `io`, `internal` |
| `close` | AnyPlay | none | Close the open device. The helper stays up |
| `bye` | AnyPlay | none | The helper exits |

### Shared memory

`opened.shm` is `{name, size}`. On macOS it is a POSIX shared memory name, and on Windows it is a named file mapping. The helper makes it and AnyPlay maps it. The area has a 64-byte header, then `slots` slots of one frame and its audio each.

| Offset | Type | Field |
| --- | --- | --- |
| 0 | `[u8;4]` | magic `APDL` |
| 4 | u32 | layout version (1) |
| 8 | u32 | slot count |
| 12 | u32 | bytes for the picture in a slot (BGRA, 8 bit, rows packed) |
| 16 | u32 | bytes for the audio in a slot (interleaved s32 samples) |
| 20 | u32 | audio channels |
| 24 | u64 | write count: slots the writer completed |
| 32 | u64 | read count: slots the reader took |
| 40 | u64 | dropped: slots the writer overwrote |

All numbers are little-endian. The writer fills slot `write count % slots`, then raises the write count. For input the helper writes and AnyPlay reads. For output it is the other way. A reader that is more than `slots` behind skips to the newest slot and counts the drop.

## Install layout and release assets

- Release tag: `decklink-v<helper version>`, for example `decklink-v1.0.0`. The helper version is a constant of the client crate and follows the protocol major.
- Assets: `anyplay-decklink-macos-aarch64` and `anyplay-decklink-windows-x64.exe`, each with a `<asset>.sha256` file. The checksum file holds the hash and the asset name on one line, like `sha256sum` writes it. AnyPlay downloads the checksum first, then the asset, and installs only when the two match. It refuses any URL that is not HTTPS.
- Install folder: `AnyPlay/plugins/decklink` under the per-user data folder (`~/Library/Application Support` on macOS, `%LOCALAPPDATA%` on Windows). AnyPlay writes a staging folder and renames it, so a failed install leaves nothing. A text file in the folder holds the installed version.
- Reading the state never downloads and never creates the folder. Only the box in the settings starts a download.
- The macOS helper must be signed and notarized before a release, or Gatekeeper may stop it. This is part of the open release check.

## Parts and their state

| Part | Where | State |
| --- | --- | --- |
| Protocol, client, install, device list entries, settings row | `crates/decklink`, `crates/capture`, `crates/ui`, `crates/app` | Written and tested with a fake helper |
| Helper: hello, list devices | `helpers/decklink` | Written, not built against a real SDK |
| Helper: open, start, shared memory, timecode | `helpers/decklink` | Not written. Needs a real card |
| Start of the helper from the app, frames into mpv, output playback | `crates/app` | Not wired. Waits for the live modes and live clock work and for a card |

## Consequences

- The GPL app and the Blackmagic-licensed code are two programs that talk over a documented protocol. This is the reason for the process boundary.
- A fake helper that speaks the protocol lets the fast group test install, checksum failure, removal, the device list and the protocol without hardware.
- A frame copy through shared memory costs time. The live latency budget of SPEC section 11 applies to DeckLink input as it does to cameras.
- Open legal check: MeyerPro confirms that the helper's license permits redistribution as a GitHub release asset, and that the shared-memory and pipe boundary keeps the two programs separate for GPL purposes. Until then the release job stays disabled.
- Open question for the same check: whether the helper source may stay in this repository, or must live in a separate repository with its own release assets. The code is written so that moving `helpers/decklink/` changes only paths and the download URL.

## NDI uses the same boundary (ticket 123)

The NDI SDK is proprietary and its license is not GPL-compatible, so NDI input follows the same decision: a separate helper program, `anyplay-ndi`, built against the NDI SDK, that AnyPlay never links.

- **Own repository.** The helper source, its build and its tests are in `sethdotfm/anyplay-ndi`. This repository has no helper source, no build target and no CI job for it, and `main_build_needs_no_ndi_sdk` keeps the SDK out.
- **Protocol 1.1.** Same framing, version rule and error codes as the DeckLink helper, with its own messages and its own version: `docs/PROTOCOL.md` in the helper repository, and `crates/ndi/src/protocol.rs` here. The shared memory has its own layout (`crates/ndi/src/shm.rs`): each slot carries the audio and the timecode of its picture. The helper writes, AnyPlay reads, and a reader that is late goes on at the newest slot.
- **Runtime.** The helper loads the NDI runtime at run time, so it starts on a computer without it and says so in its `hello`. AnyPlay never ships the runtime or NDI Tools; the row links to https://ndi.video/tools/.
- **Attribution**, as the NDI SDK license asks: the row shows "NDI® is a registered trademark of Vizrt NDI AB.", and the helper's README carries the same line and the link https://ndi.video.
- **Faults.** The helper is replaced when it crashes or when it says nothing for 8 s, and the source goes on in the same stream (SPEC 5.7). The helper removes its shared memory itself, and AnyPlay removes it when the helper could not.
- **Install.** The same rules as above, from the release `v<helper version>` of `sethdotfm/anyplay-ndi`, in the folder `AnyPlay/plugins/ndi`. The helper version has the major and minor of the protocol. The text file in the folder also holds the SHA-256 of what AnyPlay installed. AnyPlay removes or replaces only a file that still has this value, so a helper that was put there by hand stays.
- **No release exists.** Until one does, the row shows NOT AVAILABLE and nothing downloads.
- The legal check above covers NDI too, and adds two questions: whether the NDI SDK license allows the helper as a release asset of a GPL project, and whether the helper may carry the NDI runtime library or must leave it to NDI Tools (the current design).

| Part | Where | State |
| --- | --- | --- |
| Messages, client, install, timecode, source list, settings row | `crates/ndi`, `crates/capture`, `crates/ui`, `crates/app` | Written and tested with a fake helper |
| Shared memory to mpv, loss and return, live clock, format fact | `crates/player`, `crates/app` | Written and tested with a fake helper. The first version played real sources on a Mac |
| The helper | `sethdotfm/anyplay-ndi` | Written, not released |
| NDI HX detection | `sethdotfm/anyplay-ndi` | Not possible: the standard SDK gives decoded frames and does not name the sender's codec |
| Windows with the real helper and real sources | | Not tried |
| Release, signing, the legal check | | Open |

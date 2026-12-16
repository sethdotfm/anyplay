# DeckLink runs in a separate helper program

Status: proposed. MeyerPro must confirm the legal check below before release.

## Context

The operator wants SDI input and output through Blackmagic DeckLink cards. FFmpeg's `decklink` device needs `--enable-nonfree`, and a build with it cannot ship under the GPL. The DeckLink SDK has its own license and is not GPL. AnyPlay is GPL (see `AGENTS.md`).

## Decision

DeckLink support is a separate executable, `anyplay-decklink`, built against the Blackmagic DeckLink SDK (DeckLinkAPIDispatch). AnyPlay never links it. AnyPlay's FFmpeg build never gets `--enable-nonfree`.

- AnyPlay starts the helper through `anyplay-jobs`, so close kills it.
- Frames and audio travel through shared memory. A small control pipe carries commands and events (list devices, open input, open output, set mode, start, stop, status, error). The protocol has a version number. The helper and AnyPlay refuse to talk across a major version mismatch, and the settings row shows the reason.
- The helper is not part of the AnyPlay package. The operator installs it from the settings (INSTALL DECKLINK PLUGIN). It comes from a GitHub release asset on `sethdotfm/anyplay` over HTTPS, and AnyPlay checks a SHA-256 value published in the release before it installs the file in the per-user app data folder. Nothing downloads until the operator checks the box.
- AnyPlay never ships the Blackmagic Desktop Video driver. The settings row links to Blackmagic's download page when the driver is missing.
- CI builds the helper only when `DECKLINK_SDK_DIR` is set (a secret in CI, a path on a developer machine). The main build and its tests never need the SDK.

## Consequences

- The GPL app and the Blackmagic-licensed code are two programs that talk over a documented protocol. This is the reason for the process boundary.
- A fake helper that speaks the protocol lets the fast group test install, checksum failure, removal, the device list and the protocol without hardware.
- A frame copy through shared memory costs time. The live latency budget of SPEC section 11 applies to DeckLink input as it does to cameras.
- Open legal check: MeyerPro confirms that the helper's license permits redistribution as a GitHub release asset, and that the shared-memory and pipe boundary keeps the two programs separate for GPL purposes. Until then the release job stays disabled.
- Open question for the same check: whether the helper source may stay in this repository, or must live in a separate repository with its own release assets. The code is written so that moving `helpers/decklink/` changes only paths and the download URL.

# 113 Add DeckLink input and output as an installable plugin

## Goal

The operator checks INSTALL DECKLINK PLUGIN in the settings, and DeckLink cards then show up as inputs in OPEN CAMERA and as an output for playback.

## Design

- ADR `docs/adr/0013-decklink-helper-program.md` is part of this ticket. Write it first, and keep it in step with the code.
- A separate helper program, not a library. `anyplay-decklink` is its own executable, built against the Blackmagic DeckLink SDK (DeckLinkAPIDispatch). It is not GPL and AnyPlay never links it. AnyPlay's FFmpeg build never gets `--enable-nonfree`. AnyPlay starts the helper through `anyplay-jobs` and swaps frames and audio with it over shared memory plus a small control pipe, with a versioned protocol that the ADR documents. Name the remaining legal check in the ADR; MeyerPro confirms it.
- Settings checkbox: INSTALL DECKLINK PLUGIN in the SETTINGS panel.
  - Checking it downloads the helper for this platform from a GitHub release asset on `sethdotfm/anyplay` over HTTPS, verifies a SHA-256 published in the release, and installs it in the per-user app data folder. Unchecking removes it.
  - The row shows its state: NOT INSTALLED, INSTALLING with a spinner, INSTALLED with the version, or FAILED with the reason in plain words.
  - Without Blackmagic Desktop Video installed, the row says so and links to Blackmagic's download page. AnyPlay never ships the driver.
  - No download happens without the operator checking the box. A new dependency for HTTPS needs a reason and a package-size check in the commit message.
- Input: DeckLink inputs show in OPEN CAMERA's device list next to cameras, with the modes that the card reports (only those, sorted like ticket 108) and the embedded audio channels. Live mode works as for cameras. Use the embedded timecode of the SDI source (RP 188) when present (ties to ticket 109).
- Output: an OUTPUT setting picks a DeckLink output and a mode. Playback sends frames and audio to it in sync, with key and fill output when the card supports it and the file has alpha.
- Build and CI: a separate xtask target and a CI job build the helper only when `DECKLINK_SDK_DIR` is set, and attach it to releases (the release job stays disabled until the legal check in the ADR is done). The main build and its tests never need the SDK.
- Tests use a fake helper that speaks the protocol, so the protocol, install, checksum failure, removal and the device list are testable without hardware.
- Manual check with a real card, listed in the PR: input shows in the device list, a mode opens, audio channels meter, output plays in sync.

## Owns

- `crates/decklink/` (new package `anyplay-decklink-client`: protocol, install, helper process)
- `helpers/decklink/` (the helper program source, built only with the SDK)
- `crates/capture/src/` (device list entry for DeckLink)
- `crates/ui/src/panels/settings.rs` (the checkbox row and the OUTPUT setting)
- `crates/app/src/settings.rs`
- `xtask/src/` (helper build target), `.github/workflows/` (helper job)
- `docs/adr/0013-decklink-helper-program.md`, `docs/SPEC.md` (new section for DeckLink), `crates/ui/src/labels.rs`, `approved_words.txt`

## Depends on

108 (mode list rules), 109 (live clock). 105 (settings panel layout) for the row.

## Parallel with

none. This is its own area, S8.

## Acceptance tests

- `protocol_roundtrips_every_message`
- `protocol_refuses_a_major_version_mismatch`
- `fake_helper_lists_devices`
- `decklink_inputs_show_in_the_device_list`
- `decklink_modes_are_the_cards_modes_sorted_like_cameras`
- `install_checks_the_sha256_before_it_installs`
- `install_fails_on_a_checksum_mismatch_and_leaves_nothing`
- `install_downloads_nothing_until_the_box_is_checked`
- `uncheck_removes_the_helper`
- `row_shows_not_installed_installing_installed_and_failed`
- `row_links_to_blackmagic_when_the_driver_is_missing`
- `helper_runs_through_anyplay_jobs_and_close_kills_it`
- `rp188_timecode_feeds_the_live_clock`
- `main_build_needs_no_decklink_sdk`

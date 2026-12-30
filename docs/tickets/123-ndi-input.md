# 123 Receive NDI sources

The helper has since moved to `sethdotfm/anyplay-ndi`, so `helpers/ndi/`, `cargo xtask ndi-helper` and the CI job below are gone, and the release is on that repository. ADR 0013 has what is true now.

## Goal

The operator checks INSTALL NDI PLUGIN in the settings, and the NDI sources on the network then show up in OPEN CAMERA, grouped by computer. A source opens like a camera, with its audio and its NDI timecode as the live clock.

## Design

- The NDI SDK is proprietary and not GPL-compatible. NDI support is a separate helper program, `anyplay-ndi`, built against the NDI SDK, like the DeckLink helper of ADR 0013. AnyPlay never links the NDI SDK. ADR 0013 gets a short section that says the same boundary covers NDI; the legal check named there covers both helpers.
- Reuse ticket 113: the control pipe (one JSON object for each line, `Version`, the major version check), the shared memory layout (`ShmHeader`), the helper start through `anyplay-jobs`, the HTTPS fetch and the SHA-256 check. NDI adds its own messages on the same framing: `list_sources`, `sources`, `open_source` (with a bandwidth), `opened`, `format` (a change of size, rate or codec), `timecode`, `error`, `bye`.
- New package `crates/ndi` (`anyplay-ndi-client`): the NDI messages, the helper client, the install, and the NDI timecode math. `helpers/ndi/` holds the helper source, built only with the SDK.
- Settings row: INSTALL NDI PLUGIN in the SETTINGS panel, the same row as 113 with the same four states: NOT INSTALLED, INSTALLING with a spinner, INSTALLED with the version, FAILED with the reason in plain words. Checking it downloads `anyplay-ndi-<platform>` from the release `ndi-v<version>` on `sethdotfm/anyplay` over HTTPS, checks the SHA-256 published next to it, and installs it in the per-user app data folder (`AnyPlay/plugins/ndi`). Unchecking removes it. Nothing downloads before the box is checked.
- Without the NDI runtime, the row says so and links to the NDI download page. AnyPlay never ships the NDI runtime or NDI Tools.
- Attribution, as the NDI SDK license asks: the row carries the line "NDI® is a registered trademark of Vizrt NDI AB.", the package notices carry the same line and the link https://ndi.video, and the UI uses "NDI" only as the name of the protocol.
- Sources: each NDI source shows as a `Camera` with the id prefix `ndi:` and the full source name (`HOST (SOURCE)`). The list puts them after cameras and cards, grouped by host and sorted by name inside a group, and shows `NDI · HOST · SOURCE`. NDI audio shows as the source's `AudioInput` with the same id (`NDI · HOST · SOURCE · AUDIO`). NDI tells the channel count only after open, so the name has no count.
- Receive full NDI and NDI HX (H.264 and HEVC). The helper asks for the highest bandwidth. The standard SDK gives decoded frames and does not name the sender's codec; telling HX apart needs the NDI Advanced SDK or a later check, and until then the helper reports full NDI. The format of the source is a fact in the live fact strip: `NDI`, `NDI HX`, the frame rate, and the bandwidth (`HIGHEST`, `LOWEST`). An NDI source has no fixed mode list: the source sets size and rate, so the mode list holds the one current format.
- Live clock: the NDI timecode (100 ns ticks) becomes HH:MM:SS:FF at the source's rate and feeds the `LiveClock` seam of 113 and the clock of ticket 109. A synthesized timecode (the NDI "no timecode" value) leaves the clock of ticket 109 as it is.
- Build and CI: `cargo xtask ndi-helper` and a CI job build the helper only when `NDI_SDK_DIR` is set (a secret in CI, a path on a developer machine). The release upload step stays disabled until the legal check in ADR 0013 is done. The main build and its tests never need the SDK.
- Tests use a fake helper that speaks the NDI messages, so the protocol, the install, the checksum failure, the removal, the source list and the timecode are testable without a network source.

## Owns

- `crates/ndi/` (new package `anyplay-ndi-client`: messages, helper client, install, timecode)
- `helpers/ndi/` (the helper program source, built only with the SDK)
- `crates/capture/src/ndi.rs`, one `pub mod` line in `crates/capture/src/lib.rs`, `crates/capture/Cargo.toml`
- `crates/ui/src/panels/settings_panel.rs` (the INSTALL NDI PLUGIN row; the DeckLink row and the NDI row share one function), `crates/ui/src/model.rs`, `crates/ui/src/action.rs` (own block), `crates/ui/tests/settings_panel.rs`
- `crates/app/src/settings.rs` (the `ndi` flag), `crates/app/tests/settings.rs`
- `xtask/src/ndi.rs`, the `ndi-helper` line in `xtask/src/main.rs`, `.github/workflows/ndi-helper.yml`
- `docs/adr/0013-decklink-helper-program.md` (the NDI section), `docs/SPEC.md` (a short section for NDI), `crates/ui/src/labels.rs`, `approved_words.txt`

## Depends on

113 (protocol, install, settings row, `LiveClock`). 108 (mode list rules), 109 (live clock). 105 for the settings panel layout.

## Parallel with

122 (AJA). This is area S12.

## Acceptance tests

- `ndi_protocol_roundtrips_every_message`
- `ndi_protocol_refuses_a_major_version_mismatch`
- `fake_ndi_helper_lists_sources`
- `ndi_sources_show_grouped_in_the_device_list`
- `ndi_audio_shows_as_an_audio_input`
- `ndi_format_shows_codec_bandwidth_and_rate`
- `ndi_timecode_becomes_smpte_at_the_source_rate`
- `ndi_timecode_feeds_the_live_clock`
- `synthesized_ndi_timecode_keeps_the_live_clock`
- `ndi_install_checks_the_sha256_before_it_installs`
- `ndi_install_fails_on_a_checksum_mismatch_and_leaves_nothing`
- `ndi_install_downloads_nothing_until_the_box_is_checked`
- `ndi_uncheck_removes_the_helper`
- `ndi_row_shows_not_installed_installing_installed_and_failed`
- `ndi_row_links_to_ndi_when_the_runtime_is_missing`
- `ndi_row_shows_the_trademark_line`
- `ndi_helper_runs_through_anyplay_jobs_and_close_kills_it`
- `main_build_needs_no_ndi_sdk`

## Manual check on a real network

Listed in the PR, done by the operator: with the plugin installed and NDI Tools' Test Patterns (or a camera that sends NDI) on the same network, the sources show grouped by computer in OPEN CAMERA, a full NDI source and an NDI HX source each open, the audio meters, the fact strip shows NDI or NDI HX with the rate and bandwidth, and a source that sends timecode runs the live clock.

## Done when

The acceptance tests exist with these names and pass in the fast group on macOS and Windows. The helper job is in CI and skips without `NDI_SDK_DIR`. The release upload is off. The PR lists the manual check and the legal check.

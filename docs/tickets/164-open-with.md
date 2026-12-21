# 164 Open media files from Finder and Explorer with Open With

## Goal

The operator right-clicks a media file in Finder or Explorer, selects Open With, then AnyPlay, and the file opens in AnyPlay. AnyPlay never becomes the default app for any type.

## Design

- ADR 0014 records the decision and the routing rule.
- `packaging/open-with.txt` lists the extensions. It equals the "All supported files" filter of the open dialog without `ps`. A fast test in `crates/app` keeps the two equal.
- macOS: `Info.plist` has one `CFBundleDocumentTypes` entry, role Viewer, `LSHandlerRank` Alternate. `cargo xtask package` writes the extensions into it.
- macOS: winit 0.30 drops the open-documents Apple Event. `crates/app/src/open_with.rs` installs an `NSAppleEventManager` handler at `NSApplicationWillFinishLaunchingNotification`, so a cold start and a running window both get the file.
- An Empty window opens the file in place. Any other window sends it to a new window, as OPEN IN NEW WINDOW does.
- Windows: `cargo xtask package` generates `openwith.wxs` (component group `OpenWith`) for the MSI. It writes `Applications\AnyPlay.exe` (with `SupportedTypes`), the ProgID `AnyPlay.Media` and `.<ext>\OpenWithProgids` under `HKMU\Software\Classes`. It never writes the default value of an extension key. Uninstall removes the values and the two AnyPlay keys.
- The Windows zip has no installer, so Open With needs the MSI.
- AIFF is not in the list: SPEC section 2 and the open dialog do not have it. A later ticket that adds AIFF to the format table adds it here too.

Source: operator request of 2026-12-21 for the V1 peer review. Follow `AGENTS.md`.

## Owns

- `packaging/open-with.txt`, `packaging/macos/Info.plist`, `packaging/windows/anyplay.wxs`
- `xtask/src/package.rs` (the list reader), `xtask/src/package_macos.rs` (`render_plist`), `xtask/src/package_windows.rs` (`open_with_wxs` and the MSI test)
- `crates/app/src/open_with.rs`, `crates/app/tests/open_with.rs`, two call sites in `crates/app/src/app.rs`, `crates/app/Cargo.toml`
- `docs/adr/0014-open-with-routing.md`, `docs/SPEC.md` sections 4.1, 13 and 15 (Open With is a way to open a file, so it sits in 4.1 File mode, not in 5 Live mode), `docs/VERIFICATION.md`

## Depends on

051, 052, 074 (the packages and the MSI).

## Acceptance tests

- `open_with_list_matches_the_open_dialog`
- `plist_lists_open_with_types_as_alternate`
- `plist_gets_the_workspace_version`
- `wxs_offers_open_with_and_sets_no_default`
- `empty_window_opens_first_file_in_place`
- `window_with_a_file_sends_every_file_to_a_new_window`
- `queued_files_reach_the_first_frame_once`
- `offered_extensions_skip_postscript_and_keep_the_media`
- `bundle_plist_keys` (long, macOS)
- `msi_installs_runs_uninstalls` (long, Windows): the install writes the Open With entries and leaves the default app of `.mov` as it was, and the uninstall removes them.
- Manual: the Finder and Explorer rows in `docs/VERIFICATION.md`.

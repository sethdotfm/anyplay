# 072 Use the AnyPlay icon for the window

## Goal

The running window, the macOS Dock, the Windows taskbar and title bar, the exe and the installer all show the AnyPlay icon (the cyan play triangle on black).

## Problem

The app never sets a window icon, so eframe falls back to its own default icon (the egui project logo, a white hexagon). Operators see that logo on macOS and Windows while AnyPlay runs. Only the .exe file and the .app bundle carry the AnyPlay icon.

## Owns

- `packaging/brand/anyplay.png` (new, 1024 px master taken from `packaging/macos/AnyPlay.icns`)
- `crates/app/src/main.rs` or `crates/app/src/app.rs` (`ViewportBuilder::with_icon` only)
- `xtask/src/package_windows.rs`, `xtask/src/package_macos.rs` (check that both icons come from the master)

## Depends on

Nothing.

## Parallel with

All tickets. 073 and 074 also edit `package_windows.rs`; rebase.

## Acceptance tests

- `window_icon_is_anyplay`: the viewport icon passed to eframe decodes to the master PNG's pixels at its size.
- `window_icon_is_not_eframe_default`
- `ico_and_icns_match_master` (xtask): each size in the .ico and .icns matches the master scaled down, within a small tolerance.
- Manual (ticket 054 list): the Dock, taskbar and title bar show the cyan icon.

## Notes

- Embed the icon PNG with `include_bytes!` at a small size (256 px is enough for the window). Note the binary size change.

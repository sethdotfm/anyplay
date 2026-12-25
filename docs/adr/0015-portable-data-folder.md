# 0015 Portable data folder beside the app

Status: accepted

## Context

Operators run AnyPlay from the zip on more than one machine, and want their settings and their LUT files to travel with it. The settings file lived only in the OS folder (`~/Library/Application Support/AnyPlay`, `%APPDATA%\AnyPlay`). The operator asked for user storage without a configurator.

## Decision

- A folder named `AnyPlay Data` beside the app holds the settings when it exists. It sits beside `AnyPlay.app` on macOS and beside `AnyPlay.exe` on Windows. AnyPlay also looks one folder up, because the Windows package is a folder of its own: a Mac copy and a Windows copy on one USB drive then share the folder at the top. Order: `ANYPLAY_CONFIG_DIR`, then beside the app, then one folder up, then the OS folder (SPEC 13.1).
- AnyPlay makes the folder only when the operator presses MAKE PORTABLE. The operator can also make it by hand. Either way the operator chooses portable mode. If AnyPlay made it, every copy unzipped into a writable folder would turn portable without anyone choosing it. Copies under `C:\Program Files` would fail to save, because that folder is read only.
- MAKE PORTABLE copies the settings and the LUT files, and changes nothing if a step fails. It removes the folder it made, because an empty one would win at the next start and look like lost settings.
- `settings.json` has shared values at the top and one section for each computer. An audio device, a path or a screen size of one computer is wrong on the next. The section name is a hash (the hardware UUID on macOS, the computer name on Windows), so the drive does not carry the names of the computers it was in.
- A save merges into the file and keeps the keys and words it does not know. The copies on one drive can have different versions, and the older one must not remove the settings of the newer one.
- On macOS the folder is beside the bundle, never inside it. A write inside `AnyPlay.app` breaks its ad hoc signature.
- A `LUTs` folder beside the settings file holds the operator's `.cube` files. LOAD lists them, and the file dialog starts there. AnyPlay reads the folder only when SETTINGS opens and parses a file only when the operator chooses it.
- The LUT in use is still not saved (ADR 0012). If a LUT came back at start, it would change the picture of a verification player without the operator choosing it.
- Crash logs stay in the OS folder.

## Consequences

- On macOS a quarantined app runs from a random read-only path (App Translocation), and the folder is not found. Removing the quarantine flag, step 2 of the packaged-app check, fixes it.
- Version 0.2.0-rc.2 and older rewrite the whole file. A drive must not mix one of them with a newer copy.
- macOS cannot write to an NTFS drive, so a shared drive must be exFAT. macOS writes `._` files there, and the LUT list skips them.
- Two copies of AnyPlay beside one `AnyPlay Data` folder share a settings file, and each writes only the values that it changed, as two windows already do (ADR 0007).
- Proof: the acceptance tests of ticket 170, `portable_folder_beside_the_app_wins` and `lut_folder_lists_cube_files_by_name` (both platforms, in CI), `load_lists_the_lut_folder`, and the manual rows in `docs/VERIFICATION.md`.

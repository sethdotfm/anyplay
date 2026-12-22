# 0014 Portable data folder beside the app

Status: accepted

## Context

Operators run AnyPlay from the zip on more than one machine, and want their settings and their LUT files to travel with it. The settings file lived only in the OS folder (`~/Library/Application Support/AnyPlay`, `%APPDATA%\AnyPlay`). The operator asked for user storage without a configurator.

## Decision

- A folder named `AnyPlay Data` beside the app holds the settings when it exists. It sits beside `AnyPlay.app` on macOS and beside `AnyPlay.exe` on Windows. Order: `ANYPLAY_CONFIG_DIR`, then that folder, then the OS folder (SPEC 13.1).
- AnyPlay never makes the folder. The operator makes it to choose portable mode. If AnyPlay made it, every copy unzipped into a writable folder would turn portable without anyone choosing it. Copies under `C:\Program Files` would fail to save, because that folder is read only.
- On macOS the folder is beside the bundle, never inside it. A write inside `AnyPlay.app` breaks its ad hoc signature.
- A `LUTs` folder beside the settings file holds the operator's `.cube` files. LOAD lists them, and the file dialog starts there. AnyPlay reads the folder only when SETTINGS opens and parses a file only when the operator chooses it.
- The LUT in use is still not saved (ADR 0012). If a LUT came back at start, it would change the picture of a verification player without the operator choosing it.
- Crash logs stay in the OS folder.

## Consequences

- On macOS a quarantined app runs from a random read-only path (App Translocation), and the folder is not found. Removing the quarantine flag, step 2 of the packaged-app check, fixes it.
- Two copies of AnyPlay beside one `AnyPlay Data` folder share a settings file, and the last one to close wins, as two windows already do.
- Proof: `portable_folder_beside_the_app_wins` and `lut_folder_lists_cube_files_by_name` (both platforms, in CI), `load_lists_the_lut_folder`, and the manual rows in `docs/VERIFICATION.md`.

# 074 Add a Windows installer

## Goal

Besides the portable zip, Windows gets an MSI that installs AnyPlay, adds a Start menu entry, and uninstalls cleanly from Settings > Apps.

## Design

- Build an MSI with WiX Toolset v5 (`dotnet tool`) on the Windows CI runner. MSI suits IT deployment (Intune, Group Policy) better than an exe installer.
- Per-user install by default to `%LOCALAPPDATA%\Programs\AnyPlay` (no admin prompt), with an "all users" choice that installs to `Program Files` and needs admin.
- The installed layout is the portable layout of 073.
- Start menu shortcut. No desktop shortcut unless the operator ticks it. No file associations in this ticket.
- Upgrade: a newer MSI replaces an older one (stable `UpgradeCode`, `MajorUpgrade`). Uninstall removes every installed file and the shortcut. It leaves the settings file and crash logs, and the uninstall dialog says where they are.
- `cargo xtask package` on Windows writes both the zip and the MSI. CI uploads both.

## Owns

- `packaging/windows/anyplay.wxs` (new)
- `xtask/src/package_windows.rs` (the MSI step), `.github/workflows/ci.yml` (WiX install and artifact upload only)
- `docs/SPEC.md` 13, `docs/VERIFICATION.md`, `README.md` (install section)

## Depends on

073 (the layout). Start the WiX source at once; rebase on 073 before the PR is ready.

## Parallel with

072 and 073 edit `package_windows.rs`.

## Acceptance tests

- `wxs_lists_every_package_file` (xtask): every file of the portable layout is a component in the `.wxs`, and nothing else.
- `wxs_upgrade_code_is_stable`
- Long, Windows `msi_installs_runs_uninstalls`: `msiexec /i` per user in quiet mode, run the installed `AnyPlay.exe --version`, `msiexec /x`, then the install folder and the shortcut are gone.
- Long, Windows `msi_upgrade_replaces_older`: install a build with a lower version, install this one, only one entry in the installed programs list.

## Notes

- WiX is a build tool only; it adds nothing to the package. Record the MSI size.
- Signing is out of scope here. Note the SmartScreen warning in VERIFICATION.md.
- `--version` may not exist: add it in `crates/app/src/cli.rs` if needed, in this ticket.

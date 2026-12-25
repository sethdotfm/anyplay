# Install

Get the package from the [releases page](https://github.com/sethdotfm/anyplay/releases). AnyPlay has no automatic update.

## macOS

AnyPlay needs macOS 13 or later and Apple Silicon.

1. Unzip `AnyPlay-<version>-macos-arm64.zip`.
2. Apple has not notarized the app, so macOS blocks it. Clear the quarantine flag one time, in Terminal, in the folder that has the app:

```bash
xattr -dr com.apple.quarantine AnyPlay.app
```

3. Open `AnyPlay.app`.

## Windows

AnyPlay needs Windows 10 or 11, x64, and a graphics driver with OpenGL 2. Some virtual machines and remote sessions have no such driver. AnyPlay then shows a message and does not open.

There are two packages:

- **MSI.** It installs for you only, to `%LOCALAPPDATA%\Programs\AnyPlay`, and asks for no administrator. Select Advanced to install for all users or to add a desktop shortcut.
- **Zip.** Unzip the folder and start `AnyPlay.exe`. Keep all the files of the folder together.

The MSI and the program are not signed, so SmartScreen can show a warning.

To install with no windows, for one user:

```bash
msiexec /i AnyPlay-<version>-windows-x64.msi /qn
```

Add `ALLUSERS=1` for all users, and `ADDLOCAL=ALL` for the desktop shortcut.

To remove AnyPlay, use Settings, then Apps. Your settings and the crash logs stay.

## Linux

Linux x64 is experimental. There is no package, no camera input and no hardware decode. [Build it from the source](https://github.com/sethdotfm/anyplay/blob/main/docs/LINUX.md).

## Open With

AnyPlay is in the Open With menu of Finder. On Windows, the MSI adds it to the Open With menu of Explorer, and the zip does not. AnyPlay never becomes the default app.

## Start from a terminal

`anyplay <path>` opens a file.

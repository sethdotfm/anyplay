DISCLOSURE: This was written by an LLM.

# AnyPlay

AnyPlay is a small desktop player for checking recorded media. Open a file or a camera. AnyPlay shows the picture, the audio meters, the bit rate, the color tags and the metadata. You decide if the values are correct.

It is an internal MeyerPro tool for macOS (Apple Silicon) and Windows x64. The build is GPL.

![A 16-channel file playing, with the meters and the FILE tab](docs/images/playing.png)

## What it shows

- **Picture.** Frame-accurate scrub, frame step, and J/K/L shuttle. The readout shows the timecode and the frame number.
- **Meters.** Up to 32 channels from all audio tracks: sample peak with peak hold, RMS, and the highest peak since RESET. Loudness to EBU R 128: momentary, short-term and integrated LUFS, and true peak in dBTP.
- **Monitor.** SOLO, MUTE and MONITOR select which channels you hear. They do not change the meters.
- **Tabs.** FILE, VIDEO, AUDIO, COLOR and METADATA show the values from the file header.
- **MEASURE FILE.** This reads the whole file and gives the bit rate graph, the real frame rate, and the whole-file loudness. The loudness source is the same as for the meters: the whole track for a stereo or surround track, otherwise the monitor pair. It runs only when you press it.
- **Fault strip.** The top bar is grey when there is no fault. A caution is amber and a warning is red. Each one has a text label. Press it to go to the evidence.

![A file with no color tags: the COLOR ASSUMED caution and the amber badges](docs/images/color-assumed.png)

## Formats

| Item | Supported |
| --- | --- |
| Containers | MOV, MP4, MKV, MXF, AVI |
| Video | H.264, HEVC (also 10-bit and HDR), ProRes, MPEG-4 Part 2 (Xvid, DivX), MJPEG, DV, uncompressed |
| Audio | PCM, AAC, AC-3, E-AC-3, MP2, MP3, ALAC, FLAC, Opus, ADPCM |
| Camera | UVC devices, raw YUV and MJPEG, with an audio input as a pair |

HDR is tone-mapped to SDR and has a badge. AnyPlay does not change the color of the file and does not apply the display profile unless you set it.

## Use

- Open a file with OPEN, with Cmd/Ctrl+O, or drop it on the window. While you drag a file over the window, it shows two zones: "Play in this window" and "Open new window".
- From a terminal: `anyplay <path>`.
- Keys: Space plays and stops. J, K and L shuttle. Left and right arrows step one frame. Home and End go to the start and the end. Alt (Option on macOS) with 1 to 0 solos channels 1 to 10.
- A file opens stopped on the first frame, so no sound plays until you press PLAY. The setting "Play on open" changes this.
- CLOSE frees everything: the player, the helper processes, the file handle. You can eject a share or delete the file at once.

On open, AnyPlay reads only the file header. Work that reads the whole file is a job that you start.

## Install

macOS: unzip `AnyPlay-macos-arm64.zip`. The app is not notarized, so clear the quarantine flag once:

```bash
xattr -dr com.apple.quarantine AnyPlay.app
```

Windows: run the MSI from the `AnyPlay-windows-x64` artifact. It installs for you only, to `%LOCALAPPDATA%\Programs\AnyPlay`, with no admin prompt, and adds AnyPlay to the Start menu. Select Advanced to install for all users (needs admin) or to add a desktop shortcut. For IT deployment, `msiexec /i AnyPlay-<version>-windows-x64.msi /qn` installs per user; add `ALLUSERS=1` for all users and `ADDLOCAL=ALL` for the desktop shortcut. Uninstall from Settings > Apps; it keeps your settings and crash logs. The MSI is not signed, so SmartScreen can warn. You can also unzip `AnyPlay-windows-x64.zip` and start `AnyPlay.exe` with no install. AnyPlay needs an OpenGL 2 graphics driver. On a PC without one (some virtual machines and remote sessions), it shows a message and does not open.

## Build

You need Rust (stable). The native libraries (one shared FFmpeg and libmpv) are pinned in `deps/versions.toml`.

```bash
cargo xtask deps
```

```bash
cargo run -p anyplay -- path/to/file.mov
```

```bash
cargo xtask package
```

Tests: `cargo test --workspace` is the fast group. `cargo xtask gen-media` makes the test media, and `cargo xtask test-long` runs the media, player and release tests. `cargo xtask bench` measures the budgets in `docs/SPEC.md` section 11.

## Status

| Area | Evidence |
| --- | --- |
| macOS | Unit, UI, media, player and release tests pass on an M1 Pro. CI runs the same tests on a macOS VM, where tests that need a hardware GPU report a skip. The packaged app runs from another path and loads only its own libraries. |
| Windows | CI builds and tests the logic, the player without a window and the release loop. The window, the picture, drag and drop, sound and cameras are not verified until a person runs `docs/VERIFICATION.md` on a Windows PC. |
| Camera | Tested with fakes and the permission-denied path. A real camera picture in the packaged app is not verified yet. |

## Documents

- `docs/SPEC.md`: what v1 does.
- `DESIGN.md`: how the UI looks.
- `docs/adr/`: the decisions and their reasons.
- `docs/VERIFICATION.md`: the manual checks.
- `AGENTS.md`: rules for people and agents who change the code.

Most of this code and these documents were written with AI help (Claude). A person must review them before anyone relies on the tool.

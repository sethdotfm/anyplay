DISCLOSURE: This was written by an LLM.

# AnyPlay

AnyPlay is a small desktop player for checking recorded media. Open a file or a camera. AnyPlay shows the picture, the audio meters, the bit rate, the color tags and the metadata. You decide if the values are correct.

It is an internal MeyerPro tool for macOS (Apple Silicon) and Windows x64. The source is MIT and the packages are GPL 3: see [License](#license).

![A 16-channel file playing, with the meters and the FILE tab](docs/images/playing.png)

## What it shows

- **Picture.** Frame-accurate scrub, frame step, and J/K/L shuttle. The readout shows the timecode and the frame number.
- **Meters.** Up to 32 channels from all audio tracks: sample peak with peak hold, RMS, and the highest peak since RESET. Loudness to EBU R 128: momentary, short-term and integrated LUFS, and true peak in dBTP.
- **Channel strip.** Under the meters, one row each of SOLO, MUTE and MONITOR buttons per channel, as on a mixing console. They select which channels you hear and do not change the meters. A MONITOR button shows L, R or M, and is blank for a channel you do not hear.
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
- OPEN lists your five newest files and five newest streams under its three choices.
- OPEN STREAM plays a network stream. The panel lists the URL forms it takes:

  | Protocol | URL | Notes |
  | --- | --- | --- |
  | SRT caller | `srt://host:port` | Optional LATENCY, STREAM ID and PASSPHRASE (AES encryption). |
  | SRT listener | `srt://:port` | Waits for a sender. |
  | RTSP | `rtsp://user:password@host/path` | TCP or UDP. |
  | RTMP, RTMPS | `rtmp://host/app/key`, `rtmps://host/app/key` | RTMPS uses the system TLS. |

  AnyPlay never saves a passphrase or password. The RECENT list keeps each URL without them.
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

## Settings and LUTs

AnyPlay saves its settings in one file, `settings.json`:

- macOS: `~/Library/Application Support/AnyPlay`
- Windows: `%APPDATA%\AnyPlay`

To keep settings with the app (on a USB drive or a share), open SETTINGS and press MAKE PORTABLE. AnyPlay copies your settings and LUTs to a folder named `AnyPlay Data` and uses that folder instead. You can also make the folder yourself, beside the app or one folder up. To stop, remove the folder.

One drive can serve Macs and PCs. Format it as exFAT, because macOS cannot write to NTFS, and lay it out like this:

```
AnyPlay Data/
AnyPlay.app
AnyPlay-<version>-windows-x64/AnyPlay.exe
```

Theme, meters, loudness target and similar choices go with the drive. Audio output, hardware decode, panel sizes, cameras and recent files stay with each computer. Use a version newer than 0.2.0-rc.2 for every copy on the drive: older versions remove settings that they do not know.

On macOS, clear the quarantine flag first (see Install), or the app runs from a hidden copy and does not see the folder.

Put your `.cube` files in a folder named `LUTs` beside `settings.json`. In SETTINGS, LOAD lists them by name, and OPEN FILE at the end of the list opens any other file. The LUT you load applies to this window only and is not saved, so a file never opens with a LUT that you did not choose.

To keep the LUTs you use most one press away, load a `.cube` file, press REPLACE, and choose which of the four LOG TO 709 buttons it takes. AnyPlay saves the four buttons. RESET ALL, at the end of the REPLACE list, brings the built-in ones back.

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

## License

- **Source.** AnyPlay's own source is under the MIT License (`LICENSE`). The patches in `deps/patches` keep the license of the project they change, and the fonts in `assets/fonts` keep the SIL Open Font License.
- **Packages.** The macOS and Windows packages are under the GNU General Public License, version 3, because they contain libmpv built with `-Dgpl=true`. The package holds the license texts, `THIRD-PARTY-NOTICES.txt` and `SOURCES.txt`.

## Documents

- `docs/SPEC.md`: what v1 does.
- `DESIGN.md`: how the UI looks.
- `docs/adr/`: the decisions and their reasons.
- `docs/VERIFICATION.md`: the manual checks.
- `docs/REVIEW.md`: a guide for peer review of v1.
- `AGENTS.md`: rules for people and agents who change the code.

Most of this code and these documents were written with AI help (Claude). A person must review them before anyone relies on the tool.

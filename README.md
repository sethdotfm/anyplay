DISCLOSURE: This was written by an LLM.

# AnyPlay

AnyPlay is a small desktop player for checking recorded media. Open a file, a camera or a network stream. AnyPlay shows the picture, the audio meters, the bit rate, the color tags and the metadata. You decide if the values are correct.

It runs on macOS (Apple Silicon) and Windows x64. It is built with Rust, egui and libmpv.

AnyPlay belongs to Seth and is a collaboration with MeyerPro. It is not for sale.

## What it does

- **Picture.** Frame-accurate scrub, frame step, J/K/L shuttle, IN and OUT points with a loop, zoom, safe frames and alpha views.
- **Meters.** Up to 32 channels with sample peak, RMS and peak hold. Loudness to EBU R 128 with a target that you select. SOLO, MUTE and MONITOR for each channel.
- **Facts.** The codec, frame size, frame rate, scan, color, audio, duration and bit rate from the file header, and all of the metadata.
- **Alarms.** A list of the cautions and warnings with their times, such as CLIP, COLOR ASSUMED and FRAMES MISSING IN FILE.
- **ANALYZE.** Reads the whole file, or a range, when you ask: the bit rate graph, missing frames, the exact frame count, and the loudness.
- **Scopes, LUTs and captions.** Waveform, parade, vectorscope and histogram. `.cube` files. CEA-608/708, text, bitmap and sidecar captions.
- **Live.** USB cameras, AJA cards, and SRT, RTSP, RTMP and RTMPS streams.

On open, AnyPlay reads only the file header. CLOSE frees everything, so you can eject the drive or delete the file at once.

## Documentation

The operator documentation is in [`site/docs`](site/docs/index.md): how to [install](site/docs/install.md), the [shortcuts](site/docs/shortcuts.md), the [alarms](site/docs/alarms.md), the [settings](site/docs/settings.md), the [formats](site/docs/formats.md) and [troubleshooting](site/docs/troubleshooting.md). The app has the same pages offline: press F1.

## Install

Get a package from the [releases page](https://github.com/sethdotfm/anyplay/releases). The packages are not signed by Apple or Microsoft, so follow the steps in [Install](site/docs/install.md).

## Build

You need Rust; `rust-toolchain.toml` selects the version. The native libraries (one shared FFmpeg and libmpv) are pinned in `deps/versions.toml`.

```bash
cargo xtask deps
```

```bash
cargo run -p anyplay -- path/to/file.mov
```

The package and the offline documentation also need Node 24:

```bash
cargo xtask package
```

`cargo test --workspace` runs the fast tests. `cargo xtask gen-media` makes the test media, `cargo xtask test-long` runs the media, player and release tests, and `cargo xtask bench` measures the budgets in `docs/SPEC.md` section 11.

## Status

This is a release candidate.

| Area | Evidence |
| --- | --- |
| macOS | CI runs the unit, UI, media, player, release and package tests. Tests that need a hardware GPU report a skip there |
| Windows | CI runs the same groups with no window. The window, the picture, drag and drop, sound and cameras are not verified until a person runs `docs/VERIFICATION.md` on a Windows PC |
| Camera | Tested with stand-ins. A real camera in the packaged app is not verified |

## For people who change the code

- `AGENTS.md`: the rules and the crate map
- `docs/SPEC.md`: what v1 does
- `DESIGN.md`: how the UI looks
- `docs/adr/`: the decisions and their reasons
- `docs/VERIFICATION.md`: the manual checks
- `site/README.md`: the documentation site

## License

- **Source.** AnyPlay's own source is under the MIT License (`LICENSE`). The patches in `deps/patches` keep the license of the project they change, and the fonts in `assets/fonts` keep the SIL Open Font License.
- **Packages.** The macOS and Windows packages are under the GNU General Public License, version 3, because they contain libmpv built with `-Dgpl=true`. The package holds the license texts, `THIRD-PARTY-NOTICES.txt` and `SOURCES.txt`.

Most of this code and these documents were written with AI help (Claude). A person must review them before anyone relies on the tool.

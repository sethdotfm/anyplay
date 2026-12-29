DISCLOSURE: This was written by an LLM.

# AnyPlay

AnyPlay is a small desktop player for checking recorded media. It shows the picture, the audio meters, the facts from the file header, the color tags and the metadata, and it lists what looks wrong. You decide if the values are correct.

It runs on macOS (Apple Silicon) and Windows x64. Linux x64 is [experimental](docs/LINUX.md): it builds from the source, and it has no package, no cameras and no hardware decode. AnyPlay is built with Rust, egui and libmpv.

![The AnyPlay window with a synthetic file: alarms at the left, color bars in the picture, the timeline under it, and the meters, the loudness and the tabs at the right.](site/docs/images/window.webp)

## What it opens

- **Files.** Video, audio, still images and camera RAW photos. See the [formats](site/docs/formats.md).
- **Live.** USB cameras, and SRT, RTSP, RTMP and RTMPS streams.
- **With them.** `.cube` LUTs, and `.srt`, `.vtt`, `.ass` and `.scc` captions.

On open, AnyPlay reads only the file header. It reads the whole file only when you press ANALYZE or open the list of captions. It does not write to your media. CLOSE frees the file, so you can eject its drive at once.

## Documentation

The operator documentation is in [`site/docs`](site/docs/index.md): how to [verify a file](site/docs/verify.md), how to [install](site/docs/install.md), the [shortcuts](site/docs/shortcuts.md), the [alarms](site/docs/alarms.md), the [settings](site/docs/settings.md), the [formats](site/docs/formats.md) and [troubleshooting](site/docs/troubleshooting.md). The app has the same pages offline: press F1.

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

`cargo test --workspace` runs the fast tests. `AGENTS.md` lists the other commands.

## Status

This is a release candidate. CI builds and tests macOS and Windows. The window, the picture, the sound and the cameras on a real Windows PC, and a real camera in the packaged app, are not verified until a person runs `docs/VERIFICATION.md`.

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

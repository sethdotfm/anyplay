# Bundled fonts

Atkinson Hyperlegible Next and Atkinson Hyperlegible Mono, version 2.001 (head.fontRevision), SIL Open Font License 1.1. Both are variable fonts with a `wght` axis of 200 to 800. egui sets the axis per font, so the app loads each file twice: weight 400 and weight 600 (`crates/ui/src/fonts.rs`).

Source: the `google/fonts` repository, `ofl/` directory, branch `main`. Upstream is `googlefonts/atkinson-hyperlegible-next` at commit 7925f50f649b3813257faf2f4c0b381011f434f1, per that repository's `METADATA.pb`. The files in this directory are the upstream files with two renames, because `[wght]` in a file name is awkward in shells.

| File | Upstream name | SHA-256 | Bytes |
| --- | --- | --- | --- |
| `AtkinsonHyperlegibleNext-VF.ttf` | `AtkinsonHyperlegibleNext[wght].ttf` | `5a455d1cfa099b601ab70751bb9673e8fe1854dc4500c80e1a220d0d75e31745` | 114552 |
| `AtkinsonHyperlegibleMono-VF.ttf` | `AtkinsonHyperlegibleMono[wght].ttf` | `5ce8b1698d1ded7dff2178c1a3ad159470085a58ea239e8b2cb88f4fb4a6f646` | 53960 |
| `OFL.txt` | `atkinsonhyperlegiblenext/OFL.txt` | `aca6a428580965d2297d1b718042dd427c2a9443ece3b0d02d758e161e0c4030` | 4431 |
| `OFL-Mono.txt` | `atkinsonhyperlegiblemono/OFL.txt` | `1ebb31cf7393164f20d10c1d48406cddb5314feff8465531cf1e4ba37e9dd740` | 4436 |

URLs:

- https://raw.githubusercontent.com/google/fonts/main/ofl/atkinsonhyperlegiblenext/AtkinsonHyperlegibleNext%5Bwght%5D.ttf
- https://raw.githubusercontent.com/google/fonts/main/ofl/atkinsonhyperlegiblemono/AtkinsonHyperlegibleMono%5Bwght%5D.ttf
- https://raw.githubusercontent.com/google/fonts/main/ofl/atkinsonhyperlegiblenext/OFL.txt
- https://raw.githubusercontent.com/google/fonts/main/ofl/atkinsonhyperlegiblemono/OFL.txt

The two license files differ only in the copyright line, so both ship. The packages must include both (tickets 051 and 052). The test `fonts_license_present` checks these hashes.

# AnyPlay

AnyPlay is a lightweight desktop player that an operator uses to verify recorded media. Targets are macOS (Apple Silicon first) and Windows x64. Linux x64 is experimental (`docs/LINUX.md` shows how to build it and run it with no screen). It belongs to Seth and is a collaboration with MeyerPro. The source is MIT and the packages are GPL 3 (libmpv).

## Where things are

- `docs/SPEC.md` is the v1 behaviour. If code and spec disagree, stop and fix one of them in the same commit.
- `DESIGN.md` owns how the UI looks (tokens, sizes, component states). `docs/design/mock.html` is the reference render. `docs/design/ux-revision.md` is the adopted design record for tickets 090 and 075 to 089. Styling follows Belay Lab UI (revision section H). `PRODUCT.md` is the product record. Tickets do not edit these three.
- `docs/GLOSSARY.md` holds the domain words. Use these words in code names, UI text and commit messages.
- `docs/adr/` holds the decisions and their reasons. Read the related ADR before you change a decision.
- `docs/tickets/` holds the work. `docs/tickets/README.md` shows the order and what can run in parallel.

## Crate map

| Path | Package | Owns |
| --- | --- | --- |
| `crates/probe` | `anyplay-probe` | Header probe, ffprobe JSON model, timecode math, colour tag mapping, packet scan |
| `crates/meters` | `anyplay-meters` | Audio tap parser, meter model, filter graph strings, tap reader, loudness scan |
| `crates/jobs` | `anyplay-jobs` | Child process guard and the cancellable job runner |
| `crates/player` | `anyplay-player` | libmpv wrapper: core lifecycle, render context, transport, live open |
| `crates/scopes` | `anyplay-scopes` | Scope math: waveform, parade, vectorscope and histogram bins, false color and peaking |
| `crates/stream` | `anyplay-stream` | Network stream URLs, passphrase masking, stream measures. No native library |
| `crates/decklink` | `anyplay-decklink-client` | Client side of the DeckLink helper program (ADR 0013) |
| `crates/ndi` | `anyplay-ndi-client` | Client side of the NDI helper program |
| `crates/aja` | `anyplay-aja` | AJA cards through the NTV2 SDK, and the C shim in `shim/` |
| `crates/capture` | `anyplay-capture` | Camera and audio input enumeration, device URL builder |
| `crates/photo` | `anyplay-photo` | Photo kind, LibRaw and libheif develop, photo facts, EXIF reader |
| `crates/ui` | `anyplay-ui` | egui widgets and panels. Takes a view model, returns actions. No libmpv dependency |
| `crates/app` | `anyplay` (binary) | Window, wiring, settings file, new-window launch |
| `xtask` | `xtask` | Native deps, test media, long tests, packaging, benchmarks |
| `site` | | The documentation: Markdown in `site/docs`, the website and the offline copy that HELP opens |
| `assets/fonts` | | The bundled Atkinson Hyperlegible TTF files and their license |
| `deps/` | | Pinned versions and build scripts for FFmpeg and libmpv |

A ticket names the files it owns. Edit only those files. If you need a change in a file that another ticket owns, record it in your report and let that ticket's owner make it.

## Commands

```
cargo check                   # first after a change of a dependency: cargo xtask stops on a wrong Cargo.lock
cargo xtask deps              # fetch or build the pinned FFmpeg and libmpv into target/deps. Not on Windows (deps/build-windows.sh on macOS or Linux)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace        # fast group: unit tests and egui_kittest tests, no media, under 60 s
cargo xtask gen-media         # generate test media into target/test-media
cargo xtask gen-samples       # codec sample matrix and MANIFEST.md into target/samples (needs full ffmpeg)
cargo xtask test-long         # long group: media, libmpv, release loop
cargo xtask bench             # performance budgets from SPEC.md
cargo xtask docs              # offline documentation into target/site/offline (needs Node)
cargo xtask package           # .app on macOS, zip on Windows
```

## Tests

- A new or changed shortcut, setting or alarm needs its entry in `site/docs` in the same commit. The test `docs` in `crates/app` fails without it.
- Before a push, run the fast group and the tests that you added or changed, by name. CI runs the long group.
- A long test has `#[ignore = "long"]` and runs through `cargo xtask test-long`.
- Each ticket lists its acceptance tests by name. The ticket is done when those tests exist with those names and pass.
- Test media is generated. Commit text fixtures (ffprobe JSON, tap output). Keep binary media out of git.
- CI is the only Windows evidence. Record in your report what CI proved on Windows and what it did not.

## Hard rules for the product

- On open, run the header probe only. Work that reads the whole file is a job that the operator starts.
- Every child process goes through `anyplay-jobs`, so close kills it. The one exception is the new window (`crates/app/src/spawn.rs`): it is a peer process that must outlive this one (ADR 0007).
- Close frees everything: the mpv core, child processes, file handles, the tap sockets. `release_loop` in ticket 049 enforces this.
- A new dependency needs a reason in the commit message and a check of its effect on the package size.

## UI text and colour

- Every label lives in `crates/ui/src/labels.rs`. The test `labels_use_approved_words` checks each word against `crates/ui/approved_words.txt`.
- Write labels in the ASD-STE100 spirit. Use a short label, an approved verb, and one meaning for each word. SPEC.md section "Label vocabulary" has the table.
- Use the plain word when one exists. Keep industry terms that the operator needs (LUFS, dBFS, timecode).
- UI text and code use American spelling ("COLOR"), as ASD-STE100 does. Prose in docs can use "colour".
- Dark cockpit: the normal state is grey. The accent (cyan) is for focus and for items the operator selects to act on. Locations and values are neutral: the selected tab uses `current`, a latched button or segment uses `latch`. Warn yellow is a caution, error red is a warning, and each yellow or red state also has a text label. Styling follows Belay Lab UI (section H of `docs/design/ux-revision.md`).
- Take every color, size and font from `crates/ui/src/theme.rs`. Token names are Belay names (`surface-base`, `text-muted`, `status-warn`, `lamp-error`); the meter and picture colors and the 64 px transport size keep the `ap-` prefix. That file mirrors the tokens in `DESIGN.md`, and the test `theme_matches_design_md` fails if they differ. A token change edits both files in one commit, and only when the design owner asks.

## Comments

- A comment gives the reason, an invariant, a unit, or a platform quirk. The code shows what it does.
- Keep comments to one line where possible, a few lines at most.
- Leave ticket and PR numbers to git history.

## Commits

- One ticket is one commit.
- Subject line: `NNN <crate>: <imperative summary>`, at most 72 characters. Example: `009 probe: add drop-frame timecode math`.
- Body: what changed and why in a few lines, then the names of the acceptance tests.
- Docs-only changes use `docs: <summary>`.

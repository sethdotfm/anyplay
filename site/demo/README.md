# AnyPlay demo

A static page that runs the real interface, `crates/ui`, in a browser. A small program makes the
picture, the levels and the values, and answers the actions in the place of `crates/app`. The page
says what is synthetic and what the demo cannot do.

## Build

```
site/demo/build.sh
```

It adds the Wasm target, and puts the `wasm-bindgen` tool in `target/demo/tools` if it is not
installed.

The result is `site/demo/dist`, which git ignores. It has static files with relative links, so it
works in any folder of a site and also alone. It needs a web server: a browser does not load Wasm
from `file://`. For a local look, run `python3 -m http.server -d site/demo/dist`.

`page.html` is the body of the page. The docs site (`site/README.md`) shows it in its own frame and
copies `dist` to `demo/`. `build.sh` makes `dist/index.html` from the same file.

## Test

```
cd site/demo
cargo test                                      # the demo on the desktop, with no browser
cd check && npm ci && node check.mjs            # dist/ in a headless browser, pictures in shots/
node pictures.mjs                               # draws site/docs/images again, or only the names you give
```

`check/page.mjs` opens the page for both. It finds a control by its text, so a new place of a
control does not break a step. Look at each picture before you commit it.

`CHROME` gives the path of a browser. Without it the check uses the installed Google Chrome.
`.github/workflows/demo.yml` runs both and keeps `dist` and the pictures as artifacts. It deploys
nothing.

## How it stays apart from the app

- This folder is its own Cargo workspace with its own lock file, so the app gets no dependency.
- `meters/` builds the plain math of `crates/meters` from the same source files, because the full
  crate starts child processes and does not build for the web.
- The key table is the file of the app, `crates/app/src/keys.rs`.
- `src/view.rs` reads a LUT with the file of the app, `crates/probe/src/lut.rs`. It draws false color
  and peaking on the CPU with the rules of `crates/scopes/src/aids.rs`.
- `src/camera.rs` has the made-up devices.
- `src/transport.rs`, `src/audio.rs` and `src/demo.rs` follow the rules of `crates/player` and
  `crates/app`. A change of a rule there needs the same change here.

## Known limits

- The loudness has the windows and gates of EBU R 128 but no K weighting, because there are only
  levels and no samples.
- The shortcuts panel shows Ctrl on a Mac also. The Cmd keys work there, except those that the
  browser keeps, such as Cmd+W and Cmd+N.
- A floating panel stays in the canvas, because a page has no second window.
- OUTLINE for captions and SCRUB change nothing in the demo.

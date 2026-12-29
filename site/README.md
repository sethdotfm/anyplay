DISCLOSURE: This was written by an LLM.

# The AnyPlay site

One Markdown source, `docs/`, makes two copies: the website, and the offline copy that HELP opens in the app.

| Path | Holds |
| --- | --- |
| `docs/*.md` | The text, as plain Markdown. The first heading is the title. A link to another page is a link to its `.md` file |
| `docs/nav.json` | The groups and the order of the pages |
| `docs/images/` | The pictures of the docs. `demo/check/pictures.mjs` draws them from the demo, so they have only made-up data. The app carries them: keep them small |
| `demo/` | The demo page (below) |
| `src/` | The Astro part: one layout, one page file, the search index |
| `shared/assets/site.css`, `site.js` | The layout, and the find field |
| `shared/assets/belay/` | Belay Lab UI v0.2.4 (https://github.com/belaylab/ui, Unlicense). Do not change these files |

## Build

```bash
npm ci
```

```bash
npm run build
```

```bash
npm test
```

The output is in `target/site/web` and `target/site/offline`. `npm run dev` shows the pages while you write. `cargo xtask docs` makes the offline copy, and `cargo xtask package` runs it.

## Rules

- Every link is relative and names a file. The offline copy opens from `file://`, where a browser loads no module script and no `fetch`. For that reason the search index is a classic script.
- Each shortcut, setting and alarm in the code has an entry in the docs. `crates/app/tests/docs.rs` checks it.
- The text follows `docs/GLOSSARY.md`. It gives facts and has no marketing.

## The demo page

The site includes the demo when these files exist:

| File | Use |
| --- | --- |
| `demo/build.sh` | The workflow runs it before the site build |
| `demo/page.html` | The body of the page, with no `<html>` or `<head>`. It becomes `demo.html` in the shared frame |
| `demo/dist/` | Copied to `demo/` on the website. `page.html` names a file in it as `./demo/<file>`. Do not commit it |

A Docs and Demo switch then shows at the top of each page. The offline copy never has the demo.

## Change the look or the generator

To change the look, set the Belay tokens again in the `:root` block of `site.css`. To move to a different generator, keep `docs/` and `shared/`. The generator must make one flat `.html` file for each page, change the end of each link from `.md` to `.html`, and write `search-index.js` with the fields `url`, `page`, `title` and `text` for each heading.

## Publish

The workflow `site` builds and tests the site on a pull request. It publishes to GitHub Pages only when a person starts it by hand and sets "deploy". Pages must first be on in the repository settings, with GitHub Actions as the source.

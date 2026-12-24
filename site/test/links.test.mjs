// Checks the built pages: each local link and file exists, and the offline copy needs no network.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const site = fileURLToPath(new URL("../../target/site/", import.meta.url));

const files = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(join(dir, e.name)) : [join(dir, e.name)]));
const isUrl = (link) => /^[a-z][a-z0-9+.-]*:/i.test(link) || link.startsWith("//");

function references(file) {
  const text = readFileSync(file, "utf8");
  if (file.endsWith(".css")) return [...text.matchAll(/url\(\s*["']?([^"')]+)["']?\s*\)/g)].map((m) => ({ link: m[1], loads: true }));
  // A URL form that the text shows, such as srt://host:port, is not a link.
  return [...text.matchAll(/<(\w+)\b[^>]*?\s(href|src)="([^"]*)"/g)].map((m) => ({ link: m[3], loads: m[1] !== "a" }));
}

for (const build of ["web", "offline"]) {
  const root = join(site, build);

  test(`${build}: no broken links`, () => {
    const bad = [];
    const pages = files(root).filter((f) => /\.(html|css)$/.test(f));
    assert.ok(pages.some((f) => f.endsWith("index.html")), `run "npm run build" first: ${root}`);
    for (const page of pages) {
      for (const { link } of references(page)) {
        if (isUrl(link)) continue;
        const [path, hash] = link.split("#");
        const target = path ? resolve(dirname(page), decodeURIComponent(path)) : page;
        const name = `${relative(root, page)} -> ${link}`;
        // A folder link works on a server only, and an absolute path only at the root of a host.
        if (link.startsWith("/") || !existsSync(target) || statSync(target).isDirectory()) bad.push(name);
        else if (hash && !readFileSync(target, "utf8").includes(`id="${hash}"`)) bad.push(`${name} (no such heading)`);
      }
    }
    assert.deepEqual(bad, []);
  });

  test(`${build}: a search result leads to a heading`, () => {
    const context = {};
    new Function("window", readFileSync(join(root, "search-index.js"), "utf8"))(context);
    assert.ok(context.ANYPLAY_DOCS.length > 0);
    for (const { url } of context.ANYPLAY_DOCS) {
      const [path, hash] = url.split("#");
      const html = readFileSync(join(root, path), "utf8");
      if (hash) assert.ok(html.includes(`id="${hash}"`), url);
    }
  });
}

test("offline: no page loads a file from the network", () => {
  const root = join(site, "offline");
  const loads = files(root)
    .filter((f) => /\.(html|css)$/.test(f))
    .flatMap((f) => references(f).filter((r) => r.loads && isUrl(r.link) && !r.link.startsWith("data:")).map((r) => `${relative(root, f)}: ${r.link}`));
  assert.deepEqual(loads, []);
  assert.ok(!files(root).some((f) => /demo/.test(relative(root, f))), "the demo is for the website only");
});

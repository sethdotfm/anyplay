// Opens the built copies in a headless browser. The offline copy opens from file://, as HELP
// opens it, with the network off.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { chromium } from "playwright-core";

const site = fileURLToPath(new URL("../../target/site/", import.meta.url));
const offline = pathToFileURL(join(site, "offline", "index.html")).href;
const local = process.env.SITE_BROWSER || "/opt/pw-browsers/chromium";

let browser;
before(async () => {
  // The CI image has Chrome. SITE_BROWSER names another one.
  browser = await chromium.launch(existsSync(local) ? { executablePath: local } : { channel: "chrome" });
});
after(() => browser?.close());

async function open(url, options = {}) {
  const context = await browser.newContext({ offline: url.startsWith("file:"), ...options });
  const page = await context.newPage();
  page.setDefaultTimeout(5000);
  const problems = [];
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.on("pageerror", (e) => problems.push(String(e)));
  page.on("requestfailed", (r) => r.failure()?.errorText !== "net::ERR_ABORTED" && problems.push(`failed: ${r.url()}`));
  page.on("request", (r) => url.startsWith("file:") && !/^(file|data):/.test(r.url()) && problems.push(`network: ${r.url()}`));
  await page.goto(url);
  return { page, problems, context };
}

test("offline copy opens from file:// with its fonts and styles", async () => {
  const { page, problems, context } = await open(offline);
  await page.evaluate(() => document.fonts.ready);
  assert.ok(await page.evaluate(() => document.fonts.check('16px "AH"') && [...document.fonts].some((f) => f.status === "loaded")));
  assert.notEqual(await page.evaluate(() => getComputedStyle(document.querySelector(".site-bar")).display), "block");
  assert.deepEqual(problems, []);
  await context.close();
});

test("offline copy finds a page from file:// and opens it", async () => {
  const { page, problems, context } = await open(offline);
  await page.keyboard.press("/");
  await page.keyboard.type("loop");
  await page.locator("#found a").first().waitFor();
  const target = await page.locator("#found a").first().getAttribute("href");
  await page.keyboard.press("Enter");
  await page.waitForURL((u) => u.href.endsWith(target.replace("./", "/")));
  assert.match((await page.locator("main").innerText()).toLowerCase(), /loop/);
  await page.locator("#find").fill("zzqqxx");
  assert.equal(await page.locator("#found a").count(), 0);
  assert.match(await page.locator("#found").innerText(), /No page/);
  assert.deepEqual(problems, []);
  await context.close();
});

test("each page of the offline copy opens with no error, wide and narrow, and does not scroll sideways", async () => {
  const pages = readdirSync(join(site, "offline")).filter((f) => f.endsWith(".html"));
  for (const width of [1280, 390]) {
    const { page, problems, context } = await open(offline, { viewport: { width, height: 800 } });
    for (const name of pages) {
      await page.goto(offline.replace("index.html", name));
      const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      assert.ok(over <= 0, `${name} at ${width} px is ${over} px too wide`);
    }
    assert.deepEqual(problems, []);
    await context.close();
  }
});

test("the theme follows the system, and the button changes and keeps it", async () => {
  const { page, context } = await open(offline, { colorScheme: "dark" });
  const back = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  const dark = await back();
  await page.locator("[data-theme-button]").click();
  await page.waitForFunction(() => document.documentElement.dataset.theme === "light");
  await page.waitForFunction((d) => getComputedStyle(document.body).backgroundColor !== d, dark);
  await page.reload();
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "light");
  await context.close();
});

test("the website works below a path, as on GitHub Pages", async () => {
  const types = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml", ".wasm": "application/wasm" };
  const server = createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    const file = path.startsWith("/anyplay/") && join(site, "web", path.slice("/anyplay/".length) || "index.html");
    if (!file || !existsSync(file)) return res.writeHead(404).end();
    res.writeHead(200, { "content-type": types[extname(file)] || "application/octet-stream" }).end(readFileSync(file));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const { page, problems, context } = await open(`http://127.0.0.1:${server.address().port}/anyplay/`);
  await page.locator("#find").fill("loop");
  await page.locator("#found a").first().click();
  assert.match(page.url(), /\/anyplay\/[\w-]+\.html/);
  assert.deepEqual(problems, []);
  await context.close();
  server.close();
});

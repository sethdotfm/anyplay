// Opens dist/ in a headless browser as an operator does, and saves screenshots in shots/.
// CHROME is the path of a browser. Without it, the installed Google Chrome runs.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";

const here = fileURLToPath(new URL("..", import.meta.url));
const dist = join(here, "dist");
const shots = join(here, "shots");
const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".ttf": "font/ttf",
};
// Under a path, as on GitHub Pages, so that a link from the root of the site fails here.
const BASE = "/anyplay/demo/";

const server = createServer(async (request, response) => {
  const path = new URL(request.url, "http://localhost").pathname;
  const file = normalize(path.slice(BASE.length) || "index.html");
  try {
    if (!path.startsWith(BASE) || file.startsWith("..")) throw new Error("outside the demo");
    const body = await readFile(join(dist, file));
    response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "text/plain" });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const url = `http://127.0.0.1:${server.address().port}${BASE}`;
await mkdir(shots, { recursive: true });

const browser = await chromium.launch({
  ...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "chrome" }),
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});

async function open(size, colorScheme) {
  const page = await browser.newPage({ viewport: size, colorScheme });
  const errors = [];
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("requestfailed", (r) => errors.push(`${r.url()}: ${r.failure()?.errorText}`));
  page.on("request", (r) => r.url().startsWith(url) || r.url().startsWith("data:") || errors.push(`other site: ${r.url()}`));
  await page.goto(url);
  const canvas = page.locator("#app");
  const data = () => canvas.evaluate((c) => ({ ...c.dataset }));
  const until = async (what, test) => {
    const end = Date.now() + 20_000;
    for (;;) {
      const d = await data();
      if (test(d)) return d;
      if (Date.now() > end) throw new Error(`no ${what}: ${JSON.stringify(d)}`);
      await page.waitForTimeout(50);
    }
  };
  // A point in an area that the demo reports, from 0 to 1 on each axis, in page pixels.
  const point = async (area, x, y) => {
    const [left, top, width, height] = (await data())[area].split(",").map(Number);
    const box = await canvas.boundingBox();
    return [box.x + left + width * x, box.y + top + height * y];
  };
  const shot = async (name) => {
    // Egui animates a change for a few frames.
    await page.waitForTimeout(400);
    await page.screenshot({ path: join(shots, `${name}.png`) });
  };
  await until("start", (d) => d.ready === "true");
  return { page, canvas, errors, until, point, shot, data };
}

const step = (name) => console.log(`ok: ${name}`);

async function wide() {
  const { page, canvas, errors, until, point, shot, data } = await open({ width: 1600, height: 1000 }, "dark");
  await shot("01-open");
  step("the demo starts");

  await page.keyboard.press("Space");
  await until("play", (d) => d.playing === "true" && Number(d.position) > 0.5);
  await shot("02-play");
  await page.keyboard.press("Space");
  const paused = await until("pause", (d) => d.playing === "false");
  await page.waitForTimeout(300);
  assert.equal((await data()).position, paused.position, "the playhead stays while paused");
  step("Space plays and pauses");

  const [x0, y0] = await point("timeline", 0.25, 0.5);
  const [x1] = await point("timeline", 0.6, 0.5);
  await page.mouse.move(x0, y0);
  await page.mouse.down();
  const from = await until("press", (d) => Number(d.position) > 8);
  await page.mouse.move((x0 + x1) / 2, y0, { steps: 4 });
  const middle = await until("drag", (d) => Number(d.position) > Number(from.position) + 5);
  await page.mouse.move(x1, y0, { steps: 4 });
  await until("drag", (d) => Number(d.position) > Number(middle.position) + 5);
  await page.mouse.up();
  await shot("03-scrub");
  step("a drag on the timeline scrubs");

  // Over the first clip, so that the alarm shows.
  await page.keyboard.press("1");
  await until("jump", (d) => d.position === "6.00");
  await page.keyboard.press("Space");
  await until("clip", (d) => Number(d.position) > 7);
  await page.keyboard.press("Space");
  await until("pause", (d) => d.playing === "false");
  await shot("04-alarm");
  // The first alarm is the clip.
  await page.mouse.click(...(await point("alarms", 0.5, 0.06)));
  await until("alarm time", (d) => d.position === "6.00");
  step("a press on the alarm goes to its time");

  const tabs = ["File", "Video", "Audio", "Color", "Metadata", "Scopes", "Captions"];
  const seen = new Set();
  for (let i = 0; i < 40 && seen.size < tabs.length; i++) {
    const [x, y] = await point("tabs", (i + 0.5) / 40, 0.5);
    await page.mouse.click(x, y);
    await page.waitForTimeout(80);
    const { tab } = await data();
    if (!seen.has(tab)) {
      seen.add(tab);
      await shot(`05-tab-${tab.toLowerCase()}`);
    }
  }
  assert.deepEqual([...seen].sort(), [...tabs].sort());
  step("each tab opens");

  // The colors of the page and the theme of the app change together.
  const PAGE = { dark: "rgb(15, 16, 18)", light: "rgb(243, 244, 245)" };
  const themeIs = async (want) => {
    await until(want, (d) => d.theme === want);
    const color = () =>
      page.evaluate(() => getComputedStyle(document.querySelector(".demo")).backgroundColor);
    assert.equal(await color(), PAGE[want]);
  };
  await themeIs("dark");
  await page.emulateMedia({ colorScheme: "light" });
  await themeIs("light");
  await shot("06-light");
  step("the theme follows the system");
  await page.emulateMedia({ colorScheme: "dark" });
  await themeIs("dark");
  await page.keyboard.press("Control+Comma");
  const box = await canvas.boundingBox();
  // THEME is below the first screen of the panel. The end of the panel is a fixed place.
  await page.mouse.move(box.x + box.width - 155, box.y + 425);
  await page.mouse.wheel(0, 10_000);
  await shot("07-settings");
  // LIGHT in the THEME row, from the top right of the canvas. 07-settings.png shows the place.
  await page.mouse.click(box.x + box.width - 155, box.y + 425);
  await themeIs("light");
  await shot("08-theme-light");
  step("THEME in SETTINGS changes the theme");
  await page.evaluate(() => (document.documentElement.dataset.theme = "dark"));
  await themeIs("dark");
  step("the theme of the page changes the app");
  await page.keyboard.press("Escape");
  const isFull = (want) =>
    page.waitForFunction((want) => Boolean(document.fullscreenElement) === want, want);
  await page.keyboard.press("f");
  await isFull(true);
  await page.waitForTimeout(500);
  await page.keyboard.press("f");
  await isFull(false);
  await page.waitForTimeout(500);
  step("F opens and closes fullscreen");

  assert.deepEqual(errors, []);
  step("no console error in the wide window");
  await page.close();
}

async function small() {
  const { page, errors, shot } = await open({ width: 800, height: 700 }, "light");
  await shot("09-small");
  const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  assert.ok(over <= 0, `the page is ${over} px too wide`);
  assert.deepEqual(errors, []);
  step("no console error in the small window");
  await page.close();
}

try {
  await Promise.all([wide(), small()]);
} finally {
  await browser.close();
  server.close();
}

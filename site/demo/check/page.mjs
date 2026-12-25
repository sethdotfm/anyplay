// Serves dist/ and opens it in a headless browser, for check.mjs and pictures.mjs.
// CHROME is the path of a browser. Without it, the installed Google Chrome runs.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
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

// Device pixels for each CSS pixel. The emulation of a page alone leaves the canvas at 1.
const SCALE = Number(process.env.SCALE ?? 1);
const browser = await chromium.launch({
  ...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "chrome" }),
  args: [`--force-device-scale-factor=${SCALE}`, "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});

export async function open(size, colorScheme) {
  const page = await browser.newPage({ viewport: size, colorScheme, deviceScaleFactor: SCALE });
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
  // The middle of a text that the app shows, the top one of several, in page pixels.
  const text = async (label, index = -1) => {
    let found = "";
    for (let i = 0; i < 100 && !found; i++) {
      if (i) await page.waitForTimeout(50);
      await canvas.evaluate((c, label) => (c.dataset.find = label), label);
      ({ found } = await until("answer", (d) => d.find === undefined));
    }
    if (!found) throw new Error(`the app does not show ${label}`);
    const [left, top, width, height] = found.split(";").at(index).split(",").map(Number);
    const box = await canvas.boundingBox();
    return [box.x + left + width / 2, box.y + top + height / 2];
  };
  const press = async (label, index) => page.mouse.click(...(await text(label, index)));
  await until("start", (d) => d.ready === "true");
  return { page, canvas, errors, until, point, shot, data, text, press };
}

export async function end() {
  await browser.close();
  server.close();
}

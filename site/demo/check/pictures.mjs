// Draws the pictures of the docs, site/docs/images, from the demo: `node pictures.mjs` after build.sh.
// Look at each one before you commit it.
import { mkdir, stat, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

process.env.SCALE = "2";
const { end, open } = await import("./page.mjs");

const out = fileURLToPath(new URL("../../docs/images/", import.meta.url));
await mkdir(out, { recursive: true });

const WINDOW = { width: 1440, height: 900 };

/// A window of its own for each picture, so that one does not change the next.
async function picture(name, steps) {
  const app = await open(WINDOW, "dark");
  const { page, canvas } = app;
  // The app at its full size, with nothing of the page around it.
  await page.addStyleTag({ content: "#app { position: fixed; inset: 0; z-index: 9; background: #000 }" });
  await page.waitForTimeout(500);
  const box = await canvas.boundingBox();
  const at = (x, y) => [box.x + x, box.y + y];
  const area = async (key) => (await app.data())[key].split(",").map(Number);
  // `clip` is in pixels of the canvas: left, top, width, height.
  const clip = (await steps({ ...app, box, at, area })) ?? [0, 0, box.width, box.height];
  await page.waitForTimeout(500);
  const png = await page.screenshot({
    clip: { x: box.x + clip[0], y: box.y + clip[1], width: clip[2], height: clip[3] },
  });
  // The browser also makes the WebP file, so the script needs no other tool.
  const data = await page.evaluate(async (png) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    // Two pixels for each one of the column of the page, and no more: the app carries these files.
    const scale = Math.min(1, 1440 / image.width);
    const c = new OffscreenCanvas(image.width * scale, image.height * scale);
    const g = c.getContext("2d");
    g.imageSmoothingQuality = "high";
    g.drawImage(image, 0, 0, c.width, c.height);
    const bytes = new Uint8Array(await (await c.convertToBlob({ type: "image/webp", quality: 0.6 })).arrayBuffer());
    return btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(""));
  }, png.toString("base64"));
  const file = `${out}${name}.webp`;
  await writeFile(file, Buffer.from(data, "base64"));
  if (app.errors.length) throw new Error(app.errors.join("\n"));
  console.log(`${name}.webp ${(await stat(file)).size}`);
  await page.close();
}

const drag = async (page, from, to) => {
  await page.mouse.move(...from);
  // The dots show a few frames after the pointer comes.
  await page.waitForTimeout(600);
  await page.mouse.down();
  await page.mouse.move((from[0] + to[0]) / 2, (from[1] + to[1]) / 2, { steps: 5 });
  await page.mouse.move(...to, { steps: 5 });
  await page.waitForTimeout(200);
};
const aside = (page) => page.mouse.move(1, 1);

const all = {
  // The window with a file that has a clip, played past it.
  window: async ({ page, until, press, text }) => {
    await page.keyboard.press("1");
    // From before the clip, which is short: a late first frame must not go past it.
    for (let i = 0; i < 12; i++) await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Space");
    await until("play", (d) => Number(d.position) > 9);
    await page.keyboard.press("Space");
    await text("CLIP");
    await press("FILE");
    await aside(page);
  },
  "panel-drag": async ({ page, area, at }) => {
    await page.keyboard.press("4");
    const [x, y, w] = await area("meters");
    const [px, py, , ph] = await area("picture");
    await drag(page, at(x + w / 2, y + 8), at(px + 12, py + ph / 2));
  },
  "panel-scope": async ({ page, press, text, area, at }) => {
    await page.keyboard.press("4");
    await press("SCOPES");
    const [x, , w] = await area("tabs");
    const [px, py, pw, ph] = await area("picture");
    // The dots of the waveform are on the line of its IRE caption.
    const [, y] = await text("IRE");
    await drag(page, [at(x + w / 2, 0)[0], y], at(px + pw / 2, py + ph - 12));
    await page.mouse.up();
    await aside(page);
  },
  settings: async ({ page, press, text }) => {
    await page.keyboard.press("4");
    await press("SETTINGS");
    await press("LOGC3");
    await text("APPLIED");
    await press("...");
    await page.waitForTimeout(300);
    return [WINDOW.width - 720, 0, 720, 700];
  },
  camera: async ({ page, press, text }) => {
    await page.keyboard.press("Control+Shift+KeyO");
    await press("1920x1080");
    await press("3840x2160");
    await text("WAS 59.94 fps");
    await aside(page);
    return [0, 0, 780, 440];
  },
  live: async ({ page, press, text, area }) => {
    await page.keyboard.press("Control+Shift+KeyO");
    await text("AUDIO IN");
    await page.keyboard.press("Enter");
    await text("LIVE");
    await page.waitForTimeout(3500);
    await aside(page);
  },
  "false-color": async ({ page, press, text, area }) => {
    await page.keyboard.press("4");
    await press("SCOPES");
    await page.keyboard.press("e");
    await text("SKIN 52-60");
    await aside(page);
    const [x, y, w, h] = await area("picture");
    return [x, y, WINDOW.width - x, h];
  },
  peaking: async ({ page, press, text, area }) => {
    await page.keyboard.press("4");
    await press("SCOPES");
    await page.keyboard.press("p");
    // The choices of peaking are below the end of the tab.
    await page.mouse.move(...(await text("WAVEFORM")));
    await page.mouse.wheel(0, 150);
    await text("MID");
    await aside(page);
    const [x, y, w, h] = await area("picture");
    return [x, y, WINDOW.width - x, h];
  },
};

try {
  const only = process.argv.slice(2);
  const names = Object.keys(all).filter((n) => !only.length || only.includes(n));
  // Two at a time: each one draws with the CPU.
  for (let i = 0; i < names.length; i += 2) {
    await Promise.all(names.slice(i, i + 2).map((n) => picture(n, all[n])));
  }
} finally {
  await end();
}

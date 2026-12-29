// Opens dist/ in a headless browser as an operator does, and saves screenshots in shots/.
import assert from "node:assert/strict";
import { end, open } from "./page.mjs";

const step = (name) => console.log(`ok: ${name}`);

async function wide() {
  const { page, canvas, errors, until, point, shot, data, text, press } = await open({ width: 1600, height: 1000 }, "dark");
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
  // SETTINGS is longer than the window: the wheel goes to its end or back to its start.
  const wheel = async (down) => {
    const [x, y] = await text("SETTINGS");
    await page.mouse.move(x, y + 300);
    await page.mouse.wheel(0, down);
    await page.waitForTimeout(500);
  };
  await page.keyboard.press("Control+Comma");
  await shot("07-settings");
  await wheel(5000);
  await press("LIGHT");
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

  // A LUT on the picture, then false color and peaking.
  await page.keyboard.press("Control+Comma");
  await wheel(-5000);
  await press("LOGC3");
  await text("APPLIED");
  await press("CLEAR");
  await page.keyboard.press("Escape");
  step("a factory LUT is APPLIED");
  await page.keyboard.press("2");
  await page.keyboard.press("e");
  await text("SKIN 52-60");
  await shot("10-false-color");
  await page.keyboard.press("e");
  await page.keyboard.press("p");
  await shot("11-peaking");
  await page.keyboard.press("p");
  step("E shows false color and P peaking");

  // The dots of METERS, onto the left edge of the picture and into a window.
  const drag = async (from, to) => {
    await page.mouse.move(...from);
    // The dots show a few frames after the pointer comes.
    await page.waitForTimeout(300);
    await page.mouse.down();
    await page.mouse.move((from[0] + to[0]) / 2, (from[1] + to[1]) / 2, { steps: 5 });
    await page.mouse.move(...to, { steps: 5 });
  };
  const right = Number((await data()).picture.split(",")[2]);
  const [gx, gy] = await point("meters", 0.5, 0);
  await drag([gx, gy + 8], await point("picture", 0.02, 0.5));
  await shot("12-dock");
  await page.mouse.up();
  await until("dock", (d) => Number(d.picture.split(",")[2]) !== right);
  await shot("13-docked");
  step("a drag of its dots docks a panel");

  await page.keyboard.press("Control+Shift+KeyO");
  await press("1920x1080");
  await press("3840x2160");
  await text("WAS 59.94 fps");
  await shot("14-camera");
  await press("OPEN");
  await text("LIVE");
  await shot("15-live");
  step("the CAMERA panel opens a made-up device");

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
  await end();
}

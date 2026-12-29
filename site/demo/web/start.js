import init, { start, wake } from "./anyplay_demo.js";

const canvas = document.getElementById("app");
const state = document.getElementById("demo-state");

try {
  await init();
  await start(canvas);
  state.hidden = true;
  // The demo sleeps while nothing moves. Wake it to read a new theme of the page, or the text
  // that the browser test asks for.
  const waker = new MutationObserver(() => wake());
  waker.observe(document.documentElement, { attributeFilter: ["data-theme"] });
  waker.observe(canvas, { attributeFilter: ["data-find"] });
  canvas.focus({ preventScroll: true });
} catch (error) {
  console.error(error);
  state.textContent = "The demo cannot start. It needs a browser with WebAssembly and WebGL 2.";
}

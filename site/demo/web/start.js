import init, { start } from "./anyplay_demo.js";

const canvas = document.getElementById("app");
const state = document.getElementById("state");

try {
  await init();
  await start(canvas);
  state.hidden = true;
  canvas.focus({ preventScroll: true });
} catch (error) {
  console.error(error);
  state.textContent = "The demo cannot start. It needs a browser with WebAssembly and WebGL 2.";
}

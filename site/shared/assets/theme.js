// The theme: the system's, until the reader presses the button. Loaded in <head> before the
// styles apply, so a page never shows the wrong theme first.
(() => {
  const KEY = "anyplay-theme";
  const root = document.documentElement;
  const light = matchMedia("(prefers-color-scheme: light)");
  // Storage can be off, also on file://. The choice then lasts for one page.
  try { const saved = localStorage.getItem(KEY); if (saved === "light" || saved === "dark") root.dataset.theme = saved; } catch {}
  const isLight = () => (root.dataset.theme ? root.dataset.theme === "light" : light.matches);
  addEventListener("DOMContentLoaded", () => {
    const button = document.querySelector("[data-theme-button]");
    const sync = () => { button.textContent = isLight() ? "Dark mode" : "Light mode"; };
    button.addEventListener("click", () => {
      root.dataset.theme = isLight() ? "dark" : "light";
      try { localStorage.setItem(KEY, root.dataset.theme); } catch {}
      sync();
    });
    light.addEventListener("change", sync);
    sync();
  });
})();

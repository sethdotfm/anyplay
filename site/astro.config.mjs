import { defineConfig } from "astro/config";
import { cpSync, existsSync, mkdirSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";

// `astro build --mode offline` makes the copy that ships in the app. Any other mode makes the website.
const offline = process.argv.includes("offline");
const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const name = offline ? "offline" : "web";

// The static files come from several places in the repository, so one folder collects them.
const publicDir = at(`../target/site/public-${name}`);
rmSync(publicDir, { recursive: true, force: true });
mkdirSync(publicDir, { recursive: true });
cpSync(at("shared"), publicDir, { recursive: true });
cpSync(at("../docs/design/fonts"), `${publicDir}/assets/fonts`, { recursive: true });
for (const f of ["OFL.txt", "OFL-Mono.txt"]) cpSync(at(`../assets/fonts/${f}`), `${publicDir}/assets/fonts/${f}`);
cpSync(at("../packaging/brand/anyplay.svg"), `${publicDir}/assets/anyplay.svg`);
if (existsSync(at("docs/images"))) cpSync(at("docs/images"), `${publicDir}/images`, { recursive: true });
if (!offline && existsSync(at("demo/dist"))) cpSync(at("demo/dist"), `${publicDir}/demo`, { recursive: true });

export default defineConfig({
  publicDir,
  outDir: at(`../target/site/${name}`),
  cacheDir: at(`../target/site/cache-${name}`),
  // One flat file for each page: relative links then work from file:// and from any site path.
  build: { format: "file" },
  markdown: { syntaxHighlight: false },
  devToolbar: { enabled: false },
});

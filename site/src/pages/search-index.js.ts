// A classic script and not JSON: a page on file:// cannot fetch, but it can load a script.
import { pages } from "../lib/docs";

export async function GET() {
  const index = (await pages()).flatMap((p) =>
    p.sections.map((s) => ({
      url: `./${p.slug}.html${s.id ? `#${s.id}` : ""}`,
      page: p.title,
      title: s.title,
      text: s.text,
    })),
  );
  return new Response(`window.ANYPLAY_DOCS=${JSON.stringify(index)};\n`);
}

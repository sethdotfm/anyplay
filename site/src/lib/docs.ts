// Reads the Markdown in site/docs. The files hold no generator syntax: the title is the first
// heading, the order is nav.json, and a link to another page is a link to its .md file.
import nav from "../../docs/nav.json";

type Module = { compiledContent: () => Promise<string> | string };
const modules = import.meta.glob<Module>("../../docs/*.md", { eager: true });

export type Section = { id: string; title: string; text: string };
export type Page = { slug: string; title: string; html: string; sections: Section[] };

const decode = (s: string) =>
  s
    .replace(/&#x([0-9a-f]+);/gi, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    .replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(Number(d)))
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&");
const plain = (html: string) => decode(html.replace(/<[^>]+>/g, " ")).replace(/\s+/g, " ").trim();

function sections(html: string, title: string): Section[] {
  const parts = html.split(/(?=<h[123][ >])/);
  return parts
    .map((part) => {
      const head = part.match(/^<h([123])(?:[^>]*?id="([^"]*)")?[^>]*>([\s\S]*?)<\/h\1>/);
      if (!head) return { id: "", title, text: plain(part) };
      return { id: head[1] === "1" ? "" : (head[2] ?? ""), title: plain(head[3]), text: plain(part.slice(head[0].length)) };
    })
    .filter((s) => s.title || s.text);
}

export const groups = nav as { title: string; pages: string[] }[];

export async function pages(): Promise<Page[]> {
  const listed = groups.flatMap((g) => g.pages);
  const files = Object.keys(modules).map((p) => p.split("/").pop()!.replace(/\.md$/, ""));
  const missing = [...listed.filter((s) => !files.includes(s)), ...files.filter((s) => !listed.includes(s))];
  if (missing.length) throw new Error(`docs/nav.json and docs/*.md differ: ${missing.join(", ")}`);
  return Promise.all(
    listed.map(async (slug) => {
      const raw = await modules[`../../docs/${slug}.md`].compiledContent();
      const html = raw
        .replace(/href="(?:\.\/)?([\w-]+)\.md(#[^"]*)?"/g, (_, page, hash) => `href="./${page}.html${hash ?? ""}"`)
        // Astro names a picture from the root of the site, which file:// does not have.
        .replace(/src="\/_astro\//g, 'src="./_astro/')
        .replace(/<table>/g, '<div class="doc-table"><table class="bl-table">')
        .replace(/<\/table>/g, "</table></div>");
      const h1 = html.match(/<h1[^>]*>([\s\S]*?)<\/h1>/);
      if (!h1) throw new Error(`docs/${slug}.md has no first heading`);
      const title = plain(h1[1]);
      return { slug, title, html, sections: sections(html, title) };
    }),
  );
}

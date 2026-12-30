// The find field and the page list of a narrow window. A classic script: a module does not load
// from file://.
(() => {
  const nav = document.querySelector(".site-nav");
  if (nav && matchMedia("(max-width: 56rem)").matches) nav.open = false;

  const field = document.getElementById("find");
  const box = document.getElementById("found");
  const index = (window.ANYPLAY_DOCS || []).map((s) => ({
    ...s,
    lowTitle: s.title.toLowerCase(),
    lowText: `${s.page} ${s.text}`.toLowerCase(),
  }));
  const LIMIT = 12;

  // Every word must be in the section. A word in the heading counts more, and more at its start.
  function find(query) {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return [];
    const hits = [];
    for (const s of index) {
      let score = 0;
      for (const w of words) {
        const title = s.lowTitle.indexOf(w);
        const text = s.lowText.indexOf(w);
        if (title < 0 && text < 0) { score = 0; break; }
        score += (title === 0 ? 20 : title > 0 ? 10 : 0) + (text >= 0 ? 1 : 0);
      }
      if (score && s.lowTitle === words.join(" ")) score += 50;
      if (score) hits.push({ s, score, words });
    }
    return hits.sort((a, b) => b.score - a.score).slice(0, LIMIT);
  }

  function extract({ s, words }) {
    const at = s.text.toLowerCase().indexOf(words[0]);
    const from = Math.max(0, at - 40);
    const text = s.text.slice(from, from + 130);
    return `${from > 0 ? "… " : ""}${text}${from + 130 < s.text.length ? " …" : ""}`;
  }

  function show() {
    const hits = find(field.value);
    box.replaceChildren();
    box.hidden = !field.value.trim();
    if (box.hidden) return;
    if (!hits.length) {
      const p = document.createElement("p");
      p.textContent = "No page has these words.";
      box.append(p);
    }
    for (const hit of hits) {
      const a = document.createElement("a");
      a.href = hit.s.url;
      const title = document.createElement("strong");
      title.textContent = hit.s.title === hit.s.page ? hit.s.title : `${hit.s.page}: ${hit.s.title}`;
      const text = document.createElement("span");
      text.textContent = extract(hit);
      a.append(title, text);
      box.append(a);
    }
  }

  field.addEventListener("input", show);
  field.addEventListener("focus", show);
  // The page does not change for a link to a section of the same page.
  box.addEventListener("click", (e) => { if (e.target.closest("a")) box.hidden = true; });
  document.addEventListener("pointerdown", (e) => { if (!e.target.closest(".site-find")) box.hidden = true; });
  document.addEventListener("keydown", (e) => {
    const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName || "");
    if (e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); field.focus(); return; }
    if (box.hidden) return;
    const links = [...box.querySelectorAll("a")];
    const at = links.indexOf(document.activeElement);
    if (e.key === "Escape") { box.hidden = true; field.focus(); box.hidden = true; }
    else if (e.key === "ArrowDown" && links.length) { e.preventDefault(); links[Math.min(at + 1, links.length - 1)].focus(); }
    else if (e.key === "ArrowUp" && at >= 0) { e.preventDefault(); (links[at - 1] || field).focus(); }
    else if (e.key === "Enter" && document.activeElement === field && links.length) { e.preventDefault(); links[0].click(); }
  });
})();

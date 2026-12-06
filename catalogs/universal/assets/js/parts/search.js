// search: finds pages on this site as the reader types, from the site's own
// feed (its titles and summaries), fetched once on first use. Without it the
// form searches the site on DuckDuckGo.
// Runs again on "rubric:drawn", when the live preview puts new parts in the
// page without reloading it; anything set up once is marked and skipped.
// The feed's path is from the site's root, where this script's own folder
// (js/parts/) is: the built site may sit under a path.
const searchSite = (document.currentScript?.src ?? location.href).replace(/js\/parts\/[^/]*$/, "");
// Keeps an open list in sight, wherever its box sits: on the screen, and
// inside anything around it that clips or scrolls (a drawer), 12px clear of
// either edge, narrowed when there is less room than its width.
const searchPlace = (results) => {
  results.style.translate = "";
  results.style.maxWidth = "";
  const pad = 12;
  let lo = 0, hi = document.documentElement.clientWidth;
  for (let n = results.parentElement; n && n !== document.body; n = n.parentElement) {
    if (getComputedStyle(n).overflowX === "visible") continue;
    const left = n.getBoundingClientRect().left + n.clientLeft;
    lo = Math.max(lo, left);
    hi = Math.min(hi, left + n.clientWidth);
  }
  if (results.offsetWidth > hi - lo - 2 * pad) results.style.maxWidth = `${Math.max(0, hi - lo - 2 * pad)}px`;
  const r = results.getBoundingClientRect();
  let dx = 0;
  if (r.right > hi - pad) dx = hi - pad - r.right;
  if (r.left + dx < lo + pad) dx = lo + pad - r.left;
  if (dx) results.style.translate = `${Math.round(dx)}px 0`;
};
addEventListener("resize", () => document.querySelectorAll(".part-search-results:not([hidden])").forEach(searchPlace));
const searches = () => document.querySelectorAll(".part-search[data-feed]:not([data-ready])").forEach((form) => {
  form.dataset.ready = "";
  const input = form.querySelector("input[type=search]");
  const results = form.querySelector(".part-search-results");
  let items;
  const load = async () => {
    if (items) return items;
    const xml = new DOMParser().parseFromString(await (await fetch(new URL(form.dataset.feed, searchSite))).text(), "application/xml");
    items = [...xml.querySelectorAll("item")].map((i) => ({
      title: i.querySelector("title")?.textContent ?? "",
      link: i.querySelector("link")?.textContent ?? "",
      text: (i.querySelector("description")?.textContent ?? "").replace(/<[^>]+>/g, " "),
    }));
    return items;
  };
  const render = async () => {
    const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) { results.hidden = true; return; }
    const found = (await load())
      .map((it) => ({ it, score: words.reduce((n, w) => n + (it.title.toLowerCase().includes(w) ? 3 : 0) + (it.text.toLowerCase().includes(w) ? 1 : 0), 0) }))
      .filter((r) => r.score >= words.length)
      .sort((a, b) => b.score - a.score)
      .slice(0, 8);
    results.replaceChildren(...(found.length ? found.map(({ it }) => {
      const li = document.createElement("li");
      const a = document.createElement("a");
      a.href = new URL(it.link, location.href).pathname;
      a.textContent = it.title;
      li.append(a);
      return li;
    }) : [Object.assign(document.createElement("li"), { className: "part-search-none", textContent: "Nothing found" })]));
    results.hidden = false;
    searchPlace(results);
  };
  input.addEventListener("input", render);
  input.addEventListener("focus", () => { load().catch(() => {}); });
  form.addEventListener("submit", (e) => {
    const first = results.querySelector("a");
    if (first && !results.hidden) { e.preventDefault(); location.href = first.href; }
  });
  input.addEventListener("keydown", (e) => { if (e.key === "Escape") { results.hidden = true; input.blur(); } });
});
searches();
document.addEventListener("rubric:drawn", searches);

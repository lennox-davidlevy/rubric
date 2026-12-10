// The live preview's own script, loaded only by `hugo server`. Two jobs:
//
// - Hugo's live reload reloads the whole page on every change, so a video
//   starts over and a diagram is drawn again from nothing, and the page
//   jumps. This takes over that reload: it fetches the new page and changes
//   only what changed, leaving everything else as it is, playing and drawn.
//   Hugo's script picks up any window.LiveReloadPlugin* defined before it
//   runs, and this one is: it is in the head, not deferred.
// - It follows the writer's cursor. The language server tells `bun run play`
//   where the cursor is, which passes it on here (the relay); the page
//   scrolls to the block the cursor is in, using the markers the server
//   writes before each block ({{< rubric-line >}}), or opens the page the
//   writer moved to. The relay holds a cursor until the page has the text
//   its line is counted in; after a redraw the page moves only when the
//   cursor's block is out of view.
// - A plain click in the page moves the writing there: the line of the block
//   clicked goes to the relay, which tells the editors with the post open.
//   The cursor that comes back for it moves the page only if out of view.
//   A click in a part around the writing (rubric.md's) names that part
//   instead, by the marker before it (rubric/frame.html), and the relay's
//   `highlight` lights the part the editor is on.
//
// Anything unexpected falls back to the plain reload.
(() => {
  const meta = (name) => document.querySelector(`meta[name="${name}"]`)?.content;
  const source = meta("rubric-source");
  const relay = meta("rubric-relay");
  // The app's sample post: restyled live, but never leaves for the cursor.
  const stays = meta("rubric-sample") === "true";
  const warn = (why) => {
    console.warn(`rubric-live: ${why}`);
    try { window.ipc?.postMessage(`live: ${why}`); } catch {}
  };
  const parse = (html) => new DOMParser().parseFromString(html, "text/html");
  // Bound every fetch so a stalled WebKitGTK/libsoup3 request can never wedge
  // `running = true` forever; cache-bust alongside `no-store` as belt-and-suspenders.
  const FETCH_MS = window.__rubricFetchMs ?? 3000;
  let fetchSeq = 0;
  const fetchPage = async () => {
    const url = new URL(location.href);
    url.searchParams.set("_rubric", String(++fetchSeq));
    const ac = new AbortController();
    let timer;
    const timeout = new Promise((_, reject) => {
      timer = setTimeout(() => { ac.abort(); reject(new Error("fetch timed out")); }, FETCH_MS);
    });
    try {
      const html = await Promise.race([
        fetch(url.href, { cache: "no-store", signal: ac.signal }).then((res) => {
          if (!res.ok) throw new Error(`HTTP ${res.status}`);
          return res.text();
        }),
        timeout,
      ]);
      return parse(html);
    } finally {
      clearTimeout(timer);
    }
  };

  // The page as Hugo last sent it, before any script changed it. A node the
  // new page has unchanged from this one is left alone in the live page.
  let sent = fetchPage().catch((err) => { warn(`initial fetch failed (${err?.message ?? err})`); return undefined; });

  // Changes `live` to match `next`, where `live` started as `was` and only
  // scripts may have changed it since. The longest run of nodes unchanged
  // between `was` and `next` is kept as it is, never moved, so a video keeps
  // playing and a diagram stays drawn. Between them, a node of the same kind
  // is changed in place, and the rest are removed or added.
  const key = (n) => (n.nodeType === Node.ELEMENT_NODE ? n.outerHTML : `${n.nodeType}:${n.nodeValue}`);
  const partKind = (el) => {
    const cls = (el.getAttribute("class") || "").trim().split(/\s+/);
    if (!cls.includes("part")) return null;
    const parts = cls.filter((c) => c.startsWith("part-"));
    return parts.length ? parts.sort().join(" ") : null;
  };
  const kind = (a, b) => {
    if (a.nodeType !== b.nodeType || a.nodeName !== b.nodeName) return false;
    if (a.nodeType !== Node.ELEMENT_NODE) return true;
    if (a.getAttribute("class") === b.getAttribute("class")) return true;
    const pa = partKind(a);
    return pa !== null && pa === partKind(b);
  };
  // A `<video>` imported from DOMParser needs `muted` synced as a property and
  // `load()`/`play()` kicked off so WebKitGTK never leaves an autoplaying loop
  // blank or paused after a live redraw.
  const hydrate = (node) => {
    if (!node || node.nodeType !== Node.ELEMENT_NODE) return;
    const videos = node.nodeName === "VIDEO"
      ? [node]
      : typeof node.querySelectorAll === "function" ? [...node.querySelectorAll("video")] : [];
    for (const v of videos) {
      if (v.hasAttribute("muted")) v.muted = true;
      if (v.hasAttribute("autoplay")) {
        try { v.load?.(); } catch {}
        try { v.play?.()?.catch?.(() => {}); } catch {}
      }
    }
  };
  const insert = (parent, node, before) => {
    const imported = document.importNode(node, true);
    parent.insertBefore(imported, before);
    hydrate(imported);
  };
  const swap = (live, next) => {
    const imported = document.importNode(next, true);
    live.replaceWith(imported);
    hydrate(imported);
  };

  const morph = (live, was, next) => {
    const L = [...live.childNodes], W = [...was.childNodes], N = [...next.childNodes];
    if (L.length !== W.length) return false;
    const wk = W.map(key), nk = N.map(key);
    // The longest common run, by dynamic programming over the two lists.
    const cols = N.length + 1;
    const t = new Uint16Array((W.length + 1) * cols);
    for (let i = W.length - 1; i >= 0; i--) {
      for (let j = N.length - 1; j >= 0; j--) {
        t[i * cols + j] = wk[i] === nk[j] ? t[(i + 1) * cols + j + 1] + 1 : Math.max(t[(i + 1) * cols + j], t[i * cols + j + 1]);
      }
    }
    const kept = [];
    for (let i = 0, j = 0; i < W.length && j < N.length;) {
      if (wk[i] === nk[j]) { kept.push([i, j]); i++; j++; }
      else if (t[(i + 1) * cols + j] >= t[i * cols + j + 1]) i++;
      else j++;
    }
    kept.push([W.length, N.length]);
    let i = 0, j = 0;
    for (const [ki, kj] of kept) {
      const anchor = L[ki] ?? null;
      for (; j < kj; j++) {
        let q = i;
        while (q < ki && !kind(W[q], N[j])) q++;
        if (q < ki) {
          for (; i < q; i++) L[i].remove();
          patch(L[i], W[i], N[j]);
          i++;
        } else insert(live, N[j], i < ki ? L[i] : anchor);
      }
      for (; i < ki; i++) L[i].remove();
      i = ki + 1;
      j = kj + 1;
    }
    return true;
  };

  const patch = (live, was, next) => {
    if (live.nodeType !== Node.ELEMENT_NODE) {
      live.nodeValue = next.nodeValue;
      return;
    }
    // Media elements (PDFs, videos, audio) load their `<source>` / `data` once:
    // changing child `<source src>` in place never reloads them. Replace when
    // changed, leaving unchanged elements playing untouched.
    if (/^(OBJECT|EMBED|VIDEO|AUDIO)$/.test(live.nodeName)) {
      swap(live, next);
      return;
    }
    // Only what the page itself changed: an attribute a script set stays.
    for (const { name, value } of next.attributes) if (was.getAttribute(name) !== value) live.setAttribute(name, value);
    for (const { name } of was.attributes) if (!next.hasAttribute(name)) live.removeAttribute(name);
    if (!morph(live, was, next)) swap(live, next);
  };

  // The head: new stylesheets in before old ones go, so nothing flashes
  // unstyled; a part's script that is new to the page is added. A changed
  // script, or anything else, reloads (false); else it gives a promise that
  // the new stylesheets have loaded, or FETCH_MS has passed, for the body to
  // wait on: Chromium draws a part put in before its styles have come.
  const head = (next) => {
    const hrefs = (d) => [...d.querySelectorAll('link[rel="stylesheet"]')].map((l) => l.getAttribute("href"));
    const srcs = (d) => [...d.querySelectorAll("script[src]")].map((s) => s.getAttribute("src"));
    const name = (src) => src.replace(/\.[0-9a-f]{16,}\.js$/, "");
    const have = srcs(document);
    for (const src of srcs(next)) {
      if (have.includes(src)) continue;
      if (have.some((h) => name(h) === name(src))) return false;
      const script = document.createElement("script");
      const from = next.querySelector(`script[src="${CSS.escape(src)}"]`);
      for (const { name: n, value } of from.attributes) script.setAttribute(n, value);
      document.head.append(script);
    }
    let ready = Promise.resolve();
    const old = hrefs(document), now = hrefs(next);
    if (old.join() !== now.join()) {
      const gone = [...document.querySelectorAll('link[rel="stylesheet"]')].filter((l) => !now.includes(l.getAttribute("href")));
      const added = now.filter((h) => !old.includes(h)).map((h) => {
        const link = document.importNode(next.querySelector(`link[rel="stylesheet"][href="${CSS.escape(h)}"]`), true);
        document.head.append(link);
        return new Promise((r) => { link.onload = link.onerror = r; });
      });
      const all = Promise.all(added);
      all.then(() => gone.forEach((l) => l.remove()));
      ready = Promise.race([all, new Promise((r) => setTimeout(r, FETCH_MS))]);
    }
    document.title = next.title;
    // Another palette may be dark where this one was light. The sample opens
    // each theme on its own side, whatever the reader chose elsewhere.
    const root = document.documentElement;
    const scheme = next.documentElement?.getAttribute("data-scheme") ?? null;
    if (root.getAttribute("data-scheme") !== scheme) {
      if (scheme === null) root.removeAttribute("data-scheme");
      else root.setAttribute("data-scheme", scheme);
      if (stays) root.dataset.theme = scheme === "dark" ? "dark" : "light";
    }
    return ready;
  };

  let running = false, again = false;
  const redraw = async () => {
    if (running) { again = true; return; }
    running = true;
    try {
      do {
        again = false;
        const was = await sent;
        const next = await fetchPage();
        if (!was) { warn("reloading: no baseline"); return location.reload(); }
        const styled = head(next);
        if (!styled) { warn("reloading: head changed"); return location.reload(); }
        await styled;
        if (!morph(document.body, was.body, next.body)) { warn("reloading: body mismatch"); return location.reload(); }
        sent = Promise.resolve(next);
        document.dispatchEvent(new CustomEvent("rubric:drawn"));
        if (cursor) follow(cursor.line, true);
      } while (again);
    } catch (err) {
      warn(`reloading: ${err?.message ?? err}`);
      location.reload();
    } finally {
      running = false;
    }
  };

  // Both the SSE relay (`{ built: rev }`) and Hugo's LiveReload trigger a
  // redraw. When SSE is healthy it drives rebuilds directly and suppresses the
  // duplicate LiveReload fetch; if either channel stalls, the other still runs.
  let seenBuilt;
  let builtAt = 0;
  let lrTimer;

  window.LiveReloadPluginRubric = class {
    static identifier = "rubric";
    static version = "1.0";
    reload(path) {
      // Hugo asks for a whole reload with the made-up path "/x.js", which is
      // what a changed page sends. Its own navigation, and real files the
      // page loads, are its to handle.
      const asset = path !== "/x.js" && /\.(css|js|map|png|jpe?g|gif|svg|webp|avif|woff2?)$/i.test(path);
      if (path.startsWith("__hugo_navigate") || asset) return false;
      if (Date.now() - builtAt < 250) return true;
      clearTimeout(lrTimer);
      lrTimer = setTimeout(() => { lrTimer = undefined; redraw(); }, seenBuilt === undefined ? 0 : 60);
      return true;
    }
    analyze() { return {}; }
  };

  // Where the line is on the page: between the markers before and after it,
  // as far down as it is between their lines. After a redraw (`ifHidden`) the
  // page moves only when that place is out of view.
  let cursor;
  const top = (el) => el.getBoundingClientRect().top + window.scrollY;
  const follow = (line, ifHidden) => {
    const marks = [...document.querySelectorAll("link[data-rubric-line]")]
      .map((m) => ({ line: Number(m.dataset.rubricLine), el: m.nextElementSibling }))
      .filter((m) => m.el)
      .sort((a, b) => a.line - b.line);
    let before, after;
    for (const m of marks) {
      if (m.line <= line) before = m;
      else { after = m; break; }
    }
    let y = 0;
    if (before) {
      const from = top(before.el);
      const to = after ? top(after.el) : from + before.el.offsetHeight;
      const span = after ? after.line - before.line : Math.max(1, line - before.line + 1);
      y = from + Math.min(1, (line - before.line) / span) * (to - from);
    }
    if (ifHidden && y >= window.scrollY && y < window.scrollY + window.innerHeight) return;
    glide(Math.max(0, y - window.innerHeight / 3));
  };

  // The page glides to `top`, a step each frame, slowing as it nears it. A
  // new place while gliding changes where it goes, not how fast it is going:
  // Chromium starts each smooth scrollTo again from rest, so a cursor held
  // down moved the page in jerks. The writer's own wheel or keys stop it.
  let glideTo = null, glideFrame = 0, glideAt = 0;
  const GLIDE_MS = 90;
  const glide = (top) => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      glideTo = null;
      scrollTo({ top, behavior: "auto" });
      return;
    }
    const max = (document.documentElement.scrollHeight ?? Infinity) - window.innerHeight;
    glideTo = Math.max(0, Math.min(top, max));
    if (glideFrame) return;
    glideAt = performance.now();
    const step = (now) => {
      glideFrame = 0;
      if (glideTo === null) return;
      const dt = Math.min(64, Math.max(0, now - glideAt));
      glideAt = now;
      const d = glideTo - window.scrollY;
      if (Math.abs(d) < 1) {
        scrollTo({ top: glideTo, behavior: "auto" });
        glideTo = null;
        return;
      }
      // At least a pixel a frame, so rounding never holds it short.
      const by = Math.sign(d) * Math.min(Math.abs(d), Math.max(1, Math.abs(d) * (1 - Math.exp(-dt / GLIDE_MS))));
      scrollTo({ top: window.scrollY + by, behavior: "auto" });
      glideFrame = requestAnimationFrame(step);
    };
    glideFrame = requestAnimationFrame(step);
  };
  for (const type of ["wheel", "touchstart", "keydown"]) document.addEventListener(type, () => { glideTo = null; }, { passive: true });

  // A plain left click on the writing, not on anything that takes the press
  // itself, nor the end of a selection or a drag: the block's line is the
  // nearest marker before the click among its own siblings, so a click in
  // the frame around the writing (the header, the footer) says nothing.
  let clicked;
  const TAKES = "a[href], button, input, select, textarea, label, summary, details > summary, dialog, [popover], " +
    "audio, video, iframe, object, embed, canvas, [contenteditable], " +
    "[role=button], [role=link], [role=tab], [role=checkbox], [role=switch], [role=slider], [role=menuitem], [role=option]";
  // A click between blocks lands on the writing's own element, which holds
  // the markers: there the block is the last one starting above the click.
  const lineAt = (el, y) => {
    let line;
    for (const m of document.querySelectorAll("link[data-rubric-line]")) {
      if (el.contains(m)) {
        const block = m.nextElementSibling;
        if (m.parentElement === el && block && block.getBoundingClientRect().top <= y) line = Number(m.dataset.rubricLine);
        continue;
      }
      if (m.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING) break;
      if (m.parentElement?.contains(el)) line = Number(m.dataset.rubricLine);
    }
    return Number.isInteger(line) ? line : undefined;
  };
  // The part around the writing a click is in: the innermost one whose marker
  // is just before it.
  const frameAt = (el) => {
    let found;
    for (const m of document.querySelectorAll("link[data-rubric-frame]")) {
      const part = m.nextElementSibling;
      if (part?.contains(el) && (!found || found.el.contains(part))) found = { name: m.dataset.rubricFamily, el: part };
    }
    return found?.name;
  };
  // The part the editor is on, outlined; kept across redraws. Its rule is added with the first.
  let lit = null;
  let styled = false;
  const light = () => {
    for (const el of document.querySelectorAll("[data-rubric-lit]")) el.removeAttribute("data-rubric-lit");
    if (!lit) return;
    if (!styled) {
      styled = true;
      const style = document.createElement("style");
      style.textContent = "[data-rubric-lit]{outline:2px solid color-mix(in srgb, currentColor 40%, transparent);outline-offset:-2px}";
      document.head.append(style);
    }
    let found = false;
    for (const m of document.querySelectorAll("link[data-rubric-frame]")) {
      if (m.dataset.rubricFamily === lit) {
        m.nextElementSibling?.setAttribute("data-rubric-lit", "");
        found = true;
      }
    }
    // Not a frame part: every one of it in the writing (the Theme Studio's
    // component on the sample post), or for prose the writing itself.
    if (!found && /^[a-z][a-z0-9-]*$/.test(lit)) {
      const all = lit === "prose" ? [document.querySelector("main.flow, main")] : document.querySelectorAll(`main .part-${lit}`);
      for (const el of all) el?.setAttribute("data-rubric-lit", "");
    }
  };
  // On the sample, the part the Theme Studio opened is brought into view
  // when none of it shows.
  const showLit = () => {
    const els = [...document.querySelectorAll("[data-rubric-lit]")];
    if (!els.length) return;
    const seen = els.some((el) => {
      const r = el.getBoundingClientRect();
      return r.bottom > 0 && r.top < window.innerHeight;
    });
    if (seen) return;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    els[0].scrollIntoView({ block: "nearest", behavior: still ? "auto" : "smooth" });
  };
  // The parts a click on the sample is in, innermost first: `part-<name>`
  // classes up to the writing (`quote-cite`, `quote`); none for plain prose.
  const partsAt = (el) => {
    const main = el.closest("main");
    if (!main) return undefined;
    const parts = [];
    for (let n = el; n && n !== main; n = n.parentElement) {
      for (const c of n.classList) if (c.startsWith("part-") && !parts.includes(c.slice(5))) parts.push(c.slice(5));
    }
    return parts.slice(0, 16);
  };
  if (relay) document.addEventListener("rubric:drawn", light);
  let down;
  document.addEventListener("pointerdown", (e) => { down = { x: e.clientX, y: e.clientY }; }, { capture: true, passive: true });
  if (relay) {
    document.addEventListener("click", (e) => {
      if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.defaultPrevented || e.detail > 1) return;
      if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) > 4) return;
      const el = e.target instanceof Element ? e.target : e.target?.parentElement;
      if (!el) return;
      // The sample: the component clicked is opened in the Theme Studio. A
      // link there goes nowhere, so it picks its part too; a control that
      // does something (a tab, a fold, a button) is left to do it.
      if (stays) {
        const taker = el.closest(TAKES);
        if (taker && !(taker.matches("a[href]") && taker.getAttribute("href") === "#")) return;
        if (getSelection()?.isCollapsed === false) return;
        const frame = frameAt(el);
        const parts = frame ? [frame] : partsAt(el);
        if (!parts) return;
        if (taker) e.preventDefault();
        fetch(`${relay}/click`, { method: "POST", body: JSON.stringify({ sample: true, parts }) }).catch(() => {});
        return;
      }
      if (el.closest(TAKES)) return;
      if (getSelection()?.isCollapsed === false) return;
      const frame = frameAt(el);
      if (frame) {
        fetch(`${relay}/click`, { method: "POST", body: JSON.stringify({ frame }) }).catch(() => {});
        return;
      }
      if (!source) return;
      const line = lineAt(el, e.clientY);
      if (line === undefined) return;
      clicked = { line, at: Date.now() };
      fetch(`${relay}/click`, { method: "POST", body: JSON.stringify({ source, line }) }).catch(() => {});
    });
  }

  // The cursor last seen (its relay's run and `show`), and the mark a link
  // followed in the page leaves: the page it opens is browsed to, and keeps
  // its place against any cursor no newer than the mark.
  let seen;
  let anchored = (location.hash || "").length > 1;
  const KEY = "rubric-browsed";
  const browsed = (set) => {
    try {
      if (set === undefined) {
        const v = sessionStorage.getItem(KEY);
        return v ? JSON.parse(v) : undefined;
      }
      if (set === null) sessionStorage.removeItem(KEY);
      else sessionStorage.setItem(KEY, JSON.stringify(set));
    } catch {}
    return undefined;
  };
  // A plain click on a link to this site: in place or in a new page (the app
  // shows that in the preview too). The sample stays: such a link goes nowhere.
  document.addEventListener("click", (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const el = e.target instanceof Element ? e.target : e.target?.parentElement;
    const a = el?.closest?.("a[href]");
    if (!a || a.hasAttribute("download")) return;
    const target = (a.getAttribute("target") || "").toLowerCase();
    if (target && target !== "_self" && target !== "_blank") return;
    let to;
    try { to = new URL(a.getAttribute("href"), location.href); } catch { return; }
    if (to.origin !== location.origin) return;
    if (stays) {
      e.preventDefault();
      return;
    }
    if (to.pathname === location.pathname && to.search === location.search) return;
    if (seen) browsed(seen);
    else if (!browsed()) browsed({});
  });

  if (relay && "EventSource" in window) {
    const events = new EventSource(`${relay}/events`);
    events.onmessage = (e) => {
      let c;
      try { c = JSON.parse(e.data); } catch { return; }
      if (typeof c.built === "number") {
        if (seenBuilt === undefined) {
          seenBuilt = c.built;
        } else if (c.built !== seenBuilt) {
          seenBuilt = c.built;
          builtAt = Date.now();
          clearTimeout(lrTimer);
          lrTimer = undefined;
          redraw();
        }
        return;
      }
      if ("highlight" in c) {
        lit = typeof c.highlight === "string" ? c.highlight : null;
        light();
        if (stays) showLit();
        return;
      }
      if (typeof c.run === "string" && typeof c.show === "number") seen = { run: c.run, show: c.show };
      if (c.source === source) {
        browsed(null);
        cursor = c;
        // The writer's own click: the block is where they are looking.
        const mine = clicked && clicked.line === c.line && Date.now() - clicked.at < 3000;
        clicked = undefined;
        // A link to a place in the page keeps it: the first cursor does not move it.
        if (anchored) {
          anchored = false;
          return;
        }
        // A redraw under way has the page's old markers; it follows when done.
        if (!running) follow(c.line, mine);
        return;
      }
      // A page the writer browsed to stays until the editor opens another.
      const mark = browsed();
      if (mark) {
        if (mark.run === undefined && c.replay && seen) {
          browsed(seen);
          return;
        }
        if (c.replay || (c.run === mark.run && c.show <= mark.show)) return;
      }
      if (c.url && c.url !== location.pathname && !stays) {
        browsed(null);
        location.assign(c.url);
      }
    };
  }
})();

// Tests for catalogs/universal/assets/js/rubric-live.js: timeout recovery,
// non-200 fallback, cache-busting, SSE built-revision catch-up, and LiveReload fallback.

import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SCRIPT = readFileSync(join(import.meta.dir, "../catalogs/universal/assets/js/rubric-live.js"), "utf8");

class FakeNode {
  nodeType: number;
  nodeName: string;
  nodeValue: string | null;
  childNodes: FakeNode[] = [];
  attrs = new Map<string, string>();
  parentNode: FakeNode | null = null;
  muted = false;
  loads = 0;
  plays = 0;

  constructor(type: number, name: string, value: string | null = null) {
    this.nodeType = type;
    this.nodeName = name;
    this.nodeValue = value;
  }

  get attributes() {
    return [...this.attrs.entries()].map(([name, value]) => ({ name, value }));
  }

  get outerHTML(): string {
    if (this.nodeType !== 1) return this.nodeValue ?? "";
    const a = [...this.attrs.entries()].map(([k, v]) => ` ${k}="${v}"`).join("");
    const inner = this.childNodes.map((c) => c.outerHTML).join("");
    return `<${this.nodeName.toLowerCase()}${a}>${inner}</${this.nodeName.toLowerCase()}>`;
  }

  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  setAttribute(k: string, v: string) { this.attrs.set(k, v); }
  hasAttribute(k: string) { return this.attrs.has(k); }
  removeAttribute(k: string) { this.attrs.delete(k); }

  append(n: FakeNode) {
    n.parentNode = this;
    this.childNodes.push(n);
  }

  insertBefore(n: FakeNode, ref: FakeNode | null) {
    n.parentNode = this;
    if (!ref) { this.childNodes.push(n); return n; }
    const i = this.childNodes.indexOf(ref);
    if (i < 0) this.childNodes.push(n);
    else this.childNodes.splice(i, 0, n);
    return n;
  }

  remove() {
    if (!this.parentNode) return;
    const i = this.parentNode.childNodes.indexOf(this);
    if (i >= 0) this.parentNode.childNodes.splice(i, 1);
    this.parentNode = null;
  }

  replaceWith(n: FakeNode) {
    if (!this.parentNode) return;
    const i = this.parentNode.childNodes.indexOf(this);
    n.parentNode = this.parentNode;
    if (i >= 0) this.parentNode.childNodes[i] = n;
    this.parentNode = null;
  }

  load() { this.loads++; }
  play() { this.plays++; return Promise.resolve(); }

  querySelectorAll(sel: string): FakeNode[] {
    const tag = sel.toUpperCase();
    const out: FakeNode[] = [];
    const walk = (n: FakeNode) => {
      for (const ch of n.childNodes) {
        if (ch.nodeType === 1 && ch.nodeName === tag) out.push(ch);
        walk(ch);
      }
    };
    walk(this);
    return out;
  }

  clone(): FakeNode {
    const c = new FakeNode(this.nodeType, this.nodeName, this.nodeValue);
    for (const [k, v] of this.attrs) c.attrs.set(k, v);
    for (const ch of this.childNodes) c.append(ch.clone());
    return c;
  }
}

interface NodeSpec {
  tag: string;
  attrs?: Record<string, string>;
  children?: (string | NodeSpec)[];
}

function buildNode(spec: string | NodeSpec): FakeNode {
  if (typeof spec === "string") return new FakeNode(3, "#text", spec);
  const el = new FakeNode(1, spec.tag.toUpperCase());
  for (const [k, v] of Object.entries(spec.attrs ?? {})) el.setAttribute(k, v);
  for (const ch of spec.children ?? []) el.append(buildNode(ch));
  return el;
}

// The page's <html>: its data- attributes (data-scheme, data-theme).
class FakeRoot {
  dataset: Record<string, string> = {};
  constructor(scheme?: string) { if (scheme) this.dataset.scheme = scheme; }
  getAttribute(n: string): string | null { return n.startsWith("data-") ? this.dataset[n.slice(5)] ?? null : null; }
  setAttribute(n: string, v: string) { if (n.startsWith("data-")) this.dataset[n.slice(5)] = v; }
  removeAttribute(n: string) { if (n.startsWith("data-")) delete this.dataset[n.slice(5)]; }
}

// A page fetched: its body, or `{ scheme, body }` for one whose palette is dark.
type Page = (string | NodeSpec)[] | { scheme?: string; body: (string | NodeSpec)[] };

function makeDoc(items: (string | NodeSpec)[], scheme?: string) {
  const body = new FakeNode(1, "BODY");
  for (const item of items) {
    if (typeof item === "string") {
      const p = new FakeNode(1, "P");
      p.append(new FakeNode(3, "#text", item));
      body.append(p);
    } else {
      body.append(buildNode(item));
    }
  }
  return {
    title: "Post",
    body,
    documentElement: new FakeRoot(scheme),
    querySelectorAll: () => [],
    querySelector: () => null,
  };
}

interface HarnessOptions {
  relay?: string;
  fetchImpl: (url: string, init?: RequestInit) => Promise<{ ok: boolean; status: number; text: () => Promise<string> }>;
  fetchMs?: number;
  // Markers on the page: each line's block at a place down the page.
  marks?: { line: number; y: number }[];
  // Markers as elements, for clicks (`FakeEl`); in place of `marks`.
  markers?: FakeEl[];
  // The page is the app's sample post.
  sample?: boolean;
  // Its palette's scheme, as the page opened.
  scheme?: string;
  // The page's own file (`rubric-source`); none for a list page.
  source?: string | null;
  // The page's address: path and hash.
  path?: string;
  hash?: string;
  // The tab's session storage, kept across pages of one test.
  session?: Map<string, string>;
}

// An element for clicks: where it is in the document, what it is inside, and
// whether it takes the press itself.
class FakeEl {
  static count = 0;
  order = FakeEl.count++;
  parentElement: FakeEl | null = null;
  children: FakeEl[] = [];
  nextElementSibling: FakeEl | null = null;
  dataset: Record<string, string> = {};
  // A link's attributes, when the element is one.
  attrs: Record<string, string> = {};
  // Its tag (MAIN for the writing) and classes (`part-quote`).
  tag = "";
  classList: string[] = [];
  constructor(public takes = false, public top = 0) {}
  getAttribute(name: string): string | null { return this.attrs[name] ?? null; }
  hasAttribute(name: string): boolean { return name in this.attrs; }
  add(...kids: FakeEl[]): this {
    for (const k of kids) {
      const last = this.children.at(-1);
      if (last) last.nextElementSibling = k;
      k.parentElement = this;
      this.children.push(k);
    }
    return this;
  }
  contains(o: FakeEl | null): boolean {
    for (let e = o; e; e = e.parentElement) if (e === this) return true;
    return false;
  }
  closest(sel?: string): FakeEl | null {
    for (let e: FakeEl | null = this; e; e = e.parentElement) if (sel === "main" ? e.tag === "MAIN" : sel === "a[href]" ? "href" in e.attrs : e.takes) return e;
    return null;
  }
  matches(sel: string): boolean {
    return sel === "a[href]" ? "href" in this.attrs : false;
  }
  compareDocumentPosition(o: FakeEl): number {
    if (this.contains(o)) return 16 | 4;
    if (o.contains(this)) return 8 | 2;
    return o.order < this.order ? 2 : 4;
  }
  getBoundingClientRect() { return { top: this.top }; }
}

// Document order is the order made: make parents before children.
const marker = (line: number) => Object.assign(new FakeEl(), { dataset: { rubricLine: String(line) } });

function mount(opts: HarnessOptions) {
  let reloads = 0;
  let drawn = 0;
  const ipcMessages: string[] = [];
  const urls: string[] = [];
  const assigned: string[] = [];
  const doc = makeDoc(["initial"]);
  let sse: { onmessage?: (e: { data: string }) => void } | undefined;

  class FakeEventSource {
    onmessage?: (e: { data: string }) => void;
    constructor(_url: string) { sse = this; }
  }

  class FakeDOMParser {
    parseFromString(html: string) {
      const page = JSON.parse(html) as Page;
      return Array.isArray(page) ? makeDoc(page) : makeDoc(page.body, page.scheme);
    }
  }

  const listeners = new Map<string, ((e: unknown) => void)[]>();
  const documentObj = {
    addEventListener: (type: string, f: (e: unknown) => void) => listeners.set(type, [...(listeners.get(type) ?? []), f]),
    title: "Post",
    body: doc.body,
    documentElement: new FakeRoot(opts.scheme),
    head: { append() {} },
    querySelector: (sel: string) => {
      if (sel === 'meta[name="rubric-source"]') return opts.source === null ? null : { content: opts.source ?? "posts/long.md" };
      if (sel === 'meta[name="rubric-relay"]') return opts.relay ? { content: opts.relay } : null;
      if (sel === 'meta[name="rubric-sample"]') return opts.sample ? { content: "true" } : null;
      return null;
    },
    querySelectorAll: (sel: string) => sel === "link[data-rubric-line]"
      ? opts.markers ?? (opts.marks ?? []).map((m) => ({
        dataset: { rubricLine: String(m.line) },
        nextElementSibling: { offsetHeight: 40, getBoundingClientRect: () => ({ top: m.y - (windowObj.scrollY as number) }) },
      }))
      : [],
    importNode: (n: FakeNode) => n.clone(),
    dispatchEvent: () => { drawn++; return true; },
  };

  const windowObj: Record<string, unknown> = {
    EventSource: FakeEventSource,
    __rubricFetchMs: opts.fetchMs ?? 40,
    scrollY: 0,
    innerHeight: 800,
    ipc: { postMessage: (m: string) => ipcMessages.push(m) },
  };

  const path = opts.path ?? "/posts/long/";
  const locationObj = {
    href: `http://127.0.0.1:1415${path}${opts.hash ?? ""}`,
    origin: "http://127.0.0.1:1415",
    pathname: path,
    search: "",
    hash: opts.hash ?? "",
    reload: () => { reloads++; },
    assign: (url: string) => { assigned.push(url); },
  };

  const scrolls: number[] = [];
  const scrollSpy = ({ top }: { top: number }) => {
    scrolls.push(top);
    windowObj.scrollY = top;
  };

  const fetchSpy = (url: string, init?: RequestInit) => {
    urls.push(url);
    return opts.fetchImpl(url, init);
  };

  const session = opts.session ?? new Map<string, string>();
  const sessionStorage = {
    getItem: (k: string) => session.get(k) ?? null,
    setItem: (k: string, v: string) => void session.set(k, v),
    removeItem: (k: string) => void session.delete(k),
  };
  const fn = new Function(
    "window", "document", "location", "fetch", "DOMParser", "EventSource", "Node", "CustomEvent", "console", "matchMedia", "scrollTo", "Element", "getSelection", "sessionStorage",
    SCRIPT,
  );
  fn(
    windowObj,
    documentObj,
    locationObj,
    fetchSpy,
    FakeDOMParser,
    FakeEventSource,
    { ELEMENT_NODE: 1, DOCUMENT_POSITION_PRECEDING: 2 },
    class FakeCustomEvent { constructor(public type: string) {} },
    { warn: () => {} },
    () => ({ matches: true }),
    scrollSpy,
    FakeEl,
    () => ({ isCollapsed: true }),
    sessionStorage,
  );

  const Plugin = windowObj.LiveReloadPluginRubric as new () => { reload(path: string): boolean };
  return {
    root: documentObj.documentElement,
    plugin: new Plugin(),
    sse: () => sse,
    body: doc.body,
    bodyText: () => doc.body.childNodes.map((n) => n.outerHTML),
    reloads: () => reloads,
    drawn: () => drawn,
    ipcMessages,
    urls,
    assigned,
    scrolls,
    scrollBy: (y: number) => { windowObj.scrollY = y; },
    // A press and its click at (x, y) on `target`. Says whether the click was prevented.
    click: (target: FakeEl, y: number, more: Record<string, unknown> = {}, from?: { x: number; y: number }) => {
      for (const f of listeners.get("pointerdown") ?? []) f({ clientX: from?.x ?? 10, clientY: from?.y ?? y });
      const e = { button: 0, detail: 1, clientX: 10, clientY: y, target, defaultPrevented: false, ...more, preventDefault() { e.defaultPrevented = true; } };
      for (const f of listeners.get("click") ?? []) f(e);
      return e.defaultPrevented;
    },
    session,
  };
}

test("a stalled fetch aborts on timeout, warns via IPC, and reloads instead of wedging forever", async () => {
  let calls = 0;
  const h = mount({
    relay: "http://127.0.0.1:1416",
    fetchMs: 30,
    fetchImpl: () => {
      calls++;
      if (calls === 1) return Promise.resolve({ ok: true, status: 200, text: async () => JSON.stringify(["initial"]) });
      // Never resolves: simulates a wedged WebKitGTK/libsoup3 fetch.
      return new Promise(() => {});
    },
  });

  await Bun.sleep(10);
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 1 }) });
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 2 }) });
  await Bun.sleep(80);
  expect(h.reloads()).toBe(1);
  expect(h.ipcMessages.some((m) => m.includes("fetch timed out"))).toBe(true);
});

test("a non-200 response falls back to location.reload and logs the status", async () => {
  let calls = 0;
  const h = mount({
    relay: "http://127.0.0.1:1416",
    fetchImpl: async () => {
      calls++;
      if (calls === 1) return { ok: true, status: 200, text: async () => JSON.stringify(["initial"]) };
      return { ok: false, status: 500, text: async () => "error" };
    },
  });

  await Bun.sleep(10);
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 1 }) });
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 2 }) });
  await Bun.sleep(20);
  expect(h.reloads()).toBe(1);
  expect(h.ipcMessages.some((m) => m.includes("HTTP 500"))).toBe(true);
});

test("SSE built revisions drive redraw, cache-bust fetches, suppress duplicate LiveReload, and catch up after disconnect", async () => {
  let pages = ["initial"];
  const h = mount({
    relay: "http://127.0.0.1:1416",
    fetchImpl: async (_url, init) => {
      expect(init?.cache).toBe("no-store");
      return { ok: true, status: 200, text: async () => JSON.stringify(pages) };
    },
  });

  await Bun.sleep(10);
  // Initial SSE revision establishes baseline without redundant fetch.
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 10 }) });
  await Bun.sleep(10);
  expect(h.urls.length).toBe(1);

  // New build arrives via SSE; matching LiveReload /x.js right after does not double-fetch.
  pages = ["initial", "zztest"];
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 11 }) });
  expect(h.plugin.reload("/x.js")).toBe(true);
  await Bun.sleep(80);
  expect(h.bodyText()).toEqual(["<p>initial</p>", "<p>zztest</p>"]);
  expect(h.urls.length).toBe(2);
  expect(h.urls[0]).toContain("_rubric=1");
  expect(h.urls[1]).toContain("_rubric=2");
  expect(h.reloads()).toBe(0);

  // Reconnect after missed builds (or server restart with a lower revision) triggers catch-up redraw.
  pages = ["initial", "after-reconnect"];
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 15 }) });
  await Bun.sleep(20);
  expect(h.bodyText()).toEqual(["<p>initial</p>", "<p>after-reconnect</p>"]);
});

test("LiveReload still triggers redraw when no SSE relay is present", async () => {
  let pages = ["initial"];
  const h = mount({
    fetchImpl: async () => ({ ok: true, status: 200, text: async () => JSON.stringify(pages) }),
  });

  await Bun.sleep(10);
  pages = ["updated-by-livereload"];
  expect(h.plugin.reload("/x.js")).toBe(true);
  await Bun.sleep(20);
  expect(h.bodyText()).toEqual(["<p>updated-by-livereload</p>"]);
});

test("a redraw moves the page only when the cursor's block is out of view", async () => {
  const h = mount({
    relay: "http://127.0.0.1:1416",
    marks: [{ line: 6, y: 300 }, { line: 20, y: 3000 }],
    fetchImpl: async () => ({ ok: true, status: 200, text: async () => JSON.stringify(["initial"]) }),
  });
  await Bun.sleep(10);
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 1 }) });
  // A move of the cursor follows.
  h.sse()!.onmessage!({ data: JSON.stringify({ source: "posts/long.md", line: 6 }) });
  expect(h.scrolls.length).toBe(1);
  // A redraw with the block in view leaves the page where it is.
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 2 }) });
  await Bun.sleep(20);
  expect(h.scrolls.length).toBe(1);
  // Scrolled away, a redraw brings the block back.
  h.scrollBy(2500);
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 3 }) });
  await Bun.sleep(20);
  expect(h.scrolls.length).toBe(2);
  expect(h.scrolls[1]).toBeLessThan(300);
});

test("a cursor that comes during a redraw waits for the new page", async () => {
  let release!: () => void;
  let calls = 0;
  const h = mount({
    relay: "http://127.0.0.1:1416",
    marks: [{ line: 6, y: 300 }],
    fetchMs: 1000,
    fetchImpl: async () => {
      if (++calls > 1) await new Promise<void>((r) => { release = r; });
      return { ok: true, status: 200, text: async () => JSON.stringify(["initial"]) };
    },
  });
  await Bun.sleep(10);
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 1 }) });
  h.sse()!.onmessage!({ data: JSON.stringify({ built: 2 }) });
  await Bun.sleep(5);
  // Before any marker the old page would scroll to its top.
  h.sse()!.onmessage!({ data: JSON.stringify({ source: "posts/long.md", line: 2 }) });
  expect(h.scrolls).toEqual([]);
  release();
  await Bun.sleep(20);
  expect(h.drawn()).toBe(1);
  // The new page, with the block in view, does not move.
  expect(h.scrolls).toEqual([]);
});

test("a plain click on the writing posts its block's line; a click on the frame, a link, with a key held, twice or after a drag posts nothing", async () => {
  const posted: unknown[] = [];
  // The header, then the writing: a block at line 4 down to 300, one at line 8 from 300 with a link in it.
  const header = new FakeEl();
  const main = new FakeEl();
  const m4 = marker(4), p4 = new FakeEl(false, 100), m8 = marker(8), p8 = new FakeEl(false, 300);
  const words = new FakeEl(false, 310), link = new FakeEl(true, 320);
  main.add(m4, p4, m8, p8);
  p8.add(words, link);
  const h = mount({
    relay: "http://127.0.0.1:1416",
    markers: [m4, m8],
    fetchImpl: (url, init) => {
      if (url.endsWith("/click")) posted.push(JSON.parse(String(init?.body)));
      return Promise.resolve({ ok: true, status: 200, text: async () => JSON.stringify(["initial"]) });
    },
  });
  await Bun.sleep(5);

  h.click(words, 315);
  h.click(main, 250);
  expect(posted).toEqual([{ source: "posts/long.md", line: 8 }, { source: "posts/long.md", line: 4 }]);

  h.click(header, 20);
  h.click(link, 320);
  h.click(words, 315, { ctrlKey: true });
  h.click(words, 315, { detail: 2 });
  h.click(words, 315, {}, { x: 200, y: 315 });
  h.click(words, 315, { button: 1 });
  expect(posted.length).toBe(2);
});

test("a click on the sample posts the part classes around it; a # link picks its part, a control posts nothing", () => {
  const posted: unknown[] = [];
  const h = mount({
    relay: "http://127.0.0.1:1416",
    sample: true,
    fetchImpl: (url, init) => {
      if (url.endsWith("/click")) posted.push(JSON.parse(String(init?.body)));
      return Promise.resolve({ ok: true, status: 200, text: async () => JSON.stringify(["initial"]) });
    },
  });
  const el = (classes: string[] = [], more: Partial<FakeEl> = {}) => Object.assign(new FakeEl(more.takes ?? false), { classList: classes, ...more });
  const main = el([], { tag: "MAIN" });
  const quote = el(["part", "part-quote"]);
  const cite = el(["part-quote-cite"]);
  const words = el();
  const cards = el(["part", "part-cards"]);
  const card = el(["part-cards-item"]);
  const link = el([], { takes: true, attrs: { href: "#" } });
  const fold = el(["part", "part-fold"]);
  const summary = el([], { takes: true });
  main.add(quote.add(cite), words, cards.add(card.add(link)), fold.add(summary));
  h.click(cite, 100);
  h.click(words, 200);
  expect(h.click(link, 300)).toBe(true);
  h.click(summary, 400);
  expect(posted).toEqual([
    { sample: true, parts: ["quote-cite", "quote"] },
    { sample: true, parts: [] },
    { sample: true, parts: ["cards-item", "cards"] },
  ]);
});

test("a redraw into a dark palette marks the page dark, and the sample turns to it whatever was chosen", async () => {
  for (const sample of [true, false]) {
    let page: Page = ["initial"];
    const h = mount({ relay: "http://127.0.0.1:1416", sample, fetchImpl: async () => ({ ok: true, status: 200, text: async () => JSON.stringify(page) }) });
    h.root.dataset.theme = "light";
    await Bun.sleep(10);
    h.sse()!.onmessage!({ data: JSON.stringify({ built: 1 }) });
    page = { scheme: "dark", body: ["initial"] };
    h.sse()!.onmessage!({ data: JSON.stringify({ built: 2 }) });
    await Bun.sleep(20);
    expect(h.root.getAttribute("data-scheme")).toBe("dark");
    // A reader's own choice stands on the site; the sample opens the theme's side.
    expect(h.root.dataset.theme).toBe(sample ? "dark" : "light");
    page = ["initial"];
    h.sse()!.onmessage!({ data: JSON.stringify({ built: 3 }) });
    await Bun.sleep(20);
    expect(h.root.getAttribute("data-scheme")).toBeNull();
    expect(h.root.dataset.theme).toBe("light");
    expect(h.reloads()).toBe(0);
  }
});

const SWITCH = readFileSync(join(import.meta.dir, "../catalogs/universal/assets/js/parts/theme-switch.js"), "utf8");

// theme-switch.js on a page with one switch: the page is the sample or not.
function mountSwitch(sample: boolean) {
  const root = new FakeRoot("dark");
  root.dataset.theme = "dark";
  const stored = new Map<string, string>();
  const clicks: (() => void)[] = [];
  const button = { dataset: {} as Record<string, string>, attrs: {} as Record<string, string>, setAttribute(n: string, v: string) { this.attrs[n] = v; }, addEventListener: (_: string, f: () => void) => clicks.push(f) };
  let observed: (() => void) | undefined;
  const doc = {
    documentElement: root,
    querySelector: (sel: string) => (sel === 'meta[name="rubric-sample"]' && sample ? {} : null),
    querySelectorAll: (sel: string) => (sel.includes(":not([data-ready])") && "ready" in button.dataset ? [] : [button]),
    addEventListener() {},
  };
  class Observer { constructor(f: () => void) { observed = f; } observe() {} }
  new Function("document", "localStorage", "MutationObserver", SWITCH)(doc, { setItem: (k: string, v: string) => stored.set(k, v) }, Observer);
  // A click, as the browser would: the attribute changes, the observer runs.
  const click = () => { for (const f of clicks) f(); observed?.(); };
  return { root, stored, button, click, observed: () => observed?.() };
}

test("theme-switch on the sample flips the page and remembers nothing; elsewhere it remembers", () => {
  const sample = mountSwitch(true);
  expect(sample.button.attrs["aria-pressed"]).toBe("true");
  sample.click();
  expect(sample.root.dataset.theme).toBe("light");
  expect(sample.button.attrs["aria-pressed"]).toBe("false");
  expect(sample.stored.size).toBe(0);
  // Turned by the live preview, the switch says so.
  sample.root.dataset.theme = "dark";
  sample.observed();
  expect(sample.button.attrs["aria-pressed"]).toBe("true");

  const site = mountSwitch(false);
  site.click();
  expect(site.root.dataset.theme).toBe("light");
  expect(site.stored.get("rubric-theme")).toBe("light");
});

test("the cursor a click sends back does not move the page when its block is in view", async () => {
  const m4 = marker(4), p4 = new FakeEl(false, 100), m40 = marker(40), p40 = new FakeEl(false, 2000);
  const main = new FakeEl().add(m4, p4, m40, p40);
  Object.assign(p4, { offsetHeight: 40 });
  const h = mount({
    relay: "http://127.0.0.1:1416",
    markers: [m4, m40],
    fetchImpl: () => Promise.resolve({ ok: true, status: 200, text: async () => JSON.stringify(["initial"]) }),
  });
  await Bun.sleep(5);
  h.click(p4, 110);
  h.sse()!.onmessage!({ data: JSON.stringify({ source: "posts/long.md", line: 4 }) });
  expect(h.scrolls).toEqual([]);
  // A cursor the writer moved there follows as before.
  h.sse()!.onmessage!({ data: JSON.stringify({ source: "posts/long.md", line: 4 }) });
  expect(h.scrolls.length).toBe(1);
  void main;
});

test("the sample post never follows a cursor to another page but is still redrawn; any other page does follow", async () => {
  let pages = ["initial"];
  const fetchImpl = async () => ({ ok: true, status: 200, text: async () => JSON.stringify(pages) });
  const away = JSON.stringify({ source: "_index.md", line: 3, url: "/" });

  const sample = mount({ relay: "http://127.0.0.1:1416", sample: true, fetchImpl });
  await Bun.sleep(10);
  sample.sse()!.onmessage!({ data: JSON.stringify({ built: 1 }) });
  // The relay's replay of the last cursor on connecting, then a later one.
  sample.sse()!.onmessage!({ data: away });
  sample.sse()!.onmessage!({ data: away });
  pages = ["restyled"];
  sample.sse()!.onmessage!({ data: JSON.stringify({ built: 2 }) });
  await Bun.sleep(30);
  expect(sample.assigned).toEqual([]);
  expect(sample.bodyText()).toEqual(["<p>restyled</p>"]);

  const post = mount({ relay: "http://127.0.0.1:1416", fetchImpl });
  await Bun.sleep(10);
  post.sse()!.onmessage!({ data: away });
  expect(post.assigned).toEqual(["/"]);
});

// A page on the relay, with a link to `href` in it.
const quiet = async () => ({ ok: true, status: 200, text: async () => JSON.stringify(["initial"]) });
const linkTo = (href: string, target?: string) => {
  const a = new FakeEl();
  a.attrs = { href, ...(target ? { target } : {}) };
  return a;
};
const say = (h: ReturnType<typeof mount>, c: Record<string, unknown>) => h.sse()!.onmessage!({ data: JSON.stringify(c) });

test("a page the writer browsed to keeps its place against the replay and cursors no newer than the click", () => {
  const session = new Map<string, string>();
  const from = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, session });
  say(from, { source: "posts/long.md", url: "/posts/long/", line: 0, run: "r1", show: 4, replay: true });
  expect(from.click(linkTo("/posts/"), 10)).toBe(false);

  // The list page it opens: no file of its own.
  const list = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, session, source: null, path: "/posts/" });
  say(list, { source: "posts/long.md", url: "/posts/long/", line: 0, run: "r1", show: 4, replay: true });
  say(list, { source: "posts/long.md", url: "/posts/long/", line: 9, run: "r1", show: 4 });
  expect(list.assigned).toEqual([]);
  // The editor opened another page: the list follows it.
  say(list, { source: "about.md", url: "/about/", line: 0, run: "r1", show: 5 });
  expect(list.assigned).toEqual(["/about/"]);
  expect(session.size).toBe(0);
});

test("a page not browsed to follows the replay, as at startup and in a Neovim tab", () => {
  const h = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, source: null, path: "/" });
  say(h, { source: "posts/long.md", url: "/posts/long/", line: 0, run: "r1", show: 1, replay: true });
  expect(h.assigned).toEqual(["/posts/long/"]);
});

test("a link followed before any cursor keeps the mark, and the first replay fills it in", () => {
  const session = new Map<string, string>([["rubric-browsed", JSON.stringify({ run: "r1", show: 7 })]]);
  const from = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, session });
  from.click(linkTo("/tags/water/", "_blank"), 10);
  expect(JSON.parse(session.get("rubric-browsed")!)).toEqual({ run: "r1", show: 7 });

  session.set("rubric-browsed", "{}");
  const next = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, session, source: null, path: "/tags/water/" });
  say(next, { source: "posts/long.md", url: "/posts/long/", line: 0, run: "r2", show: 3, replay: true });
  say(next, { source: "posts/long.md", url: "/posts/long/", line: 5, run: "r2", show: 3 });
  expect(next.assigned).toEqual([]);
  expect(JSON.parse(session.get("rubric-browsed")!)).toEqual({ run: "r2", show: 3 });
});

test("the sample keeps its links from going anywhere; a link elsewhere is the app's", () => {
  const h = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, sample: true });
  expect(h.click(linkTo("/posts/"), 10)).toBe(true);
  expect(h.click(linkTo("https://dumbbunny.io"), 10)).toBe(false);
  expect(h.session.size).toBe(0);
});

test("a page opened at an anchor keeps it against the first cursor for itself", () => {
  const h = mount({ relay: "http://127.0.0.1:1416", fetchImpl: quiet, hash: "#team", marks: [{ line: 0, y: 0 }, { line: 9, y: 900 }] });
  h.scrollBy(500);
  say(h, { source: "posts/long.md", url: "/posts/long/", line: 0, run: "r1", show: 1, replay: true });
  expect(h.scrolls).toEqual([]);
  say(h, { source: "posts/long.md", url: "/posts/long/", line: 9, run: "r1", show: 1 });
  expect(h.scrolls.length).toBe(1);
});

test("changing a part setting keeps its video node alive; changing the video source replaces and plays it", async () => {
  const figure = (cls: string, src: string): NodeSpec => ({
    tag: "figure",
    attrs: { class: cls },
    children: [{
      tag: "div",
      attrs: { class: "gx-frame" },
      children: [{
        tag: "video",
        attrs: { class: "part-figure-motion", autoplay: "", loop: "", muted: "", playsinline: "" },
        children: [{ tag: "source", attrs: { src, type: "video/mp4" } }],
      }],
    }],
  });
  const pages = [
    JSON.stringify(["initial"]),
    JSON.stringify([figure("part part-figure--gothic-aquila part-figure metal-iron", "/media/a/media.mp4")]),
    JSON.stringify([figure("part part-figure--gothic-aquila part-figure metal-brass", "/media/a/media.mp4")]),
    JSON.stringify([figure("part part-figure--gothic-aquila part-figure metal-brass", "/media/b/media.mp4")]),
  ];
  let step = 0;
  const h = mount({
    relay: "http://127.0.0.1:1416",
    fetchImpl: async () => ({ ok: true, status: 200, text: async () => pages[Math.min(step++, pages.length - 1)]! }),
  });
  await Promise.resolve();
  await new Promise((r) => setTimeout(r, 10));

  // Initial SSE revision primes seenBuilt; next revision inserts the figure + video.
  say(h, { built: 1 });
  say(h, { built: 2 });
  await new Promise((r) => setTimeout(r, 20));
  const v1 = h.body.querySelectorAll("video")[0]!;
  expect(v1).toBeDefined();
  expect(v1.muted).toBe(true);
  expect(v1.loads).toBe(1);
  expect(v1.plays).toBe(1);

  // Toggling metal-iron -> metal-brass updates <figure>'s class in place and keeps v1 alive.
  say(h, { built: 3 });
  await new Promise((r) => setTimeout(r, 20));
  const fig = h.body.childNodes[0]!;
  expect(fig.getAttribute("class")).toContain("metal-brass");
  expect(h.body.querySelectorAll("video")[0]).toBe(v1);
  expect(v1.loads).toBe(1);

  // Switching media=a -> media=b replaces the <video> node and starts the new source playing.
  say(h, { built: 4 });
  await new Promise((r) => setTimeout(r, 20));
  const v2 = h.body.querySelectorAll("video")[0]!;
  expect(v2).not.toBe(v1);
  expect(v2.childNodes[0]!.getAttribute("src")).toBe("/media/b/media.mp4");
  expect(v2.muted).toBe(true);
  expect(v2.loads).toBe(1);
  expect(v2.plays).toBe(1);
});

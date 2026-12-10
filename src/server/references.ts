// What a theme is drawn from, besides the words: pictures, a PDF's pages and a
// website, each made into a small PNG (at most four, 1024 px on the long edge)
// in the draft's refs/, and for a website its measured look as a short JSON
// (Style DNA). Nothing of a website is kept but those.
//
// The tools are given (`RefTools`), so tests run with none of them.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

export type RefKind = "url" | "pdf" | "image";
export interface Ref { kind: RefKind; value: string; pages?: string }
// What went wrong with one reference: a title, and the fix when there is one.
export interface RefProblem { index: number; message: string; fix?: string }

export interface Ran { code: number; stdout: string; stderr: string }
export interface RefTools {
  // Whether a program is on the PATH.
  has(bin: string): boolean;
  run(cmd: string[], timeoutMs: number): Promise<Ran>;
  // A website in one run of the found browser: its first screen (1280×800), a
  // tall one (1280×3200) and its measured look, each when it could be had.
  capture?(browser: string, url: string, timeoutMs: number): Promise<Capture>;
}

export interface Capture { first?: Uint8Array; tall?: Uint8Array; dna?: Record<string, unknown> }

export const MAX_PICTURES = 4;
export const LONG_EDGE = 1024;
export const WEBSITE_MS = 20_000;
const BROWSERS = ["chromium", "chromium-browser", "google-chrome-stable", "brave"];

// The pages a PDF of `count` pages is shown by: those given, or the first and
// those a third and two thirds through.
export function pickPages(count: number, given?: string): { pages: number[]; past: number[] } {
  if (given && given.trim()) {
    const asked = [...new Set(given.split(/[\s,]+/).filter(Boolean).flatMap((p) => {
      const range = /^(\d+)-(\d+)$/.exec(p);
      if (range) {
        const [a, b] = [Number(range[1]), Number(range[2])];
        return Array.from({ length: Math.max(0, Math.min(b, a + 10) - a + 1) }, (_, i) => a + i);
      }
      return /^\d+$/.test(p) ? [Number(p)] : [];
    }))].filter((n) => n >= 1);
    return { pages: asked.filter((n) => n <= count), past: asked.filter((n) => n > count) };
  }
  const clamp = (n: number) => Math.min(count, Math.max(1, n));
  return { pages: [...new Set([1, Math.floor(count / 3), Math.floor((2 * count) / 3)].map(clamp))], past: [] };
}

// A picture's size in pixels, read from its header: PNG, JPEG or WebP.
export function imageSize(b: Uint8Array): [number, number] | undefined {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  if (b.length > 24 && b[0] === 0x89 && b[1] === 0x50) return [v.getUint32(16), v.getUint32(20)];
  if (b.length > 4 && b[0] === 0xff && b[1] === 0xd8) {
    let at = 2;
    while (at + 9 < b.length) {
      if (b[at] !== 0xff) return undefined;
      const marker = b[at + 1]!;
      const len = v.getUint16(at + 2);
      if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) return [v.getUint16(at + 7), v.getUint16(at + 5)];
      at += 2 + len;
    }
    return undefined;
  }
  const tag = (at: number) => String.fromCharCode(b[at]!, b[at + 1]!, b[at + 2]!, b[at + 3]!);
  if (b.length > 30 && tag(0) === "RIFF" && tag(8) === "WEBP") {
    const kind = tag(12);
    if (kind === "VP8X") return [1 + (b[24]! | (b[25]! << 8) | (b[26]! << 16)), 1 + (b[27]! | (b[28]! << 8) | (b[29]! << 16))];
    if (kind === "VP8L") {
      const bits = v.getUint32(21, true);
      return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
    }
    if (kind === "VP8 ") return [v.getUint16(26, true) & 0x3fff, v.getUint16(28, true) & 0x3fff];
  }
  return undefined;
}

const PICTURE = /\.(png|jpe?g|webp)$/i;

// Every reference into `dir`/refs/, in order, as far as the tools allow; a
// reference that cannot be had is a problem on its own row and the rest go on.
// `images` are paths relative to `dir`.
export async function bundle(refs: Ref[], dir: string, tools: RefTools): Promise<{ images: string[]; dna?: Record<string, unknown>; problems: RefProblem[] }> {
  const out = join(dir, "refs");
  await rm(out, { recursive: true, force: true });
  await mkdir(out, { recursive: true });
  const images: string[] = [];
  const problems: RefProblem[] = [];
  let dna: Record<string, unknown> | undefined;
  const name = () => `refs/${String(images.length + 1).padStart(2, "0")}`;
  const full = (index: number) => {
    if (images.length < MAX_PICTURES) return false;
    problems.push({ index, message: "Left out", fix: "Remove a reference" });
    return true;
  };
  // A picture made no larger than the long edge, as PNG.
  const shrink = async (from: string, to: string): Promise<boolean> => {
    if (tools.has("magick")) return (await tools.run(["magick", from, "-resize", `${LONG_EDGE}x${LONG_EDGE}>`, to], 20_000)).code === 0;
    if (tools.has("ffmpeg")) {
      const scale = `scale='if(gt(iw,ih),min(${LONG_EDGE},iw),-2)':'if(gt(iw,ih),-2,min(${LONG_EDGE},ih))'`;
      return (await tools.run(["ffmpeg", "-y", "-loglevel", "error", "-i", from, "-vf", scale, to], 20_000)).code === 0;
    }
    return false;
  };
  for (const [index, ref] of refs.entries()) {
    if (ref.kind === "image") {
      if (full(index)) continue;
      if (!existsSync(ref.value)) {
        problems.push({ index, message: "No such file" });
        continue;
      }
      if (!PICTURE.test(ref.value)) {
        problems.push({ index, message: "Not a PNG, JPEG or WebP picture" });
        continue;
      }
      const bytes = new Uint8Array(await readFile(ref.value));
      const size = imageSize(bytes);
      const ext = extname(ref.value).toLowerCase().replace(".jpeg", ".jpg");
      if (size && Math.max(...size) <= LONG_EDGE) {
        const to = `${name()}${ext}`;
        await copyFile(ref.value, join(dir, to));
        images.push(to);
      } else if (await shrink(ref.value, join(dir, `${name()}.png`))) images.push(`${name()}.png`);
      else problems.push({ index, message: "Picture too large", fix: "Install ImageMagick" });
      continue;
    }
    if (ref.kind === "pdf") {
      if (!existsSync(ref.value)) {
        problems.push({ index, message: "No such file" });
        continue;
      }
      const poppler = tools.has("pdfinfo") && tools.has("pdftoppm");
      const mutool = tools.has("mutool"), gs = tools.has("gs");
      if (!poppler && !mutool && !gs) {
        problems.push({ index, message: "PDF pages need Poppler", fix: "Install poppler-utils" });
        continue;
      }
      const count = await pageCount(ref.value, tools);
      if (!count) {
        problems.push({ index, message: "Not a PDF that opens" });
        continue;
      }
      const { pages, past } = pickPages(count, ref.pages);
      if (past.length) problems.push({ index, message: `No page ${past.join(", ")}` });
      for (const page of pages) {
        if (full(index)) break;
        const to = `${name()}.png`;
        const target = join(dir, to);
        let ok = false;
        if (poppler) ok = (await tools.run(["pdftoppm", "-png", "-singlefile", "-scale-to", String(LONG_EDGE), "-f", String(page), "-l", String(page), ref.value, target.slice(0, -4)], 30_000)).code === 0;
        else if (mutool) ok = (await tools.run(["mutool", "draw", "-q", "-o", target, "-w", String(LONG_EDGE), "-h", String(LONG_EDGE), "-F", "png", ref.value, String(page)], 30_000)).code === 0;
        else {
          const big = `${target}.full.png`;
          ok = (await tools.run(["gs", "-q", "-dSAFER", "-dBATCH", "-dNOPAUSE", "-sDEVICE=png16m", "-r100", `-dFirstPage=${page}`, `-dLastPage=${page}`, `-sOutputFile=${big}`, ref.value], 30_000)).code === 0
            && (await shrink(big, target) || (await copyFile(big, target).then(() => true, () => false)));
          await rm(big, { force: true });
        }
        if (ok && existsSync(target)) images.push(to);
        else problems.push({ index, message: `Page ${page} did not draw` });
      }
      continue;
    }
    if (ref.kind === "url") {
      let url: URL | undefined;
      try {
        url = new URL(ref.value.includes("://") ? ref.value : `https://${ref.value}`);
      } catch {}
      if (!url || (url.protocol !== "http:" && url.protocol !== "https:")) {
        problems.push({ index, message: "Only http and https addresses" });
        continue;
      }
      const browser = (process.env.RUBRIC_CHROMIUM && tools.has(process.env.RUBRIC_CHROMIUM) ? process.env.RUBRIC_CHROMIUM : undefined) ?? BROWSERS.find((b) => tools.has(b));
      if (!browser) {
        problems.push({ index, message: "Website needs Chromium", fix: "Install Chromium" });
        continue;
      }
      if (full(index)) continue;
      const started = Date.now();
      const left = () => Math.max(1000, WEBSITE_MS - (Date.now() - started));
      // One browser for both screens and the look; its own screenshots when
      // the DevTools session gives no first screen.
      const got: Capture = (await tools.capture?.(browser, url.href, left()).catch(() => ({}))) ?? {};
      if (!dna && got.dna) dna = got.dna;
      const first = `${name()}.png`;
      const firstPath = join(dir, first);
      if (got.first) await writeFile(firstPath, got.first);
      else if (!(await screenshot(browser, url.href, firstPath, [1280, 800], tools, left()))) {
        problems.push({ index, message: "Page did not load" });
        continue;
      }
      images.push(first);
      if (images.length < MAX_PICTURES) {
        const tall = join(dir, `${name()}.png`);
        const full = `${tall}.full.png`;
        const had = got.first ? (got.tall ? (await writeFile(full, got.tall), true) : false) : await screenshot(browser, url.href, full, [1280, 3200], tools, left());
        if (had && (await shrink(full, tall))) images.push(`${name()}.png`);
        await rm(full, { force: true });
      }
      // The first screen at its own size is past the long edge.
      if (await shrink(firstPath, `${firstPath}.small.png`)) await copyFile(`${firstPath}.small.png`, firstPath).then(() => rm(`${firstPath}.small.png`, { force: true }));
    }
  }
  return { images, ...(dna ? { dna } : {}), problems };
}

async function pageCount(pdf: string, tools: RefTools): Promise<number | undefined> {
  if (tools.has("pdfinfo")) {
    const r = await tools.run(["pdfinfo", pdf], 10_000);
    const n = /^Pages:\s+(\d+)/m.exec(r.stdout)?.[1];
    if (n) return Number(n);
  }
  if (tools.has("mutool")) {
    const r = await tools.run(["mutool", "show", pdf, "trailer/Root/Pages/Count"], 10_000);
    const n = /(\d+)/.exec(r.stdout)?.[1];
    if (r.code === 0 && n) return Number(n);
  }
  if (tools.has("gs")) {
    // SAFER stays on: the one file it may read is the PDF.
    const r = await tools.run(["gs", "-q", "-dNODISPLAY", "-dSAFER", `--permit-file-read=${pdf}`, "-c", `(${pdf.replace(/[()\\]/g, "\\$&")}) (r) file runpdfbegin pdfpagecount = quit`], 10_000);
    const n = /(\d+)/.exec(r.stdout)?.[1];
    if (r.code === 0 && n) return Number(n);
  }
  return undefined;
}

// The browser's own screenshot of a page: headless, in a profile of its own
// made for the run and removed after (an open browser never takes the run).
export function screenshotArgs(browser: string, url: string, out: string, [w, h]: [number, number], profile: string): string[] {
  return [browser, "--headless=new", `--user-data-dir=${profile}`, "--hide-scrollbars", "--virtual-time-budget=5000", "--no-first-run", "--no-default-browser-check", "--disable-gpu", `--window-size=${w},${h}`, `--screenshot=${out}`, url];
}

async function screenshot(browser: string, url: string, out: string, size: [number, number], tools: RefTools, timeoutMs: number): Promise<boolean> {
  const profile = await mkdtemp(join(tmpdir(), "rubric-browser-"));
  try {
    const r = await tools.run(screenshotArgs(browser, url, out, size, profile), timeoutMs);
    return r.code === 0 && existsSync(out);
  } finally {
    await removeProfile(profile);
  }
}

// A browser's helpers may still write to its profile as it exits: removed
// again until it stays gone.
async function removeProfile(dir: string): Promise<void> {
  // One no browser wrote to has nothing to wait for.
  if (existsSync(dir) && readdirSync(dir).length === 0) {
    await rm(dir, { recursive: true, force: true }).catch(() => {});
    return;
  }
  for (let i = 0; i < 10; i++) {
    await rm(dir, { recursive: true, force: true }).catch(() => {});
    await Bun.sleep(150);
    if (!existsSync(dir)) return;
  }
}

// ── the tools on this machine ───────────────────────────────────────────

export function machineTools(): RefTools {
  return {
    has: (bin) => Boolean(Bun.which(bin)),
    run: async (cmd, timeoutMs) => {
      const proc = Bun.spawn(cmd, { stdout: "pipe", stderr: "pipe", stdin: "ignore" });
      const timer = setTimeout(() => proc.kill("SIGKILL"), timeoutMs);
      try {
        const [stdout, stderr, code] = await Promise.all([new Response(proc.stdout).text(), new Response(proc.stderr).text(), proc.exited]);
        return { code, stdout, stderr };
      } finally {
        clearTimeout(timer);
      }
    },
    capture: capturePage,
  };
}

// What the page measures of itself: computed colors, sizes, radii and the
// measure, by role. Nothing else of the page leaves it.
export const DNA_SCRIPT = `(() => {
  const q = (s) => document.querySelector(s);
  const pick = (el, props) => { if (!el) return undefined; const cs = getComputedStyle(el); const o = {}; for (const k of props) o[k] = cs.getPropertyValue(k); return o; };
  const width = (el) => el ? Math.round(el.getBoundingClientRect().width) : undefined;
  const p = q("main p, article p, p"), header = q("header"), aside = q("aside, nav[aria-label]");
  return {
    page: pick(document.body, ["background-color", "color", "font-family", "font-size", "line-height"]),
    heading: pick(q("h1"), ["color", "font-family", "font-size", "font-weight", "letter-spacing", "text-transform"]),
    subheading: pick(q("h2"), ["color", "font-family", "font-size", "font-weight", "text-transform"]),
    paragraph: p ? { ...pick(p, ["color", "font-size", "line-height"]), measure: width(p) } : undefined,
    link: pick(q("main a, article a, p a"), ["color", "text-decoration-line"]),
    header: header ? { ...pick(header, ["background-color", "color", "border-bottom-style", "border-bottom-width"]), height: Math.round(header.getBoundingClientRect().height) } : undefined,
    sidebar: aside ? { ...pick(aside, ["background-color", "color"]), width: width(aside) } : undefined,
    button: pick(q("button, .button, .btn"), ["background-color", "color", "border-radius", "border-width"]),
    code: pick(q("pre, code"), ["background-color", "color", "font-family", "border-radius"]),
    quote: pick(q("blockquote"), ["border-left-style", "border-left-width", "border-left-color", "font-style"]),
    rule: pick(q("hr"), ["border-top-style", "border-top-width", "border-top-color"]),
    card: pick(q("article, .card"), ["border-radius", "box-shadow", "background-color"]),
    viewport: document.documentElement.clientWidth,
  };
})()`;

// One run of the browser, driven over its DevTools port: the page loaded, its
// first screen taken, its look measured by DNA_SCRIPT, then a tall screen; the
// browser stopped and its profile removed. Every step races the time left.
export async function capturePage(browser: string, url: string, timeoutMs: number): Promise<Capture> {
  const profile = await mkdtemp(join(tmpdir(), "rubric-browser-"));
  const proc = Bun.spawn([browser, "--headless=new", `--user-data-dir=${profile}`, "--hide-scrollbars", "--no-first-run", "--no-default-browser-check", "--disable-gpu", "--remote-debugging-port=0", "--window-size=1280,800", "about:blank"], { stdout: "ignore", stderr: "ignore", stdin: "ignore" });
  const end = Date.now() + timeoutMs;
  const out: Capture = {};
  let ws: WebSocket | undefined;
  const timers = new Set<ReturnType<typeof setTimeout>>();
  const until = (ms: number) => new Promise<void>((ok) => {
    const t = setTimeout(() => {
      timers.delete(t);
      ok();
    }, Math.max(0, Math.min(ms, end - Date.now())));
    timers.add(t);
  });
  const timeUp = () => until(Number.POSITIVE_INFINITY).then(() => { throw new Error("out of time"); });
  try {
    let port: string | undefined;
    while (!port && Date.now() < end) {
      const file = join(profile, "DevToolsActivePort");
      if (existsSync(file)) port = readFileSync(file, "utf8").split("\n")[0]?.trim() || undefined;
      if (!port) await Bun.sleep(50);
    }
    if (!port) return out;
    const listed = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(Math.max(1, end - Date.now())) });
    const page = ((await listed.json()) as { type: string; webSocketDebuggerUrl: string }[]).find((t) => t.type === "page");
    if (!page) return out;
    const sock = new WebSocket(page.webSocketDebuggerUrl);
    ws = sock;
    await Promise.race([
      new Promise<void>((ok, fail) => {
        sock.onopen = () => ok();
        sock.onerror = () => fail(new Error("no DevTools"));
      }),
      timeUp(),
    ]);
    let id = 0;
    const waiting = new Map<number, { ok: (v: Record<string, unknown>) => void; fail: (e: Error) => void }>();
    let loaded: () => void = () => {};
    let failLoad: (e: Error) => void = () => {};
    const load = new Promise<void>((ok, fail) => {
      loaded = ok;
      failLoad = fail;
    });
    const closed = () => {
      const err = new Error("DevTools closed");
      for (const w of waiting.values()) w.fail(err);
      waiting.clear();
      failLoad(err);
    };
    sock.onclose = closed;
    sock.onerror = closed;
    sock.onmessage = (e) => {
      const m = JSON.parse(String(e.data)) as { id?: number; method?: string; result?: Record<string, unknown> };
      if (m.id !== undefined) {
        const w = waiting.get(m.id);
        waiting.delete(m.id);
        w?.ok(m.result ?? {});
      }
      if (m.method === "Page.loadEventFired") loaded();
    };
    const send = (method: string, params: object = {}) => Promise.race([
      new Promise<Record<string, unknown>>((ok, fail) => {
        const n = ++id;
        waiting.set(n, { ok, fail });
        sock.send(JSON.stringify({ id: n, method, params }));
      }),
      timeUp(),
    ]);
    const shot = async () => {
      const r = await send("Page.captureScreenshot", { format: "png" }) as { data?: string };
      return r.data ? Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0)) : undefined;
    };
    const screen = (height: number) => send("Emulation.setDeviceMetricsOverride", { width: 1280, height, deviceScaleFactor: 1, mobile: false });
    await send("Page.enable");
    await screen(800);
    await send("Page.navigate", { url });
    await Promise.race([load, until(Number.POSITIVE_INFINITY)]);
    if (Date.now() >= end) return out;
    // Web fonts and late styles.
    await until(800);
    out.first = await shot();
    const r = await send("Runtime.evaluate", { expression: DNA_SCRIPT, returnByValue: true }) as { result?: { value?: Record<string, unknown> } };
    if (r.result?.value) out.dna = r.result.value;
    await screen(3200);
    await until(400);
    out.tall = await shot();
    return out;
  } catch {
    return out;
  } finally {
    for (const t of timers) clearTimeout(t);
    try {
      ws?.close();
    } catch {}
    proc.kill("SIGTERM");
    const gone = await Promise.race([proc.exited.then(() => true), Bun.sleep(2000).then(() => false)]);
    if (!gone) proc.kill("SIGKILL");
    await proc.exited.catch(() => {});
    await removeProfile(profile);
  }
}

// The stand-in for the tests and --stub: every reference is a 2×2 picture,
// no program is run, no address fetched. `offline` fails them all.
export const TINY_PNG = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVQI12M8YKnNwMDAxMDAwMDAAAAObwEoC8cTcwAAAABJRU5ErkJggg=="), (c) => c.charCodeAt(0));

export async function stubBundle(refs: Ref[], dir: string, offline: boolean): Promise<{ images: string[]; problems: RefProblem[] }> {
  await rm(join(dir, "refs"), { recursive: true, force: true });
  await mkdir(join(dir, "refs"), { recursive: true });
  const images: string[] = [];
  const problems: RefProblem[] = [];
  for (const [index, ref] of refs.entries()) {
    if (offline) {
      problems.push({ index, message: ref.kind === "url" ? "Page did not load" : "No such file" });
      continue;
    }
    if (images.length >= MAX_PICTURES) {
      problems.push({ index, message: "Left out", fix: "Remove a reference" });
      continue;
    }
    const to = `refs/${String(images.length + 1).padStart(2, "0")}.png`;
    await writeFile(join(dir, to), TINY_PNG);
    images.push(to);
  }
  return { images, problems };
}

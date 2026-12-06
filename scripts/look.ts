// Draws each theme's catalog page and stress page in a real browser, at a
// phone, a tablet and a laptop width, and checks what is drawn rather than
// what the CSS says: nothing scrolls sideways, every piece of writing can be
// read against what is really behind it (after color-mix, transparency and
// nesting), no file is missing, no script fails. Saves a picture of each to
// catalogs/<catalog>/shots/<theme>/ with an index.html to look at them side
// by side. Then opens each thing that opens over the page (the search's
// list, the header's menu, a glossary note, the sidebar and the reading
// ruler) and checks it the same way, and that it stays on the screen.

import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { hugoPath } from "../src/hugo.ts";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { chromium, type Page } from "playwright-core";
import { ThemeError, type Problem } from "../src/theme.ts";

export const WIDTHS = [360, 768, 1280];

type Found = { kind: "contrast" | "overflow" | "spill" | "nested" | "overlay"; what: string; detail: string };

// Runs in the page. Kept free of outside names, since it is sent as source.
// With a scope, checks only what it selects (something opened over the
// page): its writing can be read, and it sits wholly on the screen.
function inspect(scope: string | null): Found[] {
  const found: Found[] = [];
  type C = [number, number, number, number];
  const parse = (s: string): C | null => {
    let m = /rgba?\(([\d.]+),\s*([\d.]+),\s*([\d.]+)(?:,\s*([\d.]+))?\)/.exec(s);
    if (m) return [+m[1]!, +m[2]!, +m[3]!, m[4] === undefined ? 1 : +m[4]];
    m = /color\(srgb ([\d.e-]+) ([\d.e-]+) ([\d.e-]+)(?: \/ ([\d.]+))?\)/.exec(s);
    if (m) return [+m[1]! * 255, +m[2]! * 255, +m[3]! * 255, m[4] === undefined ? 1 : +m[4]];
    return null;
  };
  const over = (top: C, under: C): C => {
    const a = top[3] + under[3] * (1 - top[3]);
    if (!a) return [0, 0, 0, 0];
    return [0, 1, 2].map((i) => (top[i]! * top[3] + under[i]! * under[3] * (1 - top[3])) / a).concat(a) as C;
  };
  const lum = (c: C) => {
    const [r, g, b] = c.slice(0, 3).map((v) => { const s = v / 255; return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
  };
  const ratio = (a: C, b: C) => { const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m); return (x! + 0.05) / (y! + 0.05); };
  const name = (e: Element) => {
    const cls = [...e.classList].filter((c) => !c.startsWith("chroma")).slice(0, 3).join(".");
    const text = (e.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
    return `${e.tagName.toLowerCase()}${cls ? "." + cls : ""} "${text}"`;
  };
  // The ground behind an element: its own background and its ancestors',
  // laid over each other until one is solid. null when a picture or a
  // gradient is behind it, which cannot be measured this way.
  const ground = (e: Element): C | null => {
    const layers: C[] = [];
    for (let n: Element | null = e; n; n = n.parentElement) {
      const cs = getComputedStyle(n);
      if (cs.backgroundImage !== "none") return null;
      const c = parse(cs.backgroundColor);
      if (c && c[3] > 0) { layers.push(c); if (c[3] >= 1) break; }
    }
    let g: C = [255, 255, 255, 1];
    for (const l of layers.reverse()) g = over(l, g);
    return g;
  };
  const opacity = (e: Element) => { let o = 1; for (let n: Element | null = e; n; n = n.parentElement) o *= +getComputedStyle(n).opacity; return o; };
  const visible = (e: Element) => {
    if (!e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && r.bottom + scrollY > 0;
  };
  const large = (cs: CSSStyleDeclaration) => parseFloat(cs.fontSize) >= 24 || (parseFloat(cs.fontSize) >= 18.66 && +cs.fontWeight >= 700);
  const checkText = (e: Element, cs: CSSStyleDeclaration, label: string) => {
    const fg = parse(cs.color), bg = ground(e);
    if (!fg || !bg) return;
    const shown: C = [fg[0], fg[1], fg[2], fg[3] * opacity(e)];
    const r = ratio(over(shown, bg), bg), need = large(cs) ? 3 : 4.5;
    if (r < need) found.push({ kind: "contrast", what: label, detail: `contrast ${r.toFixed(2)}, needs ${need}` });
  };

  const edge = document.documentElement.clientWidth;
  const clips = (n: Element) => /auto|scroll|hidden|clip/.test(getComputedStyle(n).overflowX);
  if (scope !== null) {
    for (const root of document.querySelectorAll(scope)) {
      if (!visible(root)) continue;
      // Clipped by something inside what opened, not by the page around it.
      const clipped = (e: Element) => { for (let n = e.parentElement; n && root.contains(n); n = n.parentElement) if (clips(n)) return true; return false; };
      const off: Element[] = [];
      for (const e of [root, ...root.querySelectorAll("*")]) {
        if (!visible(e)) continue;
        const cs = getComputedStyle(e);
        if ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim())) checkText(e, cs, name(e));
        if (e !== root && clipped(e)) continue;
        // The outermost box that runs off: what holds it goes with it.
        if (off.some((o) => o.contains(e))) continue;
        const r = e.getBoundingClientRect();
        if (r.left < -1) found.push({ kind: "overlay", what: name(e), detail: `reaches ${Math.round(-r.left)}px past the screen's left edge` });
        else if (r.right > edge + 1) found.push({ kind: "overlay", what: name(e), detail: `reaches ${Math.round(r.right - edge)}px past the screen's right edge` });
        else continue;
        off.push(e);
      }
    }
    return found;
  }

  for (const e of document.querySelectorAll("body *")) {
    if (!visible(e) || e.closest(".rubric-lightbox")) continue;
    const cs = getComputedStyle(e);
    const own = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim());
    if (own) checkText(e, cs, name(e));
    for (const pseudo of ["::before", "::after"]) {
      const ps = getComputedStyle(e, pseudo);
      if (/^["']\S/.test(ps.content) && ps.display !== "none" && +ps.opacity === 1) checkText(e, ps, `${name(e)}${pseudo} ${ps.content}`);
    }
    // Writing that runs out of its own box, where nothing clips or scrolls it.
    if (own && e.scrollWidth > e.clientWidth + 1 && cs.overflowX === "visible" && cs.display !== "inline") {
      found.push({ kind: "spill", what: name(e), detail: `runs ${e.scrollWidth - e.clientWidth}px out of its box` });
    }
  }
  // The page scrolls sideways: name what reaches past the screen's edge,
  // outside anything that scrolls or clips on its own.
  const clipped = (e: Element) => { for (let n = e.parentElement; n; n = n.parentElement) { if (clips(n)) return true; } return false; };
  if (document.documentElement.scrollWidth > edge + 1) {
    const wide = [...document.querySelectorAll("body *")].filter((e) => visible(e) && e.getBoundingClientRect().right > edge + 1 && !clipped(e));
    // The innermost: the thing to fix, not everything holding it.
    const outer = wide.filter((e) => !wide.some((o) => o !== e && e.contains(o)));
    for (const e of outer.slice(0, 3)) found.push({ kind: "overflow", what: name(e), detail: `reaches ${Math.round(e.getBoundingClientRect().right - edge)}px past the screen` });
    if (!outer.length) found.push({ kind: "overflow", what: "the page", detail: `is ${document.documentElement.scrollWidth - edge}px wider than the screen` });
  }
  // Past the left edge, which never makes the page scroll: cut off unseen.
  // Something wholly off the screen is put there on purpose.
  const cut = [...document.querySelectorAll("body *")].filter((e) => {
    if (!visible(e)) return false;
    const r = e.getBoundingClientRect();
    return r.left < -1 && r.right > 0 && !clipped(e);
  });
  for (const e of cut.filter((e) => !cut.some((o) => o !== e && e.contains(o))).slice(0, 3)) {
    found.push({ kind: "overflow", what: name(e), detail: `reaches ${Math.round(-e.getBoundingClientRect().left)}px past the screen's left edge` });
  }
  // Prose inside a part (.prose) looks like prose on the page: a skin's rule
  // for a quote, rule, heading, code block or table reaches both or neither.
  // A section in a tone of its own changes the ground on purpose, so only
  // sections in the theme's tone are compared.
  const looks = (e: Element) => {
    const cs = getComputedStyle(e);
    const keys = ["border-left-width", "border-bottom-width", "border-top-width", "background-color", "font-style", "text-transform"] as const;
    return keys.map((k) => `${k}: ${cs.getPropertyValue(k)}`).concat(`::before: ${getComputedStyle(e, "::before").content}`);
  };
  const probes: [string, (x: string) => string, string[]][] = [
    ["blockquote", (x) => `${x} > blockquote`, []],
    ["hr", (x) => `${x} > hr:not(.part)`, []],
    ["h2", (x) => `${x} > h2`, []],
    ["h3", (x) => `${x} > h3`, []],
    ["pre", (x) => `${x} > pre, ${x} > .highlight > pre`, []],
    ["table", (x) => `${x} > .table > table`, ["th", "td"]],
  ];
  for (const [tag, at, inner] of probes) {
    // The catalog page's own headings are not prose.
    const page = [...document.querySelectorAll(at("main.flow"))].find((e) => ![...e.classList].some((c) => c.startsWith("catalog")));
    if (!page) continue;
    const pairs: [Element, Element, string][] = [];
    for (const nested of document.querySelectorAll(at(".prose"))) {
      if (nested.closest(".part-section:not(.tone-theme)")) continue;
      pairs.push([page, nested, tag]);
      for (const q of inner) {
        const [a, b] = [page.querySelector(q), nested.querySelector(q)];
        if (a && b) pairs.push([a, b, `${tag} ${q}`]);
      }
    }
    for (const [a, b, what] of pairs) {
      const [x, y] = [looks(a), looks(b)];
      const diff = x.flatMap((v, i) => (v === y[i] ? [] : [`${v}, inside ${y[i]!.slice(y[i]!.indexOf(":") + 2)}`]));
      const holder = b.closest(".part")?.classList[1] ?? "a part";
      if (diff.length) found.push({ kind: "nested", what: `${what} in ${holder}`, detail: `differs from the page's: ${diff.join("; ")}` });
    }
  }
  return found;
}

// A word in the catalog page site's feed: every stress page's title has it.
const QUERY = "page";

// Opens each thing on the page that opens over it, checks it with inspect,
// and closes it again, leaving the page as it was.
async function overlays(page: Page): Promise<Found[]> {
  const found: Found[] = [];
  const MARK = "data-rubric-look";
  const check = async (scope: string, what: string) => {
    for (const f of await page.evaluate(inspect, scope)) found.push({ ...f, what: `${what}, ${f.what}` });
  };
  const fail = (what: string, detail: string) => found.push({ kind: "overlay", what, detail });

  const searches = page.locator(".part-search[data-feed]");
  for (let i = 0; i < (await searches.count()); i++) {
    const form = searches.nth(i), input = form.locator("input[type=search]"), list = form.locator(".part-search-results");
    if (!(await input.isVisible())) continue;
    const what = `search ${i + 1}`;
    await input.fill(QUERY);
    try { await list.waitFor({ state: "visible", timeout: 3000 }); } catch { fail(what, "its list does not open"); continue; }
    if ((await list.locator("a").count()) === 0) fail(what, `finds nothing for "${QUERY}"`);
    await form.evaluate((e, m) => e.setAttribute(m, ""), MARK);
    await check(`[${MARK}] .part-search-results`, what);
    await form.evaluate((e, m) => e.removeAttribute(m), MARK);
    await input.press("Escape");
    await input.fill("");
    if (await list.isVisible()) fail(what, "its list stays open after Escape");
  }

  const menus = page.locator(".part-header-menu > summary");
  for (let i = 0; i < (await menus.count()); i++) {
    const summary = menus.nth(i);
    if (!(await summary.isVisible())) continue;
    const what = `header menu ${i + 1}`;
    await summary.click();
    await check(".part-header-menu[open] > ul", what);
    await summary.click();
    if (await page.locator(".part-header-menu[open]").count()) fail(what, "stays open after a second click");
  }

  const term = page.locator(".glossary-term").first();
  if ((await term.count()) && (await term.isVisible())) {
    await term.hover();
    await check(".glossary-note:not([hidden])", "glossary note");
    await page.keyboard.press("Escape");
    if (await page.locator(".glossary-note:not([hidden])").count()) fail("glossary note", "stays open after Escape");
  }

  // The sidebar and the reading ruler open over the page on a phone. The
  // catalog page draws them in the column and hides their buttons, so there
  // they are opened as their buttons would.
  const phone = await page.evaluate(() => matchMedia("(max-width: 63.99rem)").matches);
  for (const id of await page.evaluate(() => [...document.querySelectorAll("[popover][id]")].map((e) => e.id))) {
    const button = page.locator(`[popovertarget="${id}"]`).first();
    if ((await button.count()) && (await button.isVisible())) await button.click();
    else if (phone) await page.evaluate((id) => document.getElementById(id)!.showPopover(), id);
    else continue;
    if (!(await page.evaluate((id) => document.getElementById(id)!.matches(":popover-open"), id))) { fail(`#${id}`, "does not open from its button"); continue; }
    await check(":popover-open", `#${id}`);
    await page.keyboard.press("Escape");
    if (await page.evaluate(() => !!document.querySelector(":popover-open"))) fail(`#${id}`, "stays open after Escape");
  }

  // Wide enough for the ruler beside the page: its names show on pointing.
  const ruler = page.locator(".part-reading-progress-panel:not(:popover-open) .part-reading-progress-ruler").first();
  if ((await ruler.count()) && (await ruler.isVisible())) {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await ruler.hover();
    await check(".part-reading-progress-panel", "reading ruler");
    await page.emulateMedia({ reducedMotion: null });
  }

  await page.mouse.move(0, 0);
  await page.evaluate(() => { (document.activeElement as HTMLElement | null)?.blur(); scrollTo(0, 0); });
  return found;
}

// The browser to draw with. Playwright wants the exact build it was released
// with, which a machine that updated its cache separately may not have.
export function chromiumPath(): string {
  const set = process.env.RUBRIC_CHROMIUM;
  if (set) return set;
  const own = chromium.executablePath();
  if (existsSync(own)) return own;
  const cache = join(homedir(), ".cache/ms-playwright");
  const shells = existsSync(cache)
    ? readdirSync(cache).filter((d) => /^chromium_headless_shell-\d+$/.test(d)).sort((a, b) => +b.split("-")[1]! - +a.split("-")[1]!)
    : [];
  for (const d of shells) {
    const bin = join(cache, d, "chrome-headless-shell-linux64", "chrome-headless-shell");
    if (existsSync(bin)) return bin;
  }
  for (const name of ["chromium", "chromium-browser"]) {
    const bin = Bun.which(name);
    if (bin) return bin;
  }
  throw new ThemeError(`no browser to draw with: set RUBRIC_CHROMIUM, or install Playwright's (${own}), a chromium_headless_shell-* in ${cache}, or chromium on PATH`);
}

function serve(dir: string) {
  return Bun.serve({
    port: 0,
    async fetch(req) {
      let p = decodeURIComponent(new URL(req.url).pathname);
      if (p.endsWith("/")) p += "index.html";
      const f = Bun.file(join(dir, p));
      return (await f.exists()) ? new Response(f) : new Response("not found", { status: 404 });
    },
  });
}

// The picture of each theme in the editor's theme list: the first screen of
// its sample post at a laptop's width, made smaller. Saved to
// catalogs/<catalog>/previews/<theme>.png, which is committed, so a writer
// never needs a browser to see them.
export const PREVIEW = { width: 1280, height: 800, out: "800x500" };

export async function previews(catalog: string, themes: string[]): Promise<string[]> {
  const site = join(catalog, "page");
  const built = mkdtempSync(join(tmpdir(), "rubric-previews-"));
  const build = Bun.spawnSync([hugoPath() ?? "hugo", "-s", site, "-d", built, "--quiet"], { stdout: "pipe", stderr: "pipe" });
  if (build.exitCode !== 0) {
    rmSync(built, { recursive: true, force: true });
    throw new Error(`hugo failed: ${build.stderr.toString() || build.stdout.toString()}`);
  }
  const server = serve(built);
  const dir = join(catalog, "previews");
  mkdirSync(dir, { recursive: true });
  const made: string[] = [];
  let browser: Awaited<ReturnType<typeof chromium.launch>> | undefined;
  try {
    browser = await chromium.launch({ executablePath: chromiumPath() });
    const page = await browser.newPage({ viewport: { width: PREVIEW.width, height: PREVIEW.height } });
    for (const theme of themes) {
      await page.goto(`http://localhost:${server.port}/sample/${theme}/`, { waitUntil: "networkidle" });
      await page.evaluate(() => document.fonts.ready);
      const raw = join(built, `${theme}.png`);
      await page.screenshot({ path: raw });
      const out = join(dir, `${theme}.png`);
      // Fewer colors keep each picture small enough to commit.
      const shrink = Bun.spawnSync(["magick", raw, "-resize", PREVIEW.out, "-strip", "-colors", "192", `PNG8:${out}`], { stderr: "pipe" });
      if (shrink.exitCode !== 0) throw new Error(`magick failed for ${theme}: ${shrink.stderr.toString()}`);
      made.push(out);
    }
  } finally {
    await browser?.close();
    server.stop(true);
    rmSync(built, { recursive: true, force: true });
  }
  return made;
}

export async function look(catalog: string, themes: string[]): Promise<Problem[]> {
  const out: Problem[] = [];
  const site = join(catalog, "page");
  const built = mkdtempSync(join(tmpdir(), "rubric-look-"));
  const build = Bun.spawnSync([hugoPath() ?? "hugo", "-s", site, "-d", built, "--quiet"], { stdout: "pipe", stderr: "pipe" });
  if (build.exitCode !== 0) {
    rmSync(built, { recursive: true, force: true });
    return [{ where: "catalog page", level: "error", message: `hugo failed: ${(build.stderr.toString() + build.stdout.toString()).trim().split("\n").filter((l) => /ERROR/.test(l)).join("\n") || "see hugo's output"}` }];
  }
  const server = serve(built);
  const shots = join(catalog, "shots");
  const sheet: string[] = [];
  let browser: Awaited<ReturnType<typeof chromium.launch>> | undefined;
  try {
    browser = await chromium.launch({ executablePath: chromiumPath() });
    for (const theme of themes) {
      mkdirSync(join(shots, theme), { recursive: true });
      // The catalog and stress pages in the theme, and a post wearing the
      // site's frame; each in dark too, which a frame's theme-switch offers
      // and which the reader's system asks for.
      const pages: [string, string, boolean][] = [["catalog", `/${theme}/`, false], ["catalog-dark", `/${theme}/`, true], ["stress", `/stress/${theme}/`, false], ["stress-dark", `/stress/${theme}/`, true]];
      if (await Bun.file(join(built, "posts/second/index.html")).exists() && theme === themes[0]) pages.push(["post", "/posts/second/", false], ["post-dark", "/posts/second/", true]);
      for (const [label, path, dark] of pages) {
        sheet.push(`<h2>${theme}: ${label}</h2><div class="row">`);
        for (const width of WIDTHS) {
          const page = await browser.newPage({ viewport: { width, height: 900 }, colorScheme: dark ? "dark" : "light" });
          const where = `${label}/${theme} at ${width}px`;
          const failed: string[] = [];
          page.on("response", (r) => { if (r.status() >= 400) failed.push(new URL(r.url()).pathname); });
          page.on("pageerror", (e) => out.push({ where, level: "error", message: `script error: ${e.message}` }));
          await page.goto(`http://localhost:${server.port}${path}`, { waitUntil: "networkidle" });
          await page.evaluate(() => document.fonts.ready);
          // Lazy pictures load only near the screen; a full-page picture needs them all.
          await page.evaluate(() => Promise.all([...document.images].map((i) => { i.loading = "eager"; return i.complete ? null : new Promise((r) => { i.onload = i.onerror = r; }); })));
          const fonts = await page.evaluate(() => [...document.fonts].filter((f) => f.status === "error").map((f) => f.family));
          for (const f of fonts) out.push({ where, level: "error", message: `the font ${f} failed to load` });
          for (const f of new Set(failed)) out.push({ where, level: "error", message: `missing file ${f}` });
          // A catalog page that shows no parts is broken, however clean it looks.
          if (label.startsWith("catalog") && (await page.locator(".catalog-part").count()) === 0) {
            out.push({ where, level: "error", message: "the catalog page shows no parts" });
          }
          const seen = new Set<string>();
          const file = `${label}-${width}.png`;
          await page.screenshot({ path: join(shots, theme, file), fullPage: true });
          for (const f of [...(await page.evaluate(inspect, null)), ...(await overlays(page))]) {
            const key = `${f.kind} ${f.what}`;
            if (seen.has(key)) continue;
            seen.add(key);
            out.push({ where, level: f.kind === "spill" ? "warning" : "error", message: `${f.what}: ${f.detail}` });
          }
          sheet.push(`<figure><figcaption>${width}px</figcaption><a href="${theme}/${file}"><img src="${theme}/${file}" width="${Math.round(width / 2)}"></a></figure>`);
          await page.close();
        }
        sheet.push(`</div>`);
      }
    }
  } finally {
    await browser?.close();
    server.stop(true);
    rmSync(built, { recursive: true, force: true });
  }
  writeFileSync(join(shots, "index.html"), `<!doctype html><meta charset="utf-8"><title>Theme shots</title>
<style>body{font:14px system-ui;margin:24px;background:#eee}.row{display:flex;gap:16px;align-items:flex-start}figure{margin:0}img{display:block;border:1px solid #ccc;background:#fff}</style>
<h1>Theme shots</h1>${sheet.join("\n")}`);
  console.log(`pictures in ${join(shots, "index.html")}`);
  return out;
}

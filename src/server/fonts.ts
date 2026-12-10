// A theme's fonts, made ready before its pairing is read (src/server/studio.ts):
//
// - auto: the families the model named, fetched once from Google Fonts into
//   the theme's fonts/ (latin and latin-ext only), or the nearest built-in
//   pairing when that cannot be had;
// - built-in: one of the catalog's pairings, copied in whole;
// - files: the writer's own files, their family, weight and style read from
//   the files themselves.
//
// Either way the theme carries its fonts, and a built site asks no one.

import { existsSync, readFileSync } from "node:fs";
import { copyFile, mkdir, rm, writeFile } from "node:fs/promises";
import { basename, extname, join } from "node:path";
import { brotliDecompressSync } from "node:zlib";
import { parse } from "yaml";
import type { Catalog, Pairing } from "../theme.ts";
import type { FontMode } from "../site-themes.ts";

type Raw = Record<string, unknown>;
export type FontFetch = (url: string, init?: { headers?: Record<string, string>; signal?: AbortSignal }) => Promise<Response>;

export const GOOGLE_CSS = "https://fonts.googleapis.com/css2";
// A current browser's: it is what makes Google answer with woff2.
export const BROWSER_UA = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
export const FONT_CAP = 2 * 1024 * 1024;
export const FONT_FILES = 8;
const SUBSETS = ["latin", "latin-ext"];
const GENERIC = new Set(["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded", "-apple-system", "blinkmacsystemfont", "math", "emoji"]);

export interface FontOptions {
  mode: FontMode;
  // The catalog's pieces, for its pairings and their files.
  cat: Pick<Catalog, "dir" | "pairings">;
  fetch?: FontFetch;
  // The writer's own files (files).
  files?: string[];
  // The pairing chosen by name (built-in).
  pairing?: string;
  log?: (line: string) => void;
}

const list = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : typeof v === "string" ? [v] : []);
const first = (v: unknown) => list(v).find((f) => !GENERIC.has(f.toLowerCase()));

// The pairing the model wrote, with its faces and preload filled in and the
// files in `dir`/fonts. Never throws for a font that cannot be had: a
// built-in pairing stands in, and the log says so.
export async function resolveFonts(wanted: Raw, dir: string, opts: FontOptions): Promise<Raw> {
  const log = opts.log ?? (() => {});
  const fonts = join(dir, "fonts");
  await mkdir(fonts, { recursive: true });
  if (opts.mode === "built-in") {
    const name = opts.pairing && opts.cat.pairings[opts.pairing] ? opts.pairing : nearest(wanted, opts.cat);
    if (name !== opts.pairing) log(`no pairing "${opts.pairing ?? ""}"; using ${name}`);
    return copyPairing(name, wanted, fonts, opts.cat, false);
  }
  if (opts.mode === "files") return fromFiles(wanted, fonts, opts.files ?? [], log);
  try {
    return await fromGoogle(wanted, fonts, opts);
  } catch (err) {
    const name = nearest(wanted, opts.cat);
    log(`fonts: ${(err as Error).message}; using the ${name} pairing`);
    return copyPairing(name, wanted, fonts, opts.cat, true);
  }
}

// A catalog pairing's faces and files, and its families; with `whole`, its
// settings too (a fallback for families that could not be had).
async function copyPairing(name: string, wanted: Raw, fonts: string, cat: FontOptions["cat"], whole: boolean): Promise<Raw> {
  const raw = parse(readFileSync(join(cat.dir, "themes/pairings", `${name}.yaml`), "utf8")) as Raw;
  for (const f of (raw.faces ?? []) as Raw[]) {
    const file = String(f.file);
    await copyFile(join(cat.dir, "static/fonts", file), join(fonts, basename(file)));
    f.file = basename(file);
  }
  raw.preload = list(raw.preload).map((f) => basename(f));
  if (whole) return { ...raw, description: wanted.description ?? raw.description };
  return { ...raw, ...(wanted.description ? { description: wanted.description } : {}) };
}

// The catalog's pairing closest to what was asked: the same kind of body
// font (serif, sans, mono), the first such in the catalog.
export function nearest(wanted: Raw, cat: FontOptions["cat"]): string {
  const kind = (stack: string[]) => {
    const all = stack.join(" ").toLowerCase();
    if (/\bmono|monospace|code\b/.test(all)) return "mono";
    if (/sans|grotesk|system-ui|helvetica|arial|inter\b/.test(all)) return "sans";
    return "serif";
  };
  const want = kind(list(wanted.body));
  const names = Object.keys(cat.pairings);
  return names.find((n) => kind(cat.pairings[n]!.body) === want && cat.pairings[n]!.faces.length > 0) ?? names[0]!;
}

// One @font-face block of Google's answer.
export interface GoogleFace { subset: string; style: "normal" | "italic"; weight: [number, number]; url: string; range?: string }

export function parseGoogleCss(css: string): GoogleFace[] {
  const out: GoogleFace[] = [];
  for (const m of css.matchAll(/\/\*\s*([\w-]+)\s*\*\/\s*@font-face\s*\{([^}]*)\}/g)) {
    const body = m[2]!;
    const url = /src:\s*url\(([^)]+)\)/.exec(body)?.[1]?.replace(/^['"]|['"]$/g, "");
    if (!url) continue;
    const w = (/font-weight:\s*(\d+)(?:\s+(\d+))?/.exec(body) ?? []).slice(1).filter(Boolean).map(Number);
    out.push({
      subset: m[1]!,
      style: /font-style:\s*italic/.test(body) ? "italic" : "normal",
      weight: [w[0] ?? 400, w[1] ?? w[0] ?? 400],
      url,
      ...(/unicode-range:\s*([^;]+)/.exec(body) ? { range: /unicode-range:\s*([^;]+)/.exec(body)![1]!.trim() } : {}),
    });
  }
  return out;
}

const fileSlug = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

async function fromGoogle(wanted: Raw, fonts: string, opts: FontOptions): Promise<Raw> {
  const fetchFn = opts.fetch ?? (fetch as FontFetch);
  const log = opts.log ?? (() => {});
  const weight = (wanted.weight ?? {}) as Raw;
  const n = (k: string, or: number) => (typeof weight[k] === "number" ? (weight[k] as number) : or);
  // Each family and the weights and styles the page draws it in.
  const needs = new Map<string, Set<string>>();
  const need = (family: string | undefined, ital: 0 | 1, w: number) => {
    if (!family) return;
    if (!needs.has(family)) needs.set(family, new Set());
    needs.get(family)!.add(`${ital},${w}`);
  };
  const body = first(wanted.body), display = wanted.display === "body" ? body : first(wanted.display);
  const mono = first(wanted.mono), ui = wanted.ui === undefined || wanted.ui === "body" ? body : first(wanted.ui);
  need(body, 0, n("body", 400)); need(body, 0, n("strong", 700)); need(body, 1, n("body", 400));
  need(display, 0, n("heading", 700)); need(display, 0, n("display", 700));
  need(mono, 0, 400);
  need(ui, 0, n("body", 400));
  if (needs.size === 0) throw new Error("no font families named");
  const faces: Raw[] = [];
  const preload: string[] = [];
  let files = 0;
  // A catalog family's faces, copied: true when the catalog has it.
  const copyBuilt = async (family: string): Promise<boolean> => {
    const built = Object.values(opts.cat.pairings).flatMap((p) => p.faces).filter((f) => f.family.toLowerCase() === family.toLowerCase());
    for (const f of built) {
      if (!faces.some((x) => x.file === basename(f.file))) {
        await copyFile(join(opts.cat.dir, "static/fonts", f.file), join(fonts, basename(f.file)));
        faces.push({ family: f.family, file: basename(f.file), style: f.style, weight: f.weight, ...(f.slant ? { slant: f.slant } : {}) });
      }
    }
    return built.length > 0;
  };
  const out: Raw = { ...wanted };
  // Where each downloaded file came from, for fonts/SOURCES.txt.
  const sources: string[] = [];
  let had = 0;
  const failed: string[] = [];
  for (const [family, set] of needs) {
    // A catalog family is copied, not fetched.
    if (await copyBuilt(family)) {
      had++;
      continue;
    }
    // A family that cannot be had stands alone: the catalog's nearest for its
    // place takes it, and the others keep theirs.
    const mine: Raw[] = [];
    const said = sources.length;
    try {
      files = await fromGoogleFamily(family, set, files, mine);
      faces.push(...mine);
      if (family === body) {
        const lead = mine.find((f) => f.style === "normal" && String(f.file).endsWith("-latin.woff2"));
        if (lead && !preload.length) preload.push(String(lead.file));
      }
      log(`fonts: ${family} from Google Fonts`);
      had++;
    } catch (err) {
      for (const f of mine) await rm(join(fonts, String(f.file)), { force: true });
      sources.length = said;
      const stand = standIn(family, family === mono && family !== body ? "mono" : "text", wanted, opts.cat);
      log(`fonts: ${(err as Error).message}; using ${stand}`);
      failed.push(family);
      await copyBuilt(stand);
      for (const k of ["body", "display", "mono", "ui"]) {
        const stack = out[k];
        if (Array.isArray(stack) && stack[0] === family) out[k] = [stand, ...stack.slice(1)];
      }
    }
  }
  if (!had) throw new Error(`Google Fonts has none of ${failed.join(", ")}`);
  if (sources.length) await writeFile(join(fonts, "SOURCES.txt"), `# family\taddress\tfetched\n${sources.join("\n")}\n`);
  if (!preload.length) {
    const lead = faces.find((f) => f.family === first(out.body) && f.style === "normal" && String(f.file).endsWith(".woff2"));
    if (lead) preload.push(String(lead.file));
  }
  return { ...out, faces, preload };

  // One family's latin files from Google, into `mine`; the count of files
  // taken so far, after it.
  async function fromGoogleFamily(family: string, set: Set<string>, count: number, mine: Raw[]): Promise<number> {
    let files = count;
    const tuples = [...set].sort((a, b) => a.localeCompare(b, undefined, { numeric: true })).join(";");
    const ask = async (q: string) => fetchFn(`${GOOGLE_CSS}?family=${q}&display=swap`, { headers: { "User-Agent": BROWSER_UA } });
    let res = await ask(`${encodeURIComponent(family).replace(/%20/g, "+")}:ital,wght@${tuples}`);
    // Not every weight there: whatever the family has.
    if (!res.ok) res = await ask(encodeURIComponent(family).replace(/%20/g, "+"));
    if (!res.ok) throw new Error(`Google Fonts has no ${family}`);
    const blocks = parseGoogleCss(await res.text()).filter((b) => SUBSETS.includes(b.subset)).sort((a, b) => SUBSETS.indexOf(a.subset) - SUBSETS.indexOf(b.subset));
    if (!blocks.length) throw new Error(`Google Fonts has no latin ${family}`);
    // One file may serve several weights (a variable font): a face for each file.
    const byUrl = new Map<string, GoogleFace>();
    for (const b of blocks) {
      const had = byUrl.get(b.url);
      byUrl.set(b.url, had ? { ...had, weight: [Math.min(had.weight[0], b.weight[0]), Math.max(had.weight[1], b.weight[1])] } : b);
    }
    for (const b of byUrl.values()) {
      if (files >= FONT_FILES) {
        if (b.subset === "latin") throw new Error(`more than ${FONT_FILES} font files`);
        continue;
      }
      const file = `${fileSlug(family)}-${b.style}-${b.weight[0]}${b.weight[1] !== b.weight[0] ? `-${b.weight[1]}` : ""}-${b.subset}.woff2`;
      const got = await fetchFn(b.url);
      if (!got.ok) throw new Error(`${family} did not download`);
      const bytes = new Uint8Array(await got.arrayBuffer());
      if (bytes.byteLength > FONT_CAP) throw new Error(`${family} is over ${FONT_CAP / 1024 / 1024} MB`);
      await writeFile(join(fonts, file), bytes);
      files++;
      mine.push({ family, file, style: b.style, weight: b.weight, ...(b.range ? { range: b.range } : {}) });
      sources.push(`${family}\t${b.url}\t${new Date().toISOString()}`);
    }
    return files;
  }
}

// The catalog family that stands in for one Google Fonts did not have: a
// monospace one in the mono place, else the nearest pairing's body family.
function standIn(family: string, place: "mono" | "text", wanted: Raw, cat: FontOptions["cat"]): string {
  const pairings = Object.values(cat.pairings);
  if (place === "mono") {
    const p = pairings.find((p) => p.mono[0] && p.faces.some((f) => f.family === p.mono[0]));
    if (p) return p.mono[0]!;
  }
  const stack = [family, ...list(wanted.body).slice(1)];
  const p = cat.pairings[nearest({ ...wanted, body: stack }, cat)]!;
  return p.body[0] ?? family;
}

async function fromFiles(wanted: Raw, fonts: string, files: string[], log: (line: string) => void): Promise<Raw> {
  const faces: Raw[] = [];
  for (const path of files.slice(0, FONT_FILES)) {
    const file = basename(path);
    try {
      const meta = readFontMeta(new Uint8Array(readFileSync(path)));
      await copyFile(path, join(fonts, file));
      faces.push({ family: meta.family, file, style: meta.style, weight: meta.weight });
    } catch (err) {
      log(`fonts: ${file} could not be read (${(err as Error).message})`);
    }
  }
  const body = first(wanted.body);
  const lead = faces.find((f) => f.family === body && f.style === "normal") ?? faces[0];
  return { ...wanted, faces, preload: lead && extname(String(lead.file)).toLowerCase() === ".woff2" ? [lead.file] : [] };
}

// The families the writer's files hold, for the brief.
export function fileFamilies(files: string[]): string[] {
  const out = new Set<string>();
  for (const f of files) {
    try {
      if (existsSync(f)) out.add(readFontMeta(new Uint8Array(readFileSync(f))).family);
    } catch {}
  }
  return [...out];
}

// ── reading a font file ────────────────────────────────────────────────

export interface FontMeta { family: string; style: "normal" | "italic"; weight: [number, number]; license?: string }

// WOFF2's tables it knows by number (the WOFF2 spec, 5.1).
const KNOWN = "cmap head hhea hmtx maxp name OS/2 post cvt_ fpgm glyf loca prep CFF_ VORG EBDT EBLC gasp hdmx kern LTSH PCLT VDMX vhea vmtx BASE GDEF GPOS GSUB EBSC JSTF MATH CBDT CBLC COLR CPAL SVG_ sbix acnt avar bdat bloc bsln cvar fdsc feat fmtx fvar gvar hsty just lcar mort morx opbd prop trak Zapf Silf Glat Gloc Feat Sill".split(" ").map((t) => t.replace("_", " "));

// The tables of a TrueType, OpenType or WOFF2 file that say what it is.
function tables(b: Uint8Array): Map<string, Uint8Array> {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const tag = (at: number) => String.fromCharCode(b[at]!, b[at + 1]!, b[at + 2]!, b[at + 3]!);
  const out = new Map<string, Uint8Array>();
  if (tag(0) === "wOF2") {
    const count = v.getUint16(12);
    let at = 48;
    const base128 = () => {
      let n = 0;
      for (let i = 0; i < 5; i++) {
        const byte = b[at++]!;
        n = n * 128 + (byte & 0x7f);
        if (!(byte & 0x80)) return n;
      }
      throw new Error("bad WOFF2 number");
    };
    const dir: { tag: string; length: number }[] = [];
    for (let i = 0; i < count; i++) {
      const flags = b[at++]!;
      const t = (flags & 0x3f) === 63 ? (at += 4, tag(at - 4)) : KNOWN[flags & 0x3f]!;
      const version = flags >> 6;
      const orig = base128();
      const transformed = t === "glyf" || t === "loca" ? version === 0 : version !== 0;
      dir.push({ tag: t, length: transformed ? base128() : orig });
    }
    const compressed = v.getUint32(20);
    const data = new Uint8Array(brotliDecompressSync(b.subarray(at, at + compressed)));
    let off = 0;
    for (const d of dir) {
      out.set(d.tag, data.subarray(off, off + d.length));
      off += d.length;
    }
    return out;
  }
  const kind = v.getUint32(0);
  if (kind !== 0x00010000 && tag(0) !== "OTTO" && tag(0) !== "true") throw new Error("not a font file");
  const count = v.getUint16(4);
  for (let i = 0; i < count; i++) {
    const at = 12 + i * 16;
    const off = v.getUint32(at + 8), len = v.getUint32(at + 12);
    out.set(tag(at), b.subarray(off, off + len));
  }
  return out;
}

function names(t: Uint8Array): Map<number, string> {
  const v = new DataView(t.buffer, t.byteOffset, t.byteLength);
  const count = v.getUint16(2), strings = v.getUint16(4);
  const out = new Map<number, string>();
  for (let i = 0; i < count; i++) {
    const at = 6 + i * 12;
    const platform = v.getUint16(at), id = v.getUint16(at + 6), len = v.getUint16(at + 8), off = v.getUint16(at + 10);
    const raw = t.subarray(strings + off, strings + off + len);
    let s: string;
    if (platform === 3 || platform === 0) {
      s = "";
      for (let j = 0; j + 1 < raw.length; j += 2) s += String.fromCharCode((raw[j]! << 8) | raw[j + 1]!);
    } else if (platform === 1) s = String.fromCharCode(...raw);
    else continue;
    // Windows' English first.
    if (!out.has(id) || platform === 3) out.set(id, s);
  }
  return out;
}

export function readFontMeta(b: Uint8Array): FontMeta {
  const t = tables(b);
  const name = t.get("name");
  if (!name) throw new Error("no name table");
  const n = names(name);
  const family = n.get(16) ?? n.get(1);
  if (!family) throw new Error("no family name");
  let weight: [number, number] = [400, 400];
  let italic = /italic|oblique/i.test(n.get(17) ?? n.get(2) ?? "");
  const os2 = t.get("OS/2");
  if (os2 && os2.byteLength >= 64) {
    const v = new DataView(os2.buffer, os2.byteOffset, os2.byteLength);
    const w = v.getUint16(4);
    weight = [w, w];
    italic ||= (v.getUint16(62) & 1) === 1;
  }
  const fvar = t.get("fvar");
  if (fvar) {
    const v = new DataView(fvar.buffer, fvar.byteOffset, fvar.byteLength);
    const axes = v.getUint16(4), count = v.getUint16(8), size = v.getUint16(10);
    for (let i = 0; i < count; i++) {
      const at = axes + i * size;
      if (String.fromCharCode(fvar[at]!, fvar[at + 1]!, fvar[at + 2]!, fvar[at + 3]!) === "wght") {
        weight = [Math.round(v.getInt32(at + 4) / 65536), Math.round(v.getInt32(at + 12) / 65536)];
      }
    }
  }
  const license = n.get(13) ?? n.get(14);
  return { family, style: italic ? "italic" : "normal", weight, ...(license ? { license } : {}) };
}

// The pairing's families, as the review's fonts line names them.
export function families(p: Pick<Pairing, "display" | "body" | "mono">): string[] {
  return [...new Set([p.display[0], p.body[0], p.mono[0]].filter((f): f is string => !!f))];
}

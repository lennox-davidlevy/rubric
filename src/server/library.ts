// The Parts screen's list and preview (docs/app-parts.md, sitting 2). The
// list is every part the site can use, read with no Jev call: the site's own
// newest first with what was asked for each, then the catalog's in its
// groups, then the frame's. The preview is one part alone on a page of its
// own beside the theme picker's sample (sample.ts): drawn into content/ only,
// never listed, never in pages/, `rubric/pages`, a build or a feed.
//
// A frame part's preview is the sample post with the part in its family's
// place: the page's front matter carries one frame entry, and the layout's
// frame-list.html puts it in place of the site's entries of that family on
// that page alone. The site's rubric-frame page is never touched.

import { existsSync, readFileSync, rmSync, statSync } from "node:fs";
import { readdir, readFile } from "node:fs/promises";
import { basename, join } from "node:path";
import { parse, stringify } from "yaml";
import { drawnForm, familyOf, formatPlain, preprocess, scan, splitVariant, VARIANT, writeWhole, type Catalog, type FrameEntry, type Part } from "../core/index.ts";
import { changeable, DRAFT_INDEX, frameChangeable } from "../parts.ts";
import type { Site } from "../site.ts";
import { PAGE_PARTS, POST_PARTS, readable } from "./frame.ts";
import { catalogSampleText, sampleText, writersOwn } from "./sample.ts";

// Under content/: a post's section, so a frame part that belongs to posts is
// drawn on it too.
export const PREVIEW_DIR = "posts/rubric-part";
export const PREVIEW_URL = "/posts/rubric-part/";

export interface LibraryEntry {
  name: string;
  label: string;
  description: string;
  kind: "catalog" | "own" | "variant";
  place: "writing" | "site";
  group?: string;
  // A frame part of the site's own: the built-in it stands for.
  for?: string;
  // A variant: the part it is a variant of.
  of?: string;
  // Takes writing inside its block.
  writing: boolean;
  empty?: true;
  changeable: boolean;
  // The site's own: when it was kept, and the words it was asked with.
  date?: string;
  words?: string;
  uses: { blocks: number; pages: number };
}

interface Kept {
  date: number;
  words?: string;
}

// What the record says of each kept part: when it was kept last, and the
// words it was first asked with (a take of a kept part is asked with the
// part's description, not the writer's words).
export function keptParts(root: string): Map<string, Kept> {
  const out = new Map<string, Kept & { first?: number }>();
  let text = "";
  try {
    text = readFileSync(join(root, DRAFT_INDEX), "utf8");
  } catch {
    return out;
  }
  for (const line of text.split("\n")) {
    let e: { name?: string; words?: string; outcome?: string; of?: string; started?: string; seconds?: number };
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if (!e.name || (e.outcome !== "kept for the site" && e.outcome !== "kept as a variant")) continue;
    const started = Date.parse(e.started ?? "");
    if (Number.isNaN(started)) continue;
    const at = started + (e.seconds ?? 0) * 1000;
    const was = out.get(e.name);
    const words = e.of === undefined && e.words ? e.words : undefined;
    const next: Kept & { first?: number } = { date: Math.max(was?.date ?? 0, at) };
    // The words of the earliest line that has them.
    if (words !== undefined && (was?.first === undefined || started < was.first)) {
      next.words = words;
      next.first = started;
    } else if (was?.words !== undefined) {
      next.words = was.words;
      next.first = was.first!;
    }
    out.set(e.name, next);
  }
  return out;
}

// How many blocks on how many pages draw each part: the site's pages and
// rubric.md, each as the editor holds it when open.
export async function partUses(site: Site, openText: (file: string) => string | undefined): Promise<Map<string, { blocks: number; pages: number }>> {
  const files = (await readdir(site.pages, { recursive: true }).catch(() => [] as string[])).filter((f) => f.endsWith(".md")).map((f) => join(site.pages, f));
  files.push(join(site.root, "rubric.md"));
  const out = new Map<string, { blocks: number; pages: number }>();
  for (const f of files) {
    const text = openText(f) ?? (await readFile(f, "utf8").catch(() => ""));
    const here = new Map<string, number>();
    for (const d of scan(text, site.catalog).directives) {
      if (!d.plain) continue;
      const name = drawnForm(d.plain, site.catalog).part;
      here.set(name, (here.get(name) ?? 0) + 1);
    }
    for (const [name, n] of here) {
      const u = out.get(name) ?? { blocks: 0, pages: 0 };
      out.set(name, { blocks: u.blocks + n, pages: u.pages + 1 });
    }
  }
  return out;
}

// Every part the site can use, in the screen's order: the site's own newest
// first, each followed by its variants; then the catalog's for the writing
// in its groups; then the frame's in Layout's order. A variant of a catalog
// part follows that part.
export function libraryList(site: Site, uses: Map<string, { blocks: number; pages: number }>, kept = keptParts(site.root)): LibraryEntry[] {
  const catalog = site.catalog;
  const frame = new Set(frameChangeable(site.shared, site.themeDir));
  const entries = new Map<string, LibraryEntry>();
  for (const [name, p] of Object.entries(catalog.parts)) {
    if (p.origin === "draft") continue;
    entries.set(name, entry(site, name, p, frame, uses, kept));
  }
  // A variant is the site's, drawn by its part's `variant=`; it is no part of
  // the catalog's itself.
  for (const [name, o] of Object.entries(site.own)) {
    if (o.part.origin === "site" && o.part.variant !== undefined && Object.hasOwn(catalog.parts, o.part.variant)) entries.set(name, entry(site, name, o.part, frame, uses, kept));
  }
  const variantsOf = new Map<string, LibraryEntry[]>();
  for (const e of entries.values()) {
    if (e.of === undefined) continue;
    variantsOf.set(e.of, [...(variantsOf.get(e.of) ?? []), e]);
  }
  const newest = (a: LibraryEntry, b: LibraryEntry) => (b.date ?? "").localeCompare(a.date ?? "") || a.name.localeCompare(b.name);
  for (const list of variantsOf.values()) list.sort(newest);
  const out: LibraryEntry[] = [];
  const put = (e: LibraryEntry) => {
    out.push(e);
    for (const v of variantsOf.get(e.name) ?? []) out.push(v);
  };
  const all = [...entries.values()];
  for (const e of all.filter((x) => x.kind === "own").sort(newest)) put(e);
  const groups = catalog.groups ?? [];
  const rank = (e: LibraryEntry) => (e.group && groups.includes(e.group) ? groups.indexOf(e.group) : groups.length);
  const writing = all.filter((x) => x.kind === "catalog" && x.place === "writing");
  for (const { e } of writing.map((e, i) => ({ e, i })).sort((a, b) => rank(a.e) - rank(b.e) || a.i - b.i)) put(e);
  const order: string[] = [...PAGE_PARTS, ...POST_PARTS];
  const at = (e: LibraryEntry) => (order.includes(e.name) ? order.indexOf(e.name) : order.length);
  const framed = all.filter((x) => x.kind === "catalog" && x.place === "site");
  for (const { e } of framed.map((e, i) => ({ e, i })).sort((a, b) => at(a.e) - at(b.e) || a.i - b.i)) put(e);
  // A variant whose part is gone from the catalog still shows, last.
  for (const e of all) if (!out.includes(e)) out.push(e);
  return out;
}

function entry(site: Site, name: string, p: Part, frame: Set<string>, uses: Map<string, { blocks: number; pages: number }>, kept: Map<string, Kept>): LibraryEntry {
  const own = p.origin === "site";
  const v = own && p.variant !== undefined ? splitVariant(name) : undefined;
  const kind = v ? "variant" : own ? "own" : "catalog";
  const record = own ? kept.get(name) : undefined;
  let date = record ? new Date(record.date).toISOString() : undefined;
  if (own && date === undefined) {
    try {
      date = statSync(join(site.root, "parts", name)).mtime.toISOString();
    } catch {}
  }
  const place = p.place === "site" ? "site" : "writing";
  return {
    name,
    label: v ? readable(v.name) : readable(name),
    description: p.description,
    kind,
    place,
    ...(p.group && !own ? { group: p.group } : {}),
    ...(p.for ? { for: p.for } : {}),
    ...(v ? { of: v.of } : {}),
    writing: !p.empty,
    ...(p.empty ? { empty: true as const } : {}),
    changeable: own || (place === "site" ? frame.has(name) : changeable(site.shared, name, site.themeDir)),
    ...(date ? { date } : {}),
    ...(record?.words ? { words: record.words } : {}),
    uses: uses.get(name) ?? { blocks: 0, pages: 0 },
  };
}

// What the catalog page puts inside each part (samples.yaml), as far as a
// page of one part can show it: its Markdown and its settings.
interface Sample {
  md?: string;
  settings?: Record<string, unknown>;
}

function samples(themeDir: string): Record<string, Sample> {
  try {
    const all = parse(readFileSync(join(themeDir, "samples.yaml"), "utf8")) as Record<string, Sample> | null;
    return all && typeof all === "object" ? all : {};
  } catch {
    return {};
  }
}

// A part's settings from its sample, those the part takes and the variant
// left to the line.
// A picture a setting names is copied beside the preview as well.
function sampleSettings(themeDir: string, sample: Sample | undefined, part: Part, pictures: Map<string, string>): { key: string; value: string }[] {
  const out: { key: string; value: string }[] = [];
  for (const [key, value] of Object.entries(sample?.settings ?? {})) {
    if (key === VARIANT || !Object.hasOwn(part.settings, key) || value === null || typeof value === "object") continue;
    const text = String(value);
    const at = text.startsWith("/images/") ? picture(themeDir, text.slice("/images/".length), pictures) : undefined;
    out.push({ key, value: at ? `${PREVIEW_URL}${at}` : text });
  }
  return out;
}

// The catalog page's picture at `path` under page/static/images/, to be
// copied beside the preview: the name it has there, or none when missing.
function picture(themeDir: string, path: string, pictures: Map<string, string>): string | undefined {
  const from = join(themeDir, "page/static/images", path);
  if (!existsSync(from)) return undefined;
  const name = basename(path);
  pictures.set(name, from);
  return name;
}

// The catalog page's pictures (`/images/…`, under page/static/) are not the
// site's: each one a sample names is copied beside the preview and named by
// its file alone, as a page bundle's own.
function withPictures(themeDir: string, md: string, pictures: Map<string, string>): string {
  return md.replace(/\]\(\/images\/([^)\s]+)\)/g, (all, path: string) => {
    const name = picture(themeDir, path, pictures);
    return name ? `](${name})` : all;
  });
}

function frontMatter(title: string, frame?: FrameEntry, cover?: string): string {
  const fm = {
    title,
    date: "2026-06-12",
    ...(cover ? { cover } : {}),
    build: { list: "never" },
    sitemap: { disable: true },
    rubric: { sample: true, ...(frame ? { frame } : {}) },
  };
  return `---\n${stringify(fm)}---\n`;
}

// The preview page for the part `name`, and the pictures it names (by the
// name it gives each, from where it is copied); undefined for a part the
// site has not got.
export async function previewPage(site: Site, name: string): Promise<{ text: string; pictures: Map<string, string> } | undefined> {
  const catalog = site.catalog;
  const part = Object.hasOwn(catalog.parts, name) ? catalog.parts[name]! : site.own[name]?.part.variant !== undefined ? site.own[name]!.part : undefined;
  if (!part || part.origin === "draft") return undefined;
  const all = samples(site.themeDir);
  const pictures = new Map<string, string>();
  const v = part.origin === "site" && part.variant !== undefined ? splitVariant(name) : undefined;
  const base = v ? v.of : name;
  const sample = Object.hasOwn(all, name) ? all[name] : Object.hasOwn(all, base) ? all[base] : undefined;
  const md = withPictures(site.themeDir, (sample?.md ?? part.body ?? "").trimEnd(), pictures);
  const label = v ? `${readable(v.of)} ${readable(v.name).toLowerCase()}` : readable(name);
  if (part.place === "site") return { text: await framePreview(site, catalog, name, part, sample, md, label, pictures), pictures };
  const basePart = catalog.parts[base] ?? part;
  const settings = sampleSettings(site.themeDir, sample, basePart, pictures);
  if (v) settings.push({ key: VARIANT, value: v.name });
  const head = `::: ${formatPlain({ part: base, settings })}`;
  const block = part.empty ? head : `${head}\n${md}${md ? "\n" : ""}:::`;
  const out = preprocess(`${block}\n`, catalog, () => undefined, "writing");
  return { text: `${frontMatter(label)}\n${out.content}`, pictures };
}

// The sample post with the frame part in its family's place.
async function framePreview(site: Site, catalog: Catalog, name: string, part: Part, sample: Sample | undefined, md: string, label: string, pictures: Map<string, string>): Promise<string> {
  const settings: Record<string, string> = {};
  const given = new Map(sampleSettings(site.themeDir, sample, part, pictures).map((s) => [s.key, s.value]));
  for (const [key, def] of Object.entries(part.settings)) {
    if (key === VARIANT) continue;
    settings[key] = given.get(key) ?? ("default" in def && def.default !== undefined ? String(def.default) : "");
  }
  const family = familyOf(catalog, name);
  const entry: FrameEntry = { part: name, ...(family !== name ? { family } : {}), settings, body: part.empty ? "" : md };
  const body = await readFile(join(site.themeDir, "page/sample.md"), "utf8").catch(() => undefined);
  const text = body !== undefined ? catalogSampleText(body) : sampleText(false);
  // The sample's own front matter goes; the preview's takes its place.
  const after = text.indexOf("\n---\n", 4);
  const rest = after >= 0 ? text.slice(after + 5) : text;
  // A cover draws the post's own picture: the sample's.
  const cover = family === "cover" ? picture(site.themeDir, "sample.jpg", pictures) : undefined;
  return `${frontMatter(label, entry, cover ? `${PREVIEW_URL}${cover}` : undefined)}${withPictures(site.themeDir, rest, pictures)}`;
}

// Draws the part's preview into content/, unless a page of the writer's is
// at its address. Answers whether it was drawn.
export async function writePreview(site: Site, name: string, open: Iterable<string> = []): Promise<boolean | undefined> {
  if (writersOwn(site, open, PREVIEW_DIR)) return false;
  const page = await previewPage(site, name);
  if (!page) return undefined;
  const dir = join(site.content, PREVIEW_DIR);
  const tmp = join(site.root, ".rubric/tmp");
  // Pictures first, so the page never names one that is not there.
  for (const [file, from] of page.pictures) {
    const target = join(dir, file);
    if (!existsSync(target)) await writeWhole(target, readFileSync(from), tmp);
  }
  const index = join(dir, "index.md");
  if ((await readFile(index, "utf8").catch(() => undefined)) !== page.text) await writeWhole(index, page.text, tmp);
  return true;
}

export function removePreview(site: Site, open: Iterable<string> = []): void {
  if (writersOwn(site, open, PREVIEW_DIR)) return;
  rmSync(join(site.content, PREVIEW_DIR), { recursive: true, force: true });
}

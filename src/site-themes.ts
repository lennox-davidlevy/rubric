// A site's own themes: each a folder in themes/ at the site's root, committed
// with the site, made in the Theme Studio (src/server/studio.ts).
//
//   themes/<slug>/
//     theme.yaml     name (as shown), description, fonts, ornaments, words
//     palette.yaml   } read by parsePalette, parsePairing and parseScale, as
//     pairing.yaml   } the catalog's pieces are; a built-in pairing is copied
//     scale.yaml     } in whole, so a theme stands alone
//     slices/<part>.css   the skin, a slice a component
//     fonts/         the font files, and SOURCES.txt
//
// Hugo sees them through .rubric/hugo/ (src/parts.ts): data/sitethemes.json
// beside themes.yaml, each piece's CSS where the catalog keeps its own, and
// the fonts under static/fonts/custom/<slug>/. A built site names no other
// address for them.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { copyFile, mkdir, readdir, stat } from "node:fs/promises";
import { join } from "node:path";
import { parse } from "yaml";
import { frontMatterEnd, scan, type Catalog as PartCatalog } from "./core/index.ts";
import {
  checkPairing, checkPalette, checkScale, lint, paletteCss, pairingCss, parsePairing, parsePalette, parseScale, scaleCss, ThemeError,
  type Catalog, type Pairing, type Palette, type Scale,
} from "./theme.ts";

export const SITE_THEMES = "themes";
// The take being looked at in the studio, drawn under this name.
export const DRAFT_THEME = "rubric-draft";
export const THEME_FILES = ["theme.yaml", "palette.yaml", "pairing.yaml", "scale.yaml"] as const;

export type FontMode = "auto" | "built-in" | "files";
export type Ornaments = "none" | "subtle" | "rich";

export interface SiteTheme {
  slug: string;
  // As shown: `Imperial codex`.
  name: string;
  description: string;
  dir: string;
  palette: Palette;
  pairing: Pairing;
  scale: Scale;
  // The slices joined, in order.
  skin: string;
  slices: Record<string, string>;
}

type Raw = Record<string, unknown>;

const readYaml = (path: string): Raw => {
  const v = parse(readFileSync(path, "utf8")) as unknown;
  return v && typeof v === "object" && !Array.isArray(v) ? (v as Raw) : {};
};

// A piece's file with the theme's description where it gives none: the
// pieces' own are never shown.
function piece(dir: string, file: string, description: string): Raw {
  const path = join(dir, file);
  if (!existsSync(path)) throw new ThemeError(`no ${file}`);
  const raw = readYaml(path);
  return raw.description === undefined ? { ...raw, description } : raw;
}

// The slices of a theme folder, by file name.
export function readSlices(dir: string): Record<string, string> {
  const folder = join(dir, "slices");
  const out: Record<string, string> = {};
  for (const f of existsSync(folder) ? readdirSync(folder).sort() : []) {
    if (f.endsWith(".css")) out[f] = readFileSync(join(folder, f), "utf8");
  }
  return out;
}

// The skin: base first, then prose, then the parts by name.
export function joinSlices(slices: Record<string, string>): string {
  const rank = (f: string) => (f === "base.css" ? 0 : f === "prose.css" ? 1 : 2);
  return Object.keys(slices)
    .sort((a, b) => rank(a) - rank(b) || a.localeCompare(b))
    .map((f) => `/* ${f} */\n${slices[f]!.trimEnd()}\n`)
    .join("\n");
}

// One theme folder, read whole. Throws ThemeError for what does not parse.
export function readTheme(dir: string, slug: string): SiteTheme {
  if (!existsSync(join(dir, "theme.yaml"))) throw new ThemeError("no theme.yaml");
  const meta = readYaml(join(dir, "theme.yaml"));
  const name = typeof meta.name === "string" && meta.name.trim() ? meta.name.trim() : slug;
  const description = typeof meta.description === "string" ? meta.description.trim() : "";
  const slices = readSlices(dir);
  return {
    slug, name, description, dir, slices,
    palette: parsePalette(slug, piece(dir, "palette.yaml", description)),
    pairing: parsePairing(slug, piece(dir, "pairing.yaml", description)),
    scale: parseScale(slug, piece(dir, "scale.yaml", description)),
    skin: joinSlices(slices),
  };
}

// What a theme must pass to be drawn: the catalog's own checks, errors only.
export function themeProblems(t: SiteTheme, cat: Pick<Catalog, "slots">): string[] {
  const css = Object.fromEntries(Object.entries(t.slices).map(([f, text]) => [`slices/${f}`, text]));
  return [
    ...checkPalette(t.palette),
    ...checkPairing(t.pairing, join(t.dir, "fonts")),
    ...checkScale(t.scale),
    ...lint(cat as Catalog, css, [], { masks: true }),
  ].filter((p) => p.level === "error").map((p) => `${p.where.replace(/^(palettes|pairings|scales)\/[^.]+\.yaml/, (_, k: string) => `${k.slice(0, -1)}.yaml`)}: ${p.message}`);
}

// Every name a site's theme may not take: the catalog's themes, old names,
// pieces and skins, and the studio's own.
export function reservedNames(themeDir: string): Set<string> {
  const names = new Set<string>([DRAFT_THEME]);
  const keys = (file: string) => (existsSync(file) ? Object.keys(readYaml(file)) : []);
  for (const k of keys(join(themeDir, "themes.yaml"))) names.add(k);
  for (const k of keys(join(themeDir, "theme-aliases.yaml"))) names.add(k);
  for (const kind of ["palettes", "pairings", "scales"]) {
    const dir = join(themeDir, "themes", kind);
    for (const f of existsSync(dir) ? readdirSync(dir) : []) if (f.endsWith(".yaml")) names.add(f.slice(0, -5));
  }
  const skins = join(themeDir, "assets/css/skins");
  for (const f of existsSync(skins) ? readdirSync(skins) : []) if (f.endsWith(".css")) names.add(f.slice(0, -4));
  return names;
}

export const SLUG = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;

// The site's themes that pass, and what is wrong with any that do not.
export function readSiteThemes(root: string, themeDir: string): { themes: Record<string, SiteTheme>; problems: string[] } {
  const themes: Record<string, SiteTheme> = {};
  const problems: string[] = [];
  const folder = join(root, SITE_THEMES);
  if (!existsSync(folder)) return { themes, problems };
  const reserved = reservedNames(themeDir);
  const slots = (readYaml(join(themeDir, "catalog.yaml")).slots ?? []) as string[];
  for (const e of readdirSync(folder, { withFileTypes: true }).filter((e) => e.isDirectory()).sort((a, b) => a.name.localeCompare(b.name))) {
    const slug = e.name;
    const where = `themes/${slug}`;
    // Not one of ours: a Hugo theme a site keeps here (themesDir) has none.
    if (!existsSync(join(folder, slug, "theme.yaml"))) continue;
    if (!SLUG.test(slug)) {
      problems.push(`${where}: a theme's folder is one lowercase word, hyphens between`);
      continue;
    }
    if (reserved.has(slug)) {
      problems.push(`${where}: ${slug} is a name the catalog uses`);
      continue;
    }
    try {
      const t = readTheme(join(folder, slug), slug);
      const wrong = themeProblems(t, { slots });
      if (wrong.length) problems.push(`${where}: ${wrong[0]}`);
      else themes[slug] = t;
    } catch (err) {
      problems.push(`${where}: ${(err as Error).message}`);
    }
  }
  return { themes, problems };
}

export interface TreeFiles {
  // By path under .rubric/hugo/.
  text: Record<string, string>;
  // Font files, copied: path under .rubric/hugo/ to the file.
  copies: Record<string, string>;
}

// What Hugo needs for these themes, each drawn under its key: a kept one
// under its slug, the take being looked at under DRAFT_THEME. `fonts` is the
// theme's folder under static/fonts/ (a take's own, so takes never share one).
export function siteThemeFiles(themes: { as: string; theme: SiteTheme; fonts?: string }[]): TreeFiles {
  const text: Record<string, string> = {};
  const copies: Record<string, string> = {};
  const entries: Record<string, unknown> = {};
  for (const { as, theme: t, fonts = `custom/${as}` } of themes) {
    entries[as] = { description: t.description, palette: as, pairing: as, scale: as, skin: as };
    const pairing = { ...t.pairing, name: as };
    text[`data/palettes/${as}.yaml`] = `scheme: ${t.palette.scheme}\n`;
    text[`data/pairings/${as}.yaml`] = `preload: ${JSON.stringify(pairing.preload.map((f) => `${fonts}/${f}`))}\n`;
    text[`assets/css/palettes/${as}.css`] = paletteCss({ ...t.palette, name: as });
    text[`assets/css/pairings/${as}.css`] = pairingCss(pairing, `../fonts/${fonts}/`);
    text[`assets/css/scales/${as}.css`] = scaleCss({ ...t.scale, name: as });
    text[`assets/css/skins/${as}.css`] = `/* ${t.name}: a site's own theme (themes/${t.slug}/slices/). */\n${t.skin}`;
    for (const f of new Set(pairing.faces.map((x) => x.file))) copies[`static/fonts/${fonts}/${f}`] = join(t.dir, "fonts", f);
  }
  text["data/sitethemes.json"] = JSON.stringify(entries, null, 2) + "\n";
  return { text, copies };
}

// The kept themes' files, each under its slug: what a build draws.
export function keptThemeFiles(site: { themes: Record<string, SiteTheme> }): TreeFiles {
  return siteThemeFiles(Object.values(site.themes).map((t) => ({ as: t.slug, theme: t })));
}

// A kept theme: the take's files into themes/<slug>/. Never over one there.
export async function keepTheme(root: string, takeDir: string, slug: string): Promise<void> {
  const target = join(root, SITE_THEMES, slug);
  if (existsSync(target)) throw new Error(`themes/${slug} already exists`);
  await copyTree(takeDir, target, (rel) => rel === "theme.yaml" || THEME_FILES.includes(rel as never) || rel.startsWith("slices/") || rel.startsWith("fonts/"));
}

export async function copyTree(from: string, to: string, keep: (rel: string) => boolean = () => true): Promise<void> {
  for (const e of await readdir(from, { recursive: true, withFileTypes: true })) {
    if (!e.isFile()) continue;
    const src = join(e.parentPath, e.name);
    const rel = src.slice(from.length + 1).replaceAll("\\", "/");
    if (!keep(rel)) continue;
    await mkdir(join(to, rel, ".."), { recursive: true });
    await copyFile(src, join(to, rel));
  }
}

// The one word rubric.md names for a theme called `name`: lowercase, hyphens
// between words, never a name already taken (-2, -3 … added).
export function slugFor(name: string, taken: Set<string>): string {
  const words = name.toLowerCase().normalize("NFKD").replace(/[̀-ͯ]/g, "").split(/[^a-z0-9]+/).filter(Boolean);
  let base = "";
  for (const w of words) {
    const next = base ? `${base}-${w}` : w;
    if (next.length > 32) break;
    base = next;
  }
  if (!base || !/^[a-z]/.test(base)) base = base ? `theme-${base}` : "custom";
  let slug = base;
  for (let n = 2; taken.has(slug); n++) slug = `${base}-${n}`;
  return slug;
}

// Words that say nothing of the look.
const FILLER = new Set([
  "a", "an", "the", "and", "or", "but", "with", "without", "for", "of", "in", "on", "at", "to", "from", "by", "as", "into", "like", "than",
  "i", "me", "my", "we", "our", "you", "your", "it", "its", "this", "that", "these", "those", "is", "are", "be", "was", "were", "has", "have",
  "make", "made", "making", "want", "wants", "need", "needs", "please", "give", "create", "build", "design", "something", "some", "kind", "sort",
  "theme", "themes", "style", "styled", "look", "looks", "looking", "feel", "feeling", "vibe", "inspired", "based", "using", "use", "just",
  "very", "really", "quite", "bit", "little", "more", "less", "lot", "lots", "site", "website", "blog", "page", "pages", "web", "new",
  "colors", "color", "fonts", "font", "type", "headings", "heading", "text", "body", "all", "every", "should", "would", "could", "can", "will",
]);

// A short name from the brief's words, for when the model gives none: the
// first two or three words that say something, in sentence case. Never a
// prompt cut off mid-word.
export function themeName(words: string): string {
  const content = (words.match(/[\p{L}\p{N}][\p{L}\p{N}'-]*/gu) ?? [])
    .map((w) => w.toLowerCase().replace(/'s$/, ""))
    .filter((w) => !FILLER.has(w) && w.length > 1 && !/^\d+$/.test(w));
  const picked = [...new Set(content)].slice(0, 3);
  if (picked.length === 0) return "Custom theme";
  const name = picked.length === 3 && picked.join(" ").length > 28 ? picked.slice(0, 2).join(" ") : picked.join(" ");
  return name[0]!.toUpperCase() + name.slice(1);
}

// Whether a file is there and no larger than `cap` bytes.
export async function within(path: string, cap: number): Promise<boolean> {
  try {
    return (await stat(path)).size <= cap;
  } catch {
    return false;
  }
}

// rubric.md's text with its theme line naming `slug`: the line the scan takes
// as the theme line is replaced whole, its colons kept; with none, the line
// and a blank one go on top, under any front matter.
export function withThemeLine(text: string, slug: string, catalog: PartCatalog): string {
  const nl = text.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.split(/\r?\n/);
  const s = scan(text, catalog);
  const d = s.directives.find((x) => x.kind === "theme");
  if (d) {
    const colons = /^(\s*:{3,})/.exec(lines[d.line]!)?.[1] ?? ":::";
    lines[d.line] = `${colons} theme ${slug}`;
    return lines.join(nl);
  }
  const at = frontMatterEnd(lines);
  lines.splice(at, 0, `::: theme ${slug}`, ...(lines[at]?.trim() === "" || at >= lines.length ? [] : [""]));
  return lines.join(nl);
}

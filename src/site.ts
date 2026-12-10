// A Rubric site on disk: a folder with rubric.md at its root, the writer's
// pages in pages/, Hugo's content/ written from them, and Rubric's own state
// in .rubric/.

import { existsSync } from "node:fs";
import { readdir, readFile } from "node:fs/promises";
import { parse } from "yaml";
import { dirname, join, relative, resolve, sep } from "node:path";
import { loadCatalog, parseSkin, PIECES, resolveTheme, withMedia, withOwn, withSkin, type Catalog, type PageKind, type Skin, type ThemeAlias, type ThemeChoice } from "./core/index.ts";
import { readConfig, siteThemeDir } from "./hugo-config.ts";
import { readMedia, type MediaEntry } from "./media.ts";
import { readOwn, type Own } from "./parts.ts";
import { readSiteThemes, type SiteTheme } from "./site-themes.ts";

export interface Site {
  root: string;
  pages: string;
  content: string;
  cache: string;
  // Where Hugo serves files from at the site's root: the site's static/ first,
  // then the theme's. /images/walk.jpg is static/images/walk.jpg in either.
  static: string[];
  catalog: Catalog;
  // The skin the site's theme brings, whose additions are in the catalog.
  skin?: string;
  // The theme the site is drawn in: rubric.md's `::: theme` line when it has
  // one, else hugo.toml's, else Paper; an old name (theme-aliases.yaml) is
  // read as its theme. Its skin decides the catalog's parts.
  theme: string;
  // hugo.toml's theme with its swapped pieces, an old name read as its theme
  // and palette: what the site is drawn in when rubric.md names no theme.
  fallback: ThemeChoice;
  // The catalog's folder: themes.yaml, themes/ and previews/ are in it.
  themeDir: string;
  // [params.rubric] in hugo.toml, read once when the site is opened.
  params: Record<string, unknown>;
  // The site's own parts (parts/) and the finished drafts, which are in the
  // catalog too, and what was wrong with any that are not.
  own: Record<string, Own>;
  ownProblems: string[];
  // The altered pictures kept in static/media/, which the figure's media
  // setting lists.
  media: Record<string, MediaEntry>;
  // The catalog as catalog.yaml has it, without the skin's additions or the
  // site's parts: what a site's own drawing of a catalog part starts from.
  shared: Catalog;
  // The site's own themes (themes/), by slug: the theme line takes them.
  themes: Record<string, SiteTheme>;
}

// `theme` is the one rubric.md names, which comes before hugo.toml's. With
// `drafts: false`, no draft is among the site's parts: the site as published.
export async function openSite(root: string, theme?: string, drafts = true): Promise<Site> {
  const config = readConfig(root);
  const themeDir = siteThemeDir(root, config);
  const params = rubricParams(config);
  const aliases = await readAliases(themeDir);
  const fallback = resolveTheme({
    name: typeof params.theme === "string" ? params.theme : "paper",
    ...Object.fromEntries(PIECES.filter((p) => typeof params[p] === "string").map((p) => [p, params[p] as string])),
  }, aliases);
  const mine = readSiteThemes(root, themeDir);
  const skin = await skinned(themeDir, resolveTheme({ name: theme ?? fallback.name }, aliases).name!, aliases, Object.keys(mine.themes));
  const { own, problems } = readOwn(root, skin.catalog, skin.shared, themeDir, drafts);
  const media = readMedia(root);
  return {
    root,
    pages: join(root, "pages"),
    content: join(root, "content"),
    cache: join(root, ".rubric/cache.json"),
    static: [join(root, "static"), join(themeDir, "static")],
    ...skin,
    catalog: withMedia(withOwn(skin.catalog, Object.fromEntries(Object.entries(own).map(([n, o]) => [n, o.part]))), Object.keys(media.kept)),
    themeDir,
    params,
    fallback,
    own,
    ownProblems: [...problems, ...media.problems, ...mine.problems],
    media: media.kept,
    themes: mine.themes,
  };
}

// The catalog with the site's skin merged in: the skin of the theme the site
// names under [params.rubric] (themes.yaml), and every other skin known.
// The old theme names in the catalog (theme-aliases.yaml), if it has any.
async function readAliases(themeDir: string): Promise<Record<string, ThemeAlias>> {
  const file = join(themeDir, "theme-aliases.yaml");
  return existsSync(file) ? (parse(await readFile(file, "utf8")) ?? {}) as Record<string, ThemeAlias> : {};
}

// `own`: the site's own themes, which the theme line takes as it takes the catalog's.
async function skinned(themeDir: string, theme: string, aliases: Record<string, ThemeAlias>, own: string[] = []): Promise<{ catalog: Catalog; shared: Catalog; skin?: string; theme: string }> {
  const base = await loadCatalog(join(themeDir, "catalog.yaml"));
  const skins: Record<string, Skin> = {};
  const dir = join(themeDir, "skins");
  for (const f of existsSync(dir) ? (await readdir(dir)).sort() : []) {
    if (!f.endsWith(".yaml")) continue;
    const skin = parseSkin(await readFile(join(dir, f), "utf8"), base);
    skins[skin.name] = skin;
  }
  const themes = existsSync(join(themeDir, "themes.yaml")) ? (parse(await readFile(join(themeDir, "themes.yaml"), "utf8")) ?? {}) as Record<string, { skin?: string }> : {};
  const skin = themes[theme]?.skin;
  const active = skin && skins[skin] ? skin : undefined;
  const pieces = async (kind: string) => {
    const dir = join(themeDir, "themes", kind);
    return existsSync(dir) ? (await readdir(dir)).filter((f) => f.endsWith(".yaml")).map((f) => f.slice(0, -5)).sort() : [];
  };
  const names = Object.keys(themes).length
    ? { themes: [...Object.keys(themes), ...own], aliases, palette: await pieces("palettes"), pairing: await pieces("pairings"), scale: await pieces("scales") }
    : undefined;
  return { catalog: { ...withSkin(base, skins, active), ...(names ? { themes: names } : {}) }, shared: base, ...(active ? { skin: active } : {}), theme };
}

function rubricParams(config: string): Record<string, unknown> {
  try {
    const params = (Bun.TOML.parse(config) as { params?: { rubric?: unknown } }).params?.rubric;
    return typeof params === "object" && params !== null ? (params as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

// The nearest folder at or above `path` that holds rubric.md.
export function findSiteRoot(path: string): string | undefined {
  for (let dir = path; ; dir = dirname(dir)) {
    if (existsSync(join(dir, "rubric.md"))) return dir;
    if (dirname(dir) === dir) return undefined;
  }
}

// A page's path inside pages/, or undefined when the file is not a page.
// rubric.md, where the frame around every page is chosen, is "rubric.md".
export function pagePath(site: Site, file: string): string | undefined {
  if (resolve(file) === join(site.root, "rubric.md")) return "rubric.md";
  const rel = relative(site.pages, file);
  return rel.startsWith("..") || !rel.endsWith(".md") ? undefined : rel;
}

export function pageKind(rel: string): PageKind {
  if (rel === "rubric.md") return "site";
  if (rel === "_index.md") return "home";
  const parts = rel.split(sep);
  if (parts[0] === "posts") return "post";
  if (parts.length === 3 && parts[0] === "tags" && parts[2] === "_index.md") return "tag";
  return "page";
}

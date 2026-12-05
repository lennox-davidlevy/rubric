// The site's pages as the link check reads them (core/links.ts): each one's
// address, aliases, draft state and tags, from pages/ on disk or an open
// editor's text; and what in hugo.toml changes how Hugo makes addresses.

import { readdir, readFile } from "node:fs/promises";
import { join, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { tagSlugOf, type RoutePage } from "../core/links.ts";
import { readConfig } from "../hugo-config.ts";
import { pageKind, type Site } from "../site.ts";
import { fileExists } from "./files.ts";
import { pageUrl, parsePageMeta } from "./pages.ts";

// One page under pages/ (`file` absolute); none for rubric.md.
export function routePage(site: Site, file: string, text: string): RoutePage | undefined {
  const rel = relative(site.pages, file);
  if (rel.startsWith("..") || !rel.endsWith(".md")) return undefined;
  const kind = pageKind(rel);
  if (kind === "site") return undefined;
  const meta = parsePageMeta(file, text);
  return {
    rel: rel.split(sep).join("/"),
    uri: pathToFileURL(resolve(file)).href,
    url: pageUrl(rel, text),
    aliases: meta.aliases ?? [],
    draft: meta.draft,
    tags: kind === "post" ? meta.tags.map(tagSlugOf).filter(Boolean) : [],
  };
}

// Every page under pages/, an open one from its editor text.
export async function readRoutePages(site: Site, openText: (file: string) => string | undefined = () => undefined): Promise<RoutePage[]> {
  const rels = (await readdir(site.pages, { recursive: true }).catch(() => [] as string[])).filter((f) => f.endsWith(".md")).sort();
  const out: RoutePage[] = [];
  for (const rel of rels) {
    const file = resolve(join(site.pages, rel));
    const text = openText(file) ?? (await readFile(file, "utf8").catch(() => undefined));
    if (text === undefined) continue;
    const page = routePage(site, file, text);
    if (page) out.push(page);
  }
  return out;
}

// Settings in hugo.toml that change the addresses Hugo makes: with any, site
// addresses are not checked. And the taxonomies it names, `tags` and
// `categories` when it names none.
export function routeOptions(root: string): { unchecked: boolean; taxonomies: string[] } {
  let top: Record<string, unknown> = {};
  try {
    top = Bun.TOML.parse(readConfig(root)) as Record<string, unknown>;
  } catch {
    return { unchecked: true, taxonomies: [] };
  }
  const key = (name: string) => Object.keys(top).find((k) => k.toLowerCase() === name.toLowerCase());
  const set = (name: string) => {
    const k = key(name);
    return k !== undefined && top[k] !== false && top[k] !== undefined;
  };
  const unchecked = ["permalinks", "uglyURLs", "languages", "defaultContentLanguageInSubdir", "disablePathToLower"].some(set);
  const tax = key("taxonomies");
  const named = tax && top[tax] && typeof top[tax] === "object" ? Object.values(top[tax] as Record<string, unknown>).filter((v): v is string => typeof v === "string") : [];
  return { unchecked, taxonomies: named.length > 0 ? named : ["tags", "categories"] };
}

// Whether a static file answers `path` (a site address).
export function staticFile(site: Site): (path: string) => boolean {
  return (path) => fileExists(site, path);
}


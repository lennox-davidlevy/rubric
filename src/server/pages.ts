// A site's pages and tags, read fresh on each `rubric/pages` request (keeping
// nothing): every `.md` under `pages/`, taking an open document's unsaved
// editor text when open and reading the file otherwise.

import { readdir, readFile } from "node:fs/promises";
import { basename, join, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { parse } from "yaml";
import { lines as splitLines } from "../core/scan.ts";
import { pageKind, type Site } from "../site.ts";

export interface SitePage {
  uri: string;
  // The page's address on the site, as Hugo makes it.
  url: string;
  kind: "home" | "page" | "post" | "tag";
  title: string;
  date?: string;
  draft: boolean;
  tags?: string[];
}

export interface SiteTag {
  name: string;
  slug: string;
  count: number;
  // Present when `pages/tags/<slug>/_index.md` exists: kept out of `pages` and
  // sent with its tag instead.
  page?: SitePage;
}

export interface SitePages {
  site: string;
  pages: SitePage[];
  tags: SiteTag[];
}

export function tagSlug(name: string): string {
  return name.trim().toLowerCase().replace(/\s+/g, "-");
}

// Lists every `.md` under `site.pages`: home first, then pages by title, then
// posts newest first by date with undated posts last by title. Tag pages
// (`pages/tags/<slug>/_index.md`) get kind `"tag"` and are sent with their tag
// under `tags`, not among `pages`. `site` is the home page's title (when it
// has a front matter title or heading) or the site folder's name.
export async function listSitePages(
  site: Site,
  openText: (file: string) => string | undefined,
): Promise<SitePages> {
  const entries = (await readdir(site.pages, { recursive: true }).catch(() => [] as string[]))
    .filter((rel) => rel.endsWith(".md"));

  const pages: SitePage[] = [];
  const tagCounts = new Map<string, { name: string; count: number }>();
  const tagPages = new Map<string, SitePage>();
  let siteTitle: string | undefined;

  for (const rel of entries) {
    const full = resolve(join(site.pages, rel));
    const kind = pageKind(rel);
    if (kind === "site") continue;
    let text = openText(full);
    if (text === undefined) {
      try {
        text = await readFile(full, "utf8");
      } catch {
        continue;
      }
    }
    const meta = parsePageMeta(full, text);
    if (kind === "home" && meta.fromContent) {
      siteTitle = meta.title;
    }
    if (kind === "tag") {
      const slug = tagSlug(rel.split(sep)[1] ?? "");
      if (slug) {
        tagPages.set(slug, {
          uri: pathToFileURL(full).href,
          url: pageUrl(rel, text),
          kind: "tag",
          title: meta.title,
          draft: meta.draft,
        });
      }
      continue;
    }
    if (kind === "post" && meta.tags.length > 0) {
      for (const tag of meta.tags) {
        const slug = tagSlug(tag);
        if (!slug) continue;
        const prev = tagCounts.get(slug);
        if (prev) prev.count++;
        else tagCounts.set(slug, { name: tag, count: 1 });
      }
    }
    pages.push({
      uri: pathToFileURL(full).href,
      url: pageUrl(rel, text),
      kind,
      title: meta.title,
      ...(meta.date ? { date: meta.date } : {}),
      draft: meta.draft,
      ...(kind === "post" && meta.tags.length > 0 ? { tags: meta.tags } : {}),
    });
  }

  pages.sort(comparePages);

  const allSlugs = new Set([...tagCounts.keys(), ...tagPages.keys()]);
  const tags: SiteTag[] = [];
  for (const slug of allSlugs) {
    const counted = tagCounts.get(slug);
    const page = tagPages.get(slug);
    tags.push({
      name: counted?.name ?? page?.title ?? slug,
      slug,
      count: counted?.count ?? 0,
      ...(page ? { page } : {}),
    });
  }
  tags.sort((a, b) => a.name.localeCompare(b.name, "en", { sensitivity: "base" }) || a.slug.localeCompare(b.slug));

  return {
    site: siteTitle || basename(site.root),
    pages,
    tags,
  };
}

// The address Hugo gives a page, as near as the file says: its url or slug
// in the front matter, or its path, lowercased, with an index file standing
// for its folder.
export function pageUrl(rel: string, text: string): string {
  const fm = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? "";
  const field = (name: string) => new RegExp(`^${name}:\\s*["']?([^"'\\n]+?)["']?\\s*$`, "m").exec(fm)?.[1];
  const url = field("url");
  if (url) return url.startsWith("/") ? url : `/${url}`;
  const parts = rel.replace(/\\/g, "/").replace(/\.md$/, "").split("/");
  const last = parts.pop()!;
  if (last !== "_index" && last !== "index") parts.push(field("slug") ?? last);
  const path = parts.map((p) => p.toLowerCase().replace(/\s+/g, "-")).join("/");
  return path ? `/${path}/` : "/";
}

export interface PageMeta {
  title: string;
  // True when `title` came from front matter or a heading (not the file name fallback).
  fromContent: boolean;
  date?: string;
  draft: boolean;
  tags: string[];
  // Front matter `aliases`: more addresses Hugo answers for the page.
  aliases?: string[];
}

// Sitting 1's title rule: front matter `title`, else the first ATX heading
// outside front matter and code fences, else the file's name. Front matter
// that does not parse gives the file's name and no date.
export function parsePageMeta(file: string, text: string): PageMeta {
  const fallback = basename(file);
  const src = splitLines(text);
  const delim = src[0]?.trimEnd();
  let bodyStart = 0;
  let fmTitle: string | undefined;
  let emptyFmTitle = false;
  let date: string | undefined;
  let draft = false;
  let tags: string[] = [];
  let aliases: string[] = [];

  if (delim === "---" || delim === "+++") {
    let end = -1;
    for (let i = 1; i < src.length; i++) {
      const trimmed = src[i]!.trimEnd();
      if (trimmed === delim || (delim === "---" && trimmed === "...")) {
        end = i;
        break;
      }
    }
    if (end === -1) {
      return { title: fallback, fromContent: false, draft: false, tags: [] };
    }
    bodyStart = end + 1;
    const raw = src.slice(1, end).join("\n");
    let data: unknown;
    try {
      data = delim === "---" ? parse(raw) : Bun.TOML.parse(raw);
      if (data !== null && data !== undefined && (typeof data !== "object" || Array.isArray(data))) {
        return { title: fallback, fromContent: false, draft: false, tags: [] };
      }
    } catch {
      return { title: fallback, fromContent: false, draft: false, tags: [] };
    }
    if (data && typeof data === "object") {
      const rec = data as Record<string, unknown>;
      if (typeof rec.title === "string") {
        if (rec.title.trim()) fmTitle = rec.title.trim();
        else emptyFmTitle = true;
      }
      date = formatDate(rec.date);
      draft = rec.draft === true;
      tags = parseTags(rec.tags);
      if (Array.isArray(rec.aliases)) aliases = rec.aliases.filter((a): a is string => typeof a === "string" && a.trim() !== "").map((a) => a.trim());
    }
  }

  const more = aliases.length > 0 ? { aliases } : {};
  if (fmTitle) {
    return { title: fmTitle, fromContent: true, ...(date ? { date } : {}), draft, tags, ...more };
  }
  if (emptyFmTitle) {
    return { title: "Untitled", fromContent: false, ...(date ? { date } : {}), draft, tags, ...more };
  }

  const heading = firstHeading(src, bodyStart);
  if (heading) {
    return { title: heading, fromContent: true, ...(date ? { date } : {}), draft, tags, ...more };
  }
  return { title: fallback, fromContent: false, ...(date ? { date } : {}), draft, tags, ...more };
}

function parseTags(v: unknown): string[] {
  if (!Array.isArray(v)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of v) {
    if (typeof item !== "string" && typeof item !== "number") continue;
    const trimmed = String(item).trim();
    const slug = tagSlug(trimmed);
    if (!trimmed || !slug || seen.has(slug)) continue;
    seen.add(slug);
    out.push(trimmed);
  }
  return out;
}

function formatDate(v: unknown): string | undefined {
  if (typeof v === "string") {
    const m = v.trim().match(/^(\d{4}-\d{2}-\d{2})(?:$|[T\s])/);
    return m ? m[1] : undefined;
  }
  if (v instanceof Date && !Number.isNaN(v.getTime())) {
    return v.toISOString().slice(0, 10);
  }
  return undefined;
}

function firstHeading(src: string[], from: number): string | undefined {
  let fence = false;
  for (let i = from; i < src.length; i++) {
    const t = src[i]!.trimStart();
    if (t.startsWith("```") || t.startsWith("~~~")) {
      fence = !fence;
      continue;
    }
    if (fence) continue;
    let n = 0;
    while (n < t.length && t[n] === "#") n++;
    if (n >= 1 && n <= 6 && (t[n] === " " || t[n] === "\t")) {
      const words = t.slice(n).trim().replace(/#+$/, "").trim();
      if (words) return words;
    }
  }
  return undefined;
}

const KIND_ORDER: Record<SitePage["kind"], number> = { home: 0, page: 1, post: 2, tag: 3 };

function comparePages(a: SitePage, b: SitePage): number {
  const ko = KIND_ORDER[a.kind] - KIND_ORDER[b.kind];
  if (ko !== 0) return ko;
  if (a.kind === "post") {
    if (a.date && b.date && a.date !== b.date) {
      return b.date.localeCompare(a.date);
    }
    if (a.date && !b.date) return -1;
    if (!a.date && b.date) return 1;
  }
  return a.title.localeCompare(b.title, "en", { sensitivity: "base" }) || a.uri.localeCompare(b.uri);
}

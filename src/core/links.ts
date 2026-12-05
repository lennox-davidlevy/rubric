// Links in the writing: where each Markdown link's address is, what kind of
// address it is, and whether the site will have a page or file there. Shared
// by the editor's notes (server/workspace.ts) and Publish (build.ts), so both
// say the same thing about the same link.
//
// Zero false positives over catching everything: relative paths, other
// schemes, fragments and raw HTML are never checked.

import type { Catalog } from "./catalog.ts";
import type { Diagnostic } from "./diagnostic.ts";
import { lines as splitLines, scan } from "./scan.ts";
import { familyOf } from "./scope.ts";

// A link's address on a line: `start`..`end` covers the destination only
// (inside `<…>` when it is written that way).
export interface LinkRef {
  line: number;
  start: number;
  end: number;
  url: string;
}

const DIRECTIVE = /^\s*:{3,}/;
const REFERENCE = /^ {0,3}\[([^\]^][^\]]*)\]:[ \t]*(?:<([^>\n]*)>|(\S+))/;

// Inline code spans on one line, blanked to spaces so offsets stay.
function maskCode(line: string): string {
  let out = line;
  let i = 0;
  while (i < line.length) {
    if (line[i] !== "`") {
      i++;
      continue;
    }
    let n = 0;
    while (line[i + n] === "`") n++;
    let j = i + n;
    let close = -1;
    while (j < line.length) {
      if (line[j] === "`") {
        let m = 0;
        while (line[j + m] === "`") m++;
        if (m === n) {
          close = j;
          break;
        }
        j += m;
      } else j++;
    }
    if (close === -1) {
      i += n;
      continue;
    }
    out = out.slice(0, i) + " ".repeat(close + n - i) + out.slice(close + n);
    i = close + n;
  }
  return out;
}

function escaped(line: string, at: number): boolean {
  let n = 0;
  for (let k = at - 1; k >= 0 && line[k] === "\\"; k--) n++;
  return n % 2 === 1;
}

// The `]` closing the `[` at `open`, counting nested brackets.
function closeBracket(line: string, open: number): number {
  let depth = 0;
  for (let k = open; k < line.length; k++) {
    if (escaped(line, k)) continue;
    if (line[k] === "[") depth++;
    else if (line[k] === "]" && --depth === 0) return k;
  }
  return -1;
}

// The destination after `(` at `from`, and where the link ends; undefined when it is no link.
function destination(line: string, from: number): { start: number; end: number; after: number } | undefined {
  let k = from;
  while (line[k] === " " || line[k] === "\t") k++;
  let start: number;
  let end: number;
  if (line[k] === "<") {
    start = k + 1;
    end = start;
    while (end < line.length && line[end] !== ">" && line[end] !== "<") end++;
    if (line[end] !== ">") return undefined;
    k = end + 1;
  } else {
    start = k;
    let depth = 0;
    while (k < line.length) {
      const c = line[k]!;
      if (c === "\\") {
        k += 2;
        continue;
      }
      if (c === " " || c === "\t") break;
      if (c === "(") depth++;
      else if (c === ")") {
        if (depth === 0) break;
        depth--;
      }
      k++;
    }
    end = Math.min(k, line.length);
    if (end === start) return undefined;
  }
  while (line[k] === " " || line[k] === "\t") k++;
  const quote = line[k];
  if (quote === '"' || quote === "'" || quote === "(") {
    const shut = quote === "(" ? ")" : quote;
    const q = line.indexOf(shut, k + 1);
    if (q === -1) return undefined;
    k = q + 1;
    while (line[k] === " " || line[k] === "\t") k++;
  }
  if (line[k] !== ")") return undefined;
  return { start, end, after: k + 1 };
}

// Every Markdown link's address, outside `code` (front matter and fenced
// code, as scan() gives them), directive lines, inline code and pictures.
export function scanLinks(text: string, code: Set<number>): LinkRef[] {
  const out: LinkRef[] = [];
  splitLines(text).forEach((raw, line) => {
    if (code.has(line) || DIRECTIVE.test(raw)) return;
    const ref = REFERENCE.exec(raw);
    if (ref) {
      const url = ref[2] ?? ref[3]!;
      const start = raw.indexOf(ref[2] !== undefined ? `<${url}>` : url, ref[0].indexOf("]:")) + (ref[2] !== undefined ? 1 : 0);
      if (url) out.push({ line, start, end: start + url.length, url });
      return;
    }
    const masked = maskCode(raw);
    let i = 0;
    while (i < masked.length) {
      const open = masked.indexOf("[", i);
      if (open === -1) break;
      if (escaped(masked, open)) {
        i = open + 1;
        continue;
      }
      const close = closeBracket(masked, open);
      if (close === -1 || masked[close + 1] !== "(") {
        i = open + 1;
        continue;
      }
      const dest = destination(masked, close + 2);
      if (!dest) {
        i = open + 1;
        continue;
      }
      const picture = open > 0 && masked[open - 1] === "!" && !escaped(masked, open - 1);
      if (!picture) out.push({ line, start: dest.start, end: dest.end, url: masked.slice(dest.start, dest.end) });
      i = dest.after;
    }
  });
  return out;
}

// Top-level domains that are never also a file's extension: an address
// ending in one with no scheme is a site somewhere else, not a file here.
const TLDS = new Set(
  "com org net io co dev ai app me xyz info blog site page edu gov uk us ca de fr nl eu au nz jp in social so fm tv gg ly to is".split(" "),
);
const HOST = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/i;

export type LinkKind = { kind: "skip" } | { kind: "site"; path: string } | { kind: "bare-domain"; fixed: string };

export function classifyLink(url: string): LinkKind {
  const u = url.trim();
  if (!u || u.startsWith("#") || u.startsWith("//")) return { kind: "skip" };
  if (/^[a-z][a-z0-9+.-]*:/i.test(u)) return { kind: "skip" };
  if (u.startsWith("/")) return { kind: "site", path: u };
  const host = u.split(/[/?#]/)[0]!;
  if (HOST.test(host)) {
    const lower = host.toLowerCase();
    if (lower.startsWith("www.") || TLDS.has(lower.slice(lower.lastIndexOf(".") + 1))) return { kind: "bare-domain", fixed: `https://${u}` };
  }
  return { kind: "skip" };
}

// A site address as compared: no query or fragment, decoded, lowercase, one
// leading `/`, and a trailing `/` unless its last segment has an extension.
export function normPath(address: string): string {
  let path = address.replace(/[?#].*$/, "");
  try {
    path = decodeURIComponent(path);
  } catch {
    // Kept as written.
  }
  path = `/${path.toLowerCase()}`.replace(/\/{2,}/g, "/");
  const last = path.slice(path.lastIndexOf("/") + 1);
  return last && !last.includes(".") ? `${path}/` : path;
}

// One page of the site, as the route table needs it.
export interface RoutePage {
  // Its file under pages/, with `/` between folders.
  rel: string;
  uri: string;
  url: string;
  aliases: string[];
  draft: boolean;
  // A post's tags, as slugs.
  tags: string[];
}

// The addresses a build of the site will have, beside its static files.
export interface Routes {
  pages: Map<string, { draft: boolean; uri: string }>;
  // Each first folder under pages/ that holds a page (`posts`, `tags`, `notes`).
  sections: Set<string>;
  // Tags with a page: one a post carries, or a tag page.
  tags: Set<string>;
  // Taxonomies whose addresses are not checked.
  loose: string[];
  // Site addresses are not checked at all (hugo.toml changes how they are made).
  unchecked: boolean;
}

export function tagSlugOf(name: string): string {
  return name.trim().toLowerCase().replace(/\s+/g, "-");
}

// The table from the site's pages. `publish`: drafts are left out, as a build
// leaves them out, except `include`, a uri published as though it were none.
export function makeRoutes(
  pages: readonly RoutePage[],
  opts: { publish: boolean; include?: string; unchecked?: boolean; taxonomies?: string[] },
): Routes {
  const routes: Routes = {
    pages: new Map(),
    sections: new Set(),
    tags: new Set(),
    loose: (opts.taxonomies ?? ["tags", "categories"]).filter((t) => t !== "tags"),
    unchecked: opts.unchecked ?? false,
  };
  for (const p of pages) {
    const draft = p.draft && p.uri !== opts.include;
    if (opts.publish && draft) continue;
    for (const url of [p.url, ...p.aliases]) routes.pages.set(normPath(url), { draft, uri: p.uri });
    const parts = p.rel.split("/");
    if (parts.length > 1) routes.sections.add(parts[0]!.toLowerCase());
    if (parts.length === 3 && parts[0] === "tags" && parts[2] === "_index.md") routes.tags.add(tagSlugOf(parts[1]!));
    for (const t of p.tags) routes.tags.add(t);
  }
  if (routes.tags.size > 0) routes.sections.add("tags");
  return routes;
}

// Whether the site will answer `address` (a site address, `/…`). `hasFile`
// says whether a static file is at a path.
export function accepts(routes: Routes, address: string, hasFile: (path: string) => boolean): boolean {
  if (routes.unchecked) return true;
  const path = normPath(address);
  const plain = address.replace(/[?#].*$/, "");
  if (hasFile(plain) || hasFile(path) || (path.endsWith("/") && hasFile(`${path}index.html`))) return true;
  if (path === "/sitemap.xml" || path === "/robots.txt") return true;
  // A list page's feed and its further pages are there when the list is.
  const list = path.replace(/(?:index\.xml|page\/\d+\/)$/, "");
  const segs = list.split("/").filter(Boolean);
  if (segs.length > 0 && routes.loose.includes(segs[0]!)) return true;
  const known = (p: string) =>
    p === "/" ||
    routes.pages.has(p) ||
    (segs.length === 1 && routes.sections.has(segs[0]!)) ||
    (segs.length === 2 && segs[0] === "tags" && routes.tags.has(segs[1]!));
  if (known(list) || routes.pages.has(path)) return true;
  // `/v1.2` for the page at /v1.2/.
  return !path.endsWith("/") && routes.pages.has(`${path}/`);
}

// The lines of `rubric.md` inside a header's block (the header or a part
// drawn in its place).
export function headerLines(text: string, catalog: Catalog): Set<number> {
  const out = new Set<number>();
  for (const d of scan(text, catalog).directives) {
    const part = d.plain?.part;
    if (!part || d.close === undefined || familyOf(catalog, part) !== "header") continue;
    for (let l = d.line + 1; l < d.close; l++) out.add(l);
  }
  return out;
}

export interface LinkCheck {
  routes: Routes;
  hasFile: (path: string) => boolean;
  // The linking document is itself a draft: links to drafts are not noted.
  draft: boolean;
  // rubric.md's header lines: a link to a draft there is left out when
  // published, so is never noted; when `publish`, no site link there is.
  header?: Set<number>;
  publish?: boolean;
}

// What is wrong with the links in `text`: a site address with nothing there,
// one to a draft, and an address missing its `https://`.
export function linkProblems(text: string, code: Set<number>, check: LinkCheck): Diagnostic[] {
  const out: Diagnostic[] = [];
  for (const ref of scanLinks(text, code)) {
    const kind = classifyLink(ref.url);
    const at = { line: ref.line, start: ref.start, end: ref.end };
    if (kind.kind === "bare-domain") {
      out.push({ ...at, code: "bare-domain", message: "missing https://" });
      continue;
    }
    if (kind.kind !== "site") continue;
    const inHeader = check.header?.has(ref.line) ?? false;
    if (inHeader && check.publish) continue;
    if (!accepts(check.routes, kind.path, check.hasFile)) {
      out.push({ ...at, code: "broken-link", message: `no page at ${kind.path}` });
      continue;
    }
    const p = normPath(kind.path);
    const page = check.routes.pages.get(p) ?? (!p.endsWith("/") ? check.routes.pages.get(`${p}/`) : undefined);
    if (page?.draft && !check.draft && !inHeader) out.push({ ...at, code: "draft-link", message: `${kind.path} is a draft` });
  }
  return out;
}

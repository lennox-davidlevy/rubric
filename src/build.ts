// A site's pages into Hugo's content, from the cache alone, and the finished
// site into a folder with the pinned Hugo.
//
// Words lines that are not cached stay as text until an editor with the
// server open resolves them. A build writes its pages and parts under
// .rubric/publish/, never into content/ or .rubric/hugo/, which a running
// preview owns.

import { existsSync, statSync } from "node:fs";
import { mkdir, readdir, readFile, rm, stat, writeFile } from "node:fs/promises";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { accepts, Cache, classifyLink, dropHeaderLinks, frame, FRAME_PAGE, framePage, headerLines, linkProblems, makeRoutes, preprocess, scan, writeWhole, type Routes } from "./core/index.ts";
import { hugoSiteArgs, PUBLISH_DIR, readConfig, siteAddress } from "./hugo-config.ts";
import { ensureHugo } from "./hugo.ts";
import { HUGO_TREE, writeHugoTree } from "./parts.ts";
import { backfillWebm } from "./media.ts";
import { adoptTheme, keptThemeFiles } from "./site-themes.ts";
import { parsePageMeta } from "./server/pages.ts";
import { readRoutePages, routeOptions, staticFile } from "./server/routes.ts";
import { PREVIEW_DIR } from "./server/library.ts";
import { SAMPLE_DIR } from "./server/sample.ts";
import { openSite, pageKind, type Site } from "./site.ts";

// Where what a build finds goes: a page's mistakes, words not resolved yet.
export type Say = (line: string) => void;

// At the root of every folder Rubric builds, so a later build knows the
// folder is its own to clean. It holds this line and nothing else: the
// folder is uploaded as it is.
export const MARKER = ".rubric-built";
export const MARKER_LINE = "Built by Rubric.\n";
// When and where the site was last published.
export const PUBLISHED = ".rubric/published.json";

// A page that will be published with a mistake or an unresolved words line.
export interface PageProblem {
  uri: string;
  title: string;
}

export interface Built {
  out: string;
  at: string;
  hash: string;
  problems: PageProblem[];
}

export type BuildFailed = { error: string; refused?: true };

// The site's last Vercel deployment.
export interface VercelPublished {
  at: string;
  url: string;
  project: string;
  hash?: string;
}

// .rubric/published.json: the last folder publish, and the last Vercel one.
export interface PublishedRecord {
  at?: string;
  out?: string;
  hash?: string;
  vercel?: VercelPublished;
}

interface Drawn {
  rel: string;
  content: string;
  draft: boolean;
  problem?: PageProblem;
}

// What a build will have at each address: the site's pages less its drafts
// (but `include`, a file published as though it were none).
interface Published {
  routes: Routes;
  hasFile: (path: string) => boolean;
}

async function published(site: Site, include?: string): Promise<Published> {
  const pages = await readRoutePages(site);
  const routes = makeRoutes(pages, { publish: true, ...(include ? { include: pathToFileURL(include).href } : {}), ...routeOptions(site.root) });
  return { routes, hasFile: staticFile(site) };
}

// A header link whose target the build has: an address elsewhere, or one the build answers.
function keepLink(p: Published): (url: string) => boolean {
  return (url) => {
    const k = classifyLink(url);
    return k.kind !== "site" || accepts(p.routes, k.path, p.hasFile);
  };
}

// rubric.md's frame as published, and whether it has a problem: a mistake,
// words not resolved yet, or a link with nothing there.
async function drawFrame(site: Site, cache: Cache, p: Published, say: Say): Promise<{ page: string; problem?: PageProblem }> {
  const file = join(site.root, "rubric.md");
  const text = await readFile(file, "utf8").catch(() => "");
  const { entries, output } = frame(text, site.catalog, cache.resolver(site.catalog, "site"));
  const links = linkProblems(text, scan(text, site.catalog).code, { ...p, draft: false, header: headerLines(text, site.catalog), publish: true });
  for (const d of [...output.diagnostics, ...links]) say(`rubric.md:${d.line + 1}:${d.start + 1}: ${d.code}: ${d.message}`);
  const unresolved = output.entries.filter((e) => e.reason === "unresolved");
  for (const e of unresolved) say(`rubric.md:${e.line + 1}: words, not resolved yet: "${e.words}"`);
  // With the theme line's theme, which the layout draws the site in.
  const page = framePage(dropHeaderLinks(entries, keepLink(p)), output.theme);
  const problem = output.diagnostics.length > 0 || unresolved.length > 0 || links.length > 0;
  return { page, ...(problem ? { problem: { uri: pathToFileURL(file).href, title: "Rubric" } } : {}) };
}

// One page as Hugo gets it, what is wrong with it said, and whether it is a
// problem worth listing: drafts are not published, so are never listed.
// `include`: the page at this file is published as though it were no draft.
async function drawPage(site: Site, cache: Cache, rel: string, say: Say, p: Published, include?: string): Promise<Drawn | undefined> {
  const file = join(site.pages, rel);
  const text = await readFile(file, "utf8").catch(() => undefined);
  if (text === undefined) return undefined;
  const out = preprocess(text, site.catalog, cache.resolver(site.catalog, pageKind(rel)));
  for (const d of out.diagnostics) say(`${join("pages", rel)}:${d.line + 1}:${d.start + 1}: ${d.code}: ${d.message}`);
  const unresolved = out.entries.filter((e) => e.reason === "unresolved");
  for (const e of unresolved) say(`${join("pages", rel)}:${e.line + 1}: words, not resolved yet: "${e.words}"`);
  const meta = parsePageMeta(file, text);
  const draft = meta.draft && resolve(file) !== include;
  const links = draft ? [] : linkProblems(text, scan(text, site.catalog).code, { ...p, draft: false });
  for (const d of links) say(`${join("pages", rel)}:${d.line + 1}:${d.start + 1}: ${d.code}: ${d.message}`);
  const problem = !draft && (out.diagnostics.length > 0 || unresolved.length > 0 || links.length > 0);
  return { rel, content: out.content, draft, ...(problem ? { problem: { uri: pathToFileURL(file).href, title: meta.title } } : {}) };
}

async function pageFiles(site: Site): Promise<string[]> {
  return (await readdir(site.pages, { recursive: true }).catch(() => [] as string[])).filter((f) => f.endsWith(".md")).sort();
}

// The pages that will be published with a problem, without writing anything.
export async function pageProblems(site: Site, cache: Cache): Promise<PageProblem[]> {
  return (await publishOutline(site, cache)).problems;
}

// What a publish would take: the posts and pages that go (the home page and
// tag pages not counted), the drafts left out, the pages with a problem, and a
// digest of every file that affects the published site, and when the newest
// of those files last changed (ms since 1970).
// `include`: this file goes though it is a draft.
export interface Outline {
  posts: number;
  pages: number;
  drafts: number;
  problems: PageProblem[];
  hash: string;
  newest: number;
}

async function mtime(path: string): Promise<number> {
  return (await stat(path).catch(() => undefined))?.mtimeMs ?? 0;
}

async function hashFolder(hasher: Bun.CryptoHasher, root: string, folder: string, outline: Outline): Promise<void> {
  const dir = join(root, folder);
  const entries = (await readdir(dir, { recursive: true, withFileTypes: true }).catch(() => [])).filter((e) => e.isFile());
  const paths = entries.map((e) => relative(dir, join(e.parentPath, e.name)).replaceAll("\\", "/")).sort();
  for (const rel of paths) {
    const bytes = await readFile(join(dir, rel)).catch(() => undefined);
    if (!bytes) continue;
    outline.newest = Math.max(outline.newest, await mtime(join(dir, rel)));
    hasher.update(`${folder}/${rel}\0`);
    hasher.update(bytes);
    hasher.update("\0");
  }
}

// Whether a destination published at `recorded` is behind the site now. A
// record written before publishes kept a digest has only its time: then any
// published file changed since counts.
export function hasUnpublishedChanges(recorded: { at?: string; hash?: string } | undefined, now: Pick<Outline, "hash" | "newest">): boolean {
  if (!recorded?.at) return false;
  if (recorded.hash) return recorded.hash !== now.hash;
  const at = Date.parse(recorded.at);
  return Number.isFinite(at) && now.newest > at;
}

export async function publishOutline(site: Site, cache: Cache, include?: string): Promise<Outline> {
  const outline: Outline = { posts: 0, pages: 0, drafts: 0, problems: [], hash: "", newest: Math.max(await mtime(join(site.root, "hugo.toml")), await mtime(join(site.root, "rubric.md"))) };
  const hasher = new Bun.CryptoHasher("sha1");
  hasher.update(`hugo.toml\0${readConfig(site.root)}\0`);
  const p = await published(site, include);
  const framed = await drawFrame(site, cache, p, () => {});
  hasher.update(`rubric.md\0${framed.page}\0`);
  if (framed.problem) outline.problems.push(framed.problem);
  for (const rel of await pageFiles(site)) {
    const drawn = await drawPage(site, cache, rel, () => {}, p, include);
    if (!drawn) continue;
    if (drawn.problem) outline.problems.push(drawn.problem);
    const kind = pageKind(rel);
    if (drawn.draft) {
      outline.drafts++;
    } else {
      hasher.update(`pages/${rel.replaceAll("\\", "/")}\0${drawn.content}\0`);
      outline.newest = Math.max(outline.newest, await mtime(join(site.pages, rel)));
      if (kind === "post") outline.posts++;
      else if (kind === "page") outline.pages++;
    }
  }
  await hashFolder(hasher, site.root, "parts", outline);
  await hashFolder(hasher, site.root, "themes", outline);
  await hashFolder(hasher, site.root, "static", outline);
  outline.hash = hasher.digest("hex");
  return outline;
}

// rubric.md's frame as published, into the page Hugo reads but never publishes.
async function writeFrame(site: Site, cache: Cache, content: string, p: Published, say: Say): Promise<PageProblem | undefined> {
  const framed = await drawFrame(site, cache, p, say);
  await mkdir(dirname(join(content, FRAME_PAGE)), { recursive: true });
  await writeFile(join(content, FRAME_PAGE), framed.page);
  return framed.problem;
}

// Writes every page into `content` (content/ unless named) and the site's
// own parts into `tree` (under the site), rewriting in place and removing
// only pages that are gone: deleting the folder itself would leave a running
// `hugo server` watching nothing. Gives the pages with problems.
export async function writeContent(site: Site, cache: Cache, say: Say = console.log, content = site.content, tree = HUGO_TREE): Promise<PageProblem[]> {
  // Kept videos from before the VP9 copy get one, for the media data to list.
  await backfillWebm(site.root);
  // The site's own parts, where Hugo looks for them.
  await writeHugoTree(site.root, site.own, true, tree, [], keptThemeFiles(site));
  for (const p of site.ownProblems) say(`left out: ${p}`);
  const files = await pageFiles(site);
  const p = await published(site);
  const problems: PageProblem[] = [];
  const framed = await writeFrame(site, cache, content, p, say);
  if (framed) problems.push(framed);
  for (const rel of files) {
    const drawn = await drawPage(site, cache, rel, say, p);
    if (!drawn) continue;
    await mkdir(dirname(join(content, rel)), { recursive: true });
    await writeFile(join(content, rel), drawn.content);
    if (drawn.problem) problems.push(drawn.problem);
  }
  const keep = new Set([...files, FRAME_PAGE]);
  const existing = await readdir(content, { recursive: true }).catch(() => [] as string[]);
  for (const f of existing) if (f.endsWith(".md") && !keep.has(f)) await rm(join(content, f));
  // The sample post a running server drew, picture and all, is never published;
  // a page of the writer's at its address is.
  for (const dir of [SAMPLE_DIR, PREVIEW_DIR]) if (![...keep].some((f) => f.startsWith(`${dir}/`))) await rm(join(content, dir), { recursive: true, force: true });
  return problems;
}

// Hugo's keys are any case; a hugo.toml that does not parse is Hugo's to report.
function ownsRelativeURLs(root: string): boolean {
  try {
    return Object.keys(Bun.TOML.parse(readConfig(root))).some((k) => k.toLowerCase() === "relativeurls");
  } catch {
    return false;
  }
}

// Why a build may not go to `out`, or undefined when it may: the site's own
// folder or one holding it, and a folder with something in it that Rubric
// did not build. <site>/public is always Rubric's. Hidden folders do not
// count: Hugo's clean keeps them, so a repository's .git is never lost and a
// fresh clone is a folder to publish into.
export async function refusal(root: string, out: string): Promise<string | undefined> {
  const holds = relative(out, root);
  if (holds === "" || (!holds.startsWith("..") && !isAbsolute(holds))) return `holds the site: ${out}`;
  if (out === join(root, "public") || !existsSync(out)) return undefined;
  if (!statSync(out).isDirectory()) return `not a folder: ${out}`;
  if (existsSync(join(out, MARKER))) return undefined;
  const kept = (e: { name: string; isDirectory(): boolean }) => e.name.startsWith(".") && e.isDirectory();
  return (await readdir(out, { withFileTypes: true })).some((e) => !kept(e)) ? `not empty and not built by Rubric: ${out}` : undefined;
}

// A link Hugo made relative from an address with a path comes out with the
// path in it again (`./blog/css/` for /blog/css/), at any depth. Takes the
// path back out of the URL attributes of every tag, and nowhere else.
export function dropAddressPath(html: string, path: string): string {
  const seg = path.replace(/^\/+|\/+$/g, "");
  if (!seg) return html;
  const doubled = new RegExp(`^((?:\\.\\./)+|\\./)${seg.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?:/|(?=[?#]|$))`);
  const fix = (url: string) => url.replace(doubled, "$1");
  const value = (name: string, v: string) => name.toLowerCase() === "srcset"
    ? v.split(",").map((c) => c.replace(/^(\s*)(\S+)/, (_, s: string, u: string) => s + fix(u))).join(",")
    : fix(v);
  return html.replace(/<[a-zA-Z][^<>]*>/g, (tag) =>
    tag.replace(/(\s(href|src|srcset|poster|action)=)(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/gi, (_, lead: string, name: string, dq?: string, sq?: string, bare?: string) =>
      dq !== undefined ? `${lead}"${value(name, dq)}"` : sq !== undefined ? `${lead}'${value(name, sq)}'` : `${lead}${value(name, bare!)}`));
}

async function htmlFiles(dir: string): Promise<string[]> {
  return (await readdir(dir, { recursive: true })).filter((f) => f.endsWith(".html")).map((f) => join(dir, f));
}

// After Hugo, for a site that links relatively: the address's path out of
// every page's links, and the 404 page, served at any missing address,
// resolving its links from the site's root. Hugo turns a <base> written in
// the layout into "./", so it is added here.
async function settleLinks(out: string, address: string | null): Promise<void> {
  const path = address ? new URL(address).pathname.replace(/\/*$/, "/") : "/";
  if (path !== "/") {
    for (const file of await htmlFiles(out)) {
      const html = await readFile(file, "utf8");
      const fixed = dropAddressPath(html, path);
      if (fixed !== html) await writeFile(file, fixed);
    }
  }
  const missing = join(out, "404.html");
  if (!existsSync(missing)) return;
  const html = await readFile(missing, "utf8");
  await writeFile(missing, html.replace(/<head(\s[^>]*)?>/i, (head) => `${head}<base href="${path}">`));
}

// The site, ready to publish, in `out` (<site>/public unless named), built
// from `cache` (the cache file unless given) with no draft in it. With
// `record: false`, not written down as the site's folder publish.
export async function buildSite(given: Site, opts: { out?: string; cache?: Cache; say?: Say; record?: boolean } = {}): Promise<Built | BuildFailed> {
  const say = opts.say ?? console.log;
  const root = given.root;
  const out = resolve(opts.out ?? join(root, "public"));
  const refused = await refusal(root, out);
  if (refused) return { error: refused, refused: true };
  let site = await openSite(root, given.theme, false);
  // A theme from the shared shelf the line names: the site's own from now on.
  if (site.themes[site.theme]?.shelf && (await adoptTheme(root, site.theme))) site = await openSite(root, given.theme, false);
  const cache = opts.cache ?? (await Cache.load(site.cache));
  // What goes, taken before it is built: a save during the build is not in it.
  const { hash } = await publishOutline(site, cache);
  const content = join(root, PUBLISH_DIR, "content");
  await rm(content, { recursive: true, force: true });
  const problems = await writeContent(site, cache, say, content, `${PUBLISH_DIR}/hugo`);
  const hugo = await ensureHugo();
  if ("error" in hugo) return hugo;
  const address = siteAddress(readConfig(root));
  // Links relative to each page, so the folder works wherever it is put: in
  // a folder of a host, under a path, or opened from disk. The site's own
  // hugo.toml decides when it says.
  const owns = ownsRelativeURLs(root);
  const proc = Bun.spawn([hugo.path, ...(await hugoSiteArgs(root, { address: address !== null })), "--minify", "--cleanDestinationDir", "-d", out], {
    stdout: "ignore",
    stderr: "pipe",
    env: { ...process.env, ...(owns ? {} : { HUGO_RELATIVEURLS: "true" }) },
  });
  const [stderr, code] = await Promise.all([new Response(proc.stderr).text(), proc.exited]);
  const errors = stderr.split("\n").filter((l) => /ERROR/.test(l));
  if (code !== 0 || errors.length) return { error: `Hugo could not build it: ${(errors.join(" ") || stderr.trim() || `exit ${code}`).slice(0, 600)}` };
  if (!owns) await settleLinks(out, address);
  await writeFile(join(out, MARKER), MARKER_LINE);
  const at = new Date().toISOString();
  if (opts.record !== false) await writeRecord(root, { ...(await lastPublished(root)), at, out, hash });
  return { out, at, hash, problems };
}

async function writeRecord(root: string, record: PublishedRecord): Promise<void> {
  await writeWhole(join(root, PUBLISHED), `${JSON.stringify(record)}\n`, join(root, ".rubric/tmp"));
}

// The site's last Vercel deployment, written beside its last folder publish.
export async function recordVercelPublish(root: string, vercel: VercelPublished): Promise<void> {
  await writeRecord(root, { ...(await lastPublished(root)), vercel });
}

// When and where the site was last published, to a folder and to Vercel, if
// it has been.
export async function lastPublished(root: string): Promise<PublishedRecord | undefined> {
  let p: Record<string, unknown>;
  try {
    p = JSON.parse(await readFile(join(root, PUBLISHED), "utf8")) as Record<string, unknown>;
  } catch {
    return undefined;
  }
  if (typeof p !== "object" || p === null) return undefined;
  const record: PublishedRecord = {};
  if (typeof p.at === "string" && typeof p.out === "string") {
    Object.assign(record, { at: p.at, out: p.out, ...(typeof p.hash === "string" ? { hash: p.hash } : {}) });
  }
  const v = p.vercel as Record<string, unknown> | undefined;
  if (v && typeof v.at === "string" && typeof v.url === "string" && typeof v.project === "string") {
    record.vercel = { at: v.at, url: v.url, project: v.project, ...(typeof v.hash === "string" ? { hash: v.hash } : {}) };
  }
  return record;
}

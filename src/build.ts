// A site's pages into Hugo's content, from the cache alone, and the finished
// site into a folder with the pinned Hugo.
//
// Words lines that are not cached stay as text until an editor with the
// server open resolves them. A build writes its pages and parts under
// .rubric/publish/, never into content/ or .rubric/hugo/, which a running
// preview owns.

import { existsSync, statSync } from "node:fs";
import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { Cache, frame, FRAME_PAGE, framePage, preprocess, writeWhole } from "./core/index.ts";
import { hugoSiteArgs, PUBLISH_DIR, readConfig, siteAddress } from "./hugo-config.ts";
import { ensureHugo } from "./hugo.ts";
import { HUGO_TREE, writeHugoTree } from "./parts.ts";
import { parsePageMeta } from "./server/pages.ts";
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
  problems: PageProblem[];
}

export type BuildFailed = { error: string; refused?: true };

interface Drawn {
  rel: string;
  content: string;
  draft: boolean;
  problem?: PageProblem;
}

// One page as Hugo gets it, what is wrong with it said, and whether it is a
// problem worth listing: drafts are not published, so are never listed.
// `include`: the page at this file is published as though it were no draft.
async function drawPage(site: Site, cache: Cache, rel: string, say: Say, include?: string): Promise<Drawn | undefined> {
  const file = join(site.pages, rel);
  const text = await readFile(file, "utf8").catch(() => undefined);
  if (text === undefined) return undefined;
  const out = preprocess(text, site.catalog, cache.resolver(site.catalog, pageKind(rel)));
  for (const d of out.diagnostics) say(`${join("pages", rel)}:${d.line + 1}:${d.start + 1}: ${d.code}: ${d.message}`);
  const unresolved = out.entries.filter((e) => e.reason === "unresolved");
  for (const e of unresolved) say(`${join("pages", rel)}:${e.line + 1}: words, not resolved yet: "${e.words}"`);
  const meta = parsePageMeta(file, text);
  const draft = meta.draft && resolve(file) !== include;
  const problem = !draft && (out.diagnostics.length > 0 || unresolved.length > 0);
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
// tag pages not counted), the drafts left out, and the pages with a problem.
// `include`: this file goes though it is a draft.
export interface Outline {
  posts: number;
  pages: number;
  drafts: number;
  problems: PageProblem[];
}

export async function publishOutline(site: Site, cache: Cache, include?: string): Promise<Outline> {
  const outline: Outline = { posts: 0, pages: 0, drafts: 0, problems: [] };
  for (const rel of await pageFiles(site)) {
    const drawn = await drawPage(site, cache, rel, () => {}, include);
    if (!drawn) continue;
    if (drawn.problem) outline.problems.push(drawn.problem);
    const kind = pageKind(rel);
    if (drawn.draft) outline.drafts++;
    else if (kind === "post") outline.posts++;
    else if (kind === "page") outline.pages++;
  }
  return outline;
}

// rubric.md's frame, into the page Hugo reads but never publishes.
async function writeFrame(site: Site, cache: Cache, content: string, say: Say): Promise<void> {
  const text = await readFile(join(site.root, "rubric.md"), "utf8").catch(() => "");
  const { entries, output } = frame(text, site.catalog, cache.resolver(site.catalog, "site"));
  await mkdir(dirname(join(content, FRAME_PAGE)), { recursive: true });
  // With the theme line's theme, which the layout draws the site in.
  await writeFile(join(content, FRAME_PAGE), framePage(entries, output.theme));
  for (const d of output.diagnostics) say(`rubric.md:${d.line + 1}:${d.start + 1}: ${d.code}: ${d.message}`);
  for (const e of output.entries) if (e.reason === "unresolved") say(`rubric.md:${e.line + 1}: words, not resolved yet: "${e.words}"`);
}

// Writes every page into `content` (content/ unless named) and the site's
// own parts into `tree` (under the site), rewriting in place and removing
// only pages that are gone: deleting the folder itself would leave a running
// `hugo server` watching nothing. Gives the pages with problems.
export async function writeContent(site: Site, cache: Cache, say: Say = console.log, content = site.content, tree = HUGO_TREE): Promise<PageProblem[]> {
  // The site's own parts, where Hugo looks for them.
  await writeHugoTree(site.root, site.own, true, tree);
  for (const p of site.ownProblems) say(`left out: ${p}`);
  const files = await pageFiles(site);
  const problems: PageProblem[] = [];
  for (const rel of files) {
    const drawn = await drawPage(site, cache, rel, say);
    if (!drawn) continue;
    await mkdir(dirname(join(content, rel)), { recursive: true });
    await writeFile(join(content, rel), drawn.content);
    if (drawn.problem) problems.push(drawn.problem);
  }
  await writeFrame(site, cache, content, say);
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
// from `cache` (the cache file unless given) with no draft in it.
export async function buildSite(given: Site, opts: { out?: string; cache?: Cache; say?: Say } = {}): Promise<Built | BuildFailed> {
  const say = opts.say ?? console.log;
  const root = given.root;
  const out = resolve(opts.out ?? join(root, "public"));
  const refused = await refusal(root, out);
  if (refused) return { error: refused, refused: true };
  const site = await openSite(root, given.theme, false);
  const cache = opts.cache ?? (await Cache.load(site.cache));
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
  await writeWhole(join(root, PUBLISHED), `${JSON.stringify({ at, out })}\n`, join(root, ".rubric/tmp"));
  return { out, at, problems };
}

// When and where the site was last published, if it has been.
export async function lastPublished(root: string): Promise<{ at: string; out: string } | undefined> {
  try {
    const p = JSON.parse(await readFile(join(root, PUBLISHED), "utf8")) as { at?: unknown; out?: unknown };
    return typeof p.at === "string" && typeof p.out === "string" ? { at: p.at, out: p.out } : undefined;
  } catch {
    return undefined;
  }
}

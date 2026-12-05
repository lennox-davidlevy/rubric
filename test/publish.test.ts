// Publish: a site built to a folder that opens as the site from any static
// host, without touching what a running preview reads. Each Hugo build is
// shared by the assertions that only read its output.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative } from "node:path";
import { PassThrough } from "node:stream";
import { pathToFileURL } from "node:url";
import { createMessageConnection, StreamMessageReader, StreamMessageWriter } from "vscode-jsonrpc/node";
import { buildSite, dropAddressPath, hasUnpublishedChanges, MARKER, MARKER_LINE, pageProblems, publishOutline, PUBLISHED, type Built } from "../src/build.ts";
import { Cache, preprocess } from "../src/core/index.ts";
import { liveContent } from "../src/core/live.ts";
import { hugoSiteArgs } from "../src/hugo-config.ts";
import { siteAddress } from "../src/hugo-config.ts";
import { hugoPath } from "../src/hugo.ts";
import { newSite } from "../src/new-site.ts";
import { openSiteServer } from "../src/server/main.ts";
import { openSite } from "../src/site.ts";

const repo = join(import.meta.dir, "..");
const hugo = hugoPath();
const tmp = mkdtempSync(join(tmpdir(), "rubric-publish-"));
const plain = join(tmp, "plain");
const addressed = join(tmp, "addressed");
let addressedBuilt: Built;
let plainRubric = "";

const FUTURE = "---\ntitle: Next year\ndate: 2099-01-01\n---\n\nAhead.\n";
const DRAFT = "---\ntitle: Unfinished\ndraft: true\n---\n\n::: a quote about the sea\n";
const ASKING = "---\ntitle: About\n---\n\n::: a quote about the sea\n";

// Every file under `dir`, by path, as bytes.
function files(dir: string): Record<string, string> {
  const all: Record<string, string> = {};
  for (const e of readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (e.isFile()) all[relative(dir, join(e.parentPath, e.name))] = readFileSync(join(e.parentPath, e.name), "base64");
  }
  return all;
}

// Whether the 404 page, served for a missing address two folders deep under
// `at`, finds its stylesheet and its link home in `out`.
function notFoundResolves(out: string, at: string): boolean {
  const html = readFileSync(join(out, "404.html"), "utf8");
  const base = html.match(/<base href="([^"]+)"/)?.[1];
  const css = html.match(/rel="?stylesheet"? href="?([^" >]+)/)?.[1];
  if (!base || !css) return false;
  const from = new URL(base, new URL(`${at}a/b/missing`, "http://host"));
  const sheet = new URL(css, from).pathname;
  return sheet.startsWith(at) && existsSync(join(out, sheet.slice(at.length))) && new URL("./", from).pathname === at;
}

beforeAll(async () => {
  if (!hugo) return;
  // A site with no address, built by the CLI from a relative path, beside
  // what a running preview reads: its content/ and its .rubric/hugo/ with a
  // draft part on show.
  newSite(plain);
  writeFileSync(join(plain, "pages/posts/ahead.md"), FUTURE);
  writeFileSync(join(plain, "pages/posts/unfinished.md"), DRAFT);
  writeFileSync(join(plain, "pages/about.md"), ASKING);
  // A page still a draft, in the header as a new page is.
  writeFileSync(join(plain, "pages/plans.md"), "---\ntitle: Plans\ndraft: true\n---\n");
  writeFileSync(join(plain, "rubric.md"), readFileSync(join(plain, "rubric.md"), "utf8").replace("- [Posts](/posts/)", "- [Posts](/posts/)\n- [Plans](/plans/)"));
  plainRubric = readFileSync(join(plain, "rubric.md"), "utf8");
  mkdirSync(join(plain, "content/posts"), { recursive: true });
  writeFileSync(join(plain, "content/posts/first.md"), "---\ntitle: The first post\n---\n\n<!-- rubric-line 4 -->\nAs typed.\n");
  mkdirSync(join(plain, ".rubric/hugo/layouts/_partials/parts"), { recursive: true });
  mkdirSync(join(plain, ".rubric/hugo/data"), { recursive: true });
  writeFileSync(join(plain, ".rubric/hugo/layouts/_partials/parts/new-quote.html"), "<blockquote>a draft on show</blockquote>\n");
  writeFileSync(join(plain, ".rubric/hugo/data/siteparts.json"), '{"new-quote":{}}\n');
  const before = { content: files(join(plain, "content")), hugo: files(join(plain, ".rubric/hugo")) };
  const cli = Bun.spawnSync(["bun", join(repo, "src/cli.ts"), "build", "plain"], { cwd: tmp, stdout: "pipe", stderr: "pipe" });
  if (cli.exitCode !== 0) throw new Error(`rubric build plain: ${cli.stderr.toString()}`);
  expect(files(join(plain, "content"))).toEqual(before.content);
  expect(files(join(plain, ".rubric/hugo"))).toEqual(before.hugo);

  // A site with an address under a path.
  newSite(addressed);
  writeFileSync(join(addressed, "hugo.toml"), readFileSync(join(addressed, "hugo.toml"), "utf8").replace(/baseURL = .*/, 'baseURL = "https://example.org/blog/"'));
  const built = await buildSite(await openSite(addressed), { say: () => {} });
  if ("error" in built) throw new Error(built.error);
  addressedBuilt = built;
}, 20_000);

afterAll(() => rmSync(tmp, { recursive: true, force: true }));

test.skipIf(!hugo)("a site named by a relative path builds, leaving the preview's files as they were", () => {
  expect(existsSync(join(plain, "public/posts/first/index.html"))).toBe(true);
});

test.skipIf(!hugo)("a post dated after today is published and a draft is not", () => {
  expect(existsSync(join(plain, "public/posts/ahead/index.html"))).toBe(true);
  expect(existsSync(join(plain, "public/posts/unfinished"))).toBe(false);
});

test.skipIf(!hugo)("the published header leaves out a draft's link and keeps the rest; rubric.md stays as written", () => {
  const html = readFileSync(join(plain, "public/index.html"), "utf8");
  expect(html).not.toMatch(/href="?[^" >]*plans/);
  expect(html).toMatch(/href="?[^" >]*posts\/?"?/);
  expect(readFileSync(join(plain, "rubric.md"), "utf8")).toBe(plainRubric);
});

test.skipIf(!hugo)("without an address: no sitemap, no robots.txt, no canonical link", () => {
  expect(existsSync(join(plain, "public/sitemap.xml"))).toBe(false);
  expect(existsSync(join(plain, "public/robots.txt"))).toBe(false);
  expect(readFileSync(join(plain, "public/posts/first/index.html"), "utf8")).not.toContain("canonical");
});

test.skipIf(!hugo)("with an address: a sitemap of absolute addresses without the frame, robots.txt naming it, canonical links, an absolute feed", () => {
  const out = join(addressed, "public");
  const sitemap = readFileSync(join(out, "sitemap.xml"), "utf8");
  expect(sitemap).toContain("<loc>https://example.org/blog/posts/first/</loc>");
  expect(sitemap).not.toContain("rubric-frame");
  expect(readFileSync(join(out, "robots.txt"), "utf8")).toMatch(/^Sitemap: https:\/\/example\.org\/blog\/sitemap\.xml$/m);
  expect(readFileSync(join(out, "posts/first/index.html"), "utf8")).toMatch(/rel="?canonical"? href="?https:\/\/example\.org\/blog\/posts\/first\//);
  const feed = readFileSync(join(out, "index.xml"), "utf8");
  expect(feed).toContain("<link>https://example.org/blog/posts/first/</link>");
});

test.skipIf(!hugo)("with an address under a path, the home page's and a nested post's links resolve under that path", () => {
  const out = join(addressed, "public");
  for (const [page, at] of [["index.html", "/blog/"], ["posts/first/index.html", "/blog/posts/first/"]] as const) {
    const html = readFileSync(join(out, page), "utf8");
    const links = [...html.matchAll(/<(?:link|script|a)\b[^>]*?\s(?:href|src)="?([^" >]+)/g)].map((m) => m[1]!).filter((l) => l.startsWith("."));
    expect(links.length).toBeGreaterThan(3);
    for (const link of links) {
      const path = new URL(link, new URL(at, "https://example.org")).pathname;
      expect(path.startsWith("/blog/"), `${page}: ${link}`).toBe(true);
      const file = path.slice("/blog/".length);
      expect(existsSync(join(out, file.endsWith("/") || file === "" ? `${file}index.html` : file)), `${page}: ${link}`).toBe(true);
    }
  }
});

test("the address's path comes out of URL attributes at any depth, never out of prose", () => {
  const html = '<p>href=./blog/x</p><a href=../../blog/posts/>a</a><link href="./blog/css/a.css"><img srcset="./blog/a.jpg 1x, ../blog/b.jpg 2x"><a href=./blogging/>b</a><a href=./blog>c</a>';
  expect(dropAddressPath(html, "/blog/")).toBe('<p>href=./blog/x</p><a href=../../posts/>a</a><link href="./css/a.css"><img srcset="./a.jpg 1x, ../b.jpg 2x"><a href=./blogging/>b</a><a href=./>c</a>');
});

test.skipIf(!hugo)("the 404 page finds its stylesheet and its way home from a missing address two folders deep", () => {
  expect(notFoundResolves(join(plain, "public"), "/")).toBe(true);
  expect(notFoundResolves(join(addressed, "public"), "/blog/")).toBe(true);
});

test("an address is an http or https URL with a host", () => {
  expect(siteAddress('baseURL = "https://example.org/blog/"')).toBe("https://example.org/blog/");
  expect(siteAddress('baseurl = "http://example.org"')).toBe("http://example.org");
  for (const none of ['baseURL = "/"', 'baseURL = "example.org"', 'baseURL = "ftp://example.org/"', "", "title = 1 = 2"]) expect(siteAddress(none)).toBeNull();
});

test.skipIf(!hugo)("a folder with files Rubric did not build is refused and left as it was; one it built is rebuilt", async () => {
  const site = await openSite(addressed);
  const theirs = join(tmp, "theirs");
  mkdirSync(theirs);
  writeFileSync(join(theirs, "notes.txt"), "mine\n");
  expect(await buildSite(site, { out: theirs, say: () => {} })).toMatchObject({ refused: true });
  expect(files(theirs)).toEqual({ "notes.txt": Buffer.from("mine\n").toString("base64") });

  const ours = join(tmp, "ours");
  mkdirSync(ours);
  writeFileSync(join(ours, MARKER), MARKER_LINE);
  writeFileSync(join(ours, "stale.html"), "old\n");
  expect(await buildSite(site, { out: ours, say: () => {} })).toMatchObject({ out: ours });
  expect(existsSync(join(ours, "stale.html"))).toBe(false);
  expect(existsSync(join(ours, "index.html"))).toBe(true);
  expect(readFileSync(join(ours, MARKER), "utf8")).toBe(MARKER_LINE);
});

test.skipIf(!hugo)("a folder holding only a repository's .git is published into, and its .git is kept; a loose hidden file is refused", async () => {
  const site = await openSite(addressed);
  const clone = join(tmp, "clone");
  mkdirSync(join(clone, ".git"), { recursive: true });
  writeFileSync(join(clone, ".git/HEAD"), "ref: refs/heads/main\n");
  expect(await buildSite(site, { out: clone, say: () => {} })).toMatchObject({ out: clone });
  expect(readFileSync(join(clone, ".git/HEAD"), "utf8")).toBe("ref: refs/heads/main\n");
  expect(existsSync(join(clone, "index.html"))).toBe(true);

  const loose = join(tmp, "loose");
  mkdirSync(loose);
  writeFileSync(join(loose, ".nojekyll"), "");
  expect(await buildSite(site, { out: loose, say: () => {} })).toMatchObject({ refused: true });
});

test.skipIf(!hugo)("the site's own folder and a folder holding it are refused", async () => {
  const site = await openSite(addressed);
  expect(await buildSite(site, { out: addressed, say: () => {} })).toMatchObject({ refused: true });
  expect(await buildSite(site, { out: tmp, say: () => {} })).toMatchObject({ refused: true });
  expect(existsSync(join(addressed, "rubric.md"))).toBe(true);
});

test.skipIf(!hugo)("the marker holds nothing of the site's path", () => {
  const marker = readFileSync(join(plain, "public", MARKER), "utf8");
  for (const piece of plain.split("/").filter(Boolean)) expect(marker).not.toContain(piece);
});

test.skipIf(!hugo)("a page that will be published with an unresolved line is a problem; a draft with one is not", async () => {
  const site = await openSite(plain);
  const problems = await pageProblems(site, await Cache.load(site.cache));
  expect(problems.map((p) => p.uri)).toEqual([pathToFileURL(join(plain, "pages/about.md")).href]);
  expect(problems[0]!.title).toBe("About");
  expect(addressedBuilt.problems).toEqual([]);
});

test.skipIf(!hugo)("rubric/publish writes when and where it published, and two at once run one build", async () => {
  const root = join(tmp, "served");
  newSite(root);
  const server = await openSiteServer(root, { stub: true });
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  try {
    void server.attach(toServer, toEditor);
    conn.onNotification(() => {});
    conn.listen();
    await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
    await conn.sendNotification("initialized", {});
    expect(await conn.sendRequest("rubric/publishState", {})).toMatchObject({ address: null, at: null, problems: [] });
    const out = join(tmp, "served-out");
    type Answer = { out: string; at: string };
    const [a, b] = await Promise.all([conn.sendRequest<Answer>("rubric/publish", { out }), conn.sendRequest<Answer>("rubric/publish", { out })]);
    expect(a.out).toBe(out);
    expect(b.at).toBe(a.at);
    expect(JSON.parse(readFileSync(join(root, PUBLISHED), "utf8"))).toMatchObject({ at: a.at, out });
    expect(existsSync(join(out, "index.html"))).toBe(true);
    expect(await conn.sendRequest("rubric/publishState", {})).toMatchObject({ at: a.at });
  } finally {
    conn.dispose();
    server.dispose();
    toServer.destroy();
    toEditor.destroy();
  }
});

test("a header link to a draft is out of what is published, unless that draft is included", async () => {
  const root = join(tmp, "draft-header");
  newSite(root);
  writeFileSync(join(root, "pages/plans.md"), "---\ntitle: Plans\ndraft: true\n---\n");
  const site = await openSite(root);
  const cache = await Cache.load(site.cache);
  const without = (await publishOutline(site, cache)).hash;
  writeFileSync(join(root, "rubric.md"), readFileSync(join(root, "rubric.md"), "utf8").replace("- [Posts](/posts/)", "- [Posts](/posts/)\n- [Plans](/plans/)"));
  const outline = await publishOutline(site, cache);
  expect(outline.hash).toBe(without);
  expect(outline.problems).toEqual([]);
  const included = await publishOutline(site, cache, join(root, "pages/plans.md"));
  expect(included.hash).not.toBe(without);
});

test("a published page or rubric.md linking to nothing, or without https://, is a problem", async () => {
  const root = join(tmp, "broken-links");
  newSite(root);
  writeFileSync(join(root, "pages/about.md"), "---\ntitle: About\n---\n\n[Gone](/gone/) and [Home](/).\n");
  writeFileSync(join(root, "pages/posts/draft.md"), "---\ntitle: Draft\ndraft: true\n---\n\n[Gone](/gone/)\n");
  writeFileSync(join(root, "pages/links.md"), "---\ntitle: Links\n---\n\n[Shop](dumbbunny.io) [Plan](/posts/draft/)\n");
  writeFileSync(join(root, "rubric.md"), readFileSync(join(root, "rubric.md"), "utf8").replace("- [RSS](/index.xml)", "- [RSS](/index.xml)\n- [Old](/old/)"));
  const site = await openSite(root);
  const problems = await pageProblems(site, await Cache.load(site.cache));
  const uri = (f: string) => pathToFileURL(join(root, f)).href;
  expect(problems.map((p) => p.uri).sort()).toEqual([uri("pages/about.md"), uri("pages/links.md"), uri("rubric.md")].sort());
  expect(problems.find((p) => p.uri === uri("rubric.md"))!.title).toBe("Rubric");
});

// An editor attached to a server for `root`, initialized.
async function attached(root: string, opts: Parameters<typeof openSiteServer>[1]) {
  const server = await openSiteServer(root, opts);
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  void server.attach(toServer, toEditor);
  conn.onNotification(() => {});
  conn.listen();
  await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
  await conn.sendNotification("initialized", {});
  const close = () => {
    conn.dispose();
    server.dispose();
    toServer.destroy();
    toEditor.destroy();
  };
  return { conn, close };
}

test.skipIf(!hugo)("rubric/publish to Vercel builds apart from the folder, deploys, and keeps the folder publish's record", async () => {
  const root = join(tmp, "to-vercel");
  newSite(root);
  writeFileSync(join(root, "hugo.toml"), 'title = "First Kitchen"\n');
  const deployed: { dir: string; project: string }[] = [];
  const vercel = {
    ready: () => true,
    deploy: async (dir: string, project: string) => {
      deployed.push({ dir, project });
      expect(existsSync(join(dir, "index.html"))).toBe(true);
      return { url: `https://${project}.vercel.app`, project, id: "dpl_1" };
    },
  };
  const { conn, close } = await attached(root, { stub: true, vercel });
  try {
    type State = { at: string | null; vercel: { ready: boolean; project: string; url: string | null; at: string | null; changed: boolean } };
    expect((await conn.sendRequest<State>("rubric/publishState", {})).vercel).toEqual({ ready: true, project: "first-kitchen", url: null, at: null, changed: false });
    const out = join(tmp, "to-vercel-out");
    const folder = await conn.sendRequest<{ at: string }>("rubric/publish", { out });
    type Answer = { at: string; url: string; project: string; problems: unknown[] };
    const answer = await conn.sendRequest<Answer>("rubric/publish", { target: "vercel" });
    expect(answer).toMatchObject({ url: "https://first-kitchen.vercel.app", project: "first-kitchen" });
    expect(deployed).toEqual([{ dir: join(root, ".rubric/publish/vercel"), project: "first-kitchen" }]);
    expect(existsSync(join(root, "public"))).toBe(false);
    expect(JSON.parse(readFileSync(join(root, PUBLISHED), "utf8"))).toMatchObject({ at: folder.at, out, vercel: { at: answer.at, url: answer.url, project: "first-kitchen" } });

    // The project is kept: a new title still deploys to it, marks it changed, and a folder publish keeps the Vercel record.
    writeFileSync(join(root, "hugo.toml"), 'title = "Second Kitchen"\n');
    const state = await conn.sendRequest<State>("rubric/publishState", {});
    expect(state.vercel).toEqual({ ready: true, project: "first-kitchen", url: answer.url, at: answer.at, changed: true });
    expect(state.at).toBe(folder.at);
    await conn.sendRequest("rubric/publish", { target: "vercel" });
    expect(deployed.at(-1)!.project).toBe("first-kitchen");
    await conn.sendRequest("rubric/publish", { out });
    expect(JSON.parse(readFileSync(join(root, PUBLISHED), "utf8")).vercel.project).toBe("first-kitchen");
  } finally {
    close();
  }
});

test("rubric/publish to Vercel with no token builds nothing and says so", async () => {
  const root = join(tmp, "no-token");
  newSite(root);
  let deploys = 0;
  const { conn, close } = await attached(root, { stub: true, vercel: { ready: () => false, deploy: async () => ((deploys++), { error: "x" }) } });
  try {
    expect((await conn.sendRequest<{ vercel: { ready: boolean } }>("rubric/publishState", {})).vercel.ready).toBe(false);
    expect(await conn.sendRequest("rubric/publish", { target: "vercel" })).toHaveProperty("error");
    expect(deploys).toBe(0);
    expect(existsSync(join(root, ".rubric/publish/vercel"))).toBe(false);
    expect(existsSync(join(root, PUBLISHED))).toBe(false);
  } finally {
    close();
  }
});

test.skipIf(!hugo)("publishState counts what goes and the drafts left out, lists a not drafted new: line as a problem, and counts a draft it is told to include", async () => {
  const root = join(tmp, "counted");
  newSite(root);
  writeFileSync(join(root, "pages/posts/unfinished.md"), "---\ntitle: Unfinished\ndraft: true\n---\n\nNot yet.\n");
  writeFileSync(join(root, "pages/posts/timeline.md"), "---\ntitle: Timeline\n---\n\n::: new: a timeline of the walk\nMorning.\n:::\n");
  const server = await openSiteServer(root, { stub: true });
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  try {
    void server.attach(toServer, toEditor);
    conn.onNotification(() => {});
    conn.listen();
    await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
    await conn.sendNotification("initialized", {});
    type State = { posts: number; pages: number; drafts: number; problems: { uri: string }[] };
    const left = await conn.sendRequest<State>("rubric/publishState", {});
    const timeline = pathToFileURL(join(root, "pages/posts/timeline.md")).href;
    expect(left.drafts).toBe(1);
    expect(left.problems.map((p) => p.uri)).toEqual([timeline]);
    const draft = pathToFileURL(join(root, "pages/posts/unfinished.md")).href;
    const taken = await conn.sendRequest<State>("rubric/publishState", { include: draft });
    expect(taken.drafts).toBe(0);
    expect(taken.posts).toBe(left.posts + 1);
    expect(taken.pages).toBe(left.pages);
  } finally {
    conn.dispose();
    server.dispose();
    toServer.destroy();
    toEditor.destroy();
  }
});

test.skipIf(!hugo)("publishState reports unpublished changes after a post edit, ignores drafts, and clears on republish", async () => {
  const root = join(tmp, "unpublished-changes");
  newSite(root);
  writeFileSync(join(root, "pages/posts/draft.md"), DRAFT);
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const server = await openSiteServer(root, { stub: true });
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  try {
    void server.attach(toServer, toEditor);
    type State = { changed: boolean; vercel: { changed: boolean } };
    const told: State[] = [];
    conn.onNotification("rubric/publishStatus", (status: State) => void told.push(status));
    conn.listen();
    await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
    await conn.sendNotification("initialized", {});

    // Never published: no unpublished changes yet.
    const before = await conn.sendRequest<State>("rubric/publishState", {});
    expect(before.changed).toBe(false);
    expect(before.vercel.changed).toBe(false);

    // Publish to Vercel: clean immediately after.
    await conn.sendRequest("rubric/publish", { target: "vercel" });
    const clean = await conn.sendRequest<State>("rubric/publishState", {});
    expect(clean.changed).toBe(false);
    expect(clean.vercel.changed).toBe(false);

    // Editing a draft does not mark Vercel as changed.
    writeFileSync(join(root, "pages/posts/draft.md"), `${DRAFT}\nMore draft words.\n`);
    const draftOnly = await conn.sendRequest<State>("rubric/publishState", {});
    expect(draftOnly.vercel.changed).toBe(false);

    // Editing a published post marks Vercel as changed, while never-published Folder stays false.
    writeFileSync(join(root, "pages/posts/first.md"), "---\ntitle: First\n---\n\nEdited words.\n");
    const dirty = await conn.sendRequest<State>("rubric/publishState", {});
    expect(dirty.changed).toBe(false);
    expect(dirty.vercel.changed).toBe(true);

    // Republishing to Vercel clears it.
    await conn.sendRequest("rubric/publish", { target: "vercel" });
    const after = await conn.sendRequest<State>("rubric/publishState", {});
    expect(after.vercel.changed).toBe(false);

    // A published file changed by another program: the editors are told.
    // Settled first: nothing still scheduled from the edits above.
    await Bun.sleep(400);
    expect(told.at(-1)?.vercel.changed).toBe(false);
    mkdirSync(join(root, "static"), { recursive: true });
    writeFileSync(join(root, "static/notes.txt"), "Kept.\n");
    for (let i = 0; i < 100 && !told.at(-1)?.vercel.changed; i++) await Bun.sleep(20);
    expect(told.at(-1)?.vercel.changed).toBe(true);
  } finally {
    conn.dispose();
    server.dispose();
    toServer.destroy();
    toEditor.destroy();
  }
}, 20_000);

test.skipIf(!hugo)("a not drafted new: block is a dashed box in the live page and plain writing in rubric build", async () => {
  const root = join(tmp, "placeholder");
  newSite(root);
  const text = "---\ntitle: Timeline\n---\n\n::: new: a timeline of the walk\nMorning at the gate.\n:::\n";
  writeFileSync(join(root, "pages/posts/timeline.md"), text);
  const site = await openSite(root);

  // As published: the body, and nothing of the box.
  const built = await buildSite(site, { say: () => {} });
  if ("error" in built) throw new Error(built.error);
  const published = readFileSync(join(built.out, "posts/timeline/index.html"), "utf8");
  expect(published).toContain("Morning at the gate.");
  expect(published).not.toContain("rubric-new");

  // As the language server writes it for the preview, drawn by `hugo server`.
  const live = liveContent(text, preprocess(text, site.catalog), site.catalog);
  mkdirSync(join(root, "content/posts"), { recursive: true });
  writeFileSync(join(root, "content/posts/timeline.md"), live);
  // While its draft runs, a spinner instead.
  writeFileSync(join(root, "content/posts/drafting.md"), liveContent(text, preprocess(text, site.catalog), site.catalog, () => true));
  const out = join(tmp, "placeholder-live");
  const port = 20000 + Math.floor(Math.random() * 20000);
  const proc = Bun.spawn([hugo!, "server", ...(await hugoSiteArgs(root)), "--destination", out, "--port", String(port), "--bind", "127.0.0.1"], { stdout: "ignore", stderr: "ignore" });
  try {
    const page = join(out, "posts/timeline/index.html");
    for (let i = 0; i < 100 && !existsSync(page); i++) await Bun.sleep(50);
    const html = readFileSync(page, "utf8");
    expect(html).toContain("data-rubric-new");
    expect(html).toContain("a timeline of the walk");
    expect(html).toContain("Morning at the gate.");
    expect(html).not.toContain("rubric-new-spin");
    const drafting = join(out, "posts/drafting/index.html");
    for (let i = 0; i < 100 && !existsSync(drafting); i++) await Bun.sleep(50);
    expect(readFileSync(drafting, "utf8")).toContain("rubric-new-spin");
  } finally {
    proc.kill();
    await proc.exited;
  }
}, 20_000);

test("a destination is behind when its digest differs, or, recorded without one, when a published file is newer", () => {
  const at = "2026-12-01T10:00:00.000Z";
  const before = Date.parse(at) - 1000;
  const after = Date.parse(at) + 1000;
  expect(hasUnpublishedChanges(undefined, { hash: "a", newest: after })).toBe(false);
  expect(hasUnpublishedChanges({ at, hash: "a" }, { hash: "a", newest: after })).toBe(false);
  expect(hasUnpublishedChanges({ at, hash: "a" }, { hash: "b", newest: before })).toBe(true);
  expect(hasUnpublishedChanges({ at }, { hash: "a", newest: before })).toBe(false);
  expect(hasUnpublishedChanges({ at }, { hash: "a", newest: after })).toBe(true);
});

test.skipIf(!hugo)("a build keeps 0deg in part CSS, <style> blocks and style attributes", async () => {
  const root = join(tmp, "css-fidelity");
  newSite(root);
  mkdirSync(join(root, "parts/spinner"), { recursive: true });
  writeFileSync(join(root, "parts/spinner/part.yaml"), "name: spinner\ndescription: spinning badge\nchildren: true\n");
  writeFileSync(
    join(root, "parts/spinner/part.html"),
    '<div class="part part-spinner"><style>@keyframes spinner-in { from { rotate: 0deg; } }</style><svg class="badge" style="rotate: 0deg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg></div>\n',
  );
  writeFileSync(join(root, "parts/spinner/part.css"), "@keyframes spinner-turn { from { rotate: 0deg; } to { rotate: 90deg; } }\n");
  writeFileSync(join(root, "pages/posts/spin.md"), "---\ntitle: Spin\n---\n\n::: spinner\nhi\n:::\n");
  const built = await buildSite(await openSite(root), { say: () => {} });
  if ("error" in built) throw new Error(built.error);
  const html = readFileSync(join(built.out, "posts/spin/index.html"), "utf8");
  const href = /<link rel=stylesheet href=([^\s>]+)/.exec(html)?.[1]?.replace(/^["']|["']$/g, "");
  expect(href).toBeDefined();
  const css = readFileSync(join(built.out, "posts/spin", href!), "utf8");
  const bareZero = /rotate:\s*0(?![\w.%])/;
  expect(css).toMatch(/spinner-turn/);
  expect(css).not.toMatch(bareZero);
  expect(html).toMatch(/spinner-in/);
  expect(html).not.toMatch(bareZero);
});

// The theme list for the app, which has no rubric.md open: the site's theme,
// the order by words typed in a field, the choice written to rubric.md on
// disk, and the sample post, always there to look at a theme on. A new site on the
// universal catalog, with the stub resolver and the stub's ranker.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { atPlace, Cache, FRAME_PAGE, type PageKind } from "../src/core/index.ts";
import { buildSite } from "../src/build.ts";
import { hugoPath } from "../src/hugo.ts";
import { newSite } from "../src/new-site.ts";
import { SAMPLE_DIR, writeSample } from "../src/server/sample.ts";
import { stubResolver, stubThemeRanker } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite, type Site } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const hugo = hugoPath();
const tmp = mkdtempSync(join(tmpdir(), "rubric-site-themes-"));
const open: Workspace[] = [];

async function workspace(name: string, post = true, rubricParams = "") {
  const root = join(tmp, name);
  newSite(root);
  if (!post) unlinkSync(join(root, "pages/posts/first.md"));
  // hugo.toml's theme, and a rubric.md that names none, so it is drawn.
  if (rubricParams) {
    writeFileSync(join(root, "hugo.toml"), `${readFileSync(join(root, "hugo.toml"), "utf8")}\n[params.rubric]\n${rubricParams}`);
    writeFileSync(join(root, "rubric.md"), readFileSync(join(root, "rubric.md"), "utf8").replace(/^::: theme .*\n/m, ""));
  }
  const site = await openSite(root);
  const stubs = { site: stubResolver(atPlace(site.catalog, "site"), 5), writing: stubResolver(atPlace(site.catalog, "writing"), 5) };
  const resolver = (d: string, p: PageKind) => stubs[p === "site" ? "site" : "writing"](d, p);
  const ws = new Workspace(site, await Cache.load(site.cache), resolver, () => {}, { idleMs: 5, waitMs: 1000, drawMs: 5 });
  open.push(ws);
  await ws.buildAll();
  return { root, ws };
}

const frameTheme = (root: string) => JSON.parse(readFileSync(join(root, "content", FRAME_PAGE), "utf8")).theme;

afterAll(async () => {
  for (const ws of open) {
    await ws.settle();
    ws.dispose();
  }
  await Bun.sleep(50);
  rmSync(tmp, { recursive: true, force: true });
});

let listed: Awaited<ReturnType<typeof workspace>>;
beforeAll(async () => {
  listed = await workspace("listed");
});

test("with no document open, the list has every theme and the site's theme as drawn", async () => {
  const { root, ws } = listed;
  const all = ws.site.catalog.themes!.themes.length;
  // No theme line: hugo.toml's, Paper when it names none.
  let list = await ws.siteThemes();
  expect(list.themes.length).toBe(all);
  expect(list.current).toEqual({ name: "paper" });
  expect(list).toMatchObject({ post: true, sample: "/posts/rubric-sample/" });
  writeFileSync(join(root, "rubric.md"), "::: header\n- [Posts](/posts/)\n:::\n\n::: theme hyde-red palette=dracula\n");
  list = await ws.siteThemes();
  expect(list.current).toEqual({ name: "hyde", palette: "dracula" });
  // The palettes, and the one each theme starts with.
  expect(list.palette.find((p) => p.name === "dracula")?.colors?.accent).toMatch(/^#[0-9a-f]{6}$/);
  const own = list.themes.find((t) => t.name === "hyde")!.palette;
  expect(list.palette.some((p) => p.name === own)).toBe(true);
});

test("an old name in hugo.toml is its theme and palette, settles, and gives way to the line", async () => {
  const { root, ws } = await workspace("old-name", true, 'theme = "hyde-red"\n');
  // The theme it falls back to is the theme's name, never the old one, so
  // the site is not opened again and again to reach a name it never has.
  const rubric = join(root, "rubric.md");
  await ws.change(rubric, "::: theme paper\n");
  await ws.settle();
  expect(ws.site.theme).toBe("paper");
  await ws.change(rubric, "::: header\n- [Posts](/posts/)\n:::\n");
  await ws.settle();
  expect(ws.site.fallback).toEqual({ name: "hyde", palette: "hyde-red" });
  expect(ws.site.theme).toBe("hyde");
  expect((await ws.siteThemes()).current).toEqual({ name: "hyde", palette: "hyde-red" });
  // A line that only swaps a piece swaps it on hugo.toml's theme.
  await ws.change(rubric, "::: theme palette=dracula\n");
  expect((await ws.siteThemes()).current).toEqual({ name: "hyde", palette: "dracula" });
  // A line that names a theme takes nothing from hugo.toml.
  await ws.change(rubric, "::: theme paper\n");
  expect((await ws.siteThemes()).current).toEqual({ name: "paper" });
});

test("hugo.toml's own palette wins over its old name's", async () => {
  const { ws } = await workspace("old-name-swap", true, 'theme = "hyde-red"\npalette = "dracula"\n');
  expect((await ws.siteThemes()).current).toEqual({ name: "hyde", palette: "dracula" });
});

test("words order the whole list; an order that fails leaves it whole and says why", async () => {
  const { ws } = listed;
  const all = ws.site.catalog.themes!.themes.length;
  const ranked = await ws.siteThemes("monospace text file", stubThemeRanker);
  expect(ranked.ranked).toBe("monospace text file");
  expect(ranked.themes[0]!.name).toBe("risotto");
  expect(ranked.themes.length).toBe(all);
  const failed = await ws.siteThemes("warm and bookish", async () => {
    throw new Error("no answer");
  });
  expect(failed.error).toBe("no answer");
  expect(failed.ranked).toBeUndefined();
  expect(failed.themes.length).toBe(all);
});

test("a theme line written on disk restyles the site, and closing the list after it draws no frame in the old theme", async () => {
  const { root, ws } = await workspace("chosen");
  const rubric = join(root, "rubric.md");
  writeFileSync(rubric, "::: theme bear\n");
  await ws.fromDisk(rubric);
  expect(frameTheme(root)).toEqual({ name: "bear" });
  // The site is opened again in it after the frame is written.
  for (const end = Date.now() + 2000; ws.site.theme !== "bear" && Date.now() < end; ) await Bun.sleep(10);
  expect(ws.site.theme).toBe("bear");
  // The app looks at one, writes it, and closes the list before the watcher
  // passes the file on.
  await ws.previewTheme({ name: "risotto", palette: "gruvbox-dark" });
  writeFileSync(rubric, "::: theme risotto palette=gruvbox-dark\n");
  await ws.previewTheme(undefined);
  expect(frameTheme(root)).toEqual({ name: "risotto", palette: "gruvbox-dark" });
  // Closed with nothing written, the line's theme is back.
  await ws.previewTheme({ name: "paper" });
  await ws.previewTheme(undefined);
  expect(frameTheme(root)).toEqual({ name: "risotto", palette: "gruvbox-dark" });
});

// Every file under a folder, as one text, to look for a trace of the sample.
const everything = (dir: string) =>
  (readdirSync(dir, { recursive: true, withFileTypes: true }) as { name: string; parentPath: string; isFile(): boolean }[])
    .filter((f) => f.isFile())
    .map((f) => `${join(f.parentPath, f.name)}\n${readFileSync(join(f.parentPath, f.name), "utf8")}`)
    .join("\n");

test.skipIf(!hugo)("a site with posts gets the sample: every component in its own frame, served in the theme looked at, never listed, in the feed, built or kept", async () => {
  const { root, ws } = await workspace("with-post");
  const sample = join(root, "content", SAMPLE_DIR);
  expect(existsSync(sample)).toBe(false);
  const list = await ws.siteThemes();
  expect(list.post).toBe(true);
  expect(list.sample).toBe("/posts/rubric-sample/");
  // The sample page, marked as the sample, with a frame of its own.
  const text = readFileSync(join(sample, "index.md"), "utf8");
  expect(text).toMatch(/^rubric:\n {2}sample: true$/m);
  expect(text).toMatch(/^ {2}frames:$/m);
  expect((await ws.pages()).pages.some((p) => p.uri.includes("rubric-sample"))).toBe(false);
  expect(existsSync(join(root, "pages/posts/rubric-sample.md")) || existsSync(join(root, "pages", SAMPLE_DIR))).toBe(false);

  // Served by the site's Hugo at its address, in the theme being looked at,
  // its parts drawn; the post is listed and in the feed, the sample in neither.
  await ws.previewTheme({ name: "dracula" });
  const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(root), "-d", join(root, "served")]);
  expect(r.stderr.toString()).toBe("");
  const page = readFileSync(join(root, "served/posts/rubric-sample/index.html"), "utf8");
  expect(page).toMatch(/dracula-[^"]*\.css/);
  // Dracula is dark with no light twin: no switch.
  expect(page).not.toContain("part-theme-switch");
  expect(page).not.toContain("{{&lt;");
  expect(page).not.toContain("{{<");
  // Every component a theme styles, and the picture beside it.
  for (const part of ["header", "lead", "quote", "callout", "figure", "cards", "table", "code", "footer"]) expect(page).toContain(`part-${part}`);
  // And the surfaces and controls around them: the dark band, every callout
  // kind, highlighted code, the post's own frame parts, buttons and the rest.
  for (const part of ["banner", "post-meta", "author", "section", "stats", "buttons", "call-to-action", "steps", "timeline", "tabs", "glossary", "testimonial", "review"]) expect(page).toContain(`part-${part}`);
  expect(page).toMatch(/part-section[^"]*tone-dark/);
  for (const kind of ["note", "tip", "warning", "danger"]) expect(page).toContain(`kind-${kind}`);
  expect(page).toMatch(/class="(chroma|highlight)"/);
  for (const el of ["<h2", "<h3", "<code>", "<ul", "<hr", "sample.jpg"]) expect(page).toContain(el);
  expect(existsSync(join(root, "served/posts/rubric-sample/sample.jpg"))).toBe(true);
  // Its own header and footer, not rubric.md's: the site's frame is changed
  // and the sample's is still drawn.
  const ownLinks = (html: string) => [...html.matchAll(/class="part part-(header|footer)[^"]*"[\s\S]*?<\/(header|footer)>/g)].map((m) => m[0]);
  const frame = ownLinks(page).join("\n");
  expect(frame).toContain('href="#"');
  expect(ownLinks(readFileSync(join(root, "served/posts/first/index.html"), "utf8")).join("\n")).not.toContain('href="#"');
  for (const listing of ["index.html", "index.xml", "posts/index.html", "posts/index.xml"]) {
    const out = readFileSync(join(root, "served", listing), "utf8");
    expect(out).toContain("/posts/first/");
    expect(out).not.toContain("rubric-sample");
  }

  // Never published, and nowhere in what is.
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  expect(readFileSync(join(root, "public/index.xml"), "utf8")).toContain("/posts/first/");
  expect(everything(join(root, "public"))).not.toContain("rubric-sample");
  // The preview's own sample is the server's: a build leaves it alone.
  expect(existsSync(sample)).toBe(true);

  // Drawn again when asked, and gone when the server stops.
  await ws.siteThemes();
  expect(existsSync(join(sample, "index.md"))).toBe(true);
  ws.dispose();
  expect(existsSync(sample)).toBe(false);
});

test("a site with no post gets the sample too", async () => {
  const { root, ws } = await workspace("first-day", false);
  // The posts section's own page is not a post.
  writeFileSync(join(root, "pages/posts/_index.md"), "---\ntitle: Posts\n---\n");
  expect(await ws.siteThemes()).toMatchObject({ post: false, sample: "/posts/rubric-sample/" });
  expect(readFileSync(join(root, "content", SAMPLE_DIR, "index.md"), "utf8")).toContain("{{< callout");
});

test("a sample a crashed server left is replaced; a current one is left alone", async () => {
  const { root, ws } = listed;
  const sample = join(root, "content", SAMPLE_DIR);
  rmSync(sample, { recursive: true, force: true });
  mkdirSync(sample, { recursive: true });
  writeFileSync(join(sample, "index.md"), "---\ntitle: left\n---\n\nAn older sample.\n");
  writeFileSync(join(sample, "sample.jpg"), "old picture");
  await ws.siteThemes();
  const text = readFileSync(join(sample, "index.md"), "utf8");
  expect(text).not.toContain("An older sample.");
  expect(text).toMatch(/^rubric:\n {2}sample: true$/m);
  expect(text).toContain("{{< callout");
  // The old picture is the catalog's again.
  expect(readFileSync(join(sample, "sample.jpg"))).toEqual(readFileSync(join(import.meta.dir, "../catalogs/universal/page/static/images/sample.jpg")));
  // Asked again, the page is not written again (Hugo would redraw it).
  const written = statSync(join(sample, "index.md")).mtimeMs;
  await Bun.sleep(20);
  await ws.siteThemes();
  expect(statSync(join(sample, "index.md")).mtimeMs).toBe(written);
});

test("a catalog's sample page is not the theme sample: the theme sample is drawn with the catalog page's picture", async () => {
  const root = join(tmp, "no-catalog-sample");
  const themeDir = join(root, "catalog");
  mkdirSync(join(themeDir, "page/static/images"), { recursive: true });
  writeFileSync(join(themeDir, "page/static/images/sample.jpg"), "picture");
  const site = { root, content: join(root, "content"), pages: join(root, "pages"), themeDir } as Site;
  await writeSample(site);
  const dir = join(root, "content", SAMPLE_DIR);
  const text = readFileSync(join(dir, "index.md"), "utf8");
  expect(text).toMatch(/^rubric:\n {2}sample: true$/m);
  expect(text).toContain("](sample.jpg)");
  expect(readFileSync(join(dir, "sample.jpg"), "utf8")).toBe("picture");
});

// A writer's own page at the sample's address is theirs: never taken for the sample.
const OWN = "---\ntitle: My own sample\n---\n\nWritten by the writer.\n";

test.skipIf(!hugo)("a build keeps a writer's own page at the sample's address", async () => {
  const root = join(tmp, "own-build");
  newSite(root);
  mkdirSync(join(root, "pages", SAMPLE_DIR), { recursive: true });
  writeFileSync(join(root, "pages", SAMPLE_DIR, "index.md"), OWN);
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  expect(readFileSync(join(root, ".rubric/publish/content", SAMPLE_DIR, "index.md"), "utf8")).toContain("Written by the writer.");
  expect(readFileSync(join(root, "public", SAMPLE_DIR, "index.html"), "utf8")).toContain("Written by the writer.");
});

test("the theme list and the server's stop leave a writer's own page at the sample's address", async () => {
  const { root, ws } = await workspace("own-server");
  const drawn = join(root, "content", SAMPLE_DIR, "index.md");
  // The sample first, so the server has one to take away.
  await ws.siteThemes();
  expect(existsSync(drawn)).toBe(true);
  const page = join(root, "pages", SAMPLE_DIR, "index.md");
  mkdirSync(join(root, "pages", SAMPLE_DIR), { recursive: true });
  writeFileSync(page, OWN);
  await ws.fromDisk(page);
  expect((await ws.siteThemes()).post).toBe(true);
  expect(readFileSync(drawn, "utf8")).toContain("Written by the writer.");
  ws.dispose();
  await Bun.sleep(20);
  expect(readFileSync(drawn, "utf8")).toContain("Written by the writer.");
});

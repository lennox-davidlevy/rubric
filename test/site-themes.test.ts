// The theme list for the app, which has no rubric.md open: the site's theme,
// the order by words typed in a field, the choice written to rubric.md on
// disk, and the sample post while the site has none. A new site on the
// universal catalog, with the stub resolver and the stub's ranker.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { atPlace, Cache, FRAME_PAGE, type PageKind } from "../src/core/index.ts";
import { buildSite } from "../src/build.ts";
import { hugoPath } from "../src/hugo.ts";
import { newSite } from "../src/new-site.ts";
import { SAMPLE_DIR } from "../src/server/sample.ts";
import { stubResolver, stubThemeRanker } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const hugo = hugoPath();
const tmp = mkdtempSync(join(tmpdir(), "rubric-site-themes-"));
const open: Workspace[] = [];

async function workspace(name: string, post = true) {
  const root = join(tmp, name);
  newSite(root);
  if (!post) unlinkSync(join(root, "pages/posts/first.md"));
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
  expect(list).toMatchObject({ post: true });
  expect(list.sample).toBeUndefined();
  // A sample a crashed server left behind goes once a post is there.
  mkdirSync(join(root, "content", SAMPLE_DIR), { recursive: true });
  writeFileSync(join(root, "content", SAMPLE_DIR, "index.md"), "---\ntitle: left\n---\n");
  await ws.siteThemes();
  expect(existsSync(join(root, "content", SAMPLE_DIR))).toBe(false);
  writeFileSync(join(root, "rubric.md"), "::: header\n- [Posts](/posts/)\n:::\n\n::: theme hyde-red palette=dracula\n");
  list = await ws.siteThemes();
  expect(list.current).toEqual({ name: "hyde-red", palette: "dracula" });
  // The palettes, and the one each theme starts with.
  expect(list.palette.find((p) => p.name === "dracula")?.colors?.accent).toMatch(/^#[0-9a-f]{6}$/);
  const own = list.themes.find((t) => t.name === "hyde-red")!.palette;
  expect(list.palette.some((p) => p.name === own)).toBe(true);
});

test("words order the whole list; an order that fails leaves it whole and says why", async () => {
  const { ws } = listed;
  const all = ws.site.catalog.themes!.themes.length;
  const ranked = await ws.siteThemes("solarized cream", stubThemeRanker);
  expect(ranked.ranked).toBe("solarized cream");
  expect(ranked.themes[0]!.name).toBe("solarized-light");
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
  await ws.previewTheme({ name: "dracula", palette: "gruvbox-dark" });
  writeFileSync(rubric, "::: theme dracula palette=gruvbox-dark\n");
  await ws.previewTheme(undefined);
  expect(frameTheme(root)).toEqual({ name: "dracula", palette: "gruvbox-dark" });
  // Closed with nothing written, the line's theme is back.
  await ws.previewTheme({ name: "paper" });
  await ws.previewTheme(undefined);
  expect(frameTheme(root)).toEqual({ name: "dracula", palette: "gruvbox-dark" });
});

test.skipIf(!hugo)("a site with no post gets the sample: served in the theme looked at, never listed, built or kept", async () => {
  const { root, ws } = await workspace("first-day", false);
  const sample = join(root, "content", SAMPLE_DIR);
  expect(existsSync(sample)).toBe(false);
  // The posts section's own page is not a post.
  writeFileSync(join(root, "pages/posts/_index.md"), "---\ntitle: Posts\n---\n");
  const list = await ws.siteThemes();
  expect(list.post).toBe(false);
  expect(list.sample).toBe("/posts/rubric-sample/");
  expect((await ws.pages()).pages.some((p) => p.uri.includes("rubric-sample"))).toBe(false);
  expect(existsSync(join(root, "pages/posts/rubric-sample.md")) || existsSync(join(root, "pages", SAMPLE_DIR))).toBe(false);

  // Served by the site's Hugo at its address, in the theme being looked at.
  await ws.previewTheme({ name: "dracula" });
  const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(root), "-d", join(root, "served")]);
  expect(r.stderr.toString()).toBe("");
  const page = readFileSync(join(root, "served/posts/rubric-sample/index.html"), "utf8");
  expect(page).toMatch(/dracula-[^"]*\.css/);
  expect(existsSync(join(root, "served/posts/rubric-sample/sample.jpg"))).toBe(true);
  expect(page).toContain("sample.jpg");
  expect(readFileSync(join(root, "served/index.html"), "utf8")).not.toContain("rubric-sample");

  // Never published.
  expect(await buildSite(await openSite(root), () => {})).toEqual({ public: join(root, "public") });
  expect(existsSync(join(root, "public/posts/rubric-sample"))).toBe(false);

  // Drawn again when asked, gone once the site has a post, and when the server stops.
  await ws.siteThemes();
  expect(existsSync(join(sample, "index.md"))).toBe(true);
  writeFileSync(join(root, "pages/posts/first.md"), "---\ntitle: First\n---\n");
  expect((await ws.siteThemes()).post).toBe(true);
  expect(existsSync(sample)).toBe(false);
  unlinkSync(join(root, "pages/posts/first.md"));
  await ws.siteThemes();
  ws.dispose();
  expect(existsSync(sample)).toBe(false);
});

// A writer's own page at the sample's address is theirs: never taken for the sample.
const OWN = "---\ntitle: My own sample\n---\n\nWritten by the writer.\n";

test.skipIf(!hugo)("a build keeps a writer's own page at the sample's address", async () => {
  const root = join(tmp, "own-build");
  newSite(root);
  mkdirSync(join(root, "pages", SAMPLE_DIR), { recursive: true });
  writeFileSync(join(root, "pages", SAMPLE_DIR, "index.md"), OWN);
  expect(await buildSite(await openSite(root), () => {})).toEqual({ public: join(root, "public") });
  expect(readFileSync(join(root, "content", SAMPLE_DIR, "index.md"), "utf8")).toContain("Written by the writer.");
  expect(readFileSync(join(root, "public", SAMPLE_DIR, "index.html"), "utf8")).toContain("Written by the writer.");
});

test("the theme list and the server's stop leave a writer's own page at the sample's address", async () => {
  const { root, ws } = await workspace("own-server", false);
  const drawn = join(root, "content", SAMPLE_DIR, "index.md");
  // The sample first, so the server has one to take away.
  expect((await ws.siteThemes()).post).toBe(false);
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

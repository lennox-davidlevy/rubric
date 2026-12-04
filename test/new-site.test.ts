// A site from nothing: `rubric new` makes the writer's files only, and
// `rubric build` publishes it with the pinned Hugo, drawn in Paper.

import { afterAll, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { buildSite } from "../src/build.ts";
import { hugoPath } from "../src/hugo.ts";
import { newSite, titleOf } from "../src/new-site.ts";
import { openSite } from "../src/site.ts";

const tmp = mkdtempSync(join(tmpdir(), "rubric-new-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

test("a new site is named for its folder and holds no Hugo settings of Rubric's", async () => {
  const made = newSite(join(tmp, "my-garden"));
  expect(made).toEqual({ root: join(tmp, "my-garden") });
  const config = readFileSync(join(tmp, "my-garden/hugo.toml"), "utf8");
  expect(Bun.TOML.parse(config)).toMatchObject({ title: "My Garden" });
  expect(config).not.toContain("mounts");
  expect(config).not.toMatch(/^theme/m);
  const site = await openSite(join(tmp, "my-garden"));
  expect(site.theme).toBe("paper");
  expect(Object.keys(site.catalog.parts)).toContain("quote");
  expect(titleOf("/x/field_notes")).toBe("Field Notes");
});

test("a folder with anything in it is refused and left alone", () => {
  const full = join(tmp, "full");
  mkdirSync(full);
  writeFileSync(join(full, "notes.txt"), "mine\n");
  expect("error" in newSite(full)).toBe(true);
  expect(existsSync(join(full, "rubric.md"))).toBe(false);
});

test.skipIf(!hugoPath())("a new site builds to public/, with its post drawn in the default theme and parts placed", async () => {
  const root = join(tmp, "built");
  newSite(root);
  writeFileSync(join(root, "pages/posts/first.md"), "---\ntitle: The first post\n---\n\n::: quote size=large\nSaid once.\n:::\n");
  const built = await buildSite(await openSite(root), { say: () => {} });
  expect(built).toMatchObject({ out: join(root, "public") });
  const html = readFileSync(join(root, "public/posts/first/index.html"), "utf8");
  expect(html).toContain("part-quote");
  expect(html).toMatch(/paper-[^"]*\.css/);
  // The draft area and Rubric's config stay out of what is published.
  expect(existsSync(join(root, "public/rubric-frame"))).toBe(false);
  expect(existsSync(join(root, ".rubric/publish/hugo.toml"))).toBe(true);
});

test.skipIf(!hugoPath())("a build draws the site in rubric.md's theme", async () => {
  const root = join(tmp, "themed");
  newSite(root);
  writeFileSync(join(root, "rubric.md"), "::: theme terminal\n");
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  const html = readFileSync(join(root, "public/posts/first/index.html"), "utf8");
  expect(html).toMatch(/terminal-[^"]*\.css/);
  expect(html).not.toMatch(/paper-[^"]*\.css/);
});

test.skipIf(!hugoPath())("a built page finds its styles and scripts from wherever public/ is opened", async () => {
  const root = join(tmp, "portable");
  newSite(root);
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  const html = readFileSync(join(root, "public/posts/first/index.html"), "utf8");
  // Relative to the page, so it works under any path or from disk, where a
  // browser also refuses a file that carries an integrity check.
  expect(html).toMatch(/rel="?stylesheet"? href="?\.\.\/\.\.\/css\//);
  expect(html).not.toMatch(/href="?\/css\//);
  expect(html).not.toContain("integrity=");
});

test("a new site writes rubric.md with theme, header and footer, and home with posts", () => {
  const root = join(tmp, "starter-ground");
  newSite(root);
  const rubric = readFileSync(join(root, "rubric.md"), "utf8");
  expect(rubric).toContain("::: theme paper");
  expect(rubric).toContain("::: header\n- [Posts](/posts/)\n:::");
  expect(rubric).toContain(`::: footer\n- [RSS](/index.xml)\n\n© ${new Date().getFullYear()} Starter Ground\n:::`);
  const home = readFileSync(join(root, "pages/_index.md"), "utf8");
  expect(home).toContain("::: posts");
});

test.skipIf(!hugoPath())("a new site's home page draws exactly one post list, plus the header and footer parts", async () => {
  const root = join(tmp, "home-once");
  newSite(root);
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  const html = readFileSync(join(root, "public/index.html"), "utf8");
  expect(html.match(/class="?post-list\b/g)?.length).toBe(1);
  expect(html).toContain("part-header");
  expect(html).toContain("part-footer");
  expect(html).not.toMatch(/class="?masthead"?/);
  expect(html).not.toMatch(/class="?site-footer"?/);
});

test.skipIf(!hugoPath())("a legacy home page without ::: posts still draws the layout's fallback post list", async () => {
  const root = join(tmp, "home-legacy");
  newSite(root);
  writeFileSync(join(root, "pages/_index.md"), '---\ntitle: "Legacy"\n---\n\nWelcome.\n');
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  const html = readFileSync(join(root, "public/index.html"), "utf8");
  expect(html.match(/class="?post-list\b/g)?.length).toBe(1);
  expect(html).toContain("The first post");
});

test.skipIf(!hugoPath())("a site's own relativeURLs decides how a build links", async () => {
  const root = join(tmp, "absolute");
  newSite(root);
  writeFileSync(join(root, "hugo.toml"), `relativeURLs = false\n${readFileSync(join(root, "hugo.toml"), "utf8")}`);
  expect(await buildSite(await openSite(root), { say: () => {} })).toMatchObject({ out: join(root, "public") });
  expect(readFileSync(join(root, "public/posts/first/index.html"), "utf8")).toMatch(/href="?\/css\//);
});

test("a new site's first post is dated the writer's own day, not UTC's", () => {
  const before = process.env.TZ;
  process.env.TZ = "America/New_York";
  try {
    const root = join(tmp, "evening");
    // 03:00 UTC on 28 November is the evening of the 27th in New York.
    newSite(root, new Date("2026-11-28T03:00:00Z"));
    expect(readFileSync(join(root, "pages/posts/first.md"), "utf8")).toContain("date: 2026-11-27");
  } finally {
    if (before === undefined) delete process.env.TZ;
    else process.env.TZ = before;
  }
});

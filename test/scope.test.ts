// Where a frame part shows (docs/app-interface.md, sitting 2): `on=` on its
// line in rubric.md. Its value is checked, rubric/frame and rubric/frameEdit
// carry it, completion offers it, and Hugo draws each part on its kinds of
// page only. A small site on the universal catalog with the stub resolver.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { atPlace, Cache, FRAME_PAGE, fixesFor, parsePlain, validatePlain, type PageKind } from "../src/core/index.ts";
import { hugoPath } from "../src/hugo.ts";
import { stubResolver } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const repo = join(import.meta.dir, "..");
const hugo = hugoPath();
let tmp: string;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-scope-"));
});
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const masthead = {
  "parts/masthead/part.yaml": "name: masthead\ndescription: A tall header.\nplace: site\nfor: header\nchildren: true\nsettings:\n  layout:\n    type: choice\n    default: split\n    values:\n      split: s\n      centered: c\n  sticky:\n    type: choice\n    default: scrolls\n    values:\n      scrolls: s\n      stays: t\n",
  "parts/masthead/part.html": `<header class="part part-masthead">{{ .inner }}</header>\n`,
  "parts/masthead/part.css": ".part-masthead { color: var(--ink); }\n",
};

// A site with a home page, a page, a dated post with a tag (so a tag page),
// and this rubric.md.
function makeSite(name: string, rubric: string, more: Record<string, string> = {}): string {
  const dir = join(tmp, name);
  const files: Record<string, string> = {
    "hugo.toml": `baseURL = "/"\ntitle = "Field Notes"\ntheme = "universal"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\ndisableKinds = ["sitemap", "rss"]\n\n[markup.goldmark.renderer]\nunsafe = true\n`,
    "rubric.md": rubric,
    "pages/_index.md": "---\ntitle: Home\n---\n\nHello.\n",
    "pages/about.md": "---\ntitle: About\n---\n\nAbout the site.\n",
    "pages/posts/rice.md": "---\ntitle: Rice\ndate: 2026-11-01\ntags: [cooking]\n---\n\nThe rice.\n",
    ...more,
  };
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(dir, path, ".."), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  return dir;
}

async function workspace(dir: string): Promise<Workspace> {
  const site = await openSite(dir);
  let ws: Workspace | undefined;
  const current = () => ws?.site ?? site;
  const resolver = (d: string, p: PageKind) => stubResolver(atPlace(current().catalog, p === "site" ? "site" : "writing"), 5)(d, p);
  ws = new Workspace(site, await Cache.load(site.cache), resolver, () => {}, { idleMs: 5, waitMs: 1000, drawMs: 5 });
  return ws;
}

describe("on= in rubric.md", () => {
  let catalog: Awaited<ReturnType<typeof openSite>>["catalog"];
  beforeAll(async () => {
    catalog = (await openSite(makeSite("check", ""))).catalog;
  });
  const problems = (line: string) => validatePlain(parsePlain(line)!, catalog, 0);

  test("takes home, pages and posts on a page's part, and nothing else", () => {
    expect(problems("banner on=home")).toEqual([]);
    expect(problems("footer on=pages,posts")).toEqual([]);
    const bad = problems("banner on=home,kitchen");
    expect(bad.map((d) => d.code)).toEqual(["unknown-scope"]);
    expect("banner on=home,kitchen".slice(bad[0]!.start, bad[0]!.end)).toBe("kitchen");
  });

  test("a post's part shows on posts only", () => {
    expect(problems("tags on=posts")).toEqual([]);
    expect(problems("tags on=home").map((d) => d.code)).toEqual(["unknown-scope"]);
  });

  test("a part for the writing has no on", () => {
    expect(problems("quote on=home").map((d) => d.code)).toEqual(["unknown-setting"]);
  });

  test("the fix takes out the word, and on= with it when nothing is left", () => {
    const fix = (text: string) => {
      const [d] = problems(text);
      const [f] = fixesFor(`::: ${text}`, catalog, "site", { ...d!, start: d!.start + 4, end: d!.end + 4 });
      const e = f!.edit;
      const line = `::: ${text}`;
      return line.slice(0, e.startChar) + e.newText + line.slice(e.endChar);
    };
    expect(fix("banner on=home,kitchen")).toBe("::: banner on=home");
    expect(fix("banner on=kitchen variant=x")).toBe("::: banner variant=x");
    expect(fix("tags on=home")).toBe("::: tags");
  });
});

describe("rubric/frame and rubric/frameEdit", () => {
  const rubric = "::: theme paper\n\n<!-- kept -->\n::: header sticky=stays\n- [About](/about/)\n:::\n\n::: banner on=home\nNew menus.\n:::\n\n::: tags\n\n::: footer\n:::\n";
  let dir: string;
  let ws: Workspace;
  beforeAll(async () => {
    dir = makeSite("edit", rubric, masthead);
    ws = await workspace(dir);
  });
  afterAll(() => ws.dispose());

  test("each part says where it shows, where it would by default, and where it may", async () => {
    const f = await ws.frame();
    const by = (n: string) => [...f.page, ...f.post].find((p) => p.name === n)!;
    expect(by("banner")).toMatchObject({ scope: ["home"], scopeDefault: ["home", "pages", "posts"] });
    expect(by("header")).toMatchObject({ scope: ["home", "pages", "posts"] });
    expect(by("tags")).toMatchObject({ scope: ["posts"], scopeDefault: ["posts"], scopeAllowed: ["posts"] });
    // Catalog 16's frame parts: a series belongs to posts, to-top to every page.
    expect(f.post.find((p) => p.name === "series")).toMatchObject({ on: false, scopeAllowed: ["posts"] });
    expect(f.page.find((p) => p.name === "to-top")).toMatchObject({ on: false, scopeAllowed: ["home", "pages", "posts"] });
  });

  test("writes on= only when it differs from the default, the rest byte for byte", async () => {
    const pages = await ws.frameEdit({ part: "footer", scope: ["pages", "home"] });
    expect(pages).toEqual({ text: rubric.replace("::: footer\n", "::: footer on=home,pages\n") });
    const every = await ws.frameEdit({ part: "banner", scope: ["home", "pages", "posts"] });
    expect(every).toEqual({ text: rubric.replace("::: banner on=home\n", "::: banner\n") });
    const sticky = await ws.frameEdit({ part: "header", scope: ["posts"] });
    expect(sticky).toEqual({ text: rubric.replace("::: header sticky=stays\n", "::: header sticky=stays on=posts\n") });
    // A post's part shows on posts whatever is asked.
    expect(await ws.frameEdit({ part: "tags", scope: ["home"] })).toEqual({ text: rubric });
  });

  test("a stand-in takes the place of the built-in where it showed, and still loads with on", async () => {
    const res = await ws.frameEdit({ part: "masthead", on: true, scope: ["home"] });
    expect("text" in res && res.text).toContain("::: masthead on=home\n- [About](/about/)\n:::");
    const f = await ws.frame();
    expect(f.page.find((p) => p.name === "masthead")).toMatchObject({ changeable: true, own: true });
    // Its own settings are its own: on is not one it has to have.
    const site = await openSite(dir);
    expect(site.ownProblems).toEqual([]);
    expect(Object.keys(site.catalog.parts.masthead!.settings)).not.toContain("on");
    expect(validatePlain(parsePlain("masthead sticky=stays on=home")!, site.catalog, 0)).toEqual([]);
  });

  test("the part menu sets on in place, its default leaving none", async () => {
    const file = join(dir, "rubric.md");
    await ws.open(file, rubric);
    expect(await ws.part(file, 7, { name: "on", value: "home,posts" })).toEqual({ replace: "::: banner on=home,posts" });
    expect(await ws.part(file, 7, { name: "on", value: "home,pages,posts" })).toEqual({ replace: "::: banner" });
    const view = await ws.part(file, 11);
    expect(view && "scope" in view && view.scope).toEqual({ value: ["posts"], default: ["posts"], allowed: ["posts"] });
    await ws.close(file);
  });

  test("completion offers on, then the kinds not yet named", async () => {
    const file = join(dir, "rubric.md");
    await ws.open(file, "::: banner on=home,\n:::\n\n::: footer \n");
    const kinds = ws.complete(file, 0, "::: banner on=home,".length);
    expect(kinds.map((c) => c.newText).sort()).toEqual(["pages", "posts"]);
    expect(ws.complete(file, 3, "::: footer ".length).map((c) => c.label)).toContain("on");
    await ws.close(file);
  });

  test("Tab in rubric.md groups the frame by every page and every post, marking what is on", async () => {
    const file = join(dir, "rubric.md");
    const res = await ws.parts(file);
    const parts = "parts" in res ? res.parts : [];
    const by = (n: string) => parts.find((p) => p.name === n);
    expect(by("footer")).toMatchObject({ inUse: true });
    expect(by("breadcrumbs")?.inUse).toBeUndefined();
    expect(by("tags")?.group).not.toBe(by("footer")?.group);
    // Every page's parts come before every post's.
    expect(parts.findIndex((p) => p.name === "breadcrumbs")).toBeLessThan(parts.findIndex((p) => p.name === "tags"));
  });

  test("the frame page lists each part's kinds", async () => {
    const file = join(dir, "rubric.md");
    writeFileSync(file, rubric);
    await ws.fromDisk(file);
    await ws.settle();
    const entries = JSON.parse(readFileSync(join(dir, "content", FRAME_PAGE), "utf8")).frame as { part: string; on: string[] }[];
    expect(entries.find((e) => e.part === "banner")?.on).toEqual(["home"]);
    expect(entries.find((e) => e.part === "tags")?.on).toEqual(["posts"]);
  });
});

describe.skipIf(!hugo)("Hugo draws each part on its kinds of page", () => {
  const rubric = "::: theme paper\n\n::: header\n- [About](/about/)\n:::\n\n::: banner on=home\nNew menus.\n:::\n\n::: breadcrumbs on=pages\n\n::: tags\n\n::: footer\n:::\n";
  let out: string;
  const html = (path: string) => readFileSync(join(out, path, "index.html"), "utf8");

  beforeAll(async () => {
    const dir = makeSite("built", rubric);
    const ws = await workspace(dir);
    await ws.fromDisk(join(dir, "rubric.md"));
    await ws.buildAll();
    ws.dispose();
    out = join(tmp, "built-public");
    const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(dir), "-d", out], { stderr: "pipe" });
    expect(r.stderr.toString()).toBe("");
  });

  test("a banner on home is on home only", () => {
    expect(html("")).toContain("part-banner");
    expect(html("about")).not.toContain("part-banner");
    expect(html("posts/rice")).not.toContain("part-banner");
  });

  test("on=pages is on a page and a tag page, not home or a post", () => {
    expect(html("about")).toContain("part-breadcrumbs");
    expect(html("tags/cooking")).toContain("part-breadcrumbs");
    expect(html("")).not.toContain("part-breadcrumbs");
    expect(html("posts/rice")).not.toContain("part-breadcrumbs");
  });

  test("tags with no on are on posts only", () => {
    expect(html("posts/rice")).toContain("part-tags");
    expect(html("about")).not.toContain("part-tags");
    expect(html("tags/cooking")).not.toContain("part-tags");
  });

  test("a built site has no frame markers", () => {
    for (const p of ["", "about", "posts/rice", "tags/cooking"]) expect(html(p)).not.toContain("data-rubric-frame");
  });
});

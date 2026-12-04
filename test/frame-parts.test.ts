// Frame parts of the site's own (docs/app-parts.md, sitting 1): a part in
// parts/ that stands for a built-in frame part (`for: header`), a variant of
// one, and a frame part drafted from a `new:` line in rubric.md, kept into
// the block it stands for. A small site on the universal catalog, the stub
// resolver and the stub harness.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { stringify } from "yaml";
import { atPlace, Cache, CatalogError, FRAME_PAGE, parseOwnPart, type PageKind } from "../src/core/index.ts";
import { hugoPath } from "../src/hugo.ts";
import { changeable } from "../src/parts.ts";
import { brief, checkDraft } from "../src/server/draft.ts";
import { stubHarness, stubResolver } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const repo = join(import.meta.dir, "..");
const hugo = hugoPath();
let tmp: string;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-frame-parts-"));
});
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

// A site with these pages, rubric.md and parts in parts/<name>/.
function makeSite(name: string, rubric: string, parts: Record<string, { yaml: string; html: string }> = {}): string {
  const dir = join(tmp, name);
  const files: Record<string, string> = {
    "hugo.toml": `baseURL = "/"\ntitle = "Field Notes"\ntheme = "universal"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\ndisableKinds = ["sitemap", "taxonomy", "term", "rss"]\n\n[markup.goldmark.renderer]\nunsafe = true\n`,
    "rubric.md": rubric,
    "pages/_index.md": "---\ntitle: Home\n---\n\nHello.\n",
    "pages/about.md": "---\ntitle: About\n---\n\nAbout the site.\n",
    "pages/bare.md": "---\ntitle: Bare\nhide: [header]\n---\n\nNo header here.\n",
  };
  for (const [part, f] of Object.entries(parts)) {
    files[`parts/${part}/part.yaml`] = f.yaml;
    files[`parts/${part}/part.html`] = f.html;
    files[`parts/${part}/part.css`] = `.part-${part} { color: var(--ink); }\n`;
  }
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
  ws = new Workspace(site, await Cache.load(site.cache), resolver, () => {}, {
    idleMs: 5, waitMs: 1000, drawMs: 5,
    harness: (d, prompt, signal, log, use, resume, how) => stubHarness(current().catalog, 5)(d, prompt, signal, log, use, resume, how),
    drafter: () => ({ full: "stub", short: "stub" }),
  });
  return ws;
}

const HEADER_SETTINGS = "settings:\n  layout:\n    type: choice\n    default: split\n    values:\n      split: s\n      centered: c\n      stacked: t\n  sticky:\n    type: choice\n    default: scrolls\n    values:\n      scrolls: s\n      stays: t\n";
const masthead = {
  yaml: `name: masthead\ndescription: A tall header.\nplace: site\nfor: header\nchildren: true\n${HEADER_SETTINGS}`,
  html: `<header class="part part-masthead">{{ with .inner }}<nav>{{ . }}</nav>{{ end }}</header>\n`,
};
const sideColumn = {
  yaml: "name: side-column\ndescription: A column.\nplace: site\nfor: sidebar\nchildren: true\nsettings:\n  side:\n    type: choice\n    default: left\n    values:\n      left: l\n      right: r\n",
  html: `<aside class="part part-side-column part-sidebar" id="sidebar-{{ .s.side }}" popover>{{ .inner }}</aside>\n`,
};

describe("reading a frame part of the site's own", () => {
  test("only a frame part of the site's own carries for:; a variant or a part for the writing with one is a problem", async () => {
    const site = await openSite(makeSite("read-for", ""));
    const frame = ["header"];
    const variant = masthead.yaml.replace("name: masthead", "name: masthead--tall");
    expect(() => parseOwnPart(variant, site.catalog, frame)).toThrow(CatalogError);
    expect(parseOwnPart(variant.replace("for: header\n", ""), site.catalog, frame).part.place).toBe("site");
    const writing = "name: aside-box\ndescription: A box.\nchildren: true\nfor: header\nbody: Words.\n";
    expect(() => parseOwnPart(writing, site.catalog, frame)).toThrow(CatalogError);
  });

  test("for: names the built-in it stands for; none, or one that is not a frame part, is a problem naming the choices", async () => {
    const site = await openSite(makeSite("read", ""));
    const frame = ["header", "footer"];
    expect(parseOwnPart(masthead.yaml, site.catalog, frame).part.for).toBe("header");
    const none = () => parseOwnPart(masthead.yaml.replace("for: header\n", ""), site.catalog, frame);
    expect(none).toThrow(CatalogError);
    expect(none).toThrow(/header/);
    expect(() => parseOwnPart(masthead.yaml.replace("for: header", "for: quote"), site.catalog, frame)).toThrow(CatalogError);
  });

  test("search keeps its script, so it stays fixed; the sidebar can change", async () => {
    const site = await openSite(makeSite("fixed", ""));
    expect(changeable(site.shared, "search", site.themeDir)).toBe(false);
    expect(changeable(site.shared, "sidebar", site.themeDir)).toBe(true);
    expect(changeable(site.shared, "header", site.themeDir)).toBe(true);
  });

  test("rubric/frame says which parts can change, the site's own beside the built-in", async () => {
    const ws = await workspace(makeSite("framelist", "", { masthead }));
    const f = await ws.frame();
    const names = f.page.map((p) => p.name);
    expect(names.indexOf("masthead")).toBe(names.indexOf("header") + 1);
    const by = (n: string) => f.page.find((p) => p.name === n)!;
    expect([by("header").changeable, by("masthead").changeable, by("search").changeable, by("sidebar").changeable]).toEqual([true, true, false, true]);
    ws.dispose();
  });

  test("a frame part is offered only in rubric.md, and a part for the writing only in a page", async () => {
    const dir = makeSite("offered", "", { masthead });
    const ws = await workspace(dir);
    const inPage = await ws.parts(join(dir, "pages/about.md"));
    const inRubric = await ws.parts(join(dir, "rubric.md"));
    const names = (r: typeof inPage) => ("parts" in r ? r.parts.map((p) => p.name) : []);
    expect(names(inPage)).toContain("quote");
    expect(names(inPage)).not.toContain("masthead");
    expect(names(inPage)).not.toContain("header");
    expect(names(inRubric)).toContain("masthead");
    expect(names(inRubric)).not.toContain("quote");
    ws.dispose();
  });
});

describe("drawn in the place of what it stands for", () => {
  const links = "- [Posts](/posts/)\n-  [About]( /about/ )\n";
  const rubric = `::: theme paper\n\n::: header sticky=stays\n${links}:::\n\n::: footer\n:::\n`;
  let dir: string;
  let ws: Workspace;

  beforeAll(async () => {
    dir = makeSite("drawn", rubric, { masthead, "side-column": sideColumn, "header--tall": { yaml: `name: header--tall\ndescription: taller\nplace: site\nchildren: true\n${HEADER_SETTINGS}`, html: `<header class="part part-header--tall">{{ .inner }}</header>\n` } });
    ws = await workspace(dir);
  });
  afterAll(() => ws.dispose());

  test("switching between the built-in and the stand-in keeps the links byte for byte", async () => {
    await ws.open(join(dir, "rubric.md"), rubric);
    const on = await ws.frameEdit({ part: "masthead", on: true });
    if (!("text" in on)) throw new Error(on.error);
    expect(on.text).toBe(rubric.replace("::: header sticky=stays", "::: masthead"));
    await ws.change(join(dir, "rubric.md"), on.text);
    const back = await ws.frameEdit({ part: "header", on: true });
    if (!("text" in back)) throw new Error(back.error);
    expect(back.text).toBe(rubric.replace("::: header sticky=stays", "::: header"));
    await ws.close(join(dir, "rubric.md"));
  });

  test("a variant of a frame part draws on its line only", async () => {
    await ws.open(join(dir, "rubric.md"), rubric.replace("::: header sticky=stays", "::: header variant=tall"));
    await ws.settle();
    const page = () => JSON.parse(readFileSync(join(dir, "content", FRAME_PAGE), "utf8")).frame as { part: string; family?: string }[];
    expect(page().find((e) => e.family === "header" || e.part === "header")).toEqual(expect.objectContaining({ part: "header--tall", family: "header" }));
    await ws.change(join(dir, "rubric.md"), rubric);
    await ws.settle();
    expect(page().map((e) => e.part)).toContain("header");
    expect(page().map((e) => e.part)).not.toContain("header--tall");
    await ws.close(join(dir, "rubric.md"));
  });

  test.skipIf(!hugo)("Hugo draws the stand-in with the site's links and no other header; a page leaving the header out leaves it out", async () => {
    const framed = `::: masthead\n${links}:::\n\n::: side-column\n[Here](/)\n:::\n`;
    writeFileSync(join(dir, "rubric.md"), framed);
    await ws.fromDisk(join(dir, "rubric.md"));
    await ws.buildAll();
    const out = join(tmp, "drawn-public");
    const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(dir), "-d", out], { stderr: "pipe" });
    expect(r.stderr.toString()).toBe("");
    const about = readFileSync(join(out, "about/index.html"), "utf8");
    expect(about).toContain('class="part part-masthead"');
    expect(about).toMatch(/<nav>[\s\S]*href="?\/about\/"?[\s\S]*<\/nav>/);
    expect(about).not.toContain("part-header ");
    expect(about).not.toContain('class="masthead"');
    // The sidebar's stand-in brings the built-in's script, which closes it on a wide screen.
    expect(about).toMatch(/src="?\/js\/parts\/sidebar/);
    const bare = readFileSync(join(out, "bare/index.html"), "utf8");
    expect(bare).not.toContain("part-masthead");
    expect(bare).not.toContain('class="masthead"');
    rmSync(out, { recursive: true, force: true });
  });
});

describe("a frame part drafted in rubric.md", () => {
  const rubric = "::: theme paper\n\r\n::: header sticky=stays\n- [Posts](/posts/)\n- [About](/about/)\n:::\n\n::: new: header with a big title\n:::\n\n::: footer\n:::\n".replace("\r\n", "\n");
  let dir: string;
  let ws: Workspace;
  const file = () => join(dir, "rubric.md");

  beforeAll(async () => {
    dir = makeSite("drafted", rubric);
    ws = await workspace(dir);
    await ws.open(file(), rubric);
    await ws.settle();
  });
  afterAll(async () => {
    await ws.drafted();
    ws.dispose();
  });

  test("reaches ready, drawn in the header's place with its links while its line shows it", async () => {
    await ws.build(file(), 7);
    await ws.drafted();
    const view = ws.draft(file(), 7);
    expect(view?.status).toBe("ready");
    const entries = JSON.parse(readFileSync(join(dir, "content", FRAME_PAGE), "utf8")).frame as { part: string; family?: string; body: string }[];
    const header = entries.filter((e) => (e.family ?? e.part) === "header");
    expect(header).toEqual([expect.objectContaining({ part: view!.name, family: "header", body: "- [Posts](/posts/)\n- [About](/about/)" })]);
  });

  test("is never kept for every theme", async () => {
    const r = await ws.keep(file(), 7, true);
    expect(r.error).toBeDefined();
    expect(readdirSync(dir)).not.toContain("parts");
  });

  test("kept, its line becomes its block with the header's links, the header's block goes, and every other byte stays", async () => {
    const name = ws.draft(file(), 7)!.name!;
    const r = await ws.keep(file(), 7, false);
    expect(r.error).toBeUndefined();
    expect(r.text).toBe(`::: theme paper\n\n::: ${name}\n- [Posts](/posts/)\n- [About](/about/)\n:::\n\n::: footer\n:::\n`);
    expect(readdirSync(join(dir, "parts"))).toEqual([name]);
  });
});

describe("Change… on a frame part's line", () => {
  test("drafts a variant drawn in its place, and keeping it sets the line's variant", async () => {
    const rubric = "::: header : taller please\n- [Posts](/posts/)\n:::\n";
    const dir = makeSite("variant", rubric);
    const ws = await workspace(dir);
    const file = join(dir, "rubric.md");
    await ws.open(file, rubric);
    await ws.settle();
    await ws.build(file, 0, { variant: true });
    await ws.drafted();
    const view = ws.draft(file, 0)!;
    expect(view.status).toBe("ready");
    const entries = JSON.parse(readFileSync(join(dir, "content", FRAME_PAGE), "utf8")).frame as { part: string; family?: string }[];
    expect(entries).toEqual([expect.objectContaining({ part: view.name, family: "header" })]);
    const r = await ws.keep(file, 0, false);
    expect(r.replace).toBe(`::: header variant=${view.name!.slice("header--".length)}`);
    expect(readdirSync(join(dir, "parts"))).toEqual([view.name!]);
    ws.dispose();
  });
});

describe("Change… on a kept frame part of the site's own", () => {
  test("drafts a variant that stands for nothing itself, and keeping it sets the line's variant", async () => {
    const rubric = "::: masthead : taller please\n- [Posts](/posts/)\n:::\n";
    const own = { ...masthead, yaml: `${masthead.yaml}body: "- [About](/about/)"\n` };
    const dir = makeSite("variant-own", rubric, { masthead: own });
    const ws = await workspace(dir);
    const file = join(dir, "rubric.md");
    await ws.open(file, rubric);
    await ws.settle();
    await ws.build(file, 0, { variant: true });
    await ws.drafted();
    const view = ws.draft(file, 0)!;
    expect(view.status).toBe("ready");
    const r = await ws.keep(file, 0, false);
    expect(r.replace).toBe(`::: masthead variant=${view.name!.slice("masthead--".length)}`);
    expect(readFileSync(join(dir, "parts", view.name!, "part.yaml"), "utf8")).not.toMatch(/^for:/m);
    ws.dispose();
  });

  test("a reroll with changes drafts it again under its own name, and keeping the take writes over it", async () => {
    const rubric = "::: masthead\n- [Posts](/posts/)\n:::\n";
    const dir = makeSite("reroll-own", rubric, { masthead: { ...masthead, yaml: `${masthead.yaml}body: "- [About](/about/)"\n` } });
    const ws = await workspace(dir);
    const file = join(dir, "rubric.md");
    await ws.open(file, rubric);
    await ws.settle();
    await ws.build(file, 0, { change: "a thinner rule" });
    await ws.drafted();
    expect(ws.draft(file, 0)).toMatchObject({ status: "ready", name: "masthead", of: "masthead", takes: 2 });
    const r = await ws.keep(file, 0, false);
    expect(r.error).toBeUndefined();
    expect(r.replace).toBeUndefined();
    expect(readdirSync(join(dir, "parts"))).toEqual(["masthead"]);
    expect(readFileSync(join(dir, "parts/masthead/part.html"), "utf8")).toContain(`data-change="a thinner rule"`);
    expect(readFileSync(join(dir, "parts/masthead/part.yaml"), "utf8")).toMatch(/^for: header$/m);
    ws.dispose();
  });

  test("another take of a kept frame variant is not asked for for:, and a new variant is told to leave it out", async () => {
    const tall = { yaml: `name: header--tall\ndescription: Taller.\nplace: site\nchildren: true\n${HEADER_SETTINGS}`, html: `<header class="part part-header--tall">{{ .inner }}</header>\n` };
    const dir = makeSite("brief-own", "", { masthead, "header--tall": tall });
    const site = await openSite(dir);
    const take = brief(site, { words: "taller", inside: "", of: "header--tall" });
    expect(take).toMatch(/`place: site`/);
    expect(take).not.toMatch(/`for: /);
    const variant = brief(site, { words: "taller", inside: "", variant: "masthead" });
    expect(variant).toMatch(/no `for:`/);
  });
});

describe("checking a frame draft", () => {
  test("one missing a setting of the part it stands for is refused", async () => {
    const dir = makeSite("check", "");
    const site = await openSite(dir);
    const draft = join(dir, "draft");
    mkdirSync(draft);
    writeFileSync(join(draft, "part.yaml"), masthead.yaml.replace(/  sticky:[\s\S]*$/, ""));
    writeFileSync(join(draft, "part.html"), masthead.html);
    writeFileSync(join(draft, "part.css"), ".part-masthead { color: var(--ink); }\n");
    const { problems } = await checkDraft(site, draft, "a tall header", undefined, undefined, true);
    expect(problems.some((p) => p.includes("sticky"))).toBe(true);
  });

  // A draft folder with these files.
  function draftOf(dir: string, name: string, yaml: string, html: string, css = `.part-${name} { color: var(--ink); }\n`): string {
    const draft = join(dir, `draft-${name}`);
    mkdirSync(draft);
    writeFileSync(join(draft, "part.yaml"), yaml);
    writeFileSync(join(draft, "part.html"), html);
    writeFileSync(join(draft, "part.css"), css);
    return draft;
  }

  test.skipIf(!hugo)("a variant and another take of a kept frame part are held to it and drawn in its place", async () => {
    const dir = makeSite("check-own", "::: masthead\n- [About](/about/)\n:::\n", { masthead });
    const site = await openSite(dir);
    const yaml = `${masthead.yaml}body: "- [About](/about/)"\n`;
    const tall = draftOf(dir, "masthead--tall", yaml.replace("name: masthead", "name: masthead--tall").replace("for: header\n", ""), masthead.html.replaceAll("part-masthead", "part-masthead--tall"));
    const again = draftOf(dir, "masthead", yaml, masthead.html);
    const [variant, take] = await Promise.all([checkDraft(site, tall, "taller", undefined, "masthead"), checkDraft(site, again, undefined, "masthead")]);
    expect(variant).toEqual({ name: "masthead--tall", problems: [] });
    expect(take).toEqual({ name: "masthead", problems: [] });
  });

  test.skipIf(!hugo)("a stand-in drawn as its built-in is, with an auto margin, passes for every built-in that draws from the page", async () => {
    const dir = makeSite("check-built", "");
    const site = await openSite(dir);
    const results = await Promise.all(["cover", "tags", "page-contents", "pager", "related", "languages"].map((family) => {
      const built = site.shared.parts[family]!;
      const name = `own-${family}`;
      const yaml = `name: ${name}\ndescription: Its own.\nplace: site\nfor: ${family}\n${built.empty ? "empty: true\n" : "children: true\n"}${Object.keys(built.settings).length ? stringify({ settings: built.settings }) : ""}`;
      const html = readFileSync(join(repo, "catalogs/universal/layouts/_partials/parts", `${family}.html`), "utf8").replaceAll(`part-${family}`, `part-${name}`);
      return checkDraft(site, draftOf(dir, name, yaml, html, `.part-${name} { margin-inline: auto; }\n`), undefined, undefined, undefined, true);
    }));
    expect(results.flatMap((r) => r.problems)).toEqual([]);
  });
});

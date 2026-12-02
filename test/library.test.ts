// The Parts screen's server side (docs/app-parts.md, sitting 2): the list of
// every part the site can use, removing a part of the site's own by name, and
// the preview page of one part. A small site on the universal catalog, the
// stub resolver.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { atPlace, Cache, type PageKind } from "../src/core/index.ts";
import { buildSite } from "../src/build.ts";
import { hugoPath } from "../src/hugo.ts";
import { DRAFT_INDEX } from "../src/parts.ts";
import { PREVIEW_DIR, PREVIEW_URL, type LibraryEntry } from "../src/server/library.ts";
import { stubResolver } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const repo = join(import.meta.dir, "..");
const hugo = hugoPath();
let tmp: string;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-library-"));
});
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const own = (name: string, yaml = "") => ({
  [`parts/${name}/part.yaml`]: `name: ${name}\ndescription: Part ${name}.\nchildren: true\n${yaml}`,
  [`parts/${name}/part.html`]: `<div class="part part-${name}">{{ .inner }}</div>\n`,
  [`parts/${name}/part.css`]: `.part-${name} { color: var(--ink); }\n`,
});

function makeSite(name: string, files: Record<string, string>): string {
  const dir = join(tmp, name);
  const all: Record<string, string> = {
    "hugo.toml": `baseURL = "/"\ntitle = "Field Notes"\ntheme = "universal"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\ndisableKinds = ["sitemap", "taxonomy", "term"]\n\n[markup.goldmark.renderer]\nunsafe = true\n`,
    "rubric.md": "::: theme paper\n\n::: header\n- [Posts](/posts/)\n:::\n",
    "pages/_index.md": "---\ntitle: Home\n---\n\nHello.\n",
    "pages/posts/first.md": "---\ntitle: First\ndate: 2026-05-01\n---\n\nA walk.\n",
    ...files,
  };
  for (const [path, text] of Object.entries(all)) {
    mkdirSync(join(dir, path, ".."), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  return dir;
}

async function workspace(dir: string, notes?: Map<string, { code: string; line: number }[]>): Promise<Workspace> {
  const site = await openSite(dir);
  let ws: Workspace | undefined;
  const current = () => ws?.site ?? site;
  const resolver = (d: string, p: PageKind) => stubResolver(atPlace(current().catalog, p === "site" ? "site" : "writing"), 5)(d, p);
  ws = new Workspace(site, await Cache.load(site.cache), resolver, (f, n) => notes?.set(f, n), { idleMs: 5, waitMs: 1000, drawMs: 5 });
  return ws;
}

const record = (lines: object[]) => lines.map((l) => JSON.stringify(l)).join("\n") + "\n";
const names = (list: LibraryEntry[]) => list.map((e) => e.name);

describe("the list", () => {
  let dir: string;
  let ws: Workspace;

  beforeAll(async () => {
    dir = makeSite("list", {
      ...own("tide-table"),
      ...own("tide-table--dark"),
      ...own("moon-ring"),
      ...own("lead--soft"),
      "pages/posts/tides.md": "---\ntitle: Tides\ndate: 2026-06-01\n---\n\n::: tide-table\nHigh at six.\n:::\n",
      [DRAFT_INDEX]: record([
        // Asked with the writer's words, then another take of it asked with its description.
        { id: "a", words: "a table of the tides", status: "ready", name: "tide-table", outcome: "kept for the site", started: "2026-11-01T10:00:00.000Z", seconds: 20 },
        { id: "b", words: "Part tide-table.", of: "tide-table", status: "ready", name: "tide-table", outcome: "kept for the site", started: "2026-11-20T10:00:00.000Z", seconds: 5 },
        { id: "c", words: "darker", variant: "tide-table", status: "ready", name: "tide-table--dark", outcome: "kept as a variant", started: "2026-11-21T10:00:00.000Z", seconds: 5 },
        { id: "d", words: "a cancelled one", status: "ready", name: "moon-ring", outcome: "cancelled", started: "2026-12-01T10:00:00.000Z" },
      ]),
    });
    // No kept line for moon-ring: its folder's time, older than tide-table's keep.
    utimesSync(join(dir, "parts/moon-ring"), new Date("2026-10-01"), new Date("2026-10-01"));
    ws = await workspace(dir);
  });
  afterAll(() => ws.dispose());

  test("the site's own come first, newest first, with the words first asked and when kept, each variant under its part", async () => {
    const answer = await ws.library();
    if (!("parts" in answer)) throw new Error(answer.error);
    const list = answer.parts;
    const at = (n: string) => list.findIndex((e) => e.name === n);
    expect(names(list).slice(0, 3)).toEqual(["tide-table", "tide-table--dark", "moon-ring"]);
    const tide = list[0]!;
    expect(tide).toMatchObject({ kind: "own", place: "writing", words: "a table of the tides", writing: true, changeable: true });
    expect(tide.date).toBe("2026-11-20T10:00:05.000Z");
    expect(list[1]).toMatchObject({ kind: "variant", of: "tide-table", words: "darker" });
    expect(list[2]!.words).toBeUndefined();
    expect(list[2]!.date?.startsWith("2026-10-01")).toBe(true);
    // A variant of the catalog's part is under that part, in its group.
    expect(at("lead--soft")).toBe(at("lead") + 1);
    expect(list[at("lead")]!.group).toBeDefined();
    // The frame's parts last, and never a draft.
    expect(list.at(-1)!.place).toBe("site");
    expect(list.findIndex((e) => e.place === "site")).toBeGreaterThan(at("lead"));
    expect(list.find((e) => e.name === "search")).toMatchObject({ changeable: false, kind: "catalog" });
    expect(list.find((e) => e.name === "sidebar")?.changeable).toBe(true);
  });

  test("uses count blocks and pages from open text over disk, and rubric.md for the frame", async () => {
    const tides = join(dir, "pages/posts/tides.md");
    await ws.open(tides, "---\ntitle: Tides\ndate: 2026-06-01\n---\n\n::: tide-table\nA.\n:::\n\n::: tide-table\nB.\n:::\n");
    await ws.open(join(dir, "pages/posts/first.md"), "---\ntitle: First\n---\n\n::: tide-table\nC.\n:::\n");
    const answer = await ws.library();
    if (!("parts" in answer)) throw new Error(answer.error);
    expect(answer.parts.find((e) => e.name === "tide-table")?.uses).toEqual({ blocks: 3, pages: 2 });
    expect(answer.parts.find((e) => e.name === "header")?.uses).toEqual({ blocks: 1, pages: 1 });
    expect(answer.parts.find((e) => e.name === "moon-ring")?.uses).toEqual({ blocks: 0, pages: 0 });
    await ws.close(tides);
    await ws.close(join(dir, "pages/posts/first.md"));
  });

  test("with words, the parts for the writing in Jev's order", async () => {
    const answer = await ws.library(undefined, "quote");
    if (!("parts" in answer)) throw new Error(answer.error);
    expect(answer.parts[0]?.name).toBe("quote");
    expect(answer.parts.every((e) => e.place === "writing")).toBe(true);
  });
});

describe("removing a part by name", () => {
  test("moves it and its variants to the record, forgets them, and the lines that used it are unknown", async () => {
    const notes = new Map<string, { code: string; line: number }[]>();
    const dir = makeSite("remove", { ...own("tide-table"), ...own("tide-table--dark") });
    const ws = await workspace(dir, notes);
    const page = join(dir, "pages/posts/tides.md");
    await ws.open(page, "---\ntitle: Tides\n---\n\n::: tide-table\nHigh at six.\n:::\n");
    await ws.settle();
    expect(readFileSync(join(dir, "content/posts/tides.md"), "utf8")).toContain("{{< tide-table");
    expect("error" in (await ws.libraryRemove("quote"))).toBe(true);
    const done = await ws.libraryRemove("tide-table");
    if ("error" in done) throw new Error(done.error);
    expect(existsSync(join(dir, "parts/tide-table"))).toBe(false);
    expect(existsSync(join(dir, "parts/tide-table--dark"))).toBe(false);
    const removed = readdirSync(join(dir, ".rubric/logs/removed"));
    expect(removed.some((f) => f.startsWith("tide-table-"))).toBe(true);
    expect(removed.some((f) => f.startsWith("tide-table--dark-"))).toBe(true);
    await ws.settle();
    // The line no longer places a part: it reads as words.
    expect(readFileSync(join(dir, "content/posts/tides.md"), "utf8")).not.toContain("{{< tide-table");
    expect((notes.get(page) ?? []).filter((n) => n.line === 4).map((n) => n.code)).toContain("nothing-fits");
    const answer = await ws.library();
    if (!("parts" in answer)) throw new Error(answer.error);
    expect(names(answer.parts)).not.toContain("tide-table");
    ws.dispose();
  });
});

describe("removing the part being previewed", () => {
  test("takes the preview page away, also when it shows a variant of the part", async () => {
    const dir = makeSite("remove-previewed", { ...own("tide-table"), ...own("tide-table--dark") });
    const ws = await workspace(dir);
    expect(await ws.libraryPreview("tide-table--dark")).toEqual({ url: PREVIEW_URL });
    expect(existsSync(join(dir, "content", PREVIEW_DIR, "index.md"))).toBe(true);
    const done = await ws.libraryRemove("tide-table");
    if ("error" in done) throw new Error(done.error);
    expect(existsSync(join(dir, "content", PREVIEW_DIR))).toBe(false);
    ws.dispose();
  });
});

describe("the preview page", () => {
  test("is drawn into content/ only, never in rubric/pages or a build, and goes when closed or the server leaves", async () => {
    const dir = makeSite("preview", { ...own("tide-table", "body: |\n  High at six.\n") });
    const ws = await workspace(dir);
    const page = join(dir, "content", PREVIEW_DIR, "index.md");
    expect(await ws.libraryPreview("quote")).toEqual({ url: PREVIEW_URL });
    const quote = readFileSync(page, "utf8");
    expect(quote).toContain("{{< quote");
    expect(quote).toMatch(/^ {2}sample: true$/m);
    // A part of the site's own, with its body.
    await ws.libraryPreview("tide-table");
    expect(readFileSync(page, "utf8")).toContain("High at six.");
    expect((await ws.pages()).pages.some((p) => p.uri.includes("rubric-part"))).toBe(false);
    expect(existsSync(join(dir, "pages", PREVIEW_DIR))).toBe(false);
    if (hugo) {
      const built = await buildSite(await openSite(dir), { say: () => {} });
      if ("error" in built) throw new Error(built.error);
      const out = (readdirSync(built.out, { recursive: true }) as string[]).join("\n");
      expect(out).not.toContain("rubric-part");
      expect(readFileSync(join(built.out, "posts/index.xml"), "utf8")).not.toContain("rubric-part");
    }
    expect(existsSync(page)).toBe(true);
    expect(await ws.libraryPreview()).toEqual({});
    expect(existsSync(join(dir, "content", PREVIEW_DIR))).toBe(false);
    await ws.libraryPreview("quote");
    ws.dispose();
    expect(existsSync(join(dir, "content", PREVIEW_DIR))).toBe(false);
  });

  test("a picture a sample names in a setting, and a cover's, is copied beside the page", async () => {
    const dir = makeSite("preview-pictures", {});
    const ws = await workspace(dir);
    const at = join(dir, "content", PREVIEW_DIR);
    await ws.libraryPreview("testimonial");
    const photo = readFileSync(join(at, "index.md"), "utf8").match(/photo="([^"]+)"/)?.[1];
    expect(photo?.startsWith(PREVIEW_URL)).toBe(true);
    expect(existsSync(join(at, photo!.slice(PREVIEW_URL.length)))).toBe(true);
    await ws.libraryPreview("cover");
    const cover = readFileSync(join(at, "index.md"), "utf8").match(/^cover: (.+)$/m)?.[1];
    expect(cover?.startsWith(PREVIEW_URL)).toBe(true);
    expect(existsSync(join(at, cover!.slice(PREVIEW_URL.length)))).toBe(true);
    ws.dispose();
  });

  test("never writes over a page of the writer's at its address", async () => {
    const dir = makeSite("preview-own", { [`pages/${PREVIEW_DIR}.md`]: "---\ntitle: Mine\n---\n\nMine.\n" });
    const ws = await workspace(dir);
    mkdirSync(join(dir, "content", PREVIEW_DIR), { recursive: true });
    writeFileSync(join(dir, "content", PREVIEW_DIR, "index.md"), "theirs");
    expect(await ws.libraryPreview("quote")).toEqual({});
    await ws.libraryPreview();
    expect(readFileSync(join(dir, "content", PREVIEW_DIR, "index.md"), "utf8")).toBe("theirs");
    ws.dispose();
  });

  test.skipIf(!hugo)("a frame part is drawn in its family's place on the preview alone", async () => {
    const dir = makeSite("preview-frame", {
      "parts/masthead/part.yaml": "name: masthead\ndescription: A tall header.\nplace: site\nfor: header\nchildren: true\nsettings:\n  layout:\n    type: choice\n    default: split\n    values:\n      split: s\n      centered: c\n      stacked: t\n  sticky:\n    type: choice\n    default: scrolls\n    values:\n      scrolls: s\n      stays: t\n",
      "parts/masthead/part.html": `<header class="part part-masthead">{{ .inner }}</header>\n`,
      "parts/masthead/part.css": ".part-masthead { color: var(--ink); }\n",
    });
    const ws = await workspace(dir);
    await ws.buildAll();
    expect(await ws.libraryPreview("masthead")).toEqual({ url: PREVIEW_URL });
    const frame = readFileSync(join(dir, "content/rubric-frame/index.md"), "utf8");
    const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(dir), "-d", join(dir, "served")]);
    expect(r.stderr.toString()).toBe("");
    const preview = readFileSync(join(dir, "served/posts/rubric-part/index.html"), "utf8");
    expect(preview).toContain("part-masthead");
    expect(preview).not.toContain(`class="part part-header`);
    for (const other of ["index.html", "posts/first/index.html"]) {
      const html = readFileSync(join(dir, "served", other), "utf8");
      expect(html).not.toContain("part-masthead");
      expect(html).toContain("part-header");
    }
    // The site's frame is as it was.
    expect(readFileSync(join(dir, "content/rubric-frame/index.md"), "utf8")).toBe(frame);
    ws.dispose();
  });
});

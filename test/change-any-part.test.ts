// Change… on every catalog part: a scripted part's variant keeps the
// built-in's script, and a part whose drawing a draft could not keep (it
// fetches or reads files) is changed by drawing the built-in inside a part
// of the site's own. A small site on the universal catalog, the stub
// resolver and the stub harness.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parse, stringify } from "yaml";
import { atPlace, Cache, type PageKind } from "../src/core/index.ts";
import { hugoPath } from "../src/hugo.ts";
import { catalogFiles, changeable, drawingProblems, frameChangeable, readDrafts, wrapperHtml } from "../src/parts.ts";
import { brief, checkDraft } from "../src/server/draft.ts";
import { stubHarness, stubResolver } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const repo = join(import.meta.dir, "..");
const themeDir = join(repo, "catalogs/universal");
const hugo = hugoPath();
let tmp: string;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-change-any-"));
});
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

function makeSite(name: string, pages: Record<string, string> = {}, parts: Record<string, { yaml: string; html: string; css?: string }> = {}): string {
  const dir = join(tmp, name);
  const files: Record<string, string> = {
    "hugo.toml": `baseURL = "/"\ntitle = "Field Notes"\ntheme = "universal"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\ndisableKinds = ["sitemap", "taxonomy", "term", "rss"]\n\n[markup.goldmark.renderer]\nunsafe = true\n`,
    "rubric.md": "",
    "pages/_index.md": "---\ntitle: Home\n---\n\nHello.\n",
    ...Object.fromEntries(Object.entries(pages).map(([p, t]) => [`pages/${p}`, t])),
  };
  for (const [part, f] of Object.entries(parts)) {
    files[`parts/${part}/part.yaml`] = f.yaml;
    files[`parts/${part}/part.html`] = f.html;
    files[`parts/${part}/part.css`] = f.css ?? `.part-${part} { color: var(--ink); }\n`;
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

// A variant `<of>--test` of the catalog's part, its entry as catalog.yaml
// has it and the drawing given.
function variantOf(of: string, html: string): { yaml: string; html: string; css: string } {
  const entry = parse(catalogFiles(themeDir, of)!.yaml) as Record<string, unknown>;
  delete entry.script;
  delete entry.group;
  return { yaml: stringify({ ...entry, name: `${of}--test` }), html, css: `.part-${of}--test { color: var(--ink); }\n` };
}
const keepingClass = (of: string) => readFileSync(join(themeDir, "layouts/_partials/parts", `${of}.html`), "utf8").replace(`class="part part-${of}`, `class="part part-${of}--test part-${of}`);

test("every part catalog.yaml has can change, in the writing and in the frame", async () => {
  const site = await openSite(makeSite("all"));
  const names = Object.keys((parse(readFileSync(join(themeDir, "catalog.yaml"), "utf8")) as { parts: object }).parts);
  expect(names.filter((n) => !changeable(site.shared, n, site.themeDir))).toEqual([]);
  expect(frameChangeable(site.shared, site.themeDir).sort()).toEqual(names.filter((n) => site.shared.parts[n]!.place === "site").sort());
  expect(changeable(site.shared, "no-such-part", site.themeDir)).toBe(false);
});

describe("the brief for a variant or stand-in of a built-in", () => {
  test("a scripted part's keeps the built-in's class; one whose drawing fetches draws it inside", async () => {
    const site = await openSite(makeSite("brief"));
    const figure = brief(site, { words: "a torn edge", inside: "", variant: "figure" });
    expect(figure).toContain("part part-<name> part-figure");
    expect(figure).not.toContain('partial "parts/figure.html"');
    for (const of of ["code", "video", "map", "embed"]) {
      expect(brief(site, { words: "a dark band", inside: "", variant: of })).toContain(`{{ partial "parts/${of}.html" . }}`);
    }
    // A frame stand-in starts from the wrapper, not the built-in's drawing.
    const comments = brief(site, { words: "comments in a box", inside: "", frame: true });
    expect(comments).toContain(wrapperHtml("<name>", "comments").trim());
    const quote = brief(site, { words: "a torn edge", inside: "", variant: "quote" });
    expect(quote).not.toContain("part-quote …");
    expect(quote).not.toContain('partial "parts/quote.html"');
  });
});

test.skipIf(!hugo)("a new variant of code starts from a drawing that passes the checks", async () => {
  const text = "---\ntitle: Code\n---\n\n::: code : a dark band\n```\nls\n```\n:::\n";
  const dir = makeSite("seed", { "code.md": text });
  const ws = await workspace(dir);
  const file = join(dir, "pages/code.md");
  await ws.open(file, text);
  await ws.settle();
  await ws.build(file, 4, { variant: true });
  await ws.drafted();
  expect(ws.draft(file, 4)?.status).toBe("ready");
  const original = readDrafts(dir).find((d) => d.original)!;
  const html = readFileSync(join(dir, ".rubric/drafts", original.id, "part.html"), "utf8");
  expect(drawingProblems(html)).toEqual([]);
  expect(html).toContain('partial "parts/code.html"');
  ws.dispose();
});

describe.skipIf(!hugo)("Hugo draws variants of built-ins", () => {
  const wrapper = (of: string) => wrapperHtml(`${of}--test`, of);
  let dir: string;

  beforeAll(() => {
    dir = makeSite("drawn", {
      "figure.md": "---\ntitle: Figure\n---\n\n::: figure variant=test\n![A hill](/hill.png)\n:::\n",
      "tabs.md": "---\ntitle: Tabs\n---\n\n::: tabs variant=test\n## One\n\nFirst.\n\n## Two\n\nSecond.\n:::\n",
      "media.md": "---\ntitle: Media\n---\n\n::: code variant=test\n```\nls\n```\n:::\n\n::: video variant=test\nhttps://www.youtube.com/watch?v=dQw4w9WgXcQ\n:::\n",
    }, {
      "figure--test": variantOf("figure", keepingClass("figure")),
      "tabs--test": variantOf("tabs", keepingClass("tabs")),
      "code--test": variantOf("code", wrapper("code")),
      "video--test": variantOf("video", wrapper("video")),
    });
  });

  test("a scripted part's variant loads its script, and the figure's the lightbox", async () => {
    const ws = await workspace(dir);
    await ws.buildAll();
    ws.dispose();
    const out = join(tmp, "drawn-public");
    const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(dir), "-d", out], { stderr: "pipe" });
    expect(r.stderr.toString()).toBe("");
    const page = (p: string) => readFileSync(join(out, p, "index.html"), "utf8");
    const css = (html: string) => [...html.matchAll(/href="?(\/css\/[^" >]+\.css)/g)].map((m) => readFileSync(join(out, m[1]!), "utf8")).join("");

    const figure = page("figure");
    expect(figure).toContain("part-figure--test");
    expect(figure).toMatch(/src="?\/js\/lightbox/);
    expect(css(figure)).toContain(".rubric-lightbox");
    expect(page("tabs")).toMatch(/src="?\/js\/parts\/tabs/);

    // Wrapped: the built-in drawn inside, with its CSS, and no script of its own.
    const media = page("media");
    expect(media).toMatch(/class="?part part-code--test[\s\S]*class="?part part-code /);
    expect(media).toContain("youtube-nocookie.com/embed/dQw4w9WgXcQ");
    expect(css(media)).toContain(".part-video-frame");
    expect(media).not.toMatch(/src="?\/js\/parts\/(code|video)/);
    rmSync(out, { recursive: true, force: true });
  });

  test("a wrapped variant passes the checks", async () => {
    const site = await openSite(dir);
    const results = await Promise.all(["code", "video"].map(async (of) => {
      const draft = join(tmp, `draft-${of}`);
      mkdirSync(draft, { recursive: true });
      const v = variantOf(of, wrapper(of));
      writeFileSync(join(draft, "part.yaml"), v.yaml.replace(`${of}--test`, `${of}--boxed`));
      writeFileSync(join(draft, "part.html"), wrapperHtml(`${of}--boxed`, of));
      writeFileSync(join(draft, "part.css"), `.part-${of}--boxed { color: var(--ink); }\n`);
      return checkDraft(site, draft, "boxed", undefined, of);
    }));
    expect(results).toEqual([{ name: "code--boxed", problems: [] }, { name: "video--boxed", problems: [] }]);
  });
});

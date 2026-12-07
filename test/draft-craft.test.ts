// The drafting brief's craft: the curated examples it shows (each a part
// that passes the checks a draft must pass), the frame examples and craft
// recipes it picks from the request's traits, and how much of either a
// variant's first take and its rerolls get.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { catalogFiles, drawingProblems } from "../src/parts.ts";
import { brief, checkDraft, CRAFT_RECIPES, EXAMPLE_LIBRARY, FRAME_EXAMPLES, selectFrameExamples, selectRecipes } from "../src/server/draft.ts";
import { openSite, type Site } from "../src/site.ts";
import { lint } from "../src/theme.ts";

const repo = join(import.meta.dir, "..");
const examplesDir = join(repo, "catalogs/universal/examples");
let tmp: string;

function makeSite(name: string): string {
  const dir = join(tmp, name);
  mkdirSync(join(dir, "pages"), { recursive: true });
  writeFileSync(join(dir, "hugo.toml"), `baseURL = "/"\ntitle = "Field Notes"\ntheme = "universal"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\ndisableKinds = ["sitemap", "taxonomy", "term", "rss"]\n\n[markup.goldmark.renderer]\nunsafe = true\n`);
  writeFileSync(join(dir, "rubric.md"), "");
  writeFileSync(join(dir, "pages/_index.md"), "---\ntitle: Home\n---\n\nHello.\n");
  return dir;
}

let paper: Site;
let dark: Site;

beforeAll(async () => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-craft-"));
  paper = await openSite(makeSite("paper"));
  // A dark theme with a skin of its own; each site checks in its own folder.
  dark = await openSite(makeSite("dark"), "terminal");
});

afterAll(() => rmSync(tmp, { recursive: true, force: true }));

// Every rule of a part's CSS is the part's own: its selectors start with
// `.part-<name>`, outside @-rule headers and keyframe steps.
function unscoped(name: string, css: string): string[] {
  const bare = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const selectors = [...bare.matchAll(/(?:^|[{};])\s*([^{};@]+?)\s*\{/g)].map((m) => m[1]!.trim());
  // Split at commas outside parentheses: `:is(h2, h3)` is one selector.
  const split = (s: string) => {
    const out = [""];
    let depth = 0;
    for (const c of s) {
      depth += c === "(" ? 1 : c === ")" ? -1 : 0;
      if (c === "," && depth === 0) out.push("");
      else out[out.length - 1] += c;
    }
    return out.map((x) => x.trim());
  };
  return selectors.flatMap(split)
    .filter((s) => !/^(from|to|\d+%)$/.test(s) && !s.startsWith(`.part-${name}`));
}

describe("the curated examples", () => {
  test("every example the brief names has its files, and each in examples/ passes a draft's checks", async () => {
    for (const { name } of [...EXAMPLE_LIBRARY, ...FRAME_EXAMPLES]) {
      const own = join(examplesDir, name);
      expect(existsSync(join(own, "part.html")) || catalogFiles(paper.themeDir, name) !== undefined).toBe(true);
    }
    const kept = EXAMPLE_LIBRARY.filter((e) => existsSync(join(examplesDir, e.name, "part.html")));
    expect(kept.length).toBeGreaterThan(0);
    // checkDraft parses part.yaml, refuses scripts and fetching, lints the
    // CSS against the slots and builds it with Hugo for each setting value.
    const results = await Promise.all(kept.map(async (e) => [e.name, (await checkDraft(paper, join(examplesDir, e.name), undefined, e.name)).problems] as const));
    expect(results.filter(([, p]) => p.length > 0)).toEqual([]);
    for (const { name } of kept) expect(unscoped(name, readFileSync(join(examplesDir, name, "part.css"), "utf8"))).toEqual([]);
  });

  test("every frame example keeps its built-in's settings and builds as its variant, in a light and a dark theme", async () => {
    expect(new Set(FRAME_EXAMPLES.map((e) => e.for))).toEqual(new Set(["footer", "header", "sidebar", "cover", "post-meta"]));
    const runs = [paper, dark].flatMap((site) => FRAME_EXAMPLES.map(async (e) => {
      const { name, problems } = await checkDraft(site, join(examplesDir, e.name), undefined, undefined, e.for, true);
      return [site.theme, e.name, name, problems] as const;
    }));
    for (const [theme, example, name, problems] of await Promise.all(runs)) {
      expect({ theme, example, problems }).toEqual({ theme, example, problems: [] });
      expect(name).toBe(example);
    }
    for (const { name } of FRAME_EXAMPLES) expect(unscoped(name, readFileSync(join(examplesDir, name, "part.css"), "utf8"))).toEqual([]);
  });

  test("the sidebar example keeps the hooks the built-in's script and phone drawer use", () => {
    const html = readFileSync(join(examplesDir, "sidebar--index/part.html"), "utf8");
    expect(html).toContain(`popovertarget="sidebar-{{ .s.side }}"`);
    expect(html).toContain(`id="sidebar-{{ .s.side }}"`);
    expect(html).toMatch(/class="part part-sidebar--index part-sidebar[ "]/);
    expect(html).toMatch(/<aside[^>]*\spopover[\s>]/);
  });
});

describe("craft recipes", () => {
  const names = (req: Parameters<typeof selectRecipes>[0], max?: number, min?: number) => selectRecipes(req, max, min).map((r) => r.name);

  test("each recipe's snippet is slot-safe and draws nothing a draft may not", () => {
    for (const r of CRAFT_RECIPES) {
      const css = [r.lang === "css" ? r.snippet : "", r.css ?? ""].join("\n");
      expect({ recipe: r.name, problems: lint({ slots: paper.catalog.slots } as Parameters<typeof lint>[0], { "part.css": css }, ["i", "n"]).filter((p) => p.level === "error") }).toEqual({ recipe: r.name, problems: [] });
      expect({ recipe: r.name, problems: drawingProblems(r.snippet) }).toEqual({ recipe: r.name, problems: [] });
    }
  });

  test("route by trait and by what the request is, at most four", () => {
    const tabs = names({ traits: { interactive: 0.92, list: 0.8 }, inside: "### One\nA.\n\n### Two\nB." });
    const band = names({ traits: { band: 0.9, abstract: 0.6 } });
    const ornament = names({ traits: { ornament: 0.9, moves: 0.6 } });
    const sidebar = names({ traits: { list: 0.8, typographic: 0.7 }, framed: true });
    const photo = names({ traits: { picture: 0.9, surface: 0.7 }, inside: "![A pier](/pier.jpg)" });
    expect(tabs).toContain("css-only-toggle");
    expect(tabs).toContain("sections-helper");
    expect(band[0]).toBe("dark-band-contrast");
    expect(ornament).toContain("inline-svg-craft");
    expect(ornament).toContain("reduced-motion-keyframes");
    expect(sidebar[0]).toBe("frame-slot-preservation");
    expect(sidebar).toContain("sections-helper");
    expect(photo[0]).toBe("photo-caption-frame");
    expect(photo).toContain("look-surface-framing");
    for (const picked of [tabs, band, ornament, sidebar, photo]) expect(picked.length).toBeLessThanOrEqual(4);
    expect(new Set([tabs, band, ornament, sidebar, photo].map((p) => p.join())).size).toBe(5);
    // Everything strong at once is still capped.
    expect(names({ traits: Object.fromEntries(Object.keys({ moves: 1, surface: 1, list: 1, amount: 1, picture: 1, abstract: 1, interactive: 1, typographic: 1, ornament: 1, band: 1 }).map((k) => [k, 0.95])) })).toHaveLength(4);
  });

  test("keep to their place, and none without a trait or a signal", () => {
    expect(names({ traits: { interactive: 0.95 }, framed: true })).not.toContain("css-only-toggle");
    expect(names({ traits: { ornament: 0.95 } })).not.toContain("hugo-text-node-partial");
    expect(names({ traits: { ornament: 0.95 }, framed: true })).toContain("hugo-text-node-partial");
    expect(names({})).toEqual([]);
    expect(names({ traits: { moves: 0.3, list: 0.2 } })).toEqual([]);
    expect(names({ inside: "### A\nB." })).toEqual(["sections-helper"]);
  });
});

describe("frame examples", () => {
  const pick = (framed: string | undefined, traits?: Record<string, number>) => selectFrameExamples(framed, traits).map((e) => e.name);

  test("the built-in it stands for comes first, then a trait match", () => {
    expect(pick("sidebar")).toEqual(["sidebar--index"]);
    expect(pick("cover")).toEqual(["cover--plate"]);
    expect(pick("post-meta")).toEqual(["post-meta--stamp"]);
    expect(pick("footer")).toEqual(["footer--cookies"]);
    expect(pick("header", { typographic: 0.9 })).toEqual(["header--masthead"]);
    expect(pick("header", { moves: 0.8, surface: 0.7 })[0]).toBe("header--ribbon");
    expect(pick("header", { moves: 0.8, typographic: 0.9 })).toEqual(["header--masthead", "header--ribbon"]);
    // A frame with no example of its own: the closest by trait, or the first.
    expect(pick("banner", { picture: 0.9, band: 0.8 })).toEqual(["cover--plate"]);
    expect(pick("banner")).toHaveLength(1);
    // Not named yet: by trait alone, up to two.
    expect(pick("", { list: 0.9, ornament: 0.8 })).toEqual(["sidebar--index", "footer--cookies"]);
    for (const f of ["header", "sidebar", "cover", "post-meta", "footer", "banner", ""]) expect(pick(f, { band: 0.9, moves: 0.9 }).length).toBeLessThanOrEqual(2);
  });

  test("a frame brief shows the picked examples only", () => {
    const text = brief(paper, { words: "an index of the archive", inside: "", frame: true, nearest: "sidebar", traits: { list: 0.9 } });
    expect(text).toContain("### sidebar--index");
    expect(text).not.toContain("### footer--cookies");
    expect(text).toContain("## Craft techniques for this request");
  });
});

describe("a variant's brief", () => {
  let original: string;

  beforeAll(() => {
    original = join(tmp, "quote-as-it-is");
    mkdirSync(original, { recursive: true });
    const q = catalogFiles(paper.themeDir, "quote")!;
    writeFileSync(join(original, "part.yaml"), q.yaml);
    writeFileSync(join(original, "part.html"), q.html);
    writeFileSync(join(original, "part.css"), q.css);
  });

  const variantBrief = (change: string, traits: Record<string, number>, isOriginal: boolean) =>
    brief(paper, { words: change, inside: "", variant: "quote", traits, previous: { dir: original, change, ...(isOriginal ? { original: true } : {}) } });
  const exampleCount = (text: string) => [...EXAMPLE_LIBRARY.map((e) => e.name)].filter((n) => text.includes(`### ${n}\n`)).length;

  test("a first take that asks for a shape gets its craft and one example", () => {
    const text = variantBrief("a polaroid frame with tape", { surface: 0.9, picture: 0.8 }, true);
    expect(text).toContain("## Craft techniques for this request");
    expect(exampleCount(text)).toBe(1);
    // Site theme stays in the static prefix ahead of per-request craft (prompt caching in fast mode).
    expect(text.indexOf("## The site it is for")).toBeLessThan(text.indexOf("## Craft techniques"));
    const recipes = text.slice(text.indexOf("## Craft techniques"), text.indexOf("## Examples from the catalog")).match(/^### /gm) ?? [];
    expect(recipes.length).toBeGreaterThanOrEqual(1);
    expect(recipes.length).toBeLessThanOrEqual(3);
  });

  test("a first take for a small change stays lean", () => {
    const text = variantBrief("make it narrower", { typographic: 0.4, surface: 0.2 }, true);
    expect(text).not.toContain("## Craft techniques");
    expect(exampleCount(text)).toBe(0);
    expect(text.length).toBeLessThan(variantBrief("a polaroid frame with tape", { surface: 0.9, picture: 0.8 }, true).length);
  });

  test("a reroll stays on the edit", () => {
    const text = variantBrief("more tape", { surface: 0.9, picture: 0.8 }, false);
    expect(text).not.toContain("## Craft techniques");
    expect(exampleCount(text)).toBe(0);
  });

  test("a frame variant's first take gets one frame example", () => {
    const text = brief(paper, { words: "a floating bar", inside: "", variant: "header", traits: { surface: 0.9, moves: 0.7 }, previous: { dir: original, change: "a floating bar", original: true } });
    expect(FRAME_EXAMPLES.filter((e) => text.includes(`### ${e.name}\n`)).map((e) => e.name)).toEqual(["header--ribbon"]);
    expect(text).toContain("### Keep the frame's hooks");
  });
});

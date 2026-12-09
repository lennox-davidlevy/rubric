// A site's own themes, made in the Theme Studio (docs/custom-themes.md,
// sitting 1): the palette solver, the mask allowance in the lint, the fonts
// and references with their tools stood in for, the theme folder read and
// drawn, and a theme made, rerolled and kept through the workspace with the
// stub. No network, no browser, no Poppler, no model.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parse } from "yaml";
import { atPlace, Cache, type PageKind } from "../src/core/index.ts";
import { newSite } from "../src/new-site.ts";
import { HUGO_TREE } from "../src/parts.ts";
import { DRAFT_THEME, readSiteThemes, slugFor, themeName, withThemeLine } from "../src/site-themes.ts";
import { openSite } from "../src/site.ts";
import { resolveFonts } from "../src/server/fonts.ts";
import { bundle, pickPages, type RefTools } from "../src/server/references.ts";
import { STUDIO, type StudioState } from "../src/server/studio.ts";
import { stubFontFetch, stubResolver, stubStudio } from "../src/server/stub.ts";
import { themeList } from "../src/server/themes.ts";
import { Workspace } from "../src/server/workspace.ts";
import { checkPalette, hex, lint, load, pairingCss, parsePairing, parsePalette, solvePalette, type Catalog } from "../src/theme.ts";

const repo = join(import.meta.dir, "..");
const catalogDir = join(repo, "catalogs/universal");
let cat: Catalog;
let tmp: string;

beforeAll(() => {
  cat = load(catalogDir);
  tmp = mkdtempSync(join(tmpdir(), "rubric-custom-themes-"));
});
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const errors = (raw: Record<string, unknown>) => checkPalette(parsePalette("t", raw)).filter((p) => p.level === "error");
const hue = (c: string) => {
  const [r, g, b] = hex(c).map((v) => v / 255) as [number, number, number];
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
  if (d === 0) return 0;
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
};

describe("solvePalette", () => {
  const pale = {
    description: "d", scheme: "light", paper: "#f6efe0", ink: "#b0784a", accent: "#e0a070", muted: "#d0c0b0", rule: "#d8ccb8", tint: "#ece2cc",
    dark: { paper: "#1e1a16", ink: "#5a5048", accent: "#6a4a30" },
  };

  test("a pale ink comes back readable, its hue kept", () => {
    expect(errors(pale).length).toBeGreaterThan(0);
    const out = solvePalette(pale);
    expect(errors(out)).toEqual([]);
    expect(Math.abs(hue(out.ink as string) - hue(pale.ink))).toBeLessThan(6);
    expect(out.paper).toBe(pale.paper);
  });

  test("the same palette twice gives the same colors", () => {
    expect(JSON.stringify(solvePalette(pale))).toBe(JSON.stringify(solvePalette(structuredClone(pale))));
  });

  test("every catalog palette comes back as it was given", () => {
    const dir = join(catalogDir, "themes/palettes");
    for (const f of readdirSync(dir)) {
      const raw = parse(readFileSync(join(dir, f), "utf8"));
      expect(solvePalette(raw)).toBe(raw);
    }
  });
});

describe("lint with masks", () => {
  const svg = (fill: string, extra = "") => `data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'%3E${extra}%3Cpath fill=${fill} d='M0 0h10v10z'/%3E%3C/svg%3E`;
  const rule = (prop: string, url: string) => `.part-quote::before {\n  background: var(--accent);\n  ${prop}: url("${url}");\n}\n`;
  const check = (css: string, masks = true) => lint(cat, { "slices/quote.css": css }, [], { masks }).filter((p) => p.level === "error");

  test("an SVG mask filled black or %23000 passes", () => {
    expect(check(rule("mask-image", svg("'black'")))).toEqual([]);
    expect(check(rule("-webkit-mask-image", svg("'%23000'")))).toEqual([]);
    const doubled = `data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg"%3E%3Cpath fill="black" d="M0 0h10v10z"/%3E%3C/svg%3E`;
    expect(check(`.part-quote::after { background: var(--ink); mask: url('${doubled}') center / contain no-repeat; }\n`)).toEqual([]);
  });

  test("what is not a slot-filled mask is refused", () => {
    expect(check(rule("background-image", svg("'black'"))).length).toBeGreaterThan(0);
    expect(check(rule("mask-image", "https://example.com/a.svg")).length).toBeGreaterThan(0);
    expect(check(rule("mask-image", svg("'black'", "%3Cuse href='%23a'/%3E"))).length).toBeGreaterThan(0);
    expect(check(rule("mask-image", svg("'black'", "%3Cg/%3E".repeat(600)))).length).toBeGreaterThan(0);
    expect(check(`${rule("mask-image", svg("'black'"))}.part-quote { color: black; }\n`).length).toBeGreaterThan(0);
  });

  test("without the option a mask is refused, as for the catalog", () => {
    expect(check(rule("mask-image", svg("'black'")), false).length).toBeGreaterThan(0);
  });
});

describe("pairingCss", () => {
  test("a .ttf face is served as truetype", () => {
    const p = { ...cat.pairings["source-serif"]!, faces: [{ family: "Mine", file: "mine.ttf", style: "normal" as const, weight: [400, 400] as [number, number] }] };
    expect(pairingCss(p)).toContain('format("truetype")');
  });

  test("a catalog pairing's CSS is the generated file, byte for byte", () => {
    for (const name of ["source-serif", "schematic-mono"].filter((n) => cat.pairings[n])) {
      expect(pairingCss(cat.pairings[name]!)).toBe(readFileSync(join(catalogDir, `assets/css/pairings/${name}.css`), "utf8"));
    }
  });
});

describe("resolveFonts", () => {
  const wanted = { description: "d", body: ["Stub Serif", "serif"], display: "body", mono: ["ui-monospace", "monospace"], weight: { body: 400, strong: 700, heading: 600, display: 500 } };

  test("Google's latin blocks are taken and the Cyrillic one is not", async () => {
    const dir = join(tmp, "fonts-latin");
    const asked: string[] = [];
    const fetch = stubFontFetch(catalogDir);
    const raw = await resolveFonts(wanted, dir, { mode: "auto", cat, fetch: async (u) => (asked.push(u), fetch(u)) });
    const faces = raw.faces as { file: string; range?: string }[];
    expect(faces.map((f) => f.file.replace(/^.*-(latin(-ext)?|cyrillic)\.woff2$/, "$1")).sort()).toEqual(["latin", "latin", "latin-ext", "latin-ext"]);
    expect(faces.every((f) => existsSync(join(dir, "fonts", f.file)))).toBe(true);
    expect(asked.some((u) => u.startsWith("https://fonts.googleapis.com/css2?family=Stub+Serif"))).toBe(true);
    expect(raw.preload).toEqual([faces.find((f) => f.file.includes("normal") && f.file.endsWith("-latin.woff2"))!.file]);
  });

  test("each file keeps its characters, so latin-ext never stands in for latin", async () => {
    const raw = await resolveFonts(wanted, join(tmp, "fonts-range"), { mode: "auto", cat, fetch: stubFontFetch(catalogDir) });
    const whole = parse(readFileSync(join(catalogDir, "themes/pairings/source-serif.yaml"), "utf8"));
    const css = pairingCss(parsePairing("draft", { ...whole, ...raw }));
    const blocks = css.split("@font-face").slice(1);
    expect(blocks.length).toBe(4);
    for (const b of blocks) {
      const range = /unicode-range: ([^;]+);/.exec(b)?.[1];
      expect(range).toBe(b.includes("-latin-ext.woff2") ? "U+0100-024F" : "U+0000-00FF");
    }
  });

  test("a family Google does not have stands alone: the others keep their files", async () => {
    const dir = join(tmp, "fonts-one-missing");
    const said: string[] = [];
    const raw = await resolveFonts({ ...wanted, mono: ["Missing Mono", "monospace"] }, dir, { mode: "auto", cat, fetch: stubFontFetch(catalogDir), log: (l) => said.push(l) });
    const faces = raw.faces as { family: string; file: string }[];
    expect(faces.filter((f) => f.family === "Stub Serif").length).toBe(4);
    const mono = (raw.mono as string[])[0]!;
    expect(mono).not.toBe("Missing Mono");
    expect(faces.some((f) => f.family === mono)).toBe(true);
    expect(said.some((l) => l.includes("Missing Mono"))).toBe(true);
    expect(readdirSync(join(dir, "fonts")).every((f) => faces.some((x) => x.file === f))).toBe(true);
  });

  test("a family Google does not have falls back to a built-in pairing", async () => {
    const dir = join(tmp, "fonts-missing");
    const said: string[] = [];
    const raw = await resolveFonts({ ...wanted, body: ["Missing Serif", "serif"] }, dir, { mode: "auto", cat, fetch: stubFontFetch(catalogDir), log: (l) => said.push(l) });
    const faces = raw.faces as { family: string; file: string }[];
    expect(faces.length).toBeGreaterThan(0);
    expect(Object.values(cat.pairings).some((p) => p.faces.some((f) => f.family === faces[0]!.family))).toBe(true);
    expect(said.length).toBeGreaterThan(0);
  });

  test("a font over the cap is refused", async () => {
    const dir = join(tmp, "fonts-large");
    const fetch = stubFontFetch(catalogDir);
    const raw = await resolveFonts(wanted, dir, {
      mode: "auto", cat,
      fetch: async (u) => (u.startsWith("stub-font:") ? new Response(new Uint8Array(3 * 1024 * 1024)) : fetch(u)),
    });
    expect((raw.faces as { family: string }[]).some((f) => f.family === "Stub Serif")).toBe(false);
  });
});

describe("references", () => {
  // Tools that record what they are asked and draw a page as a 2×2 picture.
  const tools = (bins: string[], pages = 30): RefTools & { asked: string[][] } => {
    const asked: string[][] = [];
    return {
      asked,
      has: (b) => bins.includes(b),
      run: async (cmd) => {
        asked.push(cmd);
        if (cmd[0] === "pdfinfo") return { code: 0, stdout: `Pages:          ${pages}\n`, stderr: "" };
        if (cmd[0] === "pdftoppm") writeFileSync(`${cmd.at(-1)}.png`, "png");
        return { code: 0, stdout: "", stderr: "" };
      },
    };
  };
  const pdf = () => {
    const f = join(tmp, "book.pdf");
    writeFileSync(f, "%PDF-1.4");
    return f;
  };
  const drawn = (t: { asked: string[][] }) => t.asked.filter((c) => c[0] === "pdftoppm").map((c) => Number(c[c.indexOf("-f") + 1]));

  test("the pages given are the pages drawn", async () => {
    const t = tools(["pdfinfo", "pdftoppm"]);
    const got = await bundle([{ kind: "pdf", value: pdf(), pages: "1, 14, 22" }], join(tmp, "refs-given"), t);
    expect(drawn(t)).toEqual([1, 14, 22]);
    expect(got.images.length).toBe(3);
  });

  test("no pages given draws three spread through it, and a short PDF its first once", async () => {
    const t = tools(["pdfinfo", "pdftoppm"], 30);
    await bundle([{ kind: "pdf", value: pdf() }], join(tmp, "refs-spread"), t);
    expect(drawn(t)).toEqual([1, 10, 20]);
    expect(pickPages(2).pages).toEqual([1]);
    expect(pickPages(5, "2, 9").past).toEqual([9]);
  });

  test("no PDF tool is a problem on its row, and a picture still comes", async () => {
    const pic = join(tmp, "small.png");
    writeFileSync(pic, Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVQI12M8YKnNwMDAxMDAwMDAAAAObwEoC8cTcwAAAABJRU5ErkJggg=="), (c) => c.charCodeAt(0)));
    const got = await bundle([{ kind: "pdf", value: pdf() }, { kind: "image", value: pic }], join(tmp, "refs-nopoppler"), tools([]));
    expect(got.problems.map((p) => p.index)).toEqual([0]);
    expect(got.problems[0]!.fix).toBeDefined();
    expect(got.images).toEqual(["refs/01.png"]);
  });

  // A browser and ImageMagick that write what they are asked for.
  const browserTools = (capture?: RefTools["capture"]): RefTools & { asked: string[][] } => {
    const asked: string[][] = [];
    return {
      asked,
      has: (b) => b === "chromium" || b === "magick",
      run: async (cmd) => {
        asked.push(cmd);
        const shot = cmd.find((a) => a.startsWith("--screenshot="));
        if (shot) writeFileSync(shot.slice(13), "png");
        if (cmd[0] === "magick") writeFileSync(cmd.at(-1)!, "png");
        return { code: 0, stdout: "", stderr: "" };
      },
      ...(capture ? { capture } : {}),
    };
  };

  test("a website is one browser run: both screens and its look", async () => {
    let runs = 0;
    const t = browserTools(async () => (runs++, { first: new Uint8Array([1]), tall: new Uint8Array([2]), dna: { page: { color: "rgb(0, 0, 0)" } } }));
    const got = await bundle([{ kind: "url", value: "https://example.com" }], join(tmp, "refs-site"), t);
    expect(runs).toBe(1);
    expect(t.asked.filter((c) => c[0] === "chromium")).toEqual([]);
    expect(got.images.length).toBe(2);
    expect(got.dna).toBeDefined();
  });

  test("with no DevTools session, the browser's own screenshots stand in", async () => {
    const t = browserTools(async () => ({}));
    const got = await bundle([{ kind: "url", value: "https://example.com" }], join(tmp, "refs-site-fallback"), t);
    expect(t.asked.filter((c) => c[0] === "chromium").map((c) => c.find((a) => a.startsWith("--window-size=")))).toEqual(["--window-size=1280,800", "--window-size=1280,3200"]);
    expect(got.images.length).toBe(2);
    expect(got.problems).toEqual([]);
  });

  test("Ghostscript counts a PDF's pages with SAFER on, reading only that PDF", async () => {
    const t = tools(["gs"]);
    const book = pdf();
    await bundle([{ kind: "pdf", value: book }], join(tmp, "refs-gs"), t);
    const count = t.asked.find((c) => c[0] === "gs" && c.includes("-dNODISPLAY"))!;
    expect(count).toContain("-dSAFER");
    expect(count).not.toContain("-dNOSAFER");
    expect(count).toContain(`--permit-file-read=${book}`);
  });

  test("a file: address is refused, and nothing runs", async () => {
    const t = tools(["chromium"]);
    const got = await bundle([{ kind: "url", value: "file:///etc/passwd" }], join(tmp, "refs-file"), t);
    expect(got.problems.map((p) => p.index)).toEqual([0]);
    expect(t.asked).toEqual([]);
  });
});

describe("names", () => {
  test("fillers go, and a long prompt is never cut mid-word", () => {
    expect(themeName("Make me a theme like a gothic rulebook with crimson rules")).toBe("Gothic rulebook crimson");
    const long = themeName("extraordinarily-elaborate ornamentation, unquestionably magnificent typography everywhere");
    expect("extraordinarily-elaborate ornamentation unquestionably magnificent typography everywhere".split(" ").some((w) => w.startsWith(long.toLowerCase().split(" ").at(-1)!) && w.length === long.split(" ").at(-1)!.length)).toBe(true);
    expect(themeName("")).toBe("Custom theme");
    expect(themeName("a theme for my blog please")).toBe("Custom theme");
  });

  test("a slug never takes a name already used", () => {
    expect(slugFor("Paper", new Set(["paper"]))).toBe("paper-2");
    expect(slugFor("Imperial codex", new Set())).toBe("imperial-codex");
  });

  test("the theme line is put in rubric.md, replacing the one there", async () => {
    const site = await openSite(join(repo, "testing"));
    expect(withThemeLine("::: theme paper palette=moss\n\n::: header\n:::\n", "harbor-2", site.catalog)).toBe("::: theme harbor-2\n\n::: header\n:::\n");
    expect(withThemeLine("---\ntitle: x\n---\n::: header\n:::\n", "harbor-2", site.catalog)).toBe("---\ntitle: x\n---\n::: theme harbor-2\n\n::: header\n:::\n");
  });
});

// A theme folder as the studio keeps one, from a catalog theme's pieces.
function keptTheme(root: string, slug: string, palette = "paper"): void {
  const dir = join(root, "themes", slug);
  mkdirSync(join(dir, "slices"), { recursive: true });
  mkdirSync(join(dir, "fonts"), { recursive: true });
  writeFileSync(join(dir, "theme.yaml"), `name: Harbor ink\ndescription: A harbor at night.\n`);
  writeFileSync(join(dir, "palette.yaml"), readFileSync(join(catalogDir, `themes/palettes/${palette}.yaml`), "utf8").replace(/^accent: .*$/m, 'accent: "#7a1f5c"'));
  writeFileSync(join(dir, "pairing.yaml"), readFileSync(join(catalogDir, "themes/pairings/source-serif.yaml"), "utf8"));
  writeFileSync(join(dir, "scale.yaml"), readFileSync(join(catalogDir, "themes/scales/reading.yaml"), "utf8"));
  for (const f of ["source-serif-4-normal.woff2", "source-serif-4-italic.woff2"]) writeFileSync(join(dir, "fonts", f), readFileSync(join(catalogDir, "static/fonts", f)));
  writeFileSync(join(dir, "slices/prose.css"), ":where(.flow, .prose) > h2 { color: var(--accent); }\n");
}

describe("a site's own themes", () => {
  test("a kept theme is a theme the line takes, first in the list", async () => {
    const root = join(tmp, "own");
    newSite(root);
    keptTheme(root, "harbor-ink");
    const site = await openSite(root);
    expect(site.catalog.themes?.themes).toContain("harbor-ink");
    const list = themeList(site);
    expect(list.themes[0]).toMatchObject({ name: "harbor-ink", custom: true });
    expect(list.themes[0]!.colors.accent).toBe("#7a1f5c");
  });

  test("a catalog theme's name is refused, and a bad palette is a problem, not a crash", async () => {
    const root = join(tmp, "own-bad");
    newSite(root);
    keptTheme(root, "paper");
    keptTheme(root, "faded");
    writeFileSync(join(root, "themes/faded/palette.yaml"), readFileSync(join(root, "themes/faded/palette.yaml"), "utf8").replace(/^ink: .*$/m, 'ink: "#f0ebe0"'));
    const { themes, problems } = readSiteThemes(root, catalogDir);
    expect(Object.keys(themes)).toEqual([]);
    expect(problems.length).toBe(2);
    const site = await openSite(root);
    expect(site.ownProblems.length).toBeGreaterThanOrEqual(2);
  });
});

describe("the studio, with the stub", () => {
  async function studioSite(name: string) {
    const root = join(tmp, name);
    newSite(root);
    const site = await openSite(root);
    let changes = 0;
    let ws: Workspace | undefined;
    const current = () => ws?.site ?? site;
    const resolver = (d: string, p: PageKind) => stubResolver(atPlace(current().catalog, p === "site" ? "site" : "writing"), 5)(d, p);
    ws = new Workspace(site, await Cache.load(site.cache), resolver, () => {}, {
      idleMs: 5, waitMs: 1000, drawMs: 5,
      studio: { harness: stubStudio(5), refTools: "stub", fontFetch: stubFontFetch(catalogDir), onChange: () => changes++ },
    });
    await ws.buildAll();
    const settled = async (): Promise<StudioState> => {
      for (let i = 0; i < 200; i++) {
        const s = (await ws!.studio({})) as StudioState;
        if (s.status !== "drafting") return s;
        await Bun.sleep(10);
      }
      throw new Error("still drafting");
    };
    return { root, ws, settled, changes: () => changes };
  }

  test("words and a picture make a take, drawn as rubric-draft; a reroll with a note makes a second; keep writes the theme and the line", async () => {
    const { root, ws, settled, changes } = await studioSite("studio");
    const started = (await ws.studio({ action: "create", words: "a plum harbor at dusk", refs: [{ kind: "image", value: "/x/codex.png" }], fonts: "auto", ornaments: "subtle" })) as StudioState;
    expect(started.status).toBe("drafting");
    const one = await settled();
    expect(one.status).toBe("ready");
    expect(one.takes.map((t) => t.n)).toEqual([1]);
    expect(one.shown).toBe(1);
    expect(existsSync(join(root, STUDIO, "refs/01.png"))).toBe(true);
    const tree = join(root, HUGO_TREE);
    expect(JSON.parse(readFileSync(join(tree, "data/sitethemes.json"), "utf8"))).toHaveProperty(DRAFT_THEME);
    const drawnFonts = readdirSync(join(tree, `static/fonts/custom/${DRAFT_THEME}/1`));
    const takeFonts = (parse(readFileSync(join(root, STUDIO, "takes/1/pairing.yaml"), "utf8")) as { faces: { file: string }[] }).faces.map((f) => f.file);
    expect(drawnFonts.sort()).toEqual([...new Set(takeFonts)].sort());
    expect(readFileSync(join(root, "content/rubric-frame/index.md"), "utf8")).toContain(DRAFT_THEME);
    expect(changes()).toBeGreaterThan(0);

    await ws.studio({ action: "reroll", note: "darker headings" });
    const two = await settled();
    expect(two.takes.map((t) => t.n)).toEqual([1, 2]);
    expect(two.shown).toBe(2);
    expect(two.takes[1]!.colors.accent).not.toBe(two.takes[0]!.colors.accent);
    expect(readFileSync(join(root, STUDIO, "takes/2/slices/prose.css"), "utf8")).toContain("darker headings");
    const skin = () => readFileSync(join(tree, `assets/css/skins/${DRAFT_THEME}.css`), "utf8");
    expect(skin()).toContain("darker headings");
    const back = (await ws.studio({ action: "take", to: 1 })) as StudioState;
    expect(back.shown).toBe(1);
    expect(skin()).not.toContain("darker headings");

    await ws.studio({ action: "name", name: "Plum harbor" });
    const kept = (await ws.studio({ action: "keep" })) as { kept: string };
    expect(kept.kept).toBe("plum-harbor");
    expect(existsSync(join(root, "themes/plum-harbor/palette.yaml"))).toBe(true);
    expect(existsSync(join(root, "themes/plum-harbor/fonts"))).toBe(true);
    expect(readFileSync(join(root, "rubric.md"), "utf8")).toMatch(/^::: theme plum-harbor$/m);
    expect(await ws.studio({})).toBeNull();
    expect(JSON.parse(readFileSync(join(tree, "data/sitethemes.json"), "utf8"))).toHaveProperty("plum-harbor");
    expect(existsSync(join(tree, `assets/css/skins/${DRAFT_THEME}.css`))).toBe(false);
    expect(ws.site.theme).toBe("plum-harbor");
    ws.dispose();
  });

  test("a dim palette is solved, a broken slice is fixed by the second call, and failing fails", async () => {
    const { root, ws, settled } = await studioSite("studio-checks");
    await ws.studio({ action: "create", words: "dim and broken", fonts: "auto", ornaments: "none" });
    const s = await settled();
    expect(s.status).toBe("ready");
    expect(errors(parse(readFileSync(join(root, STUDIO, "takes/1/palette.yaml"), "utf8")))).toEqual([]);
    expect(readFileSync(join(root, STUDIO, "takes/1/slices/quote.css"), "utf8")).not.toContain("#ff0000");
    await ws.studio({ action: "create", words: "failing", fonts: "built-in", ornaments: "none" });
    const f = await settled();
    expect(f.status).toBe("failed");
    expect(f.takes).toEqual([]);
    ws.dispose();
  });

  test("references that fail keep their rows with a problem; words alone still draft", async () => {
    const { ws, settled } = await studioSite("studio-offline");
    await ws.studio({ action: "create", words: "offline harbor", refs: [{ kind: "url", value: "https://example.com" }, { kind: "pdf", value: "/x/a.pdf", pages: "2" }], fonts: "built-in", ornaments: "subtle" });
    const s = await settled();
    expect(s.status).toBe("ready");
    expect(s.brief.refs.map((r) => Boolean(r.problem))).toEqual([true, true]);
    expect(await ws.studio({ action: "create" })).toHaveProperty("error");
    ws.dispose();
  });
});

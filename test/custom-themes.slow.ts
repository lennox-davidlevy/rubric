// A site with a theme kept from the Theme Studio, made with the stub, built
// by `rubric build` with the pinned Hugo: the built CSS has the theme's
// colors, its fonts are served from the site itself, and no built file names
// Google Fonts (docs/custom-themes.md, sitting 1).

import { afterAll, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parse } from "yaml";
import { atPlace, Cache, type PageKind } from "../src/core/index.ts";
import { buildSite } from "../src/build.ts";
import { newSite } from "../src/new-site.ts";
import type { StudioState } from "../src/server/studio.ts";
import { stubFontFetch, stubResolver, stubStudio } from "../src/server/stub.ts";
import { Workspace } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";

const tmp = mkdtempSync(join(tmpdir(), "rubric-custom-themes-slow-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

test("a kept stub theme builds with its own colors and fonts, naming no outside address", async () => {
  const root = join(tmp, "site");
  newSite(root);
  const site = await openSite(root);
  const resolver = (d: string, p: PageKind) => stubResolver(atPlace(site.catalog, p === "site" ? "site" : "writing"), 5)(d, p);
  const ws = new Workspace(site, await Cache.load(site.cache), resolver, () => {}, {
    idleMs: 5, waitMs: 1000, drawMs: 5,
    studio: { harness: stubStudio(5), refTools: "stub", fontFetch: stubFontFetch(join(import.meta.dir, "../catalogs/universal")) },
  });
  await ws.buildAll();
  await ws.studio({ action: "create", words: "teal harbor ledger", fonts: "auto", ornaments: "subtle" });
  let s: StudioState | null = null;
  for (let i = 0; i < 300 && (!s || s.status === "drafting"); i++) {
    await Bun.sleep(10);
    s = (await ws.studio({})) as StudioState;
  }
  expect(s?.status).toBe("ready");
  const { kept } = (await ws.studio({ action: "keep" })) as { kept: string };
  ws.dispose();
  const accent = (parse(readFileSync(join(root, "themes", kept, "palette.yaml"), "utf8")) as { accent: string }).accent;

  const built = await buildSite(await openSite(root), { say: () => {} });
  expect(built).toMatchObject({ out: join(root, "public") });
  const out = join(root, "public");
  const files = readdirSync(out, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name));
  const css = files.filter((f) => f.endsWith(".css")).map((f) => readFileSync(f, "utf8")).join("\n");
  expect(css).toContain(`--accent: ${accent}`);
  expect(css).toContain(`fonts/custom/${kept}/`);
  expect(readdirSync(join(out, "fonts/custom", kept)).some((f) => f.endsWith(".woff2"))).toBe(true);
  for (const f of files.filter((f) => /\.(html|css|js|xml|json)$/.test(f))) {
    const text = readFileSync(f, "utf8");
    expect(text.includes("fonts.googleapis.com") || text.includes("fonts.gstatic.com")).toBe(false);
  }
  expect(existsSync(join(out, "fonts/custom/rubric-draft"))).toBe(false);
}, 60_000);

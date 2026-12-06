// Old theme names (theme-aliases.yaml): each was a design in one palette
// until every design became one theme. A site that names one must draw
// exactly as before, in every reader. The table is the palette, pairing,
// scale and skin each name had in themes.yaml before the change.

import { describe, expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { hugoPath } from "../src/hugo.ts";
import { resolveTheme } from "../src/core/index.ts";
import { load } from "../src/theme.ts";
import { siteArgs } from "./testing-site.ts";

const repo = join(import.meta.dir, "..");
const hugo = hugoPath();
const cat = load(join(repo, "catalogs/universal"));

const BEFORE: Record<string, string> = {
  "cactus-dark": "cactus-dark jetbrains-mono cactus cactus",
  "cactus-classic": "cactus-classic jetbrains-mono cactus cactus",
  "cactus-light": "cactus-light jetbrains-mono cactus cactus",
  "cactus-white": "cactus-white jetbrains-mono cactus cactus",
  "hyde-red": "hyde-red pt-abril hyde hyde",
  "hyde-orange": "hyde-orange pt-abril hyde hyde",
  "hyde-yellow": "hyde-yellow pt-abril hyde hyde",
  "hyde-green": "hyde-green pt-abril hyde hyde",
  "hyde-teal": "hyde-teal pt-abril hyde hyde",
  "hyde-blue": "hyde-blue pt-abril hyde hyde",
  "hyde-purple": "hyde-purple pt-abril hyde hyde",
  "hyde-brown": "hyde-brown pt-abril hyde hyde",
  "apprentice": "apprentice system-mono flat risotto",
  "base16-dark": "base16-dark system-mono flat risotto",
  "base16-light": "base16-light system-mono flat risotto",
  "catppuccin-frappe": "catppuccin-frappe system-mono flat risotto",
  "catppuccin-latte": "catppuccin-latte system-mono flat risotto",
  "catppuccin-macchiato": "catppuccin-macchiato system-mono flat risotto",
  "catppuccin-mocha": "catppuccin-mocha system-mono flat risotto",
  "dracula": "dracula system-mono flat risotto",
  "gruvbox-dark": "gruvbox-dark system-mono flat risotto",
  "gruvbox-light": "gruvbox-light system-mono flat risotto",
  "material": "material system-mono flat risotto",
  "papercolor-dark": "papercolor-dark system-mono flat risotto",
  "papercolor-light": "papercolor-light system-mono flat risotto",
  "solarized-dark": "solarized-dark system-mono flat risotto",
  "solarized-light": "solarized-light system-mono flat risotto",
  "tender": "tender system-mono flat risotto",
  "tokyo-night-dark": "tokyo-night-dark system-mono flat risotto",
  "tokyo-night-light": "tokyo-night-light system-mono flat risotto",
  "windows-95-light": "windows-95-light system-mono flat risotto",
  "windows-95": "windows-95 system-mono flat risotto",
  "congo-avocado": "congo-avocado congo-sans congo congo",
  "congo-cherry": "congo-cherry congo-sans congo congo",
  "congo-fire": "congo-fire congo-sans congo congo",
  "congo-ocean": "blowfish congo-sans congo congo",
  "congo-sapphire": "congo-sapphire congo-sans congo congo",
  "congo-slate": "congo-slate congo-sans congo congo",
  "relearn-dark": "relearn-dark roboto-flex relearn relearn",
  "relearn-bright": "relearn-bright roboto-flex relearn relearn",
  "relearn-learn": "relearn-learn roboto-flex relearn relearn",
  "relearn-blue": "relearn-blue roboto-flex relearn relearn",
  "relearn-green": "relearn-green roboto-flex relearn relearn",
  "relearn-red": "relearn-red roboto-flex relearn relearn",
  "relearn-neon": "relearn-neon roboto-flex relearn relearn",
  "zen-light": "zen-light roboto-flex relearn relearn",
  "zen-dark": "zen-dark roboto-flex relearn relearn",
  "tome-light": "tome-light roboto-flex relearn relearn",
  "tome-dark": "tome-dark roboto-flex relearn relearn",
};

// What a name is drawn in, read the way src/theme.ts and the server read it.
function drawn(name: string): string {
  const choice = resolveTheme({ name }, cat.aliases);
  const t = cat.themes[choice.name!]!;
  return `${choice.palette ?? t.palette} ${t.pairing} ${t.scale} ${t.skin}`;
}

// The stylesheet a page with no parts links: its pieces, then a hash of them
// and the skin (baseof.html).
function sheet(pieces: string): string {
  const [palette, pairing, scale, skin] = pieces.split(" ");
  const id = createHash("md5").update(`${palette}-${pairing}-${scale}-skin-${skin}`).digest("hex").slice(0, 8);
  return `/css/${palette}-${pairing}-${scale}-${id}.`;
}

describe("an old theme name", () => {
  test("is never a theme, and each is its old palette, pairing, scale and skin", () => {
    expect(Object.keys(cat.aliases).sort()).toEqual(Object.keys(BEFORE).sort());
    for (const name of Object.keys(BEFORE)) {
      expect(cat.themes[name]).toBeUndefined();
      expect(`${name}: ${drawn(name)}`).toBe(`${name}: ${BEFORE[name]}`);
    }
  });

  test.skipIf(!hugo)("draws the same stylesheet in Hugo, named on a page or in hugo.toml", () => {
    const s = mkdtempSync(join(tmpdir(), "rubric-aliases-"));
    try {
      mkdirSync(join(s, "content/t"), { recursive: true });
      for (const name of Object.keys(BEFORE)) writeFileSync(join(s, `content/t/${name}.md`), `---\ntitle: ${name}\nrubric:\n  theme: ${name}\n---\n\nWords.\n`);
      const build = (params: string) => {
        writeFileSync(join(s, "hugo.toml"), `baseURL = "/"\ntitle = "T"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\ntheme = "universal"\n[params.rubric]\n${params}`);
        const r = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(s), "-d", join(s, "public")]);
        expect(r.stderr.toString()).toBe("");
      };
      const href = (page: string) => readFileSync(join(s, "public", page, "index.html"), "utf8").match(/<link rel="?stylesheet"? href="?([^" >]+)/)![1]!;
      build(`theme = "hyde-red"\n`);
      for (const [name, pieces] of Object.entries(BEFORE)) expect(`${name}: ${href(`t/${name}`)}`).toStartWith(`${name}: ${sheet(pieces)}`);
      // hugo.toml's own theme, and its swap winning over the alias's palette.
      expect(href("")).toStartWith(sheet(BEFORE["hyde-red"]!));
      build(`theme = "hyde-red"\npalette = "dracula"\n`);
      expect(href("")).toStartWith(sheet("dracula pt-abril hyde hyde"));
    } finally {
      rmSync(s, { recursive: true, force: true });
    }
  });
});

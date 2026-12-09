// What Hugo needs to draw a Rubric site, written by Rubric into
// .rubric/hugo.toml whenever it runs Hugo, so a site's own hugo.toml holds
// only the writer's settings (title, params, languages). Hugo reads both,
// Rubric's first: `--config .rubric/hugo.toml,hugo.toml`, and the site's file
// wins wherever both set something.

import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { writeWhole } from "./core/write.ts";
import { HUGO_TREE } from "./parts.ts";

// The catalogs that ship with Rubric, and the one a site uses unless its
// hugo.toml names another.
export const CATALOGS = join(import.meta.dir, "..", "catalogs");
export const DEFAULT_CATALOG = "universal";
export const RUBRIC_CONFIG = ".rubric/hugo.toml";
// A build's own pages, parts and config, apart from what the preview reads.
export const PUBLISH_DIR = ".rubric/publish";

// The catalog's folder for a site: the one its hugo.toml names (`theme`,
// with `themesDir` from the site), else the universal one Rubric ships with.
// Hugo's theme is the catalog; Rubric's theme is a look inside it.
export function siteThemeDir(root: string, config = readConfig(root)): string {
  // Top-level keys only: [params.rubric] has a `theme` of its own.
  let top: Record<string, unknown> = {};
  try {
    top = Bun.TOML.parse(config) as Record<string, unknown>;
  } catch {
    // Hugo says what is wrong with it.
  }
  const catalog = typeof top.theme === "string" ? top.theme : DEFAULT_CATALOG;
  const themesDir = typeof top.themesDir === "string" ? top.themesDir : undefined;
  return themesDir === undefined ? join(CATALOGS, catalog) : resolve(root, themesDir, catalog);
}

export function readConfig(root: string): string {
  const file = join(root, "hugo.toml");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
}

// The site's address: hugo.toml's baseURL when it is an http or https
// address with a host, else null. Pages link relatively either way; only an
// address gives a sitemap, robots.txt, canonical links and absolute feeds.
export function siteAddress(config: string): string | null {
  let top: Record<string, unknown> = {};
  try {
    top = Bun.TOML.parse(config) as Record<string, unknown>;
  } catch {
    return null;
  }
  const key = Object.keys(top).find((k) => k.toLowerCase() === "baseurl");
  const value = key === undefined ? undefined : top[key];
  if (typeof value !== "string") return null;
  try {
    const url = new URL(value);
    return (url.protocol === "http:" || url.protocol === "https:") && url.hostname ? value : null;
  } catch {
    return null;
  }
}

// `themeDir` is the catalog's folder; `tree` is where the site's own parts
// are written (src/parts.ts). `address` is for a build of a site that has one.
export function rubricHugoConfig(themeDir: string, opts: { tree?: string; address?: boolean } = {}): string {
  const q = (s: string) => JSON.stringify(s);
  const tree = opts.tree ?? HUGO_TREE;
  // The site's own parts and the draft being looked at are written into
  // .rubric/hugo/ (src/parts.ts), beside the site's own folders, and the
  // altered picture being looked at into its static/ (src/media.ts). A mount
  // replaces Hugo's default for its folder, so each is named.
  const mounts = ["layouts", "assets", "data", "static"]
    .flatMap((f) => [`[[module.mounts]]\nsource = "${f}"\ntarget = "${f}"`, `[[module.mounts]]\nsource = "${tree}/${f}"\ntarget = "${f}"`])
    .join("\n");
  return `# Written by Rubric each time it runs Hugo. Change hugo.toml instead: it
# is read after this file and wins.
theme = ${q(basename(themeDir))}
themesDir = ${q(dirname(themeDir))}
# A post dated after today is in the preview and in the build alike.
buildFuture = true
# With an address, a sitemap, a robots.txt naming it, and canonical links.
${opts.address ? "enableRobotsTXT = true" : 'disableKinds = ["sitemap"]'}

${mounts}

# Nested parts hand their HTML to the outer part's RenderString.
[markup.goldmark.renderer]
unsafe = true

[markup.highlight]
noClasses = false

# Hugo's CSS minifier writes \`rotate: 0deg\` as the invalid \`rotate:0\`, in
# bundles, <style> blocks and style attributes alike.
[minify]
disableCSS = true

# For \`hugo server\` only. Its Last-Modified is to the second, so two rebuilds
# in one second answer the browser's reload with 304 Not Modified and the
# browser keeps the older page. Rubric rebuilds as the writer types.
[[server.headers]]
for = "/**"
[server.headers.values]
Cache-Control = "no-store"
${opts.address ? "\n[params]\nrubricCanonical = true\n" : ""}`;
}

// Writes .rubric/hugo.toml when it differs, and gives the arguments that
// point Hugo at the site with it. With `publish`, a build's: its config,
// pages and parts under .rubric/publish/, so a running preview is untouched.
export async function hugoSiteArgs(root: string, publish?: { address: boolean }): Promise<string[]> {
  const file = join(root, publish ? `${PUBLISH_DIR}/hugo.toml` : RUBRIC_CONFIG);
  const text = rubricHugoConfig(siteThemeDir(root), publish ? { tree: `${PUBLISH_DIR}/hugo`, address: publish.address } : {});
  if (!existsSync(file) || readFileSync(file, "utf8") !== text) {
    mkdirSync(dirname(file), { recursive: true });
    await writeWhole(file, text);
  }
  const own = join(root, "hugo.toml");
  const config = existsSync(own) ? `${file},${own}` : file;
  return ["-s", root, "--config", config, ...(publish ? ["--contentDir", `${PUBLISH_DIR}/content`] : [])];
}

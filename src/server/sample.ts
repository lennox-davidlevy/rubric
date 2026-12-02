// The sample post: a page to look at a theme on, the one the catalog's
// preview pictures are drawn from, so a theme can be judged on the first day
// and on a site whose posts are short. It is drawn into content/ only, as a
// bundle Hugo serves but never lists, and it is never in pages/, in
// `rubric/pages` or in `rubric build`'s output (writeContent removes it).

import { existsSync, rmSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { join, relative } from "node:path";
import { writeWhole } from "../core/index.ts";
import type { Site } from "../site.ts";

// Under content/: a post's section, so it is drawn as a post is.
export const SAMPLE_DIR = "posts/rubric-sample";
export const SAMPLE_URL = "/posts/rubric-sample/";

// The catalog page's sample post, Markdown with the catalog's shortcodes and
// no front matter (page/content/_content.gotmpl gives it its title and date).
const CATALOG_SAMPLE = "page/sample.md";
// The catalog page's picture, beside the built-in sample as one of its files.
const PICTURE = "page/static/images/sample.jpg";

// `rubric.sample` marks the page so its live script never follows the
// writer's cursor away from it (the catalog's baseof.html, rubric-live.js).
function frontMatter(title: string, date: string): string {
  return `---
title: ${JSON.stringify(title)}
date: ${date}
build:
  list: never
sitemap:
  disable: true
rubric:
  sample: true
---
`;
}

// The catalog's sample page, with the title and date the catalog page gives it.
export function catalogSampleText(body: string): string {
  return `${frontMatter("A year of evening walks", "2026-09-14")}\n${body}`;
}

// The built-in sample, for a catalog with no sample page of its own.
export function sampleText(picture: boolean): string {
  return `${frontMatter("A walk along the estuary", "2026-06-12")}
The path leaves the village by the church and follows the water for three miles. At low tide the mud shines, and the boats lean on their keels as if they were tired.

I walked it every evening in June, at about the same hour, and wrote down one thing each time.
${picture ? "\n![The estuary at low tide](sample.jpg)\n" : ""}
## What the notes say

> The walk is the same; the walker isn't.

Most entries are a single line. A few repeat themselves:

- a heron on the third post
- the ferry's horn at seven
- a gate painted the wrong green

By the end of the month the list was less about the estuary than about paying attention, which is what a walk is for.
`;
}

// Whether the writer has a page of their own at the sample's address (or
// another of the server's, `at`), on disk or open in an editor: then content/
// holds theirs, never the server's.
export function writersOwn(site: Site, open: Iterable<string> = [], at = SAMPLE_DIR): boolean {
  const dir = join(site.pages, at);
  const page = `${dir}.md`;
  for (const file of open) if (file === page || !relative(dir, file).startsWith("..")) return true;
  return existsSync(dir) || existsSync(page);
}

// Draws the sample into content/, the catalog's sample page if it has one,
// else the built-in one. A sample already there as it would be written is
// left alone; any other (one a crashed server or an older Rubric left) is
// written over. A page of the writer's at the address never is.
export async function writeSample(site: Site, open: Iterable<string> = []): Promise<void> {
  if (writersOwn(site, open)) return;
  const dir = join(site.content, SAMPLE_DIR);
  const page = join(dir, "index.md");
  const jpg = join(dir, "sample.jpg");
  const tmp = join(site.root, ".rubric/tmp");
  const body = await readFile(join(site.themeDir, CATALOG_SAMPLE), "utf8").catch(() => undefined);
  const picture = body === undefined ? await readFile(join(site.themeDir, PICTURE)).catch(() => undefined) : undefined;
  const text = body !== undefined ? catalogSampleText(body) : sampleText(picture !== undefined);
  if ((await readFile(page, "utf8").catch(() => undefined)) === text && (picture === undefined) === !existsSync(jpg)) return;
  // The picture first, so the page never names one that is not there.
  if (picture) await writeWhole(jpg, picture, tmp);
  await writeWhole(page, text, tmp);
  if (!picture) rmSync(jpg, { force: true });
}

export function removeSample(site: Site, open: Iterable<string> = []): void {
  if (writersOwn(site, open)) return;
  rmSync(join(site.content, SAMPLE_DIR), { recursive: true, force: true });
}

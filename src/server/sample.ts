// The sample post: what the page shows while a site has no post of its own,
// so a theme can be looked at on the first day. It is drawn into content/
// only, as a bundle Hugo serves but never lists, and it is never in pages/,
// in `rubric/pages` or in `rubric build`'s output (writeContent removes it).

import { existsSync, rmSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { join, relative } from "node:path";
import { writeWhole } from "../core/index.ts";
import type { Site } from "../site.ts";

// Under content/: a post's section, so it is drawn as a post is.
export const SAMPLE_DIR = "posts/rubric-sample";
export const SAMPLE_URL = "/posts/rubric-sample/";

// The catalog page's picture, beside the sample as one of its files.
const PICTURE = "page/static/images/sample.jpg";

export function sampleText(picture: boolean): string {
  return `---
title: "A walk along the estuary"
date: 2026-06-12
build:
  list: never
sitemap:
  disable: true
---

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

// Whether the writer has a page of their own at the sample's address, on
// disk or open in an editor: then content/ holds theirs, never the sample.
export function writersOwn(site: Site, open: Iterable<string> = []): boolean {
  const dir = join(site.pages, SAMPLE_DIR);
  const page = `${dir}.md`;
  for (const file of open) if (file === page || !relative(dir, file).startsWith("..")) return true;
  return existsSync(dir) || existsSync(page);
}

// Draws the sample into content/ unless it is there already.
export async function writeSample(site: Site, open: Iterable<string> = []): Promise<void> {
  const dir = join(site.content, SAMPLE_DIR);
  if (existsSync(join(dir, "index.md")) || writersOwn(site, open)) return;
  const tmp = join(site.root, ".rubric/tmp");
  const picture = await readFile(join(site.themeDir, PICTURE)).catch(() => undefined);
  // The picture first, so the page never names one that is not there.
  if (picture) await writeWhole(join(dir, "sample.jpg"), picture, tmp);
  await writeWhole(join(dir, "index.md"), sampleText(picture !== undefined), tmp);
}

export function removeSample(site: Site, open: Iterable<string> = []): void {
  if (writersOwn(site, open)) return;
  rmSync(join(site.content, SAMPLE_DIR), { recursive: true, force: true });
}

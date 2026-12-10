// The sample post: a page to look at a theme on, in the theme picker and the
// Theme Studio alike, so a theme can be judged on the first day and on a site
// whose posts are short. It shows every component a theme styles (header,
// prose, quote, callout, figure, cards, table, code, footer), the header and
// footer its own (`rubric.frames`), whatever rubric.md's frame holds. It is drawn into content/ only, as a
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

// The catalog page's picture, beside the built-in sample as one of its files.
const PICTURE = "page/static/images/sample.jpg";

// `rubric.sample` marks the page so its live script never follows the
// writer's cursor away from it (the catalog's baseof.html, rubric-live.js);
// `rubric.frames` is its frame, in the place of rubric.md's
// (_partials/rubric/frame-list.html).
function frontMatter(title: string, date: string, frames = false): string {
  return `---
title: ${JSON.stringify(title)}
date: ${date}
build:
  list: never
sitemap:
  disable: true
rubric:
  sample: true
${frames ? FRAMES : ""}---
`;
}

const FRAMES = `  frames:
    - part: banner
      body: |
        The sea wall path is closed past the ferry steps until July. [The detour](#)
    - part: header
      settings: { layout: split, sticky: scrolls }
      body: |
        - [Notes](#)
        - [Walks](#)
        - [Reading](#)
        - [About](#)
    - part: theme-switch
    - part: post-meta
      settings: { shows: everything }
    - part: author
      body: |
        A. Writer walks the same three miles every evening and writes about it here.
    - part: footer
      settings: { layout: columns }
      body: |
        ### Read

        - [Notes](#)
        - [Walks](#)

        ### About

        - [The writer](#)
        - [Colophon](#)

        Written on foot, 2026.
`;

// The catalog's sample page, with the title and date the catalog page gives it.
export function catalogSampleText(body: string): string {
  return `${frontMatter("A year of evening walks", "2026-09-14")}\n${body}`;
}

// The sample every theme is looked at on: each component a theme styles,
// in the order a reader meets them.
export function showcaseText(picture: boolean): string {
  return `${frontMatter("A walk along the estuary", "2026-06-12", true)}
{{< lead >}}
The path leaves the village by the church and follows the water for three miles. I walked it every evening in June and wrote down one thing each time.
{{< /lead >}}

At low tide the mud shines, and the boats lean on their keels as if they were tired. The [tide table](#) says when; the \`notes.txt\` file on my desk says what. Most evenings the walk took **under an hour**, and on the *good* ones it took twice that.

I kept to three rules: write before getting home, write one thing only, and never cross anything out. The third was the hardest to keep, and the one that made the notebook worth reading again.

## What the notes say

Most entries are a single line. A few repeat themselves, and those turned out to be the ones worth keeping:

- a heron on the third post, every evening but one
- the ferry's horn at seven, a minute late on Sundays
- a gate painted the wrong green, then painted again

### The same walk, twice

1. Out along the sea wall, with the light behind.
2. Back by the lane, with the light in front.
3. Home by the church, in time for the bells.

{{< quote cite="From the notebook, June 3" >}}
The walk is the same; the walker isn't.
{{< /quote >}}

{{< callout kind="note" >}}
The sea wall path floods at the highest spring tides. The lane is always open.
{{< /callout >}}

{{< callout kind="tip" >}}
Write the note before you get home. By the front door, it has already turned into a story.
{{< /callout >}}

{{< callout kind="warning" >}}
The mud below the wall looks firm and is not. Keep to the stones.
{{< /callout >}}

{{< callout kind="danger" >}}
The causeway to the island is cut off by the tide twice a day. Check the table before crossing.
{{< /callout >}}
${picture ? `
{{< figure >}}
![The estuary at low tide](sample.jpg)

The estuary at low tide, from the sea wall.
{{< /figure >}}
` : ""}
{{< divider style="ornament" />}}

{{< section tone="dark" width="full" >}}
## A month in numbers

The same three miles, thirty evenings running, and what the notebook made of them.

{{< stats >}}
- **93** miles walked in June
- **30** evenings out of thirty
- **214** lines in the notebook
{{< /stats >}}
{{< /section >}}

## Three evenings

{{< cards columns="three" edge="outlined" >}}
### Monday

Fog until the bridge, then nothing but gulls and the sound of the ferry. [The note](#)

### Wednesday

The heron again, and a man fishing for nothing, patiently. [The note](#)

### Saturday

A wedding on the green, heard from the far bank of the river. [The note](#)
{{< /cards >}}

{{< table lines="striped" >}}
| Evening | Miles | Minutes | Weather |
|---------|------:|--------:|---------|
| June 3 | 3.1 | 58 | Clear |
| June 10 | 3.0 | 61 | Drizzle |
| June 17 | 3.2 | 55 | Wind from the sea |
| June 24 | 3.4 | 72 | Fog, then sun |
{{< /table >}}

{{< code file="walk.ts" >}}
\`\`\`ts
// One evening's walk, and the line it leaves in the notebook.
interface Walk {
  date: string;
  miles: number;
  note?: string;
}

export function line(walk: Walk): string {
  const miles = walk.miles.toFixed(1);
  if (!walk.note) return \`\${walk.date}: \${miles} mi\`;
  return \`\${walk.date}: \${walk.note} (\${miles} mi)\`;
}
\`\`\`
{{< /code >}}

{{< quote size="large" align="center" >}}
Nobody planned the best part of the day. It was the part left over.
{{< /quote >}}

## How to walk it

{{< steps >}}
### Start at the church

The path begins at the lych gate. Turn left, toward the water.

### Follow the sea wall

Keep the river on your right as far as the ferry steps.

### Come back by the lane

It climbs past the gate painted the wrong green and drops to the church again.
{{< /steps >}}

{{< tabs >}}
## In summer

The light lasts past ten, the heron nests on the third post, and the mud smells of salt.

## In winter

The light goes by four, the wall is slick with weed, and the lane is the only lit way home.
{{< /tabs >}}

{{< fold >}}
## How long is the walk?

Three miles, about an hour at an easy pace.

## Can I bring a dog?

Yes, on a lead past the bird reserve.
{{< /fold >}}

{{< timeline >}}
### June 2026 — The notebook

- Thirty evenings, one line each.

### May 2026 — The first walk

- Out by the church, back by the lane.
{{< /timeline >}}

{{< glossary >}}
- **Causeway**: a raised road across the mud, under water at high tide.
- **Spring tide**: the highest tide of the month, at the new and full moon.
- **Staithe**: a landing place for boats, where the ferry ties up.
{{< /glossary >}}

{{< testimonial >}}
Reading these notes felt like walking the path myself, a line at a time.

— Ruth Okafor, a neighbor
{{< /testimonial >}}

{{< review >}}
## The notebook itself

**4 out of 5**

A pocket notebook that survived a month of drizzle and one fall in the mud.

### Good

- The pages stay flat
- The cover shrugs off rain

### Bad

- The elastic gave out in week three
{{< /review >}}

{{< buttons >}}
[Read the notebook](#) [About the walk](#)
{{< /buttons >}}

{{< call-to-action tone="accent" >}}
## Walk it with us on Sunday

Three miles, at an easy pace, with a stop at the ferry steps.

[Save a place](#)
{{< /call-to-action >}}

---

By the end of the month the list was less about the estuary than about paying attention, which is what a walk is for.
`;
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
  const picture = await readFile(join(site.themeDir, PICTURE)).catch(() => undefined);
  const text = showcaseText(picture !== undefined);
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

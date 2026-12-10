// Drafting a part the catalog doesn't have, for a `::: new:` line: a brief
// for the writer's harness (Claude Code, run headless), the harness run in a
// folder of its own under .rubric/drafts/, and the checks the draft has to
// pass before the writer sees it. docs/plan.md, step 7.
//
// The draft reads slots only, as the catalog's parts do, so it can go global
// later with a check and no rewrite.

import { createHash } from "node:crypto";
import { hugoSiteArgs, readConfig } from "../hugo-config.ts";
import { hugoPath } from "../hugo.ts";
import { existsSync, readFileSync } from "node:fs";
import { appendFile, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { basename, dirname, join } from "node:path";
import { parse } from "yaml";
import { familyOf, FRAME_PAGE, framePage, missingSettings, NAME, parseOwnPart, PLAIN, splitVariant, writeWhole, type Part } from "../core/index.ts";
import { builtInUndrawable, catalogFiles, draftKey, drawingProblems, DRAFTS, frameChangeable, hugoFiles, readDrafts, variantKey, wrapperHtml, type DraftState } from "../parts.ts";
import { siteThemeFiles } from "../site-themes.ts";
import type { Site } from "../site.ts";
import { lint } from "../theme.ts";
import { FILE_LINE, type Drafter, type Mode, type RunExtra, type RunStats, type Session } from "./harness.ts";

// Runs the harness in `dir` with `prompt`; resolves when it is done. The
// files it wrote are the answer; an error is why there are none. What it
// does as it goes is told to `log`, a line at a time.
// `use` is a drafter for this draft alone, in place of the writer's default.
// `resume` is an earlier conversation to go on with, when the same tool and
// model draft. It answers with what the run cost, the drafter it ran with,
// and its own session, to go on with later. A "fast" draft is one turn with
// no tools: the prompt is the whole brief, and `reply` what the model said,
// with the files in it.
export type Harness = (
  dir: string, prompt: string, signal: AbortSignal, log?: (line: string) => void, use?: Drafter, resume?: Session, mode?: Mode, extra?: RunExtra,
) => Promise<{ error?: string; stats?: RunStats; session?: Session; drafter?: Drafter; resumed?: boolean; runs?: number; reply?: string }>;

// What a draft did, as it happens, for the writer to read: in the draft's
// folder, a line a step, each with the time since it started.
export const LOG = "draft.log";

export function draftLog(dir: string, started: number): { log: (line: string) => void; flush: () => Promise<void> } {
  let queue = Promise.resolve();
  const log = (line: string) => {
    const secs = Math.max(0, Math.round((Date.now() - started) / 1000));
    const at = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
    const text = line.split("\n").map((l, i) => (i === 0 ? `${at}  ${l}` : `      ${l}`)).join("\n") + "\n";
    queue = queue.then(() => appendFile(join(dir, LOG), text)).catch(() => {});
  };
  return { log, flush: () => queue };
}

export const PROMPT = "Read brief.md in this folder and do what it asks. Write only the files it names, in this folder.";

// Another take's prompt says what is asked, so a model going on with its
// earlier conversation, which read an earlier brief, knows this one is new.
export function takePrompt(change: string): string {
  return `The writer wants another take of the part${change ? `, with this change: "${change}"` : ", drawn another way"}. brief.md in this folder is new for it: read it again before anything else, then do what it asks. Write only the files it names, in this folder.`;
}

// The brief's version, in the record: changes whenever its wording, its
// examples or the prompt do, or the catalog and theme it shows, so runs can
// be compared brief against brief.
export function briefVersion(site: Pick<Site, "theme"> & { catalog: { version: number } }): string {
  return createHash("sha1").update(brief.toString()).update(JSON.stringify(EXAMPLE_LIBRARY)).update(JSON.stringify(FRAME_EXAMPLES)).update(JSON.stringify(CRAFT_RECIPES)).update(PROMPT).update(takePrompt.toString())
    .update(`${site.catalog.version} ${site.theme}`).digest("hex").slice(0, 8);
}

// A part's files, in a draft's folder or the site's parts/.
export const PART_FILES = ["part.yaml", "part.html", "part.css"];

export interface ExampleEntry {
  name: string;
  why: string;
  traits: string[];
  gene: string;
  sections?: boolean;
}

// Curated craft examples (catalog's `examples/` plus catalog `steps`).
// Each models 1–4 genuine domain props and one distinct HTML/CSS/SVG craft gene.
export const EXAMPLE_LIBRARY: ExampleEntry[] = [
  {
    name: "steps",
    why: "Children drawn as a structure: each `###` in the block becomes a numbered item, through the catalog's `rubric/sections.html` helper, and the `body` starter has the `###`s, so the writer sees what to write.",
    traits: ["list"],
    gene: "sequence",
    sections: true,
  },
  {
    name: "clipped-note",
    why: "An object that holds the writing: a sheet of paper drawn with the slots so it stands off the page in any theme, marked `look-surface` so the look settings land on the sheet, with a small inline SVG paperclip and `side`/`tilt` settings.",
    traits: ["surface"],
    gene: "paper",
  },
  {
    name: "rain-window",
    why: "A scene that moves behind a heading, in CSS alone: streaks placed by the template's arithmetic, every measure a multiple of one unit so `size` scales the whole drawing, the writing kept readable, and the motion stopped for `prefers-reduced-motion`.",
    traits: ["moves", "abstract"],
    gene: "atmosphere",
  },
  {
    name: "tide-chart",
    why: "A list where the drawing carries meaning: each `###` becomes an item through `rubric/sections.html`, and its place in the list sets how high its water stands, through a custom property on the item, with `rise` and `pace` settings.",
    traits: ["amount", "list", "moves"],
    gene: "data",
    sections: true,
  },
  {
    name: "editorial-pull",
    why: "Pure typographic craft with no box chrome: fine hairline rules, an oversized inline SVG mark, `--u` proportional display scaling, and `align`/`scale` settings.",
    traits: ["typographic", "abstract"],
    gene: "typography",
  },
  {
    name: "margin-gloss",
    why: "A quiet marginalia aside tucked to one side with a small hanging SVG glyph and fine leader line, keeping secondary notes light and readable down to 360px, with `side`/`mark` settings.",
    traits: ["typographic"],
    gene: "marginalia",
  },
  {
    name: "polaroid-strip",
    why: "Physical photo frames over `.inner` images and `###` captions: each frame carries `look-surface`, paper tape, gentle alternating tilt, and `layout`/`tilt` settings.",
    traits: ["picture", "surface"],
    gene: "photo",
    sections: true,
  },
  {
    name: "tab-folio",
    why: "Zero-script CSS interactivity: each `###` becomes a clickable tab using `<input type=\"radio\">`, `:checked`, `md5` per-block unique names, keyboard `:focus-visible`, and `style`/`density` settings.",
    traits: ["interactive", "list"],
    gene: "tabs",
    sections: true,
  },
  {
    name: "chapter-mark",
    why: "A self-contained `empty: true` ornamental break with no body expected: inline SVG fleuron flanked by tapered hairline rules, scaled from one `--u` unit, with `motif`/`size` settings.",
    traits: ["ornament"],
    gene: "ornament",
  },
  {
    name: "night-plate",
    why: "A dramatic dark collector's band built strictly on `dark-*` slots and `color-mix()` radial glow, keeping display contrast crisp in every theme, with `frame`/`mood` settings.",
    traits: ["band", "abstract", "surface"],
    gene: "dark-band",
  },
  {
    name: "ticket",
    why: "Perforated cut-out ephemera: semicircular edge notches, tear-off stub seam, angled ink stamp, physical wear and fold creases (`stub`, `size`, `wear`, `fold`), with `look-surface` on the ticket body.",
    traits: ["surface", "abstract"],
    gene: "ephemera",
    sections: true,
  },
  {
    name: "flip-cards",
    why: "True CSS 3D depth and click-to-flip reveal: thick layered slab edges, `preserve-3d`, `<input type=\"checkbox\">` toggle with `md5` unique IDs, and pointer-following tilt (`flip`, `layout`, `depth`, `tilt`).",
    traits: ["interactive", "surface", "picture"],
    gene: "3d-flip",
    sections: true,
  },
  {
    name: "route-map",
    why: "Connected spatial topology: `###` stops linked along a bold Vignelli route spine with hollow station rings, side notes, and a softly pulsing terminus (`layout`, `size`).",
    traits: ["list", "moves"],
    gene: "topology",
    sections: true,
  },
  {
    name: "spec-sheet",
    why: "Swiss/industrial drafting precision: fine hairline grid cells, corner registration crop marks, auto-numbered indices, and proportional level bars (`layout`, `size`).",
    traits: ["amount", "list"],
    gene: "blueprint",
    sections: true,
  },
  {
    name: "ticker",
    why: "Horizontal kinetic CSS marquee: seamless duplicated track, edge fade, pause on hover, and selectable inline SVG separators (`pace`, `style`, `separator`).",
    traits: ["moves", "band", "ornament"],
    gene: "marquee",
  },
  {
    name: "compass-dial",
    why: "Non-rectangular circular/radial SVG geometry: concentric dial rings, radial tick marks, sweeping needle, and `###` points positioned around the circle (`size`, `motion`).",
    traits: ["moves", "ornament", "amount"],
    gene: "radial",
    sections: true,
  },
  {
    name: "riso-poster",
    why: "Bold graphic zine/risograph craft: hard offset shadow, CSS halftone dot texture, overlapping tilted badge, and loud display scale (`inks`, `size`).",
    traits: ["band", "typographic", "surface"],
    gene: "graphic",
    sections: true,
  },
];

// Frame craft examples (`place: site`), shown when drafting a new frame part
// or variant: the 1–2 that fit, by the built-in each stands for and by trait.
export interface FrameExample {
  name: string;
  for: string;
  why: string;
  traits: string[];
  gene: string;
}

export const FRAME_EXAMPLES: FrameExample[] = [
  {
    name: "footer--cookies",
    for: "footer",
    why: "A playful frame variant that preserves every required slot (`footer-extra`, `layout-simple`/`columns`) while using a pure Hugo inline partial to split HTML tags from text nodes safely and turn every letter `o` into an accessible CSS chocolate chip cookie.",
    traits: ["moves", "ornament", "abstract"],
    gene: "playful-footer",
  },
  {
    name: "header--masthead",
    for: "header",
    why: "A broadsheet masthead: the site's name in display type between double rules over a ruled link bar, keeping `aria-current=\"page\"`, the `tools` slot, both `layout` values and the no-script `<details>` menu on phones.",
    traits: ["typographic", "band"],
    gene: "editorial-header",
  },
  {
    name: "header--ribbon",
    for: "header",
    why: "A raised rounded bar floating inside the page's edge, marked `look-surface`, with a hover bar that scales in (gated by `prefers-reduced-motion`), the `tools` slot at its end and the phone menu in a raised panel.",
    traits: ["moves", "surface"],
    gene: "floating-header",
  },
  {
    name: "sidebar--index",
    for: "sidebar",
    why: "An archive index: each `###` through `rubric/sections.html` becomes a numbered drawer between hairline rules, while the phone popover stays whole (`popovertarget`/`id=\"sidebar-{{ .s.side }}\"`, `popover`, the `part-sidebar` class) with its own popover CSS, since the built-in's is not loaded for a variant.",
    traits: ["list", "typographic"],
    gene: "dossier-sidebar",
  },
  {
    name: "cover--plate",
    for: "cover",
    why: "An atmospheric hero plate on `dark-*` slots only: the cover image with `object-fit: cover` under a `color-mix()` scrim from `--dark-paper`, so the caption stays high-contrast in every theme, with a `scrim` setting.",
    traits: ["picture", "band", "surface"],
    gene: "editorial-cover",
  },
  {
    name: "post-meta--stamp",
    for: "post-meta",
    why: "A compact catalog stamp: an inline SVG seal in `currentColor` beside ruled `<dl>` cells for the date, reading time, update and author, keeping every value of `shows` and wrapping cleanly at 360px.",
    traits: ["surface", "ornament", "amount"],
    gene: "catalog-stamp",
  },
];

// A trait this sure is a request with a shape of its own: worth an example.
const STRONG = 0.55;

// The 1–2 frame examples for a frame part standing for `framed` (or "" when
// the words have not named one yet): the built-in's own first, then the best
// trait match when a trait is strong; with no traits, the built-in's first
// example, or the first of all.
export function selectFrameExamples(framed: string | undefined, traits?: Record<string, number>): FrameExample[] {
  const t = traits ?? {};
  const affinity = (e: FrameExample) => e.traits.reduce((best, k) => Math.max(best, t[k] ?? 0), 0)
    + e.traits.reduce((sum, k) => sum + Math.max(0, (t[k] ?? 0) - 0.5) * 0.2, 0);
  const ranked = FRAME_EXAMPLES.map((e, idx) => ({ e, idx, fit: affinity(e), same: !!framed && e.for === framed }))
    .sort((a, b) => Number(b.same) - Number(a.same) || b.fit - a.fit || a.idx - b.idx);
  const first = ranked[0]!;
  if (!first.same && first.fit < STRONG) return [FRAME_EXAMPLES.find((e) => e.for === framed) ?? FRAME_EXAMPLES[0]!];
  // A second only for the same built-in, or any when none is named yet.
  const second = ranked.slice(1).filter((r) => r.e.gene !== first.e.gene && r.fit >= STRONG && (!framed || r.e.for === framed)).sort((a, b) => b.fit - a.fit || a.idx - b.idx)[0];
  return second ? [first.e, second.e] : [first.e];
}

// Default fallback examples when no traits have been classified yet.
export const EXAMPLES: [string, string][] = EXAMPLE_LIBRARY.slice(0, 3).map((e) => [e.name, e.why]);

// Picks the `count` best-matching, genetically diverse craft examples for a
// draft from trait scores and what the writer already put inside the block;
// falls back to `EXAMPLES` when no traits are available or none clear the
// threshold. An example sharing a gene or a trait with one already picked
// counts for less, so two examples teach two things.
export function selectExamples(traits?: Record<string, number>, inside = "", count?: number): [string, string][] {
  const fallback = count === undefined ? EXAMPLES : EXAMPLES.slice(0, count);
  if (!traits || Object.keys(traits).length === 0) return fallback;
  const maxTrait = Math.max(0, ...Object.values(traits));
  if (maxTrait < 0.45) return fallback;
  const limit = count ?? 2;
  const hasSections = /^###\s/m.test(inside);
  const baseScore = (entry: ExampleEntry) =>
    entry.traits.reduce((best, t) => Math.max(best, traits[t] ?? 0), 0)
    + entry.traits.reduce((sum, t) => sum + Math.max(0, (traits[t] ?? 0) - 0.5) * 0.2, 0)
    + (hasSections && entry.sections ? 0.25 : 0);
  const pool = EXAMPLE_LIBRARY.map((entry, idx) => ({ entry, score: baseScore(entry), idx }));
  const picked: ExampleEntry[] = [];
  const usedGenes = new Set<string>();
  const usedTraits = new Set<string>();
  const score = (s: (typeof pool)[number]) => s.score - (usedGenes.has(s.entry.gene) ? 0.15 : 0) - s.entry.traits.filter((t) => usedTraits.has(t)).length * 0.1;
  while (picked.length < limit && pool.length > 0) {
    pool.sort((a, b) => score(b) - score(a) || a.idx - b.idx);
    const next = pool.shift()!;
    picked.push(next.entry);
    usedGenes.add(next.entry.gene);
    for (const t of next.entry.traits) usedTraits.add(t);
  }
  if (hasSections && !picked.some((e) => e.sections)) {
    const sec = pool.find((s) => s.entry.sections)?.entry;
    if (sec) picked[picked.length - 1] = sec;
  }
  return picked.map((e) => [e.name, e.why]);
}

// A craft technique, handed to the drafter when the request calls for it:
// what it is for and a short, slot-safe snippet. `traits` turn it on by
// score; `hasSections` (`###` in the block), `hasImages` (pictures in the
// block) and `framed` (a frame part) by what the request is. `place` keeps
// it to parts in the writing, frame parts, or both.
export interface CraftRecipe {
  name: string;
  title: string;
  when: string;
  lang: "css" | "html";
  snippet: string;
  // The CSS that goes with an HTML snippet.
  css?: string;
  traits: string[];
  place: "writing" | "site" | "both";
  hasSections?: boolean;
  hasImages?: boolean;
  framed?: boolean;
  // How much a trait's score counts for this one; 1 when left out.
  weight?: number;
}

export const CRAFT_RECIPES: CraftRecipe[] = [
  {
    name: "frame-slot-preservation",
    title: "Keep the frame's hooks",
    when: "Every frame part. The built-in's CSS is not loaded for this part, so bring the rules its markup needs, such as a popover's resting state or a phone menu.",
    lang: "html",
    snippet: `{{- $here := printf \`href="%s"\` .page.RelPermalink -}}
{{ replace (string .inner) $here (printf \`%s aria-current="page"\` $here) | safeHTML }}
{{ partial "rubric/frame.html" (dict "page" .page "slot" "tools") }}
<button type="button" popovertarget="sidebar-{{ .s.side }}" aria-label="Sidebar">…</button>
<aside class="part part-x part-sidebar" id="sidebar-{{ .s.side }}" popover>…</aside>`,
    css: `.part-x[popover] { position: static; inset: auto; display: block; width: auto; height: auto; margin: 0; border: 0; background: none; }`,
    traits: [],
    place: "site",
    framed: true,
  },
  {
    name: "sections-helper",
    title: "Items from `###` headings",
    when: "The block holds several labeled items. Parts placed inside arrive as items with no title.",
    lang: "html",
    snippet: `{{- $x := partial "rubric/sections.html" (dict "html" .inner "level" 3) -}}
{{ with $x.before }}<div class="x-intro">{{ . }}</div>{{ end }}
{{ range $i, $it := $x.items }}
<section class="x-item">{{ with $it.title }}<h3>{{ . }}</h3>{{ end }}{{ $it.body }}</section>
{{ end }}`,
    traits: ["list"],
    place: "both",
    hasSections: true,
  },
  {
    name: "css-only-toggle",
    title: "Switch, flip or reveal without script",
    when: "The reader clicks to change what shows. Names are unique per block, so two blocks on a page do not share state.",
    lang: "html",
    snippet: `{{- $id := printf "x-%s" (substr (md5 (printf "%s|%s" .page.RelPermalink .raw)) 0 8) -}}
{{ range $i, $it := $x.items }}
<input class="x-radio" type="radio" name="{{ $id }}" id="{{ $id }}-{{ $i }}"{{ if eq $i 0 }} checked{{ end }}>
<label class="x-tab" for="{{ $id }}-{{ $i }}">{{ $it.title }}</label>
<div class="x-panel">{{ $it.body }}</div>
{{ end }}`,
    css: `.part-x .x-radio { position: absolute; opacity: 0; }
.part-x .x-panel { display: none; }
.part-x .x-radio:checked + .x-tab + .x-panel { display: block; }
.part-x .x-radio:focus-visible + .x-tab { outline: var(--border) solid var(--accent); outline-offset: 0.15em; }`,
    traits: ["interactive"],
    place: "writing",
  },
  {
    name: "look-surface-framing",
    title: "The object holds the writing",
    when: "The writing sits on a drawn card, sheet, ticket or frame.",
    lang: "html",
    snippet: `<div class="part part-x tilt-{{ .s.tilt }}">
  <div class="x-sheet look-surface">{{ .inner }}</div>
</div>`,
    css: `.part-x { display: grid; justify-items: center; }
.part-x .x-sheet { width: min(100%, 34rem); padding: var(--space-3); background: var(--raised); color: var(--ink); border-radius: var(--radius); }`,
    traits: ["surface"],
    place: "writing",
  },
  {
    name: "dark-band-contrast",
    title: "A dark band that reads in every theme",
    when: "A dramatic dark plate, banner or night scene.",
    lang: "css",
    snippet: `.part-x .x-band {
  background: radial-gradient(ellipse 70% 60% at 50% 0%, color-mix(in srgb, var(--dark-accent) 18%, transparent), transparent 70%), var(--dark-paper);
  color: var(--dark-ink);
}
.part-x .x-band :is(h2, h3) { color: var(--dark-heading); }
.part-x .x-band a { color: var(--dark-link); }
.part-x .x-scrim { background: linear-gradient(to top, color-mix(in srgb, var(--dark-paper) 80%, transparent), transparent 70%); }`,
    traits: ["band"],
    place: "both",
  },
  {
    name: "inline-svg-craft",
    title: "Marks drawn in inline SVG",
    when: "A glyph, fleuron, seal, icon or line drawing.",
    lang: "html",
    snippet: `<svg class="x-mark" viewBox="0 0 24 24" aria-hidden="true">
  <path d="M2 12h7M15 12h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>
  <circle class="x-dot" cx="12" cy="12" r="2.5"/>
</svg>`,
    css: `.part-x .x-mark { width: 3em; height: auto; color: var(--rule); }
.part-x .x-dot { fill: var(--accent); }`,
    traits: ["ornament", "abstract"],
    place: "both",
  },
  {
    name: "hugo-indexed-arithmetic",
    title: "Place, stagger or size items by their index",
    when: "Bars, angles or delays that follow each item's place in the list.",
    lang: "html",
    snippet: `{{ $n := len $x.items }}
{{ range $i, $it := $x.items }}<li class="x-item" style="--i: {{ $i }}; --n: {{ $n }}">{{ $it.body }}</li>{{ end }}`,
    css: `.part-x .x-item { animation-delay: calc(var(--i) * 90ms); }
.part-x .x-bar { inline-size: calc((var(--i) + 1) / var(--n) * 100%); }
.part-x .x-spoke { transform: rotate(calc(360deg / var(--n) * var(--i))); }`,
    traits: ["amount", "moves"],
    place: "both",
    weight: 0.9,
  },
  {
    name: "reduced-motion-keyframes",
    title: "Motion that can stop",
    when: "Anything that moves. Animate transform and opacity only.",
    lang: "css",
    snippet: `@keyframes x-drift { from { transform: translateY(0); } to { transform: translateY(6em); } }
.part-x .x-streak { animation: x-drift 4s linear infinite; }
@media (prefers-reduced-motion: reduce) {
  .part-x .x-streak { animation: none; }
}`,
    traits: ["moves"],
    place: "both",
  },
  {
    name: "container-responsive-grid",
    title: "A grid that fits any width",
    when: "Several items or pictures side by side.",
    lang: "css",
    snippet: `.part-x { container-type: inline-size; }
.part-x .x-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr)); gap: var(--space-3); }
@container (max-width: 30rem) { .part-x .x-item { padding: var(--space-2); } }`,
    traits: ["list", "picture"],
    place: "writing",
    weight: 0.85,
  },
  {
    name: "editorial-hairline-type",
    title: "Hierarchy from type and hairlines, no box",
    when: "Typographic emphasis, a pull quote, a masthead or a quiet note.",
    lang: "css",
    snippet: `.part-x { padding-block: var(--space-3); border-block: var(--border) solid var(--rule); }
.part-x .x-kicker { font-family: var(--font-ui); font-size: var(--step--1); letter-spacing: var(--tracking-label); text-transform: var(--label-case); color: var(--muted); }
.part-x .x-display { font-family: var(--font-display); font-size: var(--step-3); font-weight: var(--weight-display); line-height: var(--leading-display); letter-spacing: var(--tracking-display); color: var(--heading); }`,
    traits: ["typographic"],
    place: "both",
  },
  {
    name: "photo-caption-frame",
    title: "Pictures cropped to their frame",
    when: "Photos in the block, a cover, or a variant of figure or gallery. In a figure or gallery variant, keep the `a.part-figure-zoom` link around each picture: the lightbox opens from it.",
    lang: "css",
    snippet: `.part-x figure { margin: 0; }
.part-x img { display: block; width: 100%; aspect-ratio: 4 / 3; object-fit: cover; }
.part-x figcaption { margin-top: var(--space-1); font-family: var(--font-ui); font-size: var(--step--1); color: var(--muted); }`,
    traits: ["picture"],
    place: "both",
    hasImages: true,
  },
  {
    name: "hugo-text-node-partial",
    title: "Change letters, never tags",
    when: "Restyling characters inside the writing or the links, such as a letter drawn as a picture.",
    lang: "html",
    snippet: `{{- define "partials/inline/x-letters.html" -}}
{{- $out := "" -}}
{{- range $i, $p := split (string .) "<" -}}
{{- $tag := cond (and (gt $i 0) (strings.Contains $p ">")) (printf "<%s" (replaceRE \`(?s)^([^>]*>).*$\` "$1" $p)) "" -}}
{{- $text := cond (gt $i 0) (replaceRE \`(?s)^[^>]*>\` "" $p) $p -}}
{{- $out = printf "%s%s%s" $out $tag ($text | htmlUnescape | htmlEscape | replaceRE "([oO])" \`<span class="x-o">$1</span>\`) -}}
{{- end -}}
{{- return ($out | safeHTML) -}}
{{- end -}}
{{ partial "inline/x-letters.html" .inner }}`,
    traits: ["ornament"],
    place: "site",
    weight: 0.8,
  },
  {
    name: "proportional-scale",
    title: "One unit for the whole drawing",
    when: "A size setting, or shapes that keep their proportions around the words.",
    lang: "css",
    snippet: `.part-x { --k: 1; --u: calc(var(--step-0) * var(--k)); font-size: var(--u); }
.part-x.size-small { --k: 0.8; }
.part-x.size-large { --k: 1.25; }
.part-x .x-medal { width: calc(var(--u) * 6); border-width: calc(var(--u) * 0.1); }`,
    traits: ["ornament", "amount", "abstract"],
    place: "writing",
    weight: 0.9,
  },
];

// The craft recipes a request calls for, most relevant first, at most `max`:
// by its trait scores, a frame part's own hooks, and `###` or pictures in
// what the writer has written. A recipe below `min` is left out.
export function selectRecipes(req: { traits?: Record<string, number>; inside?: string; framed?: boolean }, max = 4, min = 0.5): CraftRecipe[] {
  const t = req.traits ?? {};
  const inside = req.inside ?? "";
  const hasSections = /^###\s/m.test(inside);
  const hasImages = /!\[[^\]]*\]\(|<img\b|<figure\b/i.test(inside);
  const framed = req.framed === true;
  return CRAFT_RECIPES.map((r, idx) => ({
    r, idx,
    score: r.traits.reduce((best, k) => Math.max(best, t[k] ?? 0), 0) * (r.weight ?? 1)
      + (hasSections && r.hasSections ? 0.5 : 0) + (hasImages && r.hasImages ? 0.5 : 0) + (framed && r.framed ? 1 : 0),
  }))
    .filter(({ r, score }) => score >= min && (r.place === "both" || r.place === (framed ? "site" : "writing")))
    .sort((a, b) => b.score - a.score || a.idx - b.idx)
    .slice(0, max)
    .map(({ r }) => r);
}

// The recipes as the brief shows them, under one heading.
function craftSection(recipes: CraftRecipe[]): string {
  if (!recipes.length) return "";
  return `## Craft techniques for this request

Patterns to draw on where they suit the words, not a checklist. \`x\` stands for the part's name.

${recipes.map((r) => `### ${r.title}\n\n${r.when}\n\n${fence(r.lang, r.snippet)}${r.css ? `\n${fence("css", r.css)}` : ""}`).join("\n\n")}

`;
}

// An example's files: the catalog's own part, or one in its examples/.
function example(site: Site, name: string): { yaml: string; html: string; css: string } | undefined {
  const dir = join(site.themeDir, "examples", name);
  const kept = PART_FILES.map((f) => readText(join(dir, f))?.trim());
  if (kept.every((t) => t !== undefined)) return { yaml: kept[0]!, html: kept[1]!, css: kept[2]! };
  return catalogFiles(site.themeDir, name);
}

export interface DraftRequest {
  words: string;
  // What the writer has already written in the block.
  inside: string;
  // Reroll: what to change about the last draft, and where it is. With no
  // change, a different take.
  // `original` when it is the part as the line draws it now, not a take.
  previous?: { dir: string; change: string; original?: boolean };
  // Another take of the site's own part of this name, which keeps it; the
  // words are its description, and `previous` the take it starts from.
  of?: string;
  // A new variant of the part of this name; the words are the change, and
  // `previous` the drawing it starts from.
  variant?: string;
  // The drafter for this draft alone, in place of the writer's default.
  use?: Drafter;
  // The take it starts from's conversation, to go on with.
  resume?: Session;
  // How it is asked for: with tools, a turn a step, unless "fast". A fast
  // draft never asks whether the catalog has the part: a `new:` line says
  // the writer wants a new one, whatever the catalog offered for the words.
  mode?: Mode;
  // A `new:` line in rubric.md: a frame part, standing for a built-in one.
  frame?: boolean;
  // Craft/structure traits classified by Jev or the local decision model for routing
  // curated examples and concise structural hints.
  traits?: Record<string, number>;
  // Closest catalog part ranked by `ask` (even when `fits` was low), for structural ergonomics.
  nearest?: string;
}

// Where each built-in frame part is drawn (layouts/_partials/rubric/frame.html).
const WHERE: Record<string, string> = {
  banner: "at the very top of every page, above the header",
  header: "at the top of every page",
  breadcrumbs: "above a page's title",
  cover: "above a post's title",
  "post-meta": "under a post's title",
  author: "after a post's writing",
  tags: "after a post's writing",
  share: "after a post's writing",
  related: "after a post's writing",
  pager: "after a post's writing",
  comments: "after a post's writing",
  footer: "at the bottom of every page",
  languages: "among the header's tools, at its right",
  social: "in the footer",
  sidebar: "beside the writing, on the side its `side` setting names; on a phone, behind a button in the corner, opening over the page",
  "page-contents": "beside the writing, at its right",
};

// What a stand-in or variant must keep doing for the reader, beyond what
// its built-in's files show (docs/app-parts.md, find-out 3).
const KEEP: Record<string, string> = {
  header: "The site's name, `{{ site.Title }}`, linking home (`{{ \"/\" | relURL }}`) with `aria-current=\"page\"` on the home page (`.page.IsHome`). The block's links, which arrive in `.inner` as a list: draw them as the site's navigation, with `aria-current=\"page\"` on the link to the page being read, as the built-in does with `.page.RelPermalink`. And the tools slot, `{{ partial \"rubric/frame.html\" (dict \"page\" .page \"slot\" \"tools\") }}`, where search, the light and dark switch and languages go.",
  footer: "The block's links (in `.inner`), the copyright line, and the slot where the site's profiles go, `{{ partial \"rubric/frame.html\" (dict \"page\" .page \"slot\" \"footer-extra\") }}`.",
  sidebar: "The button that opens it on a phone, with `popovertarget=\"sidebar-{{ .s.side }}\"`, and the column itself with `id=\"sidebar-{{ .s.side }}\"`, `popover`, and the class `part-sidebar` beside its own: the built-in's script finds it by that class to close it when the screen widens.",
};

// The built-in frame part a draft is drawn in place of, if it is a frame
// part: the one a `new:` line in rubric.md names first in its words, a
// variant's part's, or a site's own part's `for:`. "" when the words of a
// frame `new:` line name none.
function frameOf(site: Site, req: DraftRequest): string | undefined {
  const catalog = site.catalog;
  const choices = frameChangeable(site.shared, site.themeDir);
  if (req.frame) {
    const named = req.words.toLowerCase().split(/[^a-z0-9-]+/).find((w) => choices.includes(w));
    if (named) return named;
    return req.nearest && choices.includes(req.nearest) ? req.nearest : "";
  }
  const of = req.variant ?? req.of;
  // A kept variant is the site's own, not the catalog's.
  const part = of === undefined ? undefined : Object.hasOwn(catalog.parts, of) ? catalog.parts[of] : site.own[of]?.part;
  if (part?.place !== "site") return undefined;
  return familyOf(catalog, of!);
}

// Concise structural hints from `nearest` and `traits` that no craft recipe
// gives (the recipes cover sections, controls, motion, surfaces and bands),
// handed to the drafter alongside the writer's verbatim prompt without
// prescribing visual taste on poetic requests.
function structuralNotes(site: Site, req: DraftRequest): string {
  if (req.previous || req.variant !== undefined || req.of !== undefined) return "";
  const notes: string[] = [];
  if (req.nearest && Object.hasOwn(site.catalog.parts, req.nearest)) {
    const desc = site.catalog.parts[req.nearest]!.description;
    notes.push(`Closest catalog ancestor: **${req.nearest}** (${desc}) — keep its layout ergonomics while inventing a genuinely bespoke look for the writer's words.`);
  }
  const t = req.traits ?? {};
  const high = (k: string) => (t[k] ?? 0) >= 0.65;
  if (high("ornament") && !req.inside.trim()) {
    notes.push("Content contract: likely `empty: true` and `children: false` (self-contained ornament/break with no body inside).");
  }
  return notes.length ? `\nStructure and craft notes (engineering invariants only — follow the writer's verbatim words above for visual craft):\n${notes.map((n) => `- ${n}`).join("\n")}\n` : "";
}

// The files in a fast draft's reply, each after a line naming it. Words
// before the first are dropped, as is a code fence around a file or all.
export function parseReply(reply: string): Record<string, string> {
  const files: Record<string, string[]> = {};
  let now: string[] | undefined;
  for (const line of reply.replace(/\r\n/g, "\n").split("\n")) {
    const file = FILE_LINE.exec(line)?.[1];
    if (file) now = files[file] = [];
    else now?.push(line);
  }
  return Object.fromEntries(Object.entries(files).map(([f, lines]) => {
    // A fence's line at either end, around this file or the whole reply.
    const text = lines.join("\n").trim().replace(/^```[\w-]*\n/, "").replace(/(^|\n)```$/, "").trim();
    return [f, text];
  }).filter(([, text]) => text !== "").map(([f, text]) => [f, `${text}\n`]));
}

// The files as a reply has them, to show a draft back to the model.
function asReply(files: Record<string, string>): string {
  return PART_FILES.filter((f) => files[f] !== undefined).map((f) => `=== ${f}\n${files[f]!.trim()}`).join("\n");
}

// What a fast draft is asked when the checks refuse it: the brief again,
// since no conversation is kept, then the draft and what is wrong with it.
export function fixPrompt(briefText: string, files: Record<string, string>, problems: string[]): string {
  return `${briefText}
## The checks refused your draft

${Object.keys(files).length ? `This is the draft:\n\n${asReply(files)}\n\n` : ""}What is wrong with it:

${problems.map((p) => `- ${p}`).join("\n")}

Fix that and change nothing else. Reply as above, with each file you change, whole; leave out a file that stays as it is.
`;
}

// The brief: what to make, what the site looks like, and how a part is put
// together, with examples from the catalog.
export function brief(site: Site, req: DraftRequest, mode: Mode = "tools"): string {
  const fast = mode === "fast";
  const catalog = site.catalog;
  const framed = frameOf(site, req);
  const themes = (readYaml(join(site.themeDir, "themes.yaml")) ?? {}) as Record<string, { description?: string; palette?: string; pairing?: string; scale?: string; skin?: string }>;
  const ownTheme = site.themes[site.theme];
  const theme = ownTheme ? { description: ownTheme.description, palette: site.theme, pairing: site.theme, scale: site.theme } : (themes[site.theme] ?? {});
  const piece = (kind: string, name?: string) => (ownTheme ? readText(join(ownTheme.dir, `${kind.slice(0, -1)}.yaml`)) : name ? readText(join(site.themeDir, "themes", kind, `${name}.yaml`)) : undefined);
  const parts = Object.entries(catalog.parts).filter(([, p]) => p.place === "writing" && p.origin !== "draft");
  // Another take starts from the last one, whose files are already in the
  // folder and shown here: the catalog's list and its examples would only
  // say again what that take already settled. The first take of a new
  // variant is the exception: a change that asks for a shape of its own (a
  // trait this sure) gets the craft it calls for and one example; a small
  // change, none.
  const prev = req.previous;
  const variant = req.variant;
  const firstVariantTake = prev?.original === true && variant !== undefined;
  const strong = Math.max(0, ...Object.values(req.traits ?? {})) >= STRONG;
  const craft = craftSection(!prev ? selectRecipes({ traits: req.traits, inside: req.inside, framed: framed !== undefined })
    : firstVariantTake && strong ? selectRecipes({ traits: req.traits, inside: req.inside, framed: framed !== undefined }, 3, STRONG) : []);
  const shown = (name: string, why: string) => {
    const files = example(site, name);
    return files ? [[
      `### ${name}`,
      why,
      "part.yaml:", fence("yaml", files.yaml),
      "part.html:", fence("html", files.html),
      "part.css:", fence("css", files.css),
    ].join("\n")] : [];
  };
  const examples = framed !== undefined ? []
    : (!prev ? selectExamples(req.traits, req.inside) : firstVariantTake && strong ? selectExamples(req.traits, req.inside, 1) : []).flatMap(([n, why]) => shown(n, why));
  const frameExamples = framed === undefined ? []
    : (!prev ? selectFrameExamples(framed, req.traits) : firstVariantTake && strong ? selectFrameExamples(framed, req.traits).slice(0, 1) : []).flatMap((e) => shown(e.name, e.why));

  // Names a new part can't have, as the checks hold it to: the catalog's
  // parts and the site's, and other lines' drafts.
  const key = req.variant !== undefined ? variantKey(req.variant, req.words) : req.words;
  const taken = [...new Set([
    ...Object.entries(catalog.parts).filter(([, p]) => p.origin !== "draft").map(([n]) => n),
    ...Object.entries(site.own).filter(([, p]) => p.part.origin === "site").map(([n]) => n),
    ...readDrafts(site.root).filter((d) => d.status === "ready" && d.name !== undefined && draftKey(d) !== key).map((d) => d.name!),
  ])];
  const base = variant !== undefined && Object.hasOwn(catalog.parts, variant) ? catalog.parts[variant]! : undefined;
  const choices = frameChangeable(site.shared, site.themeDir);
  const builtIn = framed ? catalog.parts[framed] : undefined;
  const asked = req.frame
    ? `The writer wants a frame part of their own: drawn around every page of the site in place of one of the built-in frame parts, which is then switched off. ${framed ? `It stands for the frame's **${framed}** (${builtIn?.description ?? framed}), drawn ${WHERE[framed] ?? "around the writing"}.` : "Which one it stands for is for you to choose from the words."} What they asked for:`
    : variant !== undefined
    ? `The writer wants a variant of the part **${variant}** (${base?.description ?? "a part of the site"}): a drawing of its own, drawn only on the lines that ask for it, beside the part as it is. The change they asked for:`
    : req.of
      ? `The writer has a part of their own, **${req.of}**, and wants another take of it. What it is:`
      : "The writer asked for a part the catalog does not have:";
  const previousFiles = prev ? PART_FILES.map((f) => {
    const text = readText(join(prev.dir, f));
    return text === undefined ? "" : `${f}:\n${fence(f.split(".")[1]!, text.trim())}`;
  }).filter(Boolean).join("\n") : "";
  const again = prev?.original && variant !== undefined
    ? `## The part as it is\n\n${fast ? "Its files are below. Make the change" : "Its files are already in this folder, as they are below. Make the change with edits to them"}, and leave everything the change doesn't need as it is.\n\n${previousFiles}\n`
    : prev
    ? `## This is another take\n\n${prev.change
      ? `The writer looked at the last take and asked for this change: "${prev.change}". ${fast ? "Its files are below. Make the change" : "Its files are already in this folder, as they are below. Make the change with edits to them"}, and leave everything the change doesn't need as it is.`
      : `The writer looked at the last take and wants a different one: another way to draw the same thing. ${fast ? "Its files are below; write your own take in place of them." : "Its files are in this folder, as they are below; write your own take over them."}`}\n\n${previousFiles}\n`
    : "";
  // `new:` means new: the writer saw the parts near their words in the menu
  // before the draft started, so a draft is never asked whether the catalog
  // has the part, and nothing but the writer stops one.
  const catalogSection = prev || req.frame ? "" : "## The catalog's parts\n\nThe writer asked for a new part, so draft one. These are the parts the catalog has; make it plainly different from them:";
  const naming = req.frame && !prev
    ? `\`name\`: lowercase letters, digits and hyphens, short, naming what it is (\`masthead\`, not \`my-header-part\`), and none of these, which are taken: ${taken.join(", ")}.`
    : variant !== undefined
    ? `\`name\`: \`${variant}--\` and a word or two for what is new (\`${variant}--torn-edge\`), lowercase letters, digits and hyphens; not \`${variant}--${PLAIN}\`${taken.some((n) => n.startsWith(`${variant}--`)) ? `, and none of these, which are taken: ${taken.filter((n) => n.startsWith(`${variant}--`)).join(", ")}` : ""}. A line places it as \`::: ${variant} variant=torn-edge\`. Keep every setting and every value the part has, since lines already set them; add one if the change needs it. No setting named \`variant\`.`
    : req.of
    ? `\`name\`: \`${req.of}\`, as it is now. Pages already use it by that name. Keep every setting and every value it has, since lines already set them; add one if the change needs it.`
    : prev
      ? "`name`: as it is, unless the change asks for another; lowercase letters, digits and hyphens, and not a name the catalog has."
      // A fast draft isn't shown the catalog's parts, only what they are called.
      : `\`name\`: lowercase letters, digits and hyphens, short, naming what it is (\`timeline\`, not \`my-timeline-part\`). ${fast ? `These names are taken, so it must be none of them: ${taken.join(", ")}.` : "Not one of the names above."}`;
  const wanted = `> ${req.words || "(no words yet)"}
${req.inside.trim() ? `\nWhat they have already written inside its block, which the part should draw well:\n\n${fence("markdown", req.inside.trim())}\n` : ""}${structuralNotes(site, req)}`;
  // The catalog's part this one is a variant of or stands for: its script
  // still runs on this one, and a drawing a draft could not keep is drawn
  // inside this one rather than copied.
  const builtInName = variant !== undefined && Object.hasOwn(site.shared.parts, variant) ? variant
    : framed && Object.hasOwn(site.shared.parts, framed) ? framed : undefined;
  const wraps = builtInName !== undefined && builtInUndrawable(site.themeDir, builtInName);
  const scripted = builtInName !== undefined && site.shared.parts[builtInName]!.script === true;
  const builtInNote = !builtInName || (!wraps && !scripted) ? "" : `## The built-in ${builtInName}
${scripted ? `
Its script still runs on this part. Keep the class \`part-${builtInName}\` on the outer element beside the part's own (\`class="part part-<name> part-${builtInName} …"\`), and the elements, classes and attributes its part.html gives the script to find.
` : ""}${wraps ? `
Its drawing fetches from another site or reads files, which a part of the site's own may not. Draw it inside this part with \`{{ partial "parts/${builtInName}.html" . }}\`, as is, and make the change in what is around it and in part.css. The outer element is this part's own (\`part part-<name>\`); the built-in inside keeps its class. Its part.html, for reference only:

${fence("html", (catalogFiles(site.themeDir, builtInName) ?? { html: "" }).html)}
` : ""}`;
  const shownBuiltIn = framed ? catalogFiles(site.themeDir, framed, site.skin) : undefined;
  const builtInFiles = shownBuiltIn && wraps ? { ...shownBuiltIn, html: wrapperHtml("<name>", framed!).trim(), css: "" } : shownBuiltIn;
  const frameSection = framed === undefined ? "" : `## Where it goes

${framed
    ? `It is drawn ${WHERE[framed] ?? "around the writing"}, in place of the built-in **${framed}**, around every page (or every post, for a part that is only on posts). A page that leaves out ${framed} leaves it out too.`
    : `It is drawn around every page, in place of the built-in frame part it stands for. Choose the one the words ask for:\n\n${choices.map((n) => `- ${n}: ${catalog.parts[n]?.description ?? ""} Drawn ${WHERE[n] ?? "around the writing"}.`).join("\n")}`}

Its drawing gets \`.s\` (every setting, defaults filled in), \`.inner\` (the block's Markdown from rubric.md, already rendered to HTML; nothing when the part takes nothing inside) and \`.page\` (the page it is drawn around, such as \`.page.Title\`, \`.page.IsHome\`, \`.page.RelPermalink\`, \`.page.Date\`).
${framed && KEEP[framed] ? `\nWhat it must keep working: ${KEEP[framed]}\n` : ""}${framed ? "\nKeep every setting " + framed + " has, with every value, since rubric.md's line and the editor's switches already set them; add one if the words need it." : ""}
${builtInFiles && !prev ? `\nThe built-in ${framed}'s files, to start from:\n\npart.yaml:\n${fence("yaml", builtInFiles.yaml)}\npart.html:\n${fence("html", builtInFiles.html)}\npart.css:\n${fence("css", builtInFiles.css)}\n` : ""}`;
  const frameFiles = `1. **part.yaml**: \`name:\` and the part's entry, as the built-in's is.
   - ${naming}
   - \`description\`: one plain sentence saying what the part is, in words a writer would use.
   - \`place: site\`${req.frame || (req.of !== undefined && !splitVariant(req.of)) ? `, and \`for: ${framed || "<the built-in it stands for>"}\`` : variant !== undefined ? ", and no \`for:\`: a variant takes its part's place" : ""}.
   - \`children: true\` if the block holds Markdown the part draws, as the built-in's does; \`empty: true\` instead for a part that takes nothing inside.
   - \`settings\`: every one the built-in has, as above.
   - \`body\`: as the built-in's, when it has one.
2. **part.html**: the drawing, a Hugo partial, given what is said above. The outer element's class attribute starts with \`part part-<name>\`. Turn settings into classes (\`layout-{{ .s.layout }}\`).
3. **part.css**: the part's CSS. Every rule starts with \`.part-<name>\`.`;
  const frameRules = `## Rules

- **Slots only.** Colors, fonts, weights, sizes and spaces come from the theme's slots, as \`var(--name)\`: never a literal color (\`#333\`, \`rgb()\`, \`white\`), font family or numeric font weight. Custom properties of your own are fine. The slots: ${catalog.slots.join(", ")}.
- Use \`paper\`, \`ink\`, \`accent\`, \`muted\`, \`rule\`, \`tint\` and \`raised\`: dark mode swaps their values for you. The \`dark-*\` slots are only for a part that is itself a dark band.
- It has to work in every theme and at every width from 360px: no fixed widths that can scroll sideways.
- No script, nothing fetched from another site, no images of your own. HTML and CSS only.
- American English.
- Make it look good. This is the writer's site.

`;
  const files = `1. **part.yaml**: \`name:\` and the part's entry${prev ? "" : ", as in the examples below"}.
   - ${naming}
   - ${variant !== undefined
    ? "`description`: what this variant is, in a few words a writer would use for it (`with a torn paper edge`). A small model reads it to decide when a line asks for this variant."
    : "`description`: one plain sentence saying what the part is, in words a writer would use. A small model reads it to decide when to pick this part, so say what it is and nothing a writer would not say."}
   - \`children: true\` if the block holds Markdown the part draws (most do). \`empty: true\` instead for a part that takes nothing inside.
   - \`settings\`: give every new part 1–2 genuine, useful \`choice\` settings the writer can tune from the part menu (such as \`size\`, \`pace\`, \`tilt\`, \`align\`, \`style\`, \`density\`, \`mood\`, \`motif\`), unless the request is genuinely unconfigurable. Each \`choice\` has a \`default\` and at least two \`values\`, each a few words saying what it does. Value and setting names are lowercase with hyphens. Never name a setting ${Object.keys(catalog.look).join(", ")}: every part already has those.
   - \`body\`: a short starter written into an empty block, so the writer sees what the part expects. It has exactly the structure the drawing reads: if part.html draws each \`###\` as a step, the starter has the \`###\`s. It never commits to content (\`### When: What happened\`, not \`### 2024\`).
2. **part.html**: the drawing, a Hugo partial. It gets \`.s\` (every setting, defaults filled in), \`.inner\` (the block's Markdown, already rendered to HTML), \`.raw\` (the block's Markdown as written) and \`.page\`. The outer element's class attribute starts with \`part part-<name>\`, so the theme can add classes to it. Turn settings into classes (\`size-{{ .s.size }}\`). To draw the block's \`###\` sections as items, use \`partial "rubric/sections.html" (dict "html" .inner "level" 3)\`: it gives \`.items\`, each with \`.title\` and \`.body\`, and \`.before\`, what comes before the first. A block can hold other parts (\`::: quote\` inside a slide): they arrive in \`.inner\` already drawn, their headings stay inside them, and the part only gives them room. Never redraw another part. Placed straight in a block with no \`###\`, each is an item of its own whose \`.title\` is empty, so draw a title only when there is one (\`{{ with .title }}\`).
3. **part.css**: the part's CSS. Every rule starts with \`.part-<name>\`.`;
  const writingRest = `## Rules

- **Slots only.** Colors, fonts, weights, sizes and spaces come from the theme's slots, as \`var(--name)\`: never a literal color (\`#333\`, \`rgb()\`, \`white\`), font family or numeric font weight. Custom properties of your own are fine, set in part.css or inline in part.html (\`style="--angle: 40deg"\`). The slots: ${catalog.slots.join(", ")}.
- Use \`paper\`, \`ink\`, \`accent\`, \`muted\`, \`rule\`, \`tint\` and \`raised\` for ordinary parts: dark mode swaps their values for you. The \`dark-*\` slots are only for a part that is itself a dark band.
- It has to work in every theme and at every width from 360px: no fixed widths that can scroll sideways, and writing that stays readable on the grounds you choose.
- The part sits in the page's column, a grid, and is as wide as the writing unless you narrow it. Never put \`margin-inline: auto\` on the outer element: there it shrinks the part to its contents, and a size set inside it stops working. Center what is inside instead.
- A setting for size scales the whole drawing, type included, never one measure alone: a shape made shorter around words that stay the same size goes squat. Give the part one unit taken from the type, \`--u: calc(var(--step-0) * var(--k))\`, measure the drawing in it (\`calc(var(--u) * 16)\`), set the words' \`font-size\` from it, and let each size change \`--k\` only (0.8, 1, 1.25). Then the words fit the same way at every size.
- Every part already takes the look settings, which the theme draws on its outer element: \`shadow\`, \`border\`, \`corners\` and \`text\` (size). So offer no settings of your own for those. When the outer element is only a wrapper around the thing you draw (a note, a frame, a card), give that thing the class \`look-surface\` (each of them, when there are several, such as the slips on a line), at most four levels inside the outer element: the look is then drawn on it, and not around the wrapper.
- No script, nothing fetched from another site, no images of your own. HTML and CSS only.
- No controls (buttons, checkboxes, inputs) unless the words ask for something the reader works. Motion respects \`prefers-reduced-motion\` on its own.
- Draw around the writer's words, never into them: no characters of your own before or after their headings or writing (a \`#\`, a label, a mark in \`content:\`) unless the words ask for them. The theme may add its own; a part doesn't copy them.
- American English.
- Make it look good. This is the writer's site.

## The site it is for

The site's theme is **${site.theme}**${theme.description ? `: ${theme.description}` : ""}. Draw the part so it belongs here, but through the slots only, so it works in any theme.
${[["palette", "palettes", theme.palette], ["pairing", "pairings", theme.pairing], ["scale", "scales", theme.scale]].map(([label, kind, name]) => {
    const text = piece(kind!, name);
    return text ? `\nIts ${label}, **${name}**:\n\n${fence("yaml", text.trim())}\n` : "";
  }).join("")}
${craft}${examples.length ? `## Examples from the catalog

These show how a part is put together and the care to take with one, not what to draw. The writer's part is its own idea, as well made as these: drawn for their words, with shape, detail and motion where they suit, never a plain box with a border.

${examples.join("\n\n")}

` : ""}`;

  const siteStart = writingRest.indexOf("## The site it is for");
  const siteEnd = writingRest.indexOf("\n" + (craft || "## Examples from the catalog"), siteStart);
  const theSite = (siteEnd >= 0 ? writingRest.slice(siteStart, siteEnd) : writingRest.slice(siteStart)).trimEnd();
  const frameExampleSection = frameExamples.length
    ? `\n\n## Craft examples for frame parts\n\nHow a frame part keeps its required slots while its look changes, in HTML and CSS only:\n\n${frameExamples.join("\n\n")}`
    : "";
  const rest = framed === undefined ? writingRest
    : `${frameSection}\n${frameRules}${theSite}\n\n${craft}${frameExampleSection ? `${frameExampleSection.trimStart()}\n\n` : ""}`;
  const partFiles = framed === undefined ? files : frameFiles;

  // A fast draft: everything that is the same from one draft to the next
  // comes first, so the model's provider can keep it ready, and what this
  // writer asked for comes last. No catalog to look through: the small model
  // offered what it has before the writer wrote `new:`, and asking again
  // here costs most of a draft's time in thinking. The files come back in the
  // reply; a change sends back only the files it changes.
  if (fast) {
    return `# Draft a new part for a Rubric site

Rubric turns writing into a website. A writer puts a line like \`::: quote\` in a Markdown page, and a part from a catalog is drawn there by Hugo. A writer has asked for a part; what they asked for is at the end.

## The part's files

A part is three files:

${partFiles}

${rest}## What the writer asked for

${asked}

${wanted}${again ? `\n${again}` : ""}${builtInNote ? `\n${builtInNote}` : ""}
## Your reply

${prev?.change
    ? "Reply with each file you change, whole, after a line naming it: `=== part.yaml`, `=== part.html`, `=== part.css`. Leave out a file that stays as it is."
    : "Reply with the three files, each whole, after a line naming it: `=== part.yaml`, then `=== part.html`, then `=== part.css`."} No code fences, and no words before, between or after the files: start with the first file's line at once.
`;
  }

  return `# Draft a new part for a Rubric site

Rubric turns writing into a website. A writer puts a line like \`::: quote\` in a Markdown page, and a part from a catalog is drawn there by Hugo. ${asked}

${wanted}${again ? `\n${again}` : ""}${builtInNote ? `\n${builtInNote}` : ""}${catalogSection ? `
${catalogSection}

${parts.map(([n, p]) => `- ${n}: ${p.description}`).join("\n")}
` : ""}
## ${prev ? "The part's files" : "Write the part"}

Write these files in this folder, and nothing else:

${partFiles}

${rest}## When you are done

Reply with one sentence: what you made, or what you changed. Nothing else; the files say the rest.
`;
}

// Checks a draft: its entry, its CSS against the slots, and that Hugo draws
// it in the site's theme with each value of each setting. Returns the part's
// name, or what is wrong.
// A frame draft (`frame`, or a variant or take of a frame part) is held to
// `for:` and the settings of the part it stands for, and drawn in its place.
export async function checkDraft(site: Site, dir: string, words?: string, of?: string, variant?: string, frame = false): Promise<{ name?: string; problems: string[] }> {
  const problems: string[] = [];
  const text = await readFile(join(dir, "part.yaml"), "utf8").catch(() => undefined);
  if (text === undefined) return { problems: ["there is no part.yaml"] };
  let name: string;
  let parsed: ReturnType<typeof parseOwnPart>;
  const choices = frameChangeable(site.shared, site.themeDir);
  try {
    parsed = parseOwnPart(text, site.catalog, choices);
    name = parsed.name;
  } catch (err) {
    return { problems: [`part.yaml: ${(err as Error).message}`] };
  }
  const base = variant ?? of;
  const framed = frame || (base !== undefined && keptPart(site, base)?.place === "site");
  if (framed && parsed.part.place !== "site") problems.push("part.yaml: a frame part has place: site");
  if (!framed && parsed.part.place !== "writing") problems.push("part.yaml: a part for the writing has no place: site");
  if (framed && parsed.part.for !== undefined) {
    const missing = missingSettings(site.shared.parts[parsed.part.for]!, parsed.part);
    if (missing.length) problems.push(`part.yaml: ${missing.join(", ")} must stay: a part standing for ${parsed.part.for} takes every setting it has`);
  }
  if (variant !== undefined) {
    // A new variant: named for its part, and taking every setting it does.
    const v = splitVariant(name);
    const others = readDrafts(site.root).some((d) => d.name === name && d.status === "ready" && words !== undefined && draftKey(d) !== variantKey(variant, words));
    if (v?.of !== variant) problems.push(`part.yaml: the name must be ${variant}-- and a word or two for the variant, such as ${variant}--torn-edge`);
    else if (v.name === PLAIN) problems.push(`part.yaml: ${name} is ${variant} with no variant; choose another name`);
    else if (site.own[name]?.part.origin === "site" || existsSync(join(site.root, "parts", name)) || others) problems.push(`part.yaml: ${name} is already a variant; choose another name`);
    const was = keptPart(site, variant);
    const missing = was ? missingSettings(was, parsed.part) : [];
    if (missing.length) problems.push(`part.yaml: ${missing.join(", ")} must stay: a variant takes every setting ${variant} has`);
  } else if (of !== undefined) {
    // Another take of a site's part keeps its name: pages use it.
    if (name !== of) problems.push(`part.yaml: the name must stay ${of}, which pages already use`);
    // Against the part as pages use it, and the catalog's too: a site's copy
    // may have fallen behind it.
    const shared = Object.hasOwn(site.shared.parts, of) ? site.shared.parts[of] : undefined;
    const was = keptPart(site, of);
    const missing = [...new Set([...(was ? missingSettings(was, parsed.part) : []), ...(shared ? missingSettings(shared, parsed.part) : [])])];
    // A variant's are its part's, which it must take, and any it added,
    // which lines may already use.
    const base = site.own[of]?.part.variant;
    const ofBase = base !== undefined ? keptPart(site, base) : undefined;
    const fromBase = missing.filter((s) => ofBase?.settings[s] !== undefined);
    const own = missing.filter((s) => !fromBase.includes(s));
    if (fromBase.length) problems.push(`part.yaml: ${fromBase.join(", ")} must stay: a variant takes every setting ${base} has`);
    if (own.length) problems.push(`part.yaml: ${own.join(", ")} must stay, since lines already use ${own.length === 1 ? "it" : "them"}`);
  } else {
    // A draft for the same words is the one this replaces; any other part,
    // or another line's draft, has the name already.
    const taken = site.catalog.parts[name];
    const same = taken?.origin === "draft" && words !== undefined && draftWords(site.own[name]?.dir) === words;
    // A take of other words that isn't on screen has its name too, even
    // though it isn't in the catalog now.
    const elsewhere = readDrafts(site.root).some((d) => d.name === name && d.status === "ready" && draftKey(d) !== words);
    if ((taken && !same) || elsewhere) problems.push(`part.yaml: ${name} is already a part; choose another name`);
    else if (splitVariant(name)) problems.push(`part.yaml: "--" in a name is for a part's variants; choose another name`);
  }
  if (!NAME.test(name)) problems.push(`part.yaml: ${name} is not a name`);
  if (!parsed.part.empty && parsed.part.children && !parsed.part.body) {
    problems.push("part.yaml: add a body starter showing what goes inside this part, or set empty: true if it takes nothing inside");
  }

  const html = await readFile(join(dir, "part.html"), "utf8").catch(() => undefined);
  if (html === undefined) problems.push("there is no part.html");
  else {
    if (!new RegExp(`class="part part-${name}[ "]`).test(html)) problems.push(`part.html: the outer element's class must start with "part part-${name}"`);
    problems.push(...drawingProblems(html));
  }
  const css = await readFile(join(dir, "part.css"), "utf8").catch(() => undefined);
  if (css === undefined) problems.push("there is no part.css");
  else {
    // A property the HTML sets inline is the part's own, as one part.css sets.
    const inline = [...(html ?? "").matchAll(/(?:^|[\s;"'{])--([a-z0-9-]+)\s*:/g)].map((m) => m[1]!);
    for (const p of lint({ slots: site.catalog.slots } as Parameters<typeof lint>[0], { "part.css": css }, inline)) {
      // Said for the draft: there is no catalog.yaml in its folder to look in.
      if (p.level === "error") problems.push(`${p.where}: ${p.message.replace(/ is not a slot in catalog\.yaml$/, " is not one of the theme's slots, and neither part.css nor part.html sets it; set it in one of them, or use a slot")}`);
    }
    if (/url\(\s*["']?(https?:)?\/\//i.test(css) || /@import/i.test(css)) problems.push("part.css: nothing fetched from another site");
    // In the page's grid an auto margin shrinks the part to its contents,
    // and a size set inside it stops working (spooky-frame, 2026-11-12).
    const outer = [...css.matchAll(new RegExp(`(?:^|})\\s*\\.part-${name}\\s*\\{([^}]*)\\}`, "g"))].map((m) => m[1]!).join(";");
    if (!framed && /margin(-inline|-left|-right)?\s*:[^;]*\bauto\b/.test(outer)) problems.push(`part.css: .part-${name} has an auto margin, which shrinks the part to its contents in the page's column; take it off and center what is inside instead`);
  }
  if (problems.length > 0) return { name, problems };

  const family = !framed ? undefined : parsed.part.for ?? (base !== undefined ? familyOf(site.catalog, base) : undefined);
  problems.push(...(await hugoCheck(site, dir, name, parsed.part, family)));
  return { name, problems };
}

// The part `name` as pages use it now, before any take: the site's own, as
// kept in parts/, or the catalog's.
function keptPart(site: Site, name: string): Part | undefined {
  const text = readText(join(site.root, "parts", name, "part.yaml"));
  if (text !== undefined) {
    try {
      return parseOwnPart(text, site.catalog, frameChangeable(site.shared, site.themeDir)).part;
    } catch {
      return undefined;
    }
  }
  return Object.hasOwn(site.shared.parts, name) ? site.shared.parts[name] : undefined;
}

// A TOML file without the top-level keys named: those before its first
// table, so [params.rubric]'s own `theme` stays.
function withoutTopLevel(toml: string, keys: string[]): string {
  const lines = toml.split("\n");
  const tables = lines.findIndex((l) => /^\s*\[/.test(l));
  const top = tables < 0 ? lines.length : tables;
  return lines.filter((l, i) => i >= top || !keys.some((k) => new RegExp(`^\\s*${k}\\s*=`).test(l))).join("\n");
}

// Builds a page with the part on it, once for each value of each setting, in
// a throwaway copy of the site's config, and reads what Hugo says. A frame
// part (`family`, the built-in it is drawn in place of) is drawn around the
// page instead, once for each value, with links in a header's body.
async function hugoCheck(site: Site, dir: string, name: string, part: ReturnType<typeof parseOwnPart>["part"], family?: string): Promise<string[]> {
  const hugo = hugoPath();
  if (!hugo) return [];
  const tmp = join(site.root, ".rubric/tmp", `check-${name}-${Date.now()}`);
  try {
    // The site's settings, with the catalog it is drawn from named outright,
    // since the copy is elsewhere. A frame part gets every kind of page, so
    // tags are drawn whatever the site leaves out.
    const config = `theme = ${JSON.stringify(basename(site.themeDir))}\nthemesDir = ${JSON.stringify(dirname(site.themeDir))}\n${withoutTopLevel(readConfig(site.root), ["theme", "themesDir", ...(family !== undefined ? ["disableKinds"] : [])])}`;
    await mkdir(join(tmp, "content"), { recursive: true });
    await writeFile(join(tmp, "hugo.toml"), config);
    // The site's own parts, this draft, and its custom theme (if active), as
    // the server would mount them.
    const own = Object.fromEntries(Object.entries(site.own).filter(([n, o]) => n !== name && o.part.origin === "site"));
    const ownTheme = site.themes[site.theme];
    const themeFiles = ownTheme ? siteThemeFiles([{ as: ownTheme.slug, theme: ownTheme }]).text : {};
    for (const [path, body] of Object.entries({ ...hugoFiles({ ...own, [name]: { part, dir } }), ...themeFiles })) {
      await mkdir(join(tmp, ".rubric/hugo", path, ".."), { recursive: true });
      await writeFile(join(tmp, ".rubric/hugo", path), body);
    }
    const inside = family === "header" ? CHECK_LINKS : part.body ?? "Some writing, with [a link](#) in it.";
    const values: Record<string, string>[] = [{}];
    for (const [key, def] of Object.entries(part.settings)) {
      const vs = def.type === "choice" ? Object.keys(def.values) : def.type === "level" ? Object.keys(def.levels) : def.type === "flag" ? ["true", "false"] : [];
      for (const v of vs) values.push({ [key]: v });
    }
    const front = { title: "Check", rubric: { theme: site.theme } };
    if (family !== undefined) {
      // Every value drawn around the one page at once: the frame draws each
      // entry of a family in its place.
      const settings = (given: Record<string, string>) => Object.fromEntries(Object.entries(part.settings).map(([k, d]) => [k, given[k] ?? ("default" in d && d.default !== undefined ? String(d.default) : "")]));
      const entries = values.map((v) => ({ part: name, ...(family !== name ? { family } : {}), settings: settings(v), body: part.empty ? "" : inside }));
      await mkdir(join(tmp, "content", FRAME_PAGE, ".."), { recursive: true });
      await writeFile(join(tmp, "content", FRAME_PAGE), framePage(entries));
      // A dated post with what the frame's parts draw from (a cover, tags,
      // headings) and an earlier one beside it, for the pager and related.
      const post = { ...front, tags: ["check"], cover: "/check.png" };
      await writeFile(join(tmp, "content/check.md"), `${JSON.stringify({ ...post, date: "2026-01-02" })}\n\n## One\n\nThe writing.\n\n## Two\n\nMore writing.\n`);
      await writeFile(join(tmp, "content/earlier.md"), `${JSON.stringify({ ...post, title: "Earlier", date: "2026-01-01" })}\n\nThe writing.\n`);
    } else {
      const blocks = values.map((v) => Object.entries(v).map(([k, x]) => ` ${k}="${x}"`).join("")).map((s) => (part.empty ? `{{< ${name}${s} />}}` : `{{< ${name}${s} >}}\n${inside}\n{{< /${name} >}}`));
      await writeFile(join(tmp, "content/check.md"), `${JSON.stringify(front)}\n\nBefore.\n\n${blocks.join("\n\n")}\n\nAfter.\n`);
    }
    // Not --quiet, which hides Hugo's errors too.
    const r = await runHugo([hugo, ...(await hugoSiteArgs(tmp)), "-d", join(tmp, "public")]);
    const errors = r.stderr.split("\n").filter((l) => /ERROR/.test(l));
    if (r.code !== 0 || errors.length) return [`Hugo could not draw it: ${(errors.join(" ") || r.stderr.trim() || `exit ${r.code}`).replaceAll(tmp, "").slice(0, 600)}`];
    const page = await readFile(join(tmp, "public/check/index.html"), "utf8").catch(() => "");
    // A one-language site has no translations to list.
    if (!page.includes(`part-${name}`) && family !== "languages") return [family !== undefined ? `Hugo drew the page without the part, where ${family} goes` : "Hugo drew the page without the part"];
    if (family === "header" && !page.includes(CHECK_HREF)) return ["part.html: the header's links, in .inner, are not drawn"];
    return [];
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

// The links a header's check draws, and one of them to find in the page.
const CHECK_HREF = "/check-about/";
const CHECK_LINKS = `- [Posts](/posts/)\n- [About](${CHECK_HREF})`;

// One draft, start to finish: the brief, the harness, the checks, and one
// more try with the reasons when they fail. `save` is called with each new
// state. The folder is the draft's; the caller made it.
export async function runDraft(site: Site, dir: string, state: DraftState, req: DraftRequest, harness: Harness, signal: AbortSignal, save: (s: DraftState) => Promise<void>): Promise<DraftState> {
  const { log, flush } = draftLog(dir, state.started);
  // What the runs cost, added up; the drafter, the session and whether it
  // resumed, from the last run.
  const kind: DraftState["kind"] = req.previous ? (req.previous.change ? "change" : "another") : "first";
  const mode: Mode = req.mode ?? "tools";
  const fast = mode === "fast";
  const measured: Partial<DraftState> = { kind, ...(req.previous?.change ? { change: req.previous.change } : {}), mode, brief: briefVersion(site), runs: 0 };
  const add = (r: Awaited<ReturnType<Harness>>) => {
    const first = (measured.runs ?? 0) === 0;
    measured.runs = (measured.runs ?? 0) + (r.runs ?? 1);
    if (r.drafter) measured.drafter = { harness: r.drafter.harness, ...(r.drafter.model ? { model: r.drafter.model } : {}), ...(r.drafter.effort ? { effort: r.drafter.effort } : {}) };
    if (r.session) measured.session = r.session;
    if (r.resumed !== undefined && first) measured.resumed = r.resumed;
    if (r.stats) {
      const total: NonNullable<DraftState["stats"]> = { ...measured.stats };
      for (const [k, v] of Object.entries(r.stats) as [keyof RunStats, number | undefined][]) {
        if (typeof v === "number") total[k] = Math.round(((total[k] ?? 0) + v) * 1000) / 1000;
      }
      measured.stats = total;
    }
  };
  const done = async (s: Partial<DraftState>) => {
    const next: DraftState = { ...state, ...measured, ...s, finished: Date.now() };
    log(next.status === "ready" ? `ready: ${next.name}` : `failed: ${next.message ?? "no reason given"}`);
    await flush();
    await save(next);
    return next;
  };

  try {
    return await attempts();
  } catch (err) {
    // Whatever went wrong on our side, what was measured stays in the record.
    return await done({ status: "failed", message: (err as Error).message });
  } finally {
    // Every line is on disk before anyone moves or removes the folder.
    await flush();
  }

  async function attempts(): Promise<DraftState> {
  log(req.variant !== undefined ? `a variant of ${req.variant}: "${req.words}"${state.by ? ` with ${state.by}` : ""}` : req.of ? `another take of ${req.of}${state.by ? ` with ${state.by}` : ""}` : `drafting "${req.words}"${state.by ? ` with ${state.by}` : ""}`);
  // Another take starts from the last one's files, in the folder itself,
  // so a change is a few edits rather than the whole part written again.
  const before: Record<string, string> = {};
  if (req.previous) {
    log(req.previous.change ? `rerolling, with the change: ${req.previous.change}` : "rerolling, for another take");
    for (const f of PART_FILES) {
      const text = await readFile(join(req.previous.dir, f), "utf8").catch(() => undefined);
      if (text === undefined) continue;
      before[f] = text;
      await writeFile(join(dir, f), text);
    }
  }
  const briefText = brief(site, req, mode);
  await writeFile(join(dir, "brief.md"), briefText);

  // A fast draft's prompt is the brief itself.
  let prompt = fast ? briefText : req.previous ? takePrompt(req.previous.change) : PROMPT;
  for (let attempt = 0; attempt < 2; attempt++) {
    // A second try goes on with the first's conversation, which knows the
    // draft it's fixing; a first try, with the take it starts from's. A fast
    // draft goes on with none: each call says everything.
    const ran = await harness(dir, prompt, signal, log, req.use, fast ? undefined : attempt === 0 ? req.resume : measured.session, mode);
    add(ran);
    if (signal.aborted) return done({ status: "failed", message: "stopped" });
    if (ran.error) return done({ status: "failed", message: ran.error });
    // A fast draft's files are in its reply: the ones it sent are written,
    // and the rest stay as they were, the last take's or the first try's.
    let sent = true;
    if (fast) {
      const files = parseReply(ran.reply ?? "");
      sent = Object.keys(files).length > 0;
      for (const [f, text] of Object.entries(files)) await writeFile(join(dir, f), text);
    }

    // The last take's files, untouched: the tool did nothing. Going on with
    // an earlier conversation, a model may take the work for done; once more
    // without it, then it's a failure.
    if (sent && req.previous && attempt === 0 && Object.keys(before).length > 0) {
      const unchanged = async () => (await Promise.all(PART_FILES.map(async (f) => (await readFile(join(dir, f), "utf8").catch(() => undefined)) === before[f]))).every(Boolean);
      if (await unchanged()) {
        if (!ran.resumed) return done({ status: "failed", message: "the tool changed nothing" });
        log("going on with the last conversation changed nothing; trying once more without it");
        const again = await harness(dir, prompt, signal, log, req.use);
        add(again);
        if (signal.aborted) return done({ status: "failed", message: "stopped" });
        if (again.error) return done({ status: "failed", message: again.error });
        if (await unchanged()) return done({ status: "failed", message: "the tool changed nothing" });
      }
    }
    log("checking the draft, and building it with Hugo");
    const { name, problems } = sent
      ? await checkDraft(site, dir, req.words, req.of, req.variant, req.frame === true)
      : { name: undefined, problems: ["the reply had no files in it: each file comes after a line naming it, `=== part.yaml`, `=== part.html` or `=== part.css`"] };
    measured.refused = (measured.refused ?? 0) + (problems.length > 0 ? 1 : 0);
    if (problems.length === 0) return done({ status: "ready", name: name! });
    log(`the checks refused it:\n${problems.map((p) => `- ${p}`).join("\n")}`);
    if (attempt === 1) return done({ status: "failed", message: problems.join("; ") });
    log("asking for a fix, once");
    if (fast) {
      const now: Record<string, string> = {};
      for (const f of PART_FILES) {
        const text = await readFile(join(dir, f), "utf8").catch(() => undefined);
        if (text !== undefined) now[f] = text;
      }
      prompt = fixPrompt(briefText, now, problems);
    } else prompt = `The checks refused the draft in this folder. Fix it, and change nothing else:\n\n${problems.map((p) => `- ${p}`).join("\n")}\n\nThe brief is still in brief.md.`;
  }
  return done({ status: "failed", message: "no draft" });
  }
}

// Hugo, without holding up the language server while it builds.
export async function runHugo(args: string[]): Promise<{ code: number; stderr: string }> {
  const proc = Bun.spawn(args, { stdout: "ignore", stderr: "pipe" });
  const [stderr, code] = await Promise.all([new Response(proc.stderr).text(), proc.exited]);
  return { code, stderr };
}

// The words a draft in `dir` was made for.
function draftWords(dir: string | undefined): string | undefined {
  try {
    return dir ? (JSON.parse(readFileSync(join(dir, "state.json"), "utf8")) as DraftState).words : undefined;
  } catch {
    return undefined;
  }
}

// A new draft's folder and first state.
export async function newDraft(root: string, words: string, by?: string, of?: string, variant?: string): Promise<{ dir: string; state: DraftState }> {
  const slug = (of ?? (variant !== undefined ? `${variant}-${words}` : words)).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 32) || "part";
  const id = `${slug}-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  const dir = join(root, DRAFTS, id);
  await mkdir(dir, { recursive: true });
  const state: DraftState = { id, words, status: "drafting", started: Date.now(), ...(by ? { by } : {}), ...(of !== undefined ? { of } : {}), ...(variant !== undefined ? { variant } : {}) };
  return { dir, state };
}

export function saveState(root: string): (s: DraftState) => Promise<void> {
  return (s) => writeWhole(join(root, DRAFTS, s.id, "state.json"), JSON.stringify(s, null, 2) + "\n", join(root, ".rubric/tmp"));
}

function fence(lang: string, text: string): string {
  return `\`\`\`${lang}\n${text}\n\`\`\``;
}

function readText(path: string): string | undefined {
  return existsSync(path) ? readFileSync(path, "utf8") : undefined;
}

function readYaml(path: string): unknown {
  const text = readText(path);
  return text === undefined ? undefined : parse(text);
}

// Where a frame part shows: `on=home,pages,posts` on its line in rubric.md.
// Home is the home page; Posts are dated pages; Pages are everything else,
// tag and section lists included. Omitted, a part shows where its family
// does by default: every page, or posts only for a post's parts. `on` is
// Rubric's own setting of every frame part, as the look is of every part in
// the writing: it is never in catalog.yaml and Jev is never asked about it.

import type { Catalog, Setting } from "./catalog.ts";
import { splitVariant } from "./variant.ts";

export const SCOPE = "on";
export const KINDS = ["home", "pages", "posts"] as const;
export type Kind = (typeof KINDS)[number];

// The setting as settingsOf gives it: words, so no question is ever built
// from it (questions.ts asks nothing of text settings).
export const SCOPE_SETTING: Setting = { type: "text" };

// The built-in frame parts that belong to a post. They stay on posts for now:
// what each draws on Home and on other pages is not settled.
export const POST_ONLY: readonly string[] = ["cover", "post-meta", "author", "tags", "share", "series", "related", "pager", "comments"];

// The built-in frame part a frame part stands for or is drawn in place of:
// its `for:`, the part a variant is of, or itself. The layouts place, hide
// and fall back by it.
export function familyOf(catalog: Catalog, name: string): string {
  const own = Object.hasOwn(catalog.parts, name) ? catalog.parts[name]!.for : undefined;
  if (own !== undefined) return own;
  const v = splitVariant(name);
  return v ? familyOf(catalog, v.of) : name;
}

export function isKind(word: string): word is Kind {
  return (KINDS as readonly string[]).includes(word);
}

// The kinds a frame part may show on.
export function scopeAllowed(catalog: Catalog, name: string): Kind[] {
  return POST_ONLY.includes(familyOf(catalog, name)) ? ["posts"] : [...KINDS];
}

// Where it shows when its line says nothing.
export function scopeDefault(catalog: Catalog, name: string): Kind[] {
  return scopeAllowed(catalog, name);
}

// The words of an `on=` value, each with where it is in the value.
export function scopeWords(value: string): { word: string; start: number; end: number }[] {
  const out: { word: string; start: number; end: number }[] = [];
  let at = 0;
  for (const raw of value.split(",")) {
    const lead = raw.length - raw.trimStart().length;
    const word = raw.trim();
    if (word) out.push({ word, start: at + lead, end: at + lead + word.length });
    at += raw.length + 1;
  }
  return out;
}

// The kinds a line's `on=` value asks for that the part may show on, in
// their order; the default when it names none of them.
export function scopeOf(catalog: Catalog, name: string, value?: string): Kind[] {
  const allowed = scopeAllowed(catalog, name);
  if (value === undefined) return scopeDefault(catalog, name);
  const asked = new Set(scopeWords(value).map((w) => w.word));
  const kinds = allowed.filter((k) => asked.has(k));
  return kinds.length ? kinds : scopeDefault(catalog, name);
}

// What a line writes for `kinds`: none when that is where the part shows by
// default (all three on a page's part is every page), else the kinds it may
// show on, in order.
export function scopeValue(catalog: Catalog, name: string, kinds: readonly string[]): string | undefined {
  const allowed = scopeAllowed(catalog, name);
  const want = allowed.filter((k) => kinds.includes(k));
  const dflt = scopeDefault(catalog, name);
  if (want.length === 0 || (want.length === dflt.length && want.every((k) => dflt.includes(k)))) return undefined;
  return want.join(",");
}

// What is wrong with an `on=` value: each word that is no kind, or a kind
// the part may not show on, with where it is in the value.
export function scopeProblems(catalog: Catalog, name: string, value: string): { start: number; end: number; message: string }[] {
  const allowed = scopeAllowed(catalog, name);
  const words = scopeWords(value);
  if (words.length === 0) return [{ start: 0, end: value.length, message: `on takes ${KINDS.join(", ")}` }];
  const out: { start: number; end: number; message: string }[] = [];
  for (const w of words) {
    if (!isKind(w.word)) out.push({ start: w.start, end: w.end, message: `No page kind "${w.word}"` });
    else if (!allowed.includes(w.word)) out.push({ start: w.start, end: w.end, message: `${familyOf(catalog, name)} shows on ${allowed.join(", ")} only` });
  }
  return out;
}

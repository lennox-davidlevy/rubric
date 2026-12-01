// The frame around every page, from rubric.md: each placed `:::` block there
// becomes one entry, with its settings (defaults filled in) and the Markdown
// inside it. The server writes the list into a page Hugo never publishes,
// content/rubric-frame/index.md, and the layout draws each entry in its place.

import type { Catalog } from "./catalog.ts";
import { parsePlain } from "./plain.ts";
import { preprocess, type DrawAs, type Output, type Resolve } from "./preprocess.ts";
import type { ThemeChoice } from "./theme-line.ts";
import { splitVariant, VARIANT } from "./variant.ts";

export interface FrameEntry {
  part: string;
  // The built-in frame part it is drawn in place of (familyOf), when not itself.
  family?: string;
  settings: Record<string, string>;
  body: string;
}

export const FRAME_PAGE = "rubric-frame/index.md";

// The built-in frame part a frame part stands for or is drawn in place of:
// its `for:`, the part a variant is of, or itself. The layouts place, hide
// and fall back by it.
export function familyOf(catalog: Catalog, name: string): string {
  const own = Object.hasOwn(catalog.parts, name) ? catalog.parts[name]!.for : undefined;
  if (own !== undefined) return own;
  const v = splitVariant(name);
  return v ? familyOf(catalog, v.of) : name;
}

// A line drawn by a variant names the variant; a draft on a `new:` line is
// drawn in place of the part of its family, whose writing it takes while
// its own block is empty.
export function frame(text: string, catalog: Catalog, resolve: Resolve, drawAs?: DrawAs): { entries: FrameEntry[]; output: Output } {
  const output = preprocess(text, catalog, resolve, "site", drawAs);
  const lines = text.split("\n").map((l) => l.replace(/\r$/, ""));
  const entries: (FrameEntry & { fresh: boolean; empty: boolean })[] = [];
  for (const e of output.entries) {
    if (!e.placed || e.plain === undefined) continue;
    const form = parsePlain(e.plain);
    const part = form && catalog.parts[form.part];
    if (!form || !part) continue;
    if (e.close === undefined && !part.empty) continue;
    const settings: Record<string, string> = {};
    for (const [name, def] of Object.entries(part.settings)) {
      if (name === VARIANT) continue;
      const given = form.settings.find((s) => s.key === name)?.value;
      const fallback = "default" in def && def.default !== undefined ? String(def.default) : "";
      settings[name] = given ?? fallback;
    }
    // A part that takes nothing inside has no body, even when its words had a block.
    const body = part.empty || e.close === undefined ? "" : lines.slice(e.line + 1, e.close).join("\n").trim();
    const drawn = e.drawn ?? form.part;
    const family = familyOf(catalog, form.part);
    entries.push({ part: drawn, ...(family !== drawn ? { family } : {}), settings, body, fresh: e.kind === "new", empty: part.empty === true });
  }
  const fam = (x: FrameEntry) => x.family ?? x.part;
  const drafted = new Set(entries.filter((x) => x.fresh).map(fam));
  const out: FrameEntry[] = [];
  for (const x of entries) {
    if (!x.fresh && drafted.has(fam(x))) continue;
    const { fresh, empty, ...entry } = x;
    if (fresh && !empty && entry.body === "") entry.body = entries.find((y) => !y.fresh && fam(y) === fam(x))?.body ?? "";
    out.push(entry);
  }
  return { entries: out, output };
}

// The frame page: headless, so Hugo reads it but never publishes it. It also
// carries the theme from rubric.md's `::: theme` line, or the one being
// looked at in the editor's list, which the layout uses before hugo.toml's.
export function framePage(entries: FrameEntry[], theme?: ThemeChoice): string {
  return `${JSON.stringify({ title: "The frame, from rubric.md", build: { render: "never", list: "never" }, frame: entries, ...(theme ? { theme } : {}) }, null, 2)}\n`;
}

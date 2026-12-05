// The frame around every page, from rubric.md: each placed `:::` block there
// becomes one entry, with its settings (defaults filled in) and the Markdown
// inside it. The server writes the list into a page Hugo never publishes,
// content/rubric-frame/index.md, and the layout draws each entry in its place.

import type { Catalog } from "./catalog.ts";
import { parsePlain } from "./plain.ts";
import { preprocess, type DrawAs, type Output, type Resolve } from "./preprocess.ts";
import { familyOf, SCOPE, scopeOf, type Kind } from "./scope.ts";
import type { ThemeChoice } from "./theme-line.ts";
import { VARIANT } from "./variant.ts";

export { familyOf };

export interface FrameEntry {
  part: string;
  // The built-in frame part it is drawn in place of (familyOf), when not itself.
  family?: string;
  settings: Record<string, string>;
  // Where it shows: the kinds of page its line's `on=` names, else its
  // default. Without it (a part's preview, a draft's check), a post's parts
  // show on posts and the rest on every page.
  on?: Kind[];
  body: string;
}

export const FRAME_PAGE = "rubric-frame/index.md";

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
    const on = scopeOf(catalog, form.part, form.settings.find((s) => s.key === SCOPE)?.value);
    entries.push({ part: drawn, ...(family !== drawn ? { family } : {}), settings, on, body, fresh: e.kind === "new", empty: part.empty === true });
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

// A header link on a line of its own: `- [Label](/url/)`, the list mark optional.
export const HEADER_LINK = /^\s*(?:[-*+]\s+)?\[([^\]]+)\]\(([^)]+)\)\s*$/;

// The frame as published: each header's link whose target `keep` refuses is
// left out, with the items indented under it. Other parts are as they were.
export function dropHeaderLinks(entries: FrameEntry[], keep: (url: string) => boolean): FrameEntry[] {
  return entries.map((e) => {
    if ((e.family ?? e.part) !== "header" || !e.body) return e;
    const lines = e.body.split("\n");
    const kept: string[] = [];
    let under: number | undefined;
    for (const line of lines) {
      const indent = /^\s*/.exec(line)![0].length;
      if (under !== undefined) {
        if (line.trim() !== "" && indent > under) continue;
        under = undefined;
      }
      const m = HEADER_LINK.exec(line);
      if (m && !keep(m[2]!.trim())) {
        under = indent;
        continue;
      }
      kept.push(line);
    }
    return kept.length === lines.length ? e : { ...e, body: kept.join("\n").trim() };
  });
}

// The frame page: headless, so Hugo reads it but never publishes it. It also
// carries the theme from rubric.md's `::: theme` line, or the one being
// looked at in the editor's list, which the layout uses before hugo.toml's.
export function framePage(entries: FrameEntry[], theme?: ThemeChoice): string {
  return `${JSON.stringify({ title: "The frame, from rubric.md", build: { render: "never", list: "never" }, frame: entries, ...(theme ? { theme } : {}) }, null, 2)}\n`;
}

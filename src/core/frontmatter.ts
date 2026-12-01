// Whether a page's front matter parses. While the writer is mid-way through
// a line such as `hide: [comments`, it does not, and a page Hugo cannot read
// leaves Hugo's dev server in a state its next rebuild crashes on (Hugo
// 0.169, with taxonomies: "Shift: unknown type *hugolib.pageMetaSource").
// So a page is written only when its front matter parses.

import { isScalar, isSeq, parse, parseDocument } from "yaml";
import type { Catalog } from "./catalog.ts";
import { lines as splitLines } from "./scan.ts";
import type { Diagnostic } from "./diagnostic.ts";

export function frontMatterProblem(text: string): Diagnostic | undefined {
  const src = splitLines(text);
  const delim = src[0]?.trimEnd();
  if (delim !== "---" && delim !== "+++") return undefined;
  let end = -1;
  for (let i = 1; i < src.length; i++) if (src[i]!.trimEnd() === delim) { end = i; break; }
  if (end === -1) return undefined;
  const body = src.slice(1, end).join("\n");
  let line = 0;
  let reason: string | undefined;
  try {
    const data = delim === "---" ? parse(body) : Bun.TOML.parse(body);
    if (data !== null && data !== undefined && (typeof data !== "object" || Array.isArray(data))) reason = "it is not a list of key: value lines";
  } catch (err) {
    const e = err as { message?: string; linePos?: [{ line: number }]; line?: number };
    line = e.linePos?.[0]?.line ?? e.line ?? 0;
    reason = (e.message ?? String(err)).split("\n")[0]!.replace(/ at line \d+, column \d+:?$/, "");
  }
  if (reason === undefined) return undefined;
  const at = Math.min(Math.max(line, 1), end - 1 || 1);
  return {
    line: at,
    start: 0,
    end: src[at]?.length ?? 0,
    code: "bad-front-matter",
    message: `Invalid front matter: ${reason}`,
  };
}

// Names in a page's `hide` front matter that do not match any frame part in
// the catalog, each underlined at the name. Silently ignored if front matter
// does not parse (frontMatterProblem reports that).
export function hideProblems(text: string, catalog: Catalog): Diagnostic[] {
  const src = splitLines(text);
  const delim = src[0]?.trimEnd();
  if (delim !== "---" && delim !== "+++") return [];
  let end = -1;
  for (let i = 1; i < src.length; i++) if (src[i]!.trimEnd() === delim) { end = i; break; }
  if (end === -1) return [];
  const bodyLines = src.slice(1, end);
  const body = bodyLines.join("\n");
  const isFramePart = (name: string) =>
    Object.hasOwn(catalog.parts, name) && catalog.parts[name]!.place === "site" && catalog.parts[name]!.origin !== "draft";

  if (delim === "---") {
    const doc = parseDocument(body);
    if (doc.errors.length > 0) return [];
    const node = doc.get("hide", true);
    const items = isSeq(node) ? node.items : isScalar(node) && typeof node.value === "string" ? [node] : [];
    if (items.length === 0) return [];

    // Character offset of the start of each line in `body` (line i is src[i + 1]).
    const starts: number[] = [];
    let pos = 0;
    for (const l of bodyLines) {
      starts.push(pos);
      pos += l.length + 1;
    }
    const atOffset = (off: number): { line: number; col: number } => {
      let lo = 0;
      let hi = starts.length - 1;
      while (lo < hi) {
        const mid = (lo + hi + 1) >> 1;
        if (starts[mid]! <= off) lo = mid;
        else hi = mid - 1;
      }
      return { line: lo + 1, col: off - starts[lo]! };
    };

    const out: Diagnostic[] = [];
    for (const item of items) {
      if (!isScalar(item) || item.value === null || item.value === undefined) continue;
      const name = String(item.value);
      if (isFramePart(name)) continue;
      const range = item.range;
      if (!range) continue;
      let [s, e] = [range[0], range[1]];
      if (e - s >= 2 && ((body[s] === '"' && body[e - 1] === '"') || (body[s] === "'" && body[e - 1] === "'"))) {
        s++;
        e--;
      }
      const from = atOffset(s);
      const to = atOffset(Math.max(s, e));
      out.push({
        line: from.line,
        start: from.col,
        end: to.line === from.line ? to.col : (src[from.line]?.length ?? from.col),
        code: "unknown-hide",
        message: `No frame part "${name}"`,
      });
    }
    return out;
  }

  // TOML front matter: `hide = ["header", "bogus"]`.
  let data: unknown;
  try {
    data = Bun.TOML.parse(body);
  } catch {
    return [];
  }
  if (!data || typeof data !== "object" || Array.isArray(data)) return [];
  const rawHide = (data as Record<string, unknown>).hide;
  const names = Array.isArray(rawHide) ? rawHide.filter((v): v is string => typeof v === "string") : [];
  if (names.length === 0) return [];

  const out: Diagnostic[] = [];
  const hideStart = bodyLines.findIndex((l) => /^\s*hide\s*=/.test(l));
  if (hideStart < 0) return [];
  let searchLine = hideStart;
  let searchCol = bodyLines[hideStart]!.indexOf("=") + 1;
  for (const name of names) {
    if (isFramePart(name)) continue;
    for (let i = searchLine; i < bodyLines.length; i++) {
      const from = i === searchLine ? searchCol : 0;
      const hit = bodyLines[i]!.indexOf(name, from);
      if (hit >= 0) {
        out.push({ line: i + 1, start: hit, end: hit + name.length, code: "unknown-hide", message: `No frame part "${name}"` });
        searchLine = i;
        searchCol = hit + name.length;
        break;
      }
    }
  }
  return out;
}

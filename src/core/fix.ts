// One-edit fixes for core diagnostics. Used by both the LSP codeAction
// handler (Neovim) and `Diagnostic.data.fix` (the app's status line and Tab).

import { settingsOf, type Catalog, type Place } from "./catalog.ts";
import type { Diagnostic } from "./diagnostic.ts";
import { formatPlain, parsePlain } from "./plain.ts";
import { SCOPE, scopeAllowed, scopeValue, scopeWords } from "./scope.ts";
import { lines as splitLines, splitRefine } from "./scan.ts";
import { PIECES, type Piece } from "./theme-line.ts";

export interface TextEdit {
  startLine: number;
  startChar: number;
  endLine: number;
  endChar: number;
  newText: string;
}

export interface Fix {
  title: string;
  edit: TextEdit;
  preferred?: true;
}

const OPEN = /^(\s*:{3,})\s*(\S.*?)\s*$/;
const FENCE = /^\s*:{3,}/;

export function fixesFor(text: string, catalog: Catalog, place: Place, d: Diagnostic): Fix[] {
  const src = splitLines(text);
  const line = src[d.line];
  if (line === undefined) return [];
  const eol = text.includes("\r\n") ? "\r\n" : "\n";

  switch (d.code) {
    case "unclosed-block": {
      const indent = /^\s*/.exec(line)?.[0] ?? "";
      let after = d.line + 1;
      while (after < src.length && src[after]!.trim() !== "" && !FENCE.test(src[after]!)) {
        after++;
      }
      const prev = after - 1;
      return [{
        title: "Add :::",
        preferred: true,
        edit: {
          startLine: prev,
          startChar: src[prev]!.length,
          endLine: prev,
          endChar: src[prev]!.length,
          newText: `${eol}${indent}:::`,
        },
      }];
    }

    case "bare-domain": {
      const url = line.slice(d.start, d.end);
      return [{
        title: `Use https://${url}`,
        preferred: true,
        edit: { startLine: d.line, startChar: d.start, endLine: d.line, endChar: d.start, newText: "https://" },
      }];
    }

    case "stray-closer":
      return [{ title: "Remove :::", preferred: true, edit: deleteLine(src, d.line) }];

    case "second-theme":
      return [{ title: "Remove line", preferred: true, edit: deleteLine(src, d.line) }];

    case "unfinished-part": {
      const typed = line.slice(d.start, d.end);
      const matches = Object.entries(catalog.parts)
        .filter(([name, part]) => part.origin !== "draft" && part.place === place && name.startsWith(typed))
        .map(([name]) => name);
      if (matches.length !== 1) return [];
      const part = matches[0]!;
      return [{
        title: `Use ${part}`,
        preferred: true,
        edit: { startLine: d.line, startChar: d.start, endLine: d.line, endChar: d.end, newText: part },
      }];
    }

    case "value-not-allowed": {
      const plain = parseDirectivePlain(line);
      if (plain) {
        const setting = plain.settings.find((s) => s.valueSpan.start === d.start && s.valueSpan.end === d.end);
        if (!setting) return [];
        const def = settingsOf(catalog, plain.part, plain.settings)[setting.key];
        if (!def) return [];
        const allowed =
          def.type === "choice" ? Object.keys(def.values)
          : def.type === "level" ? Object.keys(def.levels)
          : def.type === "flag" ? ["true", "false"]
          : undefined;
        if (!allowed || allowed.length === 0) return [];
        const fallback = def.type === "flag" ? (def.default ? "true" : "false") : typeof def.default === "string" ? def.default : undefined;
        const best = pickAllowed(setting.value, allowed, fallback, def.type === "flag");
        const ordered = [best, ...allowed.filter((v) => v !== best)];
        const offered = ordered.length <= 6 ? ordered : [best];
        return offered.map((val, i) => ({
          title: `Use ${val}`,
          ...(i === 0 ? { preferred: true as const } : {}),
          edit: { startLine: d.line, startChar: d.start, endLine: d.line, endChar: d.end, newText: val },
        }));
      }
      // Theme line: `palette=neon` where a typo matches a known piece value.
      const token = line.slice(d.start, d.end);
      const eq = token.indexOf("=");
      if (eq > 0 && catalog.themes) {
        const key = token.slice(0, eq) as Piece;
        const val = token.slice(eq + 1);
        if ((PIECES as readonly string[]).includes(key) && val !== "") {
          const near = closest(val, catalog.themes[key]);
          if (near) {
            return [{
              title: `Use ${near}`,
              preferred: true,
              edit: { startLine: d.line, startChar: d.start, endLine: d.line, endChar: d.end, newText: `${key}=${near}` },
            }];
          }
        }
      }
      return [];
    }

    case "duplicate-setting": {
      const span = settingTokenSpan(line, d.start, d.end);
      if (!span) return [];
      return [{
        title: "Remove duplicate",
        preferred: true,
        edit: deleteSpanWithLeadSpace(line, d.line, span.start, span.end),
      }];
    }

    case "unknown-setting": {
      const plain = parseDirectivePlain(line);
      if (plain) {
        const setting = plain.settings.find((s) => s.keySpan.start === d.start && s.keySpan.end === d.end);
        if (!setting) return [];
        const used = new Set(plain.settings.map((s) => s.key));
        const defs = Object.keys(settingsOf(catalog, plain.part, plain.settings)).filter((k) => !used.has(k));
        const near = closest(setting.key, defs);
        const remove: Fix = {
          title: `Remove ${setting.key}`,
          ...(near ? {} : { preferred: true as const }),
          edit: deleteSpanWithLeadSpace(line, d.line, setting.keySpan.start, setting.valueSpan.end),
        };
        if (near) {
          return [
            {
              title: `Use ${near}`,
              preferred: true,
              edit: { startLine: d.line, startChar: setting.keySpan.start, endLine: d.line, endChar: setting.keySpan.end, newText: near },
            },
            remove,
          ];
        }
        return [remove];
      }
      const token = line.slice(d.start, d.end);
      const eq = token.indexOf("=");
      const key = eq >= 0 ? token.slice(0, eq) : token;
      const near = closest(key, [...PIECES]);
      const remove: Fix = {
        title: `Remove ${key}`,
        ...(near ? {} : { preferred: true as const }),
        edit: deleteSpanWithLeadSpace(line, d.line, d.start, d.end),
      };
      if (near && eq >= 0) {
        return [
          {
            title: `Use ${near}`,
            preferred: true,
            edit: { startLine: d.line, startChar: d.start, endLine: d.line, endChar: d.start + eq, newText: near },
          },
          remove,
        ];
      }
      return [remove];
    }

    case "gone-variant":
    case "gone-media": {
      const key = d.code === "gone-media" ? "media" : "variant";
      const plain = parseDirectivePlain(line);
      if (!plain) return [];
      const setting = plain.settings.find((s) => s.key === key && s.valueSpan.start === d.start && s.valueSpan.end === d.end);
      if (!setting) return [];
      return [{
        title: `Remove ${key}`,
        preferred: true,
        edit: deleteSpanWithLeadSpace(line, d.line, setting.keySpan.start, setting.valueSpan.end),
      }];
    }

    // The words that are no kind the part shows on go; with none left, or what
    // is left the part's default, so does `on=`.
    case "unknown-scope": {
      const plain = parseDirectivePlain(line);
      if (!plain || !Object.hasOwn(catalog.parts, plain.part)) return [];
      const setting = plain.settings.find((x) => x.key === SCOPE && x.valueSpan.start <= d.start && d.end <= x.valueSpan.end);
      if (!setting) return [];
      const allowed = scopeAllowed(catalog, plain.part) as string[];
      const kept = scopeWords(setting.value).map((w) => w.word).filter((w) => allowed.includes(w));
      const value = kept.length ? scopeValue(catalog, plain.part, kept) : undefined;
      const settings = plain.settings.filter((x) => x !== setting).map((x) => ({ key: x.key, value: x.value }));
      if (value !== undefined) settings.splice(plain.settings.indexOf(setting), 0, { key: SCOPE, value });
      const start = plain.partSpan.start;
      const end = plain.settings.at(-1)!.valueSpan.end;
      const bad = line.slice(d.start, d.end);
      return [{
        title: `Remove ${bad || SCOPE}`,
        preferred: true,
        edit: { startLine: d.line, startChar: start, endLine: d.line, endChar: end, newText: formatPlain({ part: plain.part, settings }) },
      }];
    }

    case "unknown-hide": {
      const typed = line.slice(d.start, d.end);
      const frameParts = Object.entries(catalog.parts)
        .filter(([, p]) => p.place === "site" && p.origin !== "draft")
        .map(([name]) => name);
      const near = closest(typed, frameParts);
      if (!near) return [];
      return [{
        title: `Use ${near}`,
        preferred: true,
        edit: { startLine: d.line, startChar: d.start, endLine: d.line, endChar: d.end, newText: near },
      }];
    }

    default:
      return [];
  }
}

function parseDirectivePlain(line: string) {
  const m = OPEN.exec(line);
  if (!m) return undefined;
  const col = line.indexOf(m[2]!, m[1]!.length);
  const split = splitRefine(m[2]!, col);
  return parsePlain(split.plain, col);
}

function settingTokenSpan(line: string, start: number, end: number): { start: number; end: number } | undefined {
  const plain = parseDirectivePlain(line);
  if (plain) {
    const setting = plain.settings.find((s) => s.keySpan.start === start && s.keySpan.end === end);
    if (setting) return { start: setting.keySpan.start, end: setting.valueSpan.end };
  }
  return start < end ? { start, end } : undefined;
}

function deleteLine(src: string[], line: number): TextEdit {
  if (line + 1 < src.length) {
    return { startLine: line, startChar: 0, endLine: line + 1, endChar: 0, newText: "" };
  }
  if (line > 0) {
    return { startLine: line - 1, startChar: src[line - 1]!.length, endLine: line, endChar: src[line]!.length, newText: "" };
  }
  return { startLine: 0, startChar: 0, endLine: 0, endChar: src[0]!.length, newText: "" };
}

function deleteSpanWithLeadSpace(line: string, lineNo: number, start: number, end: number): TextEdit {
  let s = start;
  while (s > 0 && (line[s - 1] === " " || line[s - 1] === "\t")) s--;
  return { startLine: lineNo, startChar: s, endLine: lineNo, endChar: end, newText: "" };
}

function pickAllowed(value: string, allowed: string[], fallback: string | undefined, isFlag: boolean): string {
  const lower = value.toLowerCase();
  if (isFlag) {
    if (["yes", "on", "1", "t", "y"].includes(lower)) return "true";
    if (["no", "off", "0", "f", "n"].includes(lower)) return "false";
  }
  const near = closest(value, allowed);
  if (near) return near;
  if (fallback && allowed.includes(fallback)) return fallback;
  return allowed[0]!;
}

function closest(value: string, choices: string[]): string | undefined {
  if (choices.length === 0) return undefined;
  const lower = value.toLowerCase();
  const exact = choices.find((c) => c.toLowerCase() === lower);
  if (exact) return exact;
  const prefixes = choices.filter((c) => c.toLowerCase().startsWith(lower));
  if (prefixes.length === 1) return prefixes[0];
  let best: string | undefined;
  let bestDist = Infinity;
  let tie = false;
  for (const c of choices) {
    const dist = levenshtein(lower, c.toLowerCase());
    if (dist < bestDist) {
      bestDist = dist;
      best = c;
      tie = false;
    } else if (dist === bestDist) {
      tie = true;
    }
  }
  const limit = lower.length <= 3 ? 1 : 2;
  return !tie && bestDist <= limit ? best : undefined;
}

function levenshtein(a: string, b: string): number {
  if (a === b) return 0;
  if (a.length === 0) return b.length;
  if (b.length === 0) return a.length;
  const prev = new Array<number>(b.length + 1);
  const curr = new Array<number>(b.length + 1);
  for (let j = 0; j <= b.length; j++) prev[j] = j;
  for (let i = 1; i <= a.length; i++) {
    curr[0] = i;
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      curr[j] = Math.min(prev[j]! + 1, curr[j - 1]! + 1, prev[j - 1]! + cost);
    }
    for (let j = 0; j <= b.length; j++) prev[j] = curr[j]!;
  }
  return prev[b.length]!;
}

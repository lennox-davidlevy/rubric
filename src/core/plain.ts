// The plain form: `quote size=large align=center cite="J. R. R. Tolkien"`.
// A part name followed by key=value settings, where a value with spaces is in
// double quotes. Plain form is the source of truth; words resolve to it.

import { NAME, settingsOf, type Catalog } from "./catalog.ts";
import { SCOPE, scopeProblems } from "./scope.ts";
import { MEDIA, MEDIA_PART, PLAIN, VARIANT } from "./variant.ts";
import type { Diagnostic } from "./diagnostic.ts";

export interface Span {
  start: number;
  end: number;
}

export interface PlainSetting {
  key: string;
  value: string;
  keySpan: Span;
  valueSpan: Span;
}

export interface PlainForm {
  part: string;
  partSpan: Span;
  settings: PlainSetting[];
}

const TOKEN = /([a-z][a-z0-9-]*)="([^"]*)"|([^\s"]+)/y;

// Reads text as a plain form, or returns undefined when it is not shaped like
// one. `offset` is the column the text starts at, so spans are line columns.
// The part name is not checked against the catalog here; see isPlain.
export function parsePlain(text: string, offset = 0): PlainForm | undefined {
  const tokens: { quoted?: [string, string]; bare?: string; span: Span }[] = [];
  let pos = 0;
  while (true) {
    while (pos < text.length && /\s/.test(text[pos]!)) pos++;
    if (pos >= text.length) break;
    TOKEN.lastIndex = pos;
    const m = TOKEN.exec(text);
    if (!m) return undefined;
    const span = { start: offset + pos, end: offset + pos + m[0].length };
    tokens.push(m[3] === undefined ? { quoted: [m[1]!, m[2]!], span } : { bare: m[3], span });
    pos = TOKEN.lastIndex;
  }

  const [first, ...rest] = tokens;
  if (!first?.bare || !NAME.test(first.bare)) return undefined;

  const settings: PlainSetting[] = [];
  for (const t of rest) {
    if (t.quoted) {
      const [key, value] = t.quoted;
      const keySpan = { start: t.span.start, end: t.span.start + key.length };
      settings.push({ key, value, keySpan, valueSpan: { start: keySpan.end + 1, end: t.span.end } });
      continue;
    }
    const eq = t.bare!.indexOf("=");
    const key = t.bare!.slice(0, eq);
    const value = t.bare!.slice(eq + 1);
    if (eq < 1 || !NAME.test(key) || value === "") return undefined;
    const keySpan = { start: t.span.start, end: t.span.start + key.length };
    settings.push({ key, value, keySpan, valueSpan: { start: keySpan.end + 1, end: t.span.end } });
  }
  return { part: first.bare, partSpan: first.span, settings };
}

// Resolves a renamed part (`formerly:` in catalog.yaml) to its current name,
// keeping the source span where the writer typed it.
export function resolveAlias(form: PlainForm, catalog: Catalog): PlainForm {
  if (Object.hasOwn(catalog.parts, form.part)) return form;
  const target = Object.hasOwn(catalog.aliases, form.part) ? catalog.aliases[form.part] : undefined;
  return target && Object.hasOwn(catalog.parts, target) ? { ...form, part: target } : form;
}

// A directive line is plain form when its first token is a part in the
// catalog, a recent alias of one, or in another skin's, and every remaining
// token is key=value. Anything else is words.
export function isPlain(form: PlainForm | undefined, catalog: Catalog): form is PlainForm {
  return form !== undefined && (Object.hasOwn(catalog.parts, form.part) || Object.hasOwn(catalog.aliases, form.part) || Object.hasOwn(catalog.elsewhere.parts, form.part));
}

// Problems with a plain form. A part or a setting another skin adds is an
// "other-skin" note, not a mistake: switching skins never breaks a page.
// A draft is drawn only on its own `new:` line (`draft`), until it is kept.
// The settings a variant adds are the line's when it draws that variant, or
// `drawn`, a variant take drawn on the line in its place.
export function validatePlain(form: PlainForm, catalog: Catalog, line: number, draft = false, drawn?: string): Diagnostic[] {
  form = resolveAlias(form, catalog);
  const part = Object.hasOwn(catalog.parts, form.part) ? catalog.parts[form.part] : undefined;
  if (part?.origin === "draft" && !draft) {
    return [{ line, ...form.partSpan, code: "unknown-part", message: `${form.part} is an unkept draft` }];
  }
  if (!part) {
    const skin = catalog.elsewhere.parts[form.part];
    if (skin) return [{ line, ...form.partSpan, code: "other-skin", message: `${form.part} needs the ${skin} skin` }];
    return [{ line, ...form.partSpan, code: "unknown-part", message: `Unknown part "${form.part}"` }];
  }

  const defs = settingsOf(catalog, form.part, form.settings, drawn);
  const out: Diagnostic[] = [];
  const seen = new Set<string>();
  for (const s of form.settings) {
    const def = Object.hasOwn(defs, s.key) ? defs[s.key] : undefined;
    // The part with no variant, which a line may say whether it has any.
    if (!def && s.key === VARIANT && s.value === PLAIN) continue;
    if (seen.has(s.key)) {
      out.push({ line, ...s.keySpan, code: "duplicate-setting", message: `${s.key} given twice` });
      continue;
    }
    seen.add(s.key);
    // A variant the site doesn't have, as once one is removed: the part draws.
    if (s.key === VARIANT && (!def || (def.type === "choice" && !Object.hasOwn(def.values, s.value)))) {
      out.push({ line, ...s.valueSpan, code: "gone-variant", message: `No ${form.part} variant "${s.value}"` });
      continue;
    }
    // An altered picture the site no longer has: the figure draws its own.
    if (s.key === MEDIA && form.part === MEDIA_PART && (!def || (def.type === "choice" && !Object.hasOwn(def.values, s.value)))) {
      out.push({ line, ...s.valueSpan, code: "gone-media", message: `No media named ${s.value}` });
      continue;
    }
    if (!def) {
      const skin = catalog.elsewhere.settings[form.part]?.[s.key];
      out.push(skin
        ? { line, ...s.keySpan, code: "other-skin", message: `${s.key} needs the ${skin} skin` }
        : { line, ...s.keySpan, code: "unknown-setting", message: `${form.part} has no setting "${s.key}"` });
      continue;
    }

    // Where a frame part shows: each word a kind of page it may show on.
    if (s.key === SCOPE && part.place === "site") {
      const at = s.valueSpan.start + (s.valueSpan.end - s.valueSpan.start > s.value.length ? 1 : 0);
      for (const p of scopeProblems(catalog, form.part, s.value)) {
        out.push({ line, start: s.value === "" ? s.valueSpan.start : at + p.start, end: s.value === "" ? s.valueSpan.end : at + p.end, code: "unknown-scope", message: p.message });
      }
      continue;
    }
    const allowed =
      def.type === "choice" ? Object.keys(def.values)
      : def.type === "level" ? Object.keys(def.levels)
      : def.type === "flag" ? ["true", "false"]
      : undefined;
    const ok =
      allowed ? allowed.includes(s.value)
      : def.type === "number" ? Number.isFinite(Number(s.value))
      : true;
    if (!ok) {
      const message = allowed ? `${s.key} takes ${allowed.join(", ")}` : `${s.key} takes a number`;
      out.push({ line, ...s.valueSpan, code: "value-not-allowed", message });
    }
  }
  return out;
}

// The plain form as text, with values quoted only where they need it.
export function formatPlain(form: { part: string; settings: readonly { key: string; value: string }[] }): string {
  return [form.part, ...form.settings.map((s) => `${s.key}=${/^[^\s"]+$/.test(s.value) ? s.value : `"${s.value}"`}`)].join(" ");
}

export function openShortcode(form: PlainForm): string {
  return `{{< ${[form.part, ...form.settings.map((s) => `${s.key}="${s.value}"`)].join(" ")} >}}`;
}

// A part that takes nothing inside: one call, closed in itself.
export function aloneShortcode(form: PlainForm): string {
  return openShortcode(form).replace(/ >\}\}$/, " />}}");
}

export function closeShortcode(form: PlainForm): string {
  return `{{< /${form.part} >}}`;
}

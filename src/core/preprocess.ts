// Writes Hugo content from a page. A placed directive's opening line becomes
// one shortcode call and its closing fence the closing call; every other line
// is copied byte for byte, so line N of the content is line N of the source.
// A directive that is not placed is left as its fence lines in plain text, so
// it shows in the preview and nothing is silently lost.

import type { Catalog, Place } from "./catalog.ts";
import type { Diagnostic } from "./diagnostic.ts";
import { hideProblems } from "./frontmatter.ts";
import { aloneShortcode, closeShortcode, formatPlain, openShortcode, resolveAlias, validatePlain, type PlainForm } from "./plain.ts";
import { scan, type Directive, type Kind } from "./scan.ts";
import { formatThemeLine, type ThemeChoice } from "./theme-line.ts";
import { drawnForm, MEDIA, PLAIN, VARIANT } from "./variant.ts";

// Why a directive was left as text. "unresolved" is a words line with no
// answer yet; the others carry a diagnostic.
export type Reason = "unresolved" | "invalid" | "unclosed" | "no-children" | "wrong-place";

// What each directive became and why: the sidecar, for the editor and for
// re-resolving later.
export interface Entry {
  line: number;
  close?: number;
  kind: Kind;
  words?: string;
  plain?: string;
  // The part that draws it, when another than the line's: a variant.
  drawn?: string;
  placed: boolean;
  reason?: Reason;
}

export interface Output {
  content: string;
  entries: Entry[];
  diagnostics: Diagnostic[];
  // The theme chosen in rubric.md, when one is.
  theme?: ThemeChoice;
}

// Looks up the plain form a words line resolved to: the cache, in the server.
// For a `new` line, the draft made for it, if there is one yet.
export type Resolve = (words: string, kind?: "words" | "new") => PlainForm | undefined;

// What draws a placed line in place of its part, when something else does:
// in the server, the take on screen of a variant being drafted for it.
export type DrawAs = (d: Directive, form: PlainForm) => PlainForm | undefined;

// `place` is where the text is: a page ("writing") or rubric.md ("site"). A
// part chosen in the other place is left as text, with a diagnostic.
export function preprocess(text: string, catalog: Catalog, resolve: Resolve = () => undefined, place: Place = "writing", drawAs: DrawAs = () => undefined): Output {
  const { directives, strayClosers } = scan(text, catalog);
  const raw = text.split("\n");
  const out = [...raw];
  const set = (i: number, line: string) => (out[i] = raw[i]!.endsWith("\r") ? `${line}\r` : line);
  const whole = (i: number) => ({ line: i, start: 0, end: raw[i]!.replace(/\r$/, "").length });

  const diagnostics: Diagnostic[] = place === "writing" ? hideProblems(text, catalog) : [];
  const forms: (PlainForm | undefined)[] = [];
  const entries: Entry[] = [];
  let theme: ThemeChoice | undefined;

  for (const d of directives) {
    if (d.kind === "theme") {
      const entry: Entry = { line: d.line, kind: "theme", placed: false };
      if (!d.theme!.words && Object.keys(d.theme!.choice).length > 0) entry.plain = formatThemeLine(d.theme!.choice);
      entries.push(entry);
      forms.push(undefined);
      if (place !== "site") {
        entry.reason = "wrong-place";
        diagnostics.push({ ...whole(d.line), code: "wrong-place", message: "Theme belongs in rubric.md" });
      } else if (d.problems.length > 0) {
        entry.reason = "invalid";
        diagnostics.push(...d.problems);
      } else if (d.theme!.words || Object.keys(d.theme!.choice).length === 0) {
        entry.reason = "unresolved";
        diagnostics.push({ ...whole(d.line), code: "theme-unpicked", message: "No theme chosen" });
      } else if (theme) {
        entry.reason = "invalid";
        diagnostics.push({ ...whole(d.line), code: "second-theme", message: "Theme already set above" });
      } else {
        entry.placed = true;
        theme = d.theme!.choice;
      }
      continue;
    }
    let form = d.plain;
    let problems = d.problems;
    // A variant take drawn on the line takes the settings it adds.
    const takeOn = form ? drawAs(d, form) : undefined;
    if (form && takeOn && takeOn.part !== form.part) problems = validatePlain(form, catalog, d.line, false, takeOn.part);
    if (!form && (d.kind === "words" || d.kind === "new") && d.words !== undefined) {
      form = resolve(d.words, d.kind);
      if (form) form = resolveAlias(form, catalog);
      // A cached pick the catalog no longer allows. Its spans point into the
      // cached text, not the line, so the whole line is marked instead.
      if (form) {
        const picked = formatPlain(form);
        problems = validatePlain(form, catalog, d.line, d.kind === "new").map((p) => ({
          ...p, ...whole(d.line), message: `Cached pick ${picked} no longer fits: ${p.message}`,
        }));
      }
    }
    // Settings another skin adds are kept in the pin but left out of the
    // page, with a note; the part still draws. A part another skin adds
    // does not draw at all.
    // A variant the site no longer has draws as its part, with a note too.
    // So does an altered picture it no longer has, which is left out.
    const notes = problems.filter((p) => p.code === "other-skin" || p.code === "gone-variant" || p.code === "gone-media");
    if (form && notes.length > 0 && notes.length === problems.length && Object.hasOwn(catalog.parts, form.part)) {
      const elsewhere = catalog.elsewhere.settings[form.part] ?? {};
      const gone = notes.some((p) => p.code === "gone-variant");
      const goneMedia = notes.some((p) => p.code === "gone-media");
      // The part itself, even when another variant is every line's default.
      form = {
        ...form,
        settings: form.settings.filter((s) => !Object.hasOwn(elsewhere, s.key) && !(goneMedia && s.key === MEDIA)).map((s) => (gone && s.key === VARIANT ? { ...s, value: PLAIN } : s)),
      };
      diagnostics.push(...notes);
      problems = [];
    }
    forms.push(form);

    const wrongPlace = form && Object.hasOwn(catalog.parts, form.part) && catalog.parts[form.part]!.place !== place;

    const entry: Entry = {
      line: d.line,
      ...(d.close === undefined ? {} : { close: d.close }),
      kind: d.kind,
      ...(d.words === undefined ? {} : { words: d.words }),
      ...(form ? { plain: formatPlain(form) } : {}),
      placed: false,
    };
    entries.push(entry);

    const parentForm = d.parent === undefined ? undefined : forms[d.parent];
    const parentPart = parentForm && catalog.parts[parentForm.part];

    // Takes nothing inside: from the line, or from what its words picked.
    const empty = form !== undefined && Object.hasOwn(catalog.parts, form.part) && catalog.parts[form.part]!.empty === true;

    if (d.close === undefined && !d.alone) {
      entry.reason = "unclosed";
      diagnostics.push({ ...whole(d.line), code: "unclosed-block", message: "No closing :::" });
    } else if (wrongPlace) {
      entry.reason = "wrong-place";
      const at = d.plain ? { line: d.line, ...form!.partSpan } : whole(d.line);
      diagnostics.push({
        ...at,
        code: "wrong-place",
        message: place === "writing"
          ? `${form!.part} belongs in rubric.md`
          : `${form!.part} belongs in a page`,
      });
    } else if (problems.length > 0) {
      entry.reason = "invalid";
      diagnostics.push(...problems);
    } else if (!form) {
      entry.reason = "unresolved";
    } else if (parentPart && !parentPart.children) {
      entry.reason = "no-children";
      diagnostics.push({ ...whole(d.line), code: "no-children", message: `Not allowed inside ${parentForm!.part}` });
    } else {
      entry.placed = true;
      // Drawn by the variant the line asks for, under its own name.
      const drawn = drawAs(d, form) ?? drawnForm(form, catalog);
      if (drawn.part !== form.part) entry.drawn = drawn.part;
      if (empty) {
        // Words that picked such a part had a block: what's in it stays
        // as writing, after the part, and its closer goes.
        set(d.line, aloneShortcode(drawn));
        if (d.close !== undefined) set(d.close, "");
      } else {
        set(d.line, openShortcode(drawn));
        set(d.close!, closeShortcode(drawn));
      }
    }
  }

  for (const i of strayClosers) {
    // Most often the closer of a part that takes nothing inside, from before
    // such parts had none, or typed by habit.
    let above = i - 1;
    while (above >= 0 && raw[above]!.trim() === "") above--;
    const alone = directives.find((d) => d.line === above && d.alone && d.kind === "plain");
    const message = alone ? `${alone.plain!.part} takes nothing inside` : "No open block for :::";
    diagnostics.push({ ...whole(i), code: "stray-closer", message });
  }
  diagnostics.sort((a, b) => a.line - b.line || a.start - b.start);

  return { content: out.join("\n"), entries, diagnostics, ...(theme ? { theme } : {}) };
}

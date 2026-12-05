// `rubric/frame` and `rubric/frameEdit`: reading and editing a site's frame in
// `rubric.md` without writing to disk. The app (and any editor) writes the
// returned text itself, or applies it to an open `rubric.md` buffer.

import {
  familyOf as familyIn,
  HEADER_LINK,
  formatPlain,
  parsePlain,
  preprocess,
  SCOPE,
  scopeAllowed,
  scopeDefault,
  scopeOf,
  scopeValue,
  type Catalog,
  type Kind,
  type Part,
  type Resolve,
  type Setting,
  VARIANT,
} from "../core/index.ts";

export type FrameGroup = "page" | "post";

export interface FrameLink {
  label: string;
  url: string;
}

export interface FrameSetting {
  name: string;
  type: Setting["type"];
  values?: string[];
  default?: string;
  value?: string;
}

export interface FramePartView {
  name: string;
  label: string;
  group: FrameGroup;
  on: boolean;
  holdsWriting: boolean;
  settings: FrameSetting[];
  // 0-based line range in rubric.md when the part is on (`close` for blocks).
  line?: number;
  close?: number;
  // A writer's own frame part (`parts/<name>/`): `own: true`, and `for` names
  // the built-in frame part it stands in for.
  own?: true;
  for?: string;
  // Whether the site can have its own drawing of it: a variant, a stand-in,
  // or another take of its own.
  changeable: boolean;
  // Where it shows (its line's `on=`, else its default), where it shows when
  // its line says nothing, and where it may show at all.
  scope: Kind[];
  scopeDefault: Kind[];
  scopeAllowed: Kind[];
}

export interface SiteFrame {
  uri: string;
  page: FramePartView[];
  post: FramePartView[];
  links: FrameLink[];
}

export interface FrameEditRequest {
  part: string;
  on?: boolean;
  // Where it shows: the kinds of page, any of home, pages and posts. Its
  // default (or all three, for a part every page has) leaves no `on=`.
  scope?: string[];
  settings?: Record<string, string>;
  links?: FrameLink[];
}

// Built-in frame parts in their Layout order (matching `docs/app-site.md` and
// `catalogs/universal/layouts/_partials/rubric/frame-list.html`).
export const PAGE_PARTS = [
  "header",
  "banner",
  "footer",
  "sidebar",
  "breadcrumbs",
  "search",
  "theme-switch",
  "languages",
  "social",
  "page-contents",
  "reading-progress",
  "to-top",
] as const;

export const POST_PARTS = [
  "cover",
  "post-meta",
  "author",
  "tags",
  "share",
  "series",
  "related",
  "pager",
  "comments",
] as const;

const POST_SET = new Set<string>(POST_PARTS);

const LABELS: Record<string, string> = {
  header: "Header",
  banner: "Banner",
  footer: "Footer",
  sidebar: "Sidebar",
  breadcrumbs: "Breadcrumbs",
  search: "Search",
  "theme-switch": "Light and dark",
  languages: "Languages",
  social: "Profiles",
  "page-contents": "Contents",
  "reading-progress": "Progress",
  "to-top": "To top",
  cover: "Cover",
  "post-meta": "Date",
  author: "Author",
  tags: "Tags",
  share: "Share",
  series: "Series",
  related: "Related",
  pager: "Next and previous",
  comments: "Comments",
};

export function readable(name: string): string {
  if (Object.hasOwn(LABELS, name)) return LABELS[name]!;
  const words = name.replace(/[-_]+/g, " ");
  return words ? words[0]!.toUpperCase() + words.slice(1) : "";
}

function valuesOf(s: Setting): string[] | undefined {
  return s.type === "choice" ? Object.keys(s.values)
    : s.type === "level" ? Object.keys(s.levels)
    : s.type === "flag" ? ["true", "false"]
    : undefined;
}

function defaultOf(s: Setting): string | undefined {
  if (!("default" in s) || s.default === undefined) return undefined;
  return String(s.default);
}

// The built-in slot family a frame part belongs to: a writer's own part with
// `for: header` shares family `"header"` with `header` and any other `for: header`.
function familyOf(name: string, catalog: Catalog): string {
  return catalog.parts[name]?.for ?? name;
}

function groupOf(name: string, catalog: Catalog): FrameGroup {
  return POST_SET.has(familyOf(name, catalog)) ? "post" : "page";
}

interface ActiveBlock {
  part: string;
  line: number;
  close?: number;
  settings: { key: string; value: string }[];
  // Exact inner lines between `line` and `close` (empty array for `empty` parts).
  bodyLines: string[];
}

interface LineSpan {
  // Start of line in `text`.
  start: number;
  // End of line content (before `\r\n` or `\n`).
  end: number;
  // End of line including its trailing `\r\n` or `\n` (or `text.length`).
  fullEnd: number;
}

function lineSpans(text: string): LineSpan[] {
  if (text.length === 0) return [];
  const spans: LineSpan[] = [];
  let start = 0;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === "\n") {
      const end = i > start && text[i - 1] === "\r" ? i - 1 : i;
      spans.push({ start, end, fullEnd: i + 1 });
      start = i + 1;
    }
  }
  if (start < text.length) {
    const end = text.endsWith("\r") ? text.length - 1 : text.length;
    spans.push({ start, end, fullEnd: text.length });
  }
  return spans;
}

function activeBlocks(text: string, catalog: Catalog, resolve: Resolve): ActiveBlock[] {
  const out = preprocess(text, catalog, resolve, "site");
  const lines = text.split("\n").map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l));
  const blocks: ActiveBlock[] = [];
  for (const e of out.entries) {
    if (!e.placed || e.plain === undefined) continue;
    const form = parsePlain(e.plain);
    const def = form && Object.hasOwn(catalog.parts, form.part) ? catalog.parts[form.part] : undefined;
    if (!form || !def) continue;
    if (e.close === undefined && !def.empty) continue;
    const bodyLines = def.empty || e.close === undefined ? [] : lines.slice(e.line + 1, e.close);
    blocks.push({
      part: form.part,
      line: e.line,
      ...(e.close === undefined ? {} : { close: e.close }),
      settings: form.settings.map((s) => ({ key: s.key, value: s.value })),
      bodyLines,
    });
  }
  return blocks;
}

export function parseHeaderLinks(body: string): FrameLink[] {
  const links: FrameLink[] = [];
  for (const raw of body.split(/\r?\n/)) {
    const m = HEADER_LINK.exec(raw);
    if (m) links.push({ label: m[1]!, url: m[2]!.trim() });
  }
  return links;
}

export function formatHeaderLinks(links: readonly FrameLink[], eol: string): string {
  return links.map((l) => `- [${l.label}](${l.url})`).join(eol);
}

// Reads the site's frame from `rubric.md` (open text or disk) into the two
// Layout groups, with each part's state, settings, lines, and the active
// header's links.
export function readSiteFrame(uri: string, text: string, catalog: Catalog, resolve: Resolve, canChange: (name: string) => boolean = () => false): SiteFrame {
  const active = activeBlocks(text, catalog, resolve);
  const byPart = new Map<string, ActiveBlock>();
  for (const b of active) if (!byPart.has(b.part)) byPart.set(b.part, b);

  const siteParts = Object.entries(catalog.parts).filter(([, p]) => p.place === "site" && p.origin !== "draft");
  const ownByFor = new Map<string, [string, Part][]>();
  const extraPage: [string, Part][] = [];
  const extraPost: [string, Part][] = [];
  const builtIn = new Set<string>([...PAGE_PARTS, ...POST_PARTS]);

  for (const [name, part] of siteParts) {
    if (builtIn.has(name)) continue;
    if (part.for && builtIn.has(part.for)) {
      const list = ownByFor.get(part.for) ?? [];
      list.push([name, part]);
      ownByFor.set(part.for, list);
    } else if (groupOf(name, catalog) === "post") {
      extraPost.push([name, part]);
    } else {
      extraPage.push([name, part]);
    }
  }

  const toView = (name: string, part: Part, group: FrameGroup): FramePartView => {
    const hit = byPart.get(name);
    const given = new Map((hit?.settings ?? []).map((s) => [s.key, s.value]));
    const settings: FrameSetting[] = Object.entries(part.settings)
      .filter(([k]) => k !== VARIANT)
      .map(([k, s]) => {
        const values = valuesOf(s);
        const dflt = defaultOf(s);
        const val = given.get(k);
        return {
          name: k,
          type: s.type,
          ...(values ? { values } : {}),
          ...(dflt !== undefined ? { default: dflt } : {}),
          ...(val !== undefined ? { value: val } : {}),
        };
      });
    return {
      name,
      label: readable(name),
      group,
      on: hit !== undefined,
      holdsWriting: !part.empty,
      settings,
      ...(hit ? { line: hit.line } : {}),
      ...(hit?.close !== undefined ? { close: hit.close } : {}),
      ...(part.origin === "site" ? { own: true as const } : {}),
      ...(part.for ? { for: part.for } : {}),
      changeable: part.origin === "site" || canChange(name),
      scope: scopeOf(catalog, name, given.get(SCOPE)),
      scopeDefault: scopeDefault(catalog, name),
      scopeAllowed: scopeAllowed(catalog, name),
    };
  };

  const buildGroup = (ordered: readonly string[], extra: [string, Part][], group: FrameGroup): FramePartView[] => {
    const out: FramePartView[] = [];
    for (const name of ordered) {
      const part = Object.hasOwn(catalog.parts, name) ? catalog.parts[name] : undefined;
      if (part && part.place === "site" && part.origin !== "draft") {
        out.push(toView(name, part, group));
      }
      for (const [ownName, ownPart] of ownByFor.get(name) ?? []) {
        out.push(toView(ownName, ownPart, group));
      }
    }
    for (const [name, part] of extra) {
      out.push(toView(name, part, group));
    }
    return out;
  };

  const activeHeader = active.find((b) => familyOf(b.part, catalog) === "header");
  const links = activeHeader ? parseHeaderLinks(activeHeader.bodyLines.join("\n")) : [];

  return {
    uri,
    page: buildGroup(PAGE_PARTS, extraPage, "page"),
    post: buildGroup(POST_PARTS, extraPost, "post"),
    links,
  };
}

// Applies a frame edit (`on`, `settings`, `links`) to `rubric.md` text and
// returns the whole new text, keeping every untouched byte (comments, other
// blocks, theme line, CRLF/LF) verbatim. Writes nothing to disk.
export function editSiteFrame(
  text: string,
  catalog: Catalog,
  resolve: Resolve,
  req: FrameEditRequest,
): { text: string } | { error: string } {
  const def = Object.hasOwn(catalog.parts, req.part) ? catalog.parts[req.part] : undefined;
  if (!def || def.place !== "site" || def.origin === "draft") {
    return { error: `no frame part "${req.part}"` };
  }

  const eol = text.includes("\r\n") ? "\r\n" : "\n";
  const spans = lineSpans(text);
  const active = activeBlocks(text, catalog, resolve);
  const existing = active.find((b) => b.part === req.part);
  const family = familyOf(req.part, catalog);
  const sibling = active.find((b) => b.part !== req.part && familyOf(b.part, catalog) === family);

  // Validate any supplied settings upfront against the target part's definition.
  const applySettings = (
    base: readonly { key: string; value: string }[],
    targetDef: Part,
    targetName: string,
    patch?: Record<string, string>,
  ): { settings: { key: string; value: string }[] } | { error: string } => {
    const next = base.map((s) => ({ ...s }));
    if (!patch) return { settings: next };
    for (const [key, value] of Object.entries(patch)) {
      const sdef = Object.hasOwn(targetDef.settings, key) ? targetDef.settings[key] : undefined;
      if (!sdef || key === VARIANT) return { error: `${targetName} has no setting "${key}"` };
      const allowed = valuesOf(sdef);
      if (allowed ? !allowed.includes(value) : sdef.type === "number" ? value !== "" && !Number.isFinite(Number(value)) : value.includes('"')) {
        return { error: `"${value}" is not allowed for ${key}` };
      }
      const drop = value === defaultOf(sdef) || (!allowed && value === "");
      const at = next.findIndex((x) => x.key === key);
      if (drop && at >= 0) next.splice(at, 1);
      else if (!drop && at >= 0) next[at] = { key, value };
      else if (!drop) next.push({ key, value });
    }
    return { settings: next };
  };

  if (req.scope !== undefined && (!Array.isArray(req.scope) || req.scope.some((k) => typeof k !== "string"))) {
    return { error: "scope is a list of kinds of page" };
  }

  // Case 1: turn OFF.
  if (req.on === false) {
    if (!existing) return { text };
    return { text: removeBlock(text, spans, existing.line, existing.close ?? existing.line) };
  }

  // Case 2: turn ON (adding a new block, or switching from a sibling in the same family).
  if (req.on === true) {
    // Already on: apply any settings/links update in place (and remove any duplicate sibling).
    if (existing) {
      let updated = text;
      if (req.settings !== undefined || req.links !== undefined || req.scope !== undefined) {
        const res = updateBlock(updated, existing, def, req.part, req.settings, req.links, eol, applySettings, catalog, req.scope);
        if ("error" in res) return res;
        updated = res.text;
      }
      if (sibling) {
        const nextActive = activeBlocks(updated, catalog, resolve);
        const sib = nextActive.find((b) => b.part === sibling.part);
        if (sib) updated = removeBlock(updated, lineSpans(updated), sib.line, sib.close ?? sib.line);
      }
      return { text: updated };
    }

    const built = applySettings([], def, req.part, req.settings);
    if ("error" in built) return built;
    // Where it shows: as asked, else where the part it takes the place of showed.
    const was = sibling?.settings.find((x) => x.key === SCOPE)?.value;
    const scope = req.scope !== undefined ? scopeValue(catalog, req.part, req.scope)
      : was !== undefined ? scopeValue(catalog, req.part, scopeOf(catalog, sibling!.part, was))
      : undefined;
    if (scope !== undefined) built.settings.push({ key: SCOPE, value: scope });
    const open = `::: ${formatPlain({ part: req.part, settings: built.settings })}`;
    const body = def.empty
      ? undefined
      : req.links !== undefined
        ? formatHeaderLinks(req.links, eol)
        : sibling !== undefined
          ? sibling.bodyLines.join(eol)
          : (def.body?.trimEnd() ?? "").replace(/\r?\n/g, eol);

    const block = def.empty ? open : body ? `${open}${eol}${body}${eol}:::` : `${open}${eol}:::`;

    // Switching from another part that stands for the same slot (e.g. header <-> custom header):
    // replace that block in place, moving its body across untouched.
    if (sibling) {
      const from = spans[sibling.line]!.start;
      const to = spans[sibling.close ?? sibling.line]!.end;
      return { text: text.slice(0, from) + block + text.slice(to) };
    }

    // Adding a brand new block at the end of rubric.md, preserving every prior byte.
    if (text.length === 0) return { text: `${block}${eol}` };
    const sep = text.endsWith(`${eol}${eol}`) ? "" : text.endsWith("\n") ? eol : `${eol}${eol}`;
    return { text: `${text}${sep}${block}${eol}` };
  }

  // Case 3: edit settings and/or links on an already-on block.
  // For `links`, if the requested part (e.g. `header`) is replaced by a custom
  // sibling (`for: header`), edit the active sibling's links.
  const target = existing ?? (req.links !== undefined ? sibling : undefined);
  if (!target) return { text };
  const targetDef = catalog.parts[target.part]!;
  return updateBlock(text, target, targetDef, target.part, req.settings, req.links, eol, applySettings, catalog, req.scope);
}

function updateBlock(
  text: string,
  block: ActiveBlock,
  def: Part,
  partName: string,
  settingsPatch: Record<string, string> | undefined,
  links: FrameLink[] | undefined,
  eol: string,
  applySettings: (
    base: readonly { key: string; value: string }[],
    targetDef: Part,
    targetName: string,
    patch?: Record<string, string>,
  ) => { settings: { key: string; value: string }[] } | { error: string },
  catalog: Catalog,
  scope?: string[],
): { text: string } | { error: string } {
  const spans = lineSpans(text);
  const openSpan = spans[block.line]!;
  const closeLine = block.close ?? block.line;
  const closeSpan = spans[closeLine]!;

  let newOpen = text.slice(openSpan.start, openSpan.end);
  if (settingsPatch !== undefined || scope !== undefined) {
    const res = applySettings(block.settings, def, partName, settingsPatch);
    if ("error" in res) return res;
    let settings = res.settings;
    if (scope !== undefined) {
      // In its place on the line, or at the end; gone when it is the default.
      const value = scopeValue(catalog, partName, scope);
      const at = settings.findIndex((x) => x.key === SCOPE);
      settings = settings.filter((x) => x.key !== SCOPE);
      if (value !== undefined) settings.splice(at >= 0 ? at : settings.length, 0, { key: SCOPE, value });
    }
    const prefix = /^\s*:{3,}/.exec(newOpen)?.[0] ?? ":::";
    // The words after a lone ":" stay as they were.
    const words = /\s:\s.*$/.exec(newOpen)?.[0] ?? "";
    newOpen = `${prefix} ${formatPlain({ part: partName, settings })}${words}`;
  }

  if (links !== undefined && !def.empty && block.close !== undefined) {
    const body = formatHeaderLinks(links, eol);
    const closeText = text.slice(closeSpan.start, closeSpan.end);
    const replacement = body ? `${newOpen}${eol}${body}${eol}${closeText}` : `${newOpen}${eol}${closeText}`;
    return { text: text.slice(0, openSpan.start) + replacement + text.slice(closeSpan.end) };
  }

  if (settingsPatch !== undefined || scope !== undefined) {
    return { text: text.slice(0, openSpan.start) + newOpen + text.slice(openSpan.end) };
  }
  return { text };
}

function removeBlock(text: string, spans: LineSpan[], startLine: number, endLine: number): string {
  const isBlank = (i: number) => i >= 0 && i < spans.length && text.slice(spans[i]!.start, spans[i]!.end).trim() === "";
  let fromLine = startLine;
  let toLine = endLine;

  // Absorb one adjacent blank separator line so removing a block between two
  // sections does not leave a doubled blank line, while keeping every comment
  // and neighboring block intact byte for byte.
  if (toLine + 1 < spans.length && isBlank(toLine + 1) && (fromLine === 0 || isBlank(fromLine - 1))) {
    toLine++;
  } else if (fromLine > 0 && isBlank(fromLine - 1) && toLine + 1 === spans.length) {
    fromLine--;
  }

  const from = spans[fromLine]!.start;
  const to = spans[toLine]!.fullEnd;
  return text.slice(0, from) + text.slice(to);
}

// rubric.md once the frame draft on the `new:` line at `line` (its closer at
// `close`) is kept as the site's part `name`: the line becomes the part's,
// and the block of the part it stands for goes, its writing moved across
// when the new block has none (the header's links), as a switch in Layout
// moves it. Every other byte stays. `catalog` has the kept part in it.
export function keepFrameText(text: string, line: number, close: number | undefined, name: string, catalog: Catalog, resolve: Resolve): string {
  const def = Object.hasOwn(catalog.parts, name) ? catalog.parts[name]! : undefined;
  const cr = text.includes("\r\n") ? "\r" : "";
  const lines = text.split("\n");
  if (line >= lines.length) return text;
  const lead = /^\s*:{3,}/.exec(lines[line]!)?.[0] ?? ":::";
  lines[line] = `${lead} ${name}${lines[line]!.endsWith("\r") ? "\r" : ""}`;
  // A part that takes nothing inside has no closer.
  if (def?.empty && close !== undefined && close > line && close < lines.length) lines.splice(close, 1);
  let next = lines.join("\n");
  const family = familyIn(catalog, name);
  const active = activeBlocks(next, catalog, resolve);
  const mine = active.find((b) => b.line === line);
  const isSibling = (b: ActiveBlock) => b !== mine && b.part !== name && familyIn(catalog, b.part) === family;
  const sibling = active.find(isSibling);
  if (!sibling) return next;
  if (mine?.close !== undefined && !def?.empty && mine.bodyLines.every((l) => l.trim() === "") && sibling.bodyLines.length > 0) {
    const ls = next.split("\n");
    ls.splice(mine.line + 1, mine.close - mine.line - 1, ...sibling.bodyLines.map((l) => `${l}${cr}`));
    next = ls.join("\n");
  }
  const again = activeBlocks(next, catalog, resolve).find((b) => b.part === sibling.part && b.line !== line && familyIn(catalog, b.part) === family);
  return again ? removeBlock(next, lineSpans(next), again.line, again.close ?? again.line) : next;
}

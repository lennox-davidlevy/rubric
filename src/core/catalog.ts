// The catalog file is the contract. Everything else reads it through these
// types, so a malformed catalog fails here, once, with the path to the problem.

import { readFile } from "node:fs/promises";
import { parse } from "yaml";
import { SCOPE, SCOPE_SETTING } from "./scope.ts";
import { MEDIA, MEDIA_PART, PLAIN, VARIANT } from "./variant.ts";

// Choice, level and flag settings are asked of Jev; `question` overrides the
// generated wording when it reads badly. Choice and level need a default,
// because an unsettled answer falls back to it. Text, number and image
// settings are never asked; they come from the plain form. An image is a
// picture's address on the site, such as /images/walk.jpg, which the editor
// completes from the site's static files and checks. A text setting may be
// `needed`, which says what its value is: the editor notes a placed part
// without it. `site` names a key under [params.rubric] in hugo.toml that
// gives it for every page, so a form's address is set once.
export type Setting =
  | { type: "choice"; default: string; values: Record<string, string>; question?: string; already?: Record<string, Record<string, string>> }
  | { type: "level"; default: string; levels: Record<string, string>; question?: string }
  | { type: "flag"; default?: boolean; true?: string; false?: string; question?: string }
  | { type: "text"; default?: string; needed?: string; site?: string }
  | { type: "number"; default?: number }
  | { type: "image"; default?: string };

// Where a part is chosen: in the writing, with a `:::` line, or once for the
// whole site in rubric.md (the frame around the writing: header, footer,
// sidebar, breadcrumbs). A page may override a site part at its top.
export type Place = "writing" | "site";

export interface Part {
  description: string;
  place: Place;
  // What the editor writes inside an empty block once the part is picked,
  // so the writer sees what the part expects. Never over anything written.
  body?: string;
  children: boolean;
  // The part takes nothing inside (a divider, a search box), so its line has
  // no closing `:::`.
  empty?: true;
  // The part brings a script, loaded only on pages that use it. The part
  // still works without it.
  script: boolean;
  settings: Record<string, Setting>;
  // Look values the part already has by being itself: a lead is already big,
  // so a line that says "big" picks the part and does not also ask for this.
  already?: Record<string, string>;
  // Not the catalog's: the site's own part (`parts/<name>/` in the site), or
  // a draft the writer is looking at, which only its `::: new:` line draws
  // and Jev is never asked about.
  origin?: "site" | "draft";
  // Drafted from a writer's words and then kept for every theme: a catalog
  // part like any other, but offered with the writer's own when they look
  // for parts they already have.
  drafted?: true;
  // A variant of the part of this name (variant.ts): its own drawing, which
  // a line asks for with `variant=` on that part. It is never a part of the
  // catalog itself: the part's `variant` setting lists it.
  variant?: string;
  // The variant drawn for every line of its part that sets none.
  everywhere?: true;
  // Where the editor lists it among the catalog's parts ("Media"), one of
  // the catalog's `groups`. Jev is never sent it.
  group?: string;
  // Earlier names this part had in the catalog, read as this part for one
  // version after a rename so existing pages keep drawing. Jev never sees it.
  formerly?: string[];
  // For a site's own frame part (`place: site`), the built-in frame part it
  // stands in for (such as `header`). Switching it on switches that one off.
  for?: string;
}

export interface Catalog {
  name: string;
  version: number;
  // The groups the editor lists parts under, in their order.
  groups?: string[];
  slots: string[];
  parts: Record<string, Part>;
  // Old part names mapped to their current name (from `formerly:`).
  aliases: Record<string, string>;
  // Settings every part in the writing has, the same for all of them: how it
  // looks (a shadow, a border, its corners, its size). Each skin draws them.
  look: Record<string, Setting>;
  // The skin whose additions are merged in, if any: Jev reads them too, so
  // its name and version are part of every cached answer's key.
  skin?: { name: string; version: number };
  // What other skins add, so a pin made in one skin reads as such in another
  // instead of as a mistake: part name to skin, and part to setting to skin.
  elsewhere: { parts: Record<string, string>; settings: Record<string, Record<string, string>> };
  // The themes a site can name with `::: theme` in rubric.md, and the pieces
  // it can swap: from themes.yaml and themes/, when the catalog has them.
  themes?: ThemeNames;
  // A fingerprint of the site's own parts, which Jev reads too, so it is part
  // of every cached answer's key.
  own?: string;
  // The site's variants and the variant takes being looked at, by their
  // drawn name (`ticket--worn`): never parts, so Jev never hears of them,
  // but the settings they add are the line's when it draws one.
  variants?: Record<string, Part>;
}

export interface ThemeNames {
  themes: string[];
  // Old names (theme-aliases.yaml), each a theme in a palette: never listed,
  // but read as that theme and palette wherever a theme is named.
  aliases?: Record<string, ThemeAlias>;
  palette: string[];
  pairing: string[];
  scale: string[];
}

export interface ThemeAlias {
  theme: string;
  // Left out, the theme's own.
  palette?: string;
}

// What a skin adds to the catalog: settings on the catalog's own parts, and
// parts of its own. Anything two skins share moves into the catalog.
export interface Skin {
  name: string;
  version: number;
  settings: Record<string, Record<string, Setting>>;
  parts: Record<string, Part>;
}

export class CatalogError extends Error {}

// The parts that can be chosen in one place: a `:::` line in a page is never
// asked about the frame, nor a line in rubric.md about blocks.
export function atPlace(catalog: Catalog, place: Place): Catalog {
  const parts = Object.fromEntries(Object.entries(catalog.parts).filter(([, p]) => p.place === place && p.origin !== "draft"));
  const aliases = Object.fromEntries(Object.entries(catalog.aliases).filter(([, target]) => Object.hasOwn(parts, target)));
  return {
    ...catalog,
    parts,
    aliases,
    look: place === "writing" ? catalog.look : {},
  };
}

// Every setting a part takes: its own, the skin's additions merged in, and
// the look settings if it is in the writing, or where it shows (`on`,
// scope.ts) if it is around it.
// With `given`, the line's settings, those of the variant the line draws
// too (variantOf): what Jev is asked about never includes them.
export function settingsOf(catalog: Catalog, part: string, given?: readonly { key: string; value: string }[], drawn?: string): Record<string, Setting> {
  const p = Object.hasOwn(catalog.parts, part) ? catalog.parts[part]! : undefined;
  if (!p) return {};
  const v = given || drawn ? variantOf(catalog, part, given ?? [], drawn) : undefined;
  const own = v ? { ...p.settings, ...withoutVariant(v.settings) } : p.settings;
  return p.place === "writing" ? { ...own, ...catalog.look } : { ...own, [SCOPE]: SCOPE_SETTING };
}

// The variant a line of `part` with `given` settings draws: the one it
// sets, else the one every line of the part draws; none for `plain`.
// `drawn` names a variant take drawn on the line in its place.
export function variantOf(catalog: Catalog, part: string, given: readonly { key: string; value: string }[], drawn?: string): Part | undefined {
  const variants = catalog.variants ?? {};
  if (drawn !== undefined) return Object.hasOwn(variants, drawn) ? variants[drawn] : undefined;
  const def = Object.hasOwn(catalog.parts, part) ? catalog.parts[part]!.settings[VARIANT] : undefined;
  if (def?.type !== "choice") return undefined;
  const value = given.find((s) => s.key === VARIANT)?.value ?? def.default;
  const name = `${part}--${value}`;
  return value !== PLAIN && Object.hasOwn(variants, name) ? variants[name] : undefined;
}

// A part's or a variant's own entry, by its drawn name.
export function partOrVariant(catalog: Catalog, name: string): Part | undefined {
  if (Object.hasOwn(catalog.parts, name)) return catalog.parts[name];
  return catalog.variants && Object.hasOwn(catalog.variants, name) ? catalog.variants[name] : undefined;
}

function withoutVariant(settings: Record<string, Setting>): Record<string, Setting> {
  const { [VARIANT]: _, ...rest } = settings;
  return rest;
}

// The catalog as a site with `active` as its skin sees it: that skin's
// settings and parts merged in, and every other skin's remembered.
export function withSkin(catalog: Catalog, skins: Record<string, Skin>, active?: string): Catalog {
  const parts = Object.fromEntries(Object.entries(catalog.parts).map(([n, p]) => [n, { ...p, settings: { ...p.settings } }]));
  const elsewhere: Catalog["elsewhere"] = { parts: {}, settings: {} };
  for (const skin of Object.values(skins)) {
    if (skin.name === active) {
      for (const [part, settings] of Object.entries(skin.settings)) Object.assign(parts[part]!.settings, settings);
      Object.assign(parts, skin.parts);
      continue;
    }
    for (const part of Object.keys(skin.parts)) elsewhere.parts[part] ??= skin.name;
    for (const [part, settings] of Object.entries(skin.settings)) {
      for (const key of Object.keys(settings)) (elsewhere.settings[part] ??= {})[key] ??= skin.name;
    }
  }
  const skin = active ? skins[active] : undefined;
  // Something the active skin has is never elsewhere.
  for (const part of Object.keys(parts)) delete elsewhere.parts[part];
  for (const [part, settings] of Object.entries(elsewhere.settings)) {
    for (const key of Object.keys(settings)) if (parts[part] && Object.hasOwn(parts[part]!.settings, key)) delete settings[key];
  }
  return { ...catalog, parts, elsewhere, ...(skin ? { skin: { name: skin.name, version: skin.version } } : {}) };
}

export function parseSkin(text: string, catalog: Catalog): Skin {
  const root = record(parse(text) as unknown, "skin");
  const name = string(root.name, "name");
  named(name, "name");
  const version = root.version;
  if (typeof version !== "number" || !Number.isInteger(version) || version < 1) throw new CatalogError(`${name}: version must be a whole number from 1`);
  const settings: Skin["settings"] = {};
  const parts: Skin["parts"] = {};
  for (const [partName, rawPart] of Object.entries(record(root.parts ?? {}, `${name}.parts`))) {
    const at = `${name}.parts.${partName}`;
    named(partName, at);
    const own = Object.hasOwn(catalog.parts, partName) ? catalog.parts[partName]! : undefined;
    if (!own) {
      parts[partName] = parsePart(rawPart, at);
      continue;
    }
    // A part the catalog has: the skin may only add settings to it.
    const r = record(rawPart, at);
    for (const k of Object.keys(r)) if (k !== "settings") throw new CatalogError(`${at}: a skin adds settings to the catalog's own parts, not ${k}`);
    settings[partName] = {};
    for (const [settingName, rawSetting] of Object.entries(record(r.settings ?? {}, `${at}.settings`))) {
      named(settingName, `${at}.settings.${settingName}`);
      if (Object.hasOwn(own.settings, settingName) || Object.hasOwn(catalog.look, settingName)) {
        throw new CatalogError(`${at}.settings.${settingName}: the catalog already has it`);
      }
      settings[partName]![settingName] = setting(rawSetting, `${at}.settings.${settingName}`);
    }
  }
  return { name, version, settings, parts };
}

// The catalog with the site's own parts and the drafts being looked at added.
// A name the catalog already has stays the catalog's, unless the site's part
// is its own drawing of it.
export function withOwn(catalog: Catalog, own: Record<string, Part>): Catalog {
  const added = Object.entries(own).filter(([name, p]) => p.variant === undefined && !Object.hasOwn(catalog.parts, name));
  // A draft's variant is drawn only on its line, and Jev never hears of it.
  const variants = Object.entries(own).filter(([, p]) => p.variant !== undefined && p.origin === "site").sort(([a], [b]) => a.localeCompare(b));
  const drawings = Object.fromEntries(Object.entries(own).filter(([, p]) => p.variant !== undefined));
  if (added.length === 0 && Object.keys(drawings).length === 0) return catalog;
  const parts = { ...catalog.parts, ...Object.fromEntries(added) };
  for (const [name, p] of variants) {
    const of = p.variant!;
    if (!Object.hasOwn(parts, of)) continue;
    const was = parts[of]!.settings[VARIANT];
    const values: Record<string, string> = was?.type === "choice" ? { ...was.values } : { [PLAIN]: `the ${of} as it is, with no variant` };
    const v = name.slice(of.length + 2);
    values[v] = p.description;
    const def = p.everywhere ? v : was?.type === "choice" ? was.default : PLAIN;
    parts[of] = { ...parts[of]!, settings: { ...parts[of]!.settings, [VARIANT]: { type: "choice", default: def, values } } };
  }
  const kept = [...added, ...variants].filter(([, p]) => p.origin === "site").sort(([a], [b]) => a.localeCompare(b));
  return {
    ...catalog,
    parts,
    ...(kept.length ? { own: fingerprint(JSON.stringify(kept)) } : {}),
    ...(Object.keys(drawings).length ? { variants: drawings } : {}),
  };
}

// The catalog with the site's altered pictures (static/media/) as a choice
// on the figure: the picture as it is, or one of them. Never in
// catalog.yaml and never asked of Jev (questions.ts), so a variant of the
// figure kept before it is not missing it.
export function withMedia(catalog: Catalog, names: readonly string[]): Catalog {
  const figure = Object.hasOwn(catalog.parts, MEDIA_PART) ? catalog.parts[MEDIA_PART]! : undefined;
  if (!figure || names.length === 0) return catalog;
  const values: Record<string, string> = { original: "the picture as it is" };
  for (const n of [...names].sort()) values[n] = n;
  const setting: Setting = { type: "choice", default: "original", values };
  return { ...catalog, parts: { ...catalog.parts, [MEDIA_PART]: { ...figure, settings: { ...figure.settings, [MEDIA]: setting } } } };
}

// What `part` lacks of `was`: each setting it dropped or made another kind,
// and each value of a choice or level it dropped, as `setting` or
// `setting=value`. A change may add settings, never take one away, since
// lines already use them.
export function missingSettings(was: Part, part: Part): string[] {
  const missing: string[] = [];
  for (const [key, def] of Object.entries(was.settings)) {
    if (key === MEDIA) continue;
    const now = part.settings[key];
    if (!now || now.type !== def.type) {
      missing.push(key);
      continue;
    }
    const values = (s: Setting) => (s.type === "choice" ? Object.keys(s.values) : s.type === "level" ? Object.keys(s.levels) : []);
    for (const v of values(def)) if (!values(now).includes(v)) missing.push(`${key}=${v}`);
  }
  return missing;
}

// One part's entry on its own, as a draft or a site's part is written:
// `name:` and then what catalog.yaml has under the part's name. A frame part
// of the site's own (`place: site`) stands for one of the built-in frame
// parts `frame` lists, named in `for:`; a variant of one (`header--name`)
// names none.
export function parseOwnPart(text: string, catalog: Catalog, frame: readonly string[] = []): { name: string; part: Part } {
  const root = record(parse(text) as unknown, "part.yaml");
  const name = string(root.name, "name");
  named(name, "name");
  const { name: _, ...rest } = root;
  const part = parsePart(rest, name);
  if (part.place === "site" && !name.includes("--")) {
    if (part.for === undefined || !frame.includes(part.for)) {
      throw new CatalogError(`${name}.for: a frame part of your own stands for one of ${frame.join(", ") || "none"}`);
    }
  } else if (part.for !== undefined) {
    throw new CatalogError(`${name}.for: only a frame part of your own stands for another; take it off`);
  }
  for (const k of Object.keys(part.settings)) {
    if (Object.hasOwn(catalog.look, k)) throw new CatalogError(`${name}.settings.${k}: every part already has it, from look`);
    if (k === SCOPE && part.place === "site") throw new CatalogError(`${name}.settings.${k}: Rubric's own, for where a frame part shows`);
    if (k === VARIANT) throw new CatalogError(`${name}.settings.${k}: Rubric's own, for the part's variants`);
  }
  return { name, part: root.everywhere === true ? { ...part, everywhere: true } : part };
}

// A short, stable fingerprint of some text (FNV-1a).
function fingerprint(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
  return (h >>> 0).toString(16).padStart(8, "0");
}

// Part, setting and value names end up in shortcode calls and CSS classes.
export const NAME = /^[a-z][a-z0-9-]*$/;

export async function loadCatalog(path: string): Promise<Catalog> {
  return parseCatalog(await readFile(path, "utf8"));
}

export function parseCatalog(text: string): Catalog {
  const raw = parse(text) as unknown;
  const root = record(raw, "catalog");
  const name = string(root.name, "name");
  const version = root.version;
  if (typeof version !== "number" || !Number.isInteger(version) || version < 1) {
    throw new CatalogError("version must be a whole number from 1");
  }
  const slots = root.slots === undefined ? [] : array(root.slots, "slots").map((s, i) => string(s, `slots[${i}]`));

  const look: Record<string, Setting> = {};
  for (const [settingName, rawSetting] of Object.entries(record(root.look ?? {}, "look"))) {
    named(settingName, `look.${settingName}`);
    look[settingName] = setting(rawSetting, `look.${settingName}`);
  }

  const parts: Record<string, Part> = {};
  for (const [partName, rawPart] of Object.entries(record(root.parts, "parts"))) {
    const at = `parts.${partName}`;
    named(partName, at);
    parts[partName] = parsePart(rawPart, at);
    for (const k of Object.keys(parts[partName]!.settings)) {
      if (Object.hasOwn(look, k)) throw new CatalogError(`${at}.settings.${k}: every part already has it, from look`);
    }
  }
  if (Object.keys(parts).length === 0) throw new CatalogError("parts must name at least one part");
  const groups = root.groups === undefined ? undefined : array(root.groups, "groups").map((g, i) => string(g, `groups[${i}]`));
  const aliases: Record<string, string> = {};
  for (const [partName, p] of Object.entries(parts)) {
    if (p.group !== undefined && !groups?.includes(p.group)) throw new CatalogError(`parts.${partName}.group: "${p.group}" is not one of groups`);
    for (const old of p.formerly ?? []) {
      if (Object.hasOwn(parts, old) || Object.hasOwn(aliases, old)) {
        throw new CatalogError(`parts.${partName}.formerly: "${old}" is already a part name`);
      }
      aliases[old] = partName;
    }
  }

  return { name, version, ...(groups ? { groups } : {}), slots, parts, aliases, look, elsewhere: { parts: {}, settings: {} } };
}

function parsePart(rawPart: unknown, at: string): Part {
  const part = record(rawPart, at);
  const children = part.children ?? false;
  if (typeof children !== "boolean") throw new CatalogError(`${at}.children must be true or false`);
  const script = part.script ?? false;
  if (typeof script !== "boolean") throw new CatalogError(`${at}.script must be true or false`);
  const empty = part.empty ?? false;
  if (typeof empty !== "boolean") throw new CatalogError(`${at}.empty must be true or false`);
  if (empty && (children || part.body !== undefined)) throw new CatalogError(`${at} takes nothing inside, so it has no children and no body`);
  const settings: Record<string, Setting> = {};
  for (const [settingName, rawSetting] of Object.entries(record(part.settings ?? {}, `${at}.settings`))) {
    named(settingName, `${at}.settings.${settingName}`);
    settings[settingName] = setting(rawSetting, `${at}.settings.${settingName}`);
  }
  const place = part.place ?? "writing";
  if (place !== "writing" && place !== "site") throw new CatalogError(`${at}.place must be writing or site`);
  const body = part.body === undefined ? {} : { body: string(part.body, `${at}.body`) };
  const already = part.already === undefined ? {} : {
    already: Object.fromEntries(Object.entries(record(part.already, `${at}.already`)).map(([k, v]) => [k, string(v, `${at}.already.${k}`)])),
  };
  const group = part.group === undefined ? {} : { group: string(part.group, `${at}.group`) };
  const formerly = part.formerly === undefined ? {} : {
    formerly: (Array.isArray(part.formerly) ? part.formerly : [part.formerly]).map((v, i) => {
      const s = string(v, `${at}.formerly[${i}]`);
      named(s, `${at}.formerly[${i}]`);
      return s;
    }),
  };
  let standsFor: { for: string } | Record<string, never> = {};
  if (part.for !== undefined) {
    const f = string(part.for, `${at}.for`);
    named(f, `${at}.for`);
    if (place !== "site") throw new CatalogError(`${at}.for is only for frame parts (place: site)`);
    standsFor = { for: f };
  }
  return { description: string(part.description, `${at}.description`), place, ...body, ...group, ...formerly, ...standsFor, children, ...(empty ? { empty: true as const } : {}), script, settings, ...(part.drafted === true ? { drafted: true as const } : {}), ...already };
}

function setting(raw: unknown, at: string): Setting {
  const s = record(raw, at);
  const question = s.question === undefined ? {} : { question: string(s.question, `${at}.question`) };
  switch (s.type) {
    case "choice":
    case "level": {
      const key = s.type === "choice" ? "values" : "levels";
      const values = record(s[key], `${at}.${key}`);
      const names = Object.keys(values);
      if (names.length < 2) throw new CatalogError(`${at}.${key} needs at least two`);
      for (const v of names) {
        named(v, `${at}.${key}.${v}`);
        string(values[v], `${at}.${key}.${v}`);
      }
      if (s.default === undefined || !names.includes(String(s.default))) {
        throw new CatalogError(`${at}.default must be one of ${names.join(", ")}`);
      }
      const def = String(s.default);
      // Look values a choice's value already gives: a large quote is already
      // bigger, so the line that says "big" does not also ask for bigger text.
      const already = s.already === undefined ? {} : {
        already: Object.fromEntries(Object.entries(record(s.already, `${at}.already`)).map(([v, looks]) => {
          if (!names.includes(v)) throw new CatalogError(`${at}.already.${v} is not one of ${names.join(", ")}`);
          return [v, Object.fromEntries(Object.entries(record(looks, `${at}.already.${v}`)).map(([k, l]) => [k, string(l, `${at}.already.${v}.${k}`)]))];
        })),
      };
      if (s.type === "level" && s.already !== undefined) throw new CatalogError(`${at}.already is for a choice`);
      return s.type === "choice"
        ? { type: "choice", default: def, values: values as Record<string, string>, ...question, ...already }
        : { type: "level", default: def, levels: values as Record<string, string>, ...question };
    }
    case "flag": {
      if (s.default !== undefined && typeof s.default !== "boolean") throw new CatalogError(`${at}.default must be true or false`);
      return {
        type: "flag",
        ...question,
        ...(s.default === undefined ? {} : { default: s.default }),
        ...(s.true === undefined ? {} : { true: string(s.true, `${at}.true`) }),
        ...(s.false === undefined ? {} : { false: string(s.false, `${at}.false`) }),
      };
    }
    case "text":
      return {
        type: "text",
        ...(s.default === undefined ? {} : { default: string(s.default, `${at}.default`) }),
        ...(s.needed === undefined ? {} : { needed: string(s.needed, `${at}.needed`) }),
        ...(s.site === undefined ? {} : { site: string(s.site, `${at}.site`) }),
      };
    case "image":
      return { type: "image", ...(s.default === undefined ? {} : { default: string(s.default, `${at}.default`) }) };
    case "number":
      if (s.default !== undefined && typeof s.default !== "number") throw new CatalogError(`${at}.default must be a number`);
      return { type: "number", ...(s.default === undefined ? {} : { default: s.default }) };
    default:
      throw new CatalogError(`${at}.type must be choice, level, flag, text, number or image`);
  }
}

function record(v: unknown, at: string): Record<string, unknown> {
  if (typeof v !== "object" || v === null || Array.isArray(v)) throw new CatalogError(`${at} must be a mapping`);
  return v as Record<string, unknown>;
}

function array(v: unknown, at: string): unknown[] {
  if (!Array.isArray(v)) throw new CatalogError(`${at} must be a list`);
  return v;
}

function string(v: unknown, at: string): string {
  if (typeof v !== "string" || v.trim() === "") throw new CatalogError(`${at} must be text`);
  return v;
}

function named(name: string, at: string): void {
  if (!NAME.test(name)) throw new CatalogError(`${at}: names are lowercase letters, digits and hyphens`);
}

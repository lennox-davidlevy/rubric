// Themes, built from three kinds of piece in a catalog's themes/ folder:
//
//   palettes/<name>.yaml  the colors
//   pairings/<name>.yaml  the fonts and how they are set
//   scales/<name>.yaml    type sizes, spacing and widths
//
// themes.yaml names the designed combinations. Each piece becomes one CSS
// file under assets/css/, which the catalog's layout loads together. The CSS
// is generated, never edited; `bun scripts/theme.ts build` writes it and
// `check` says whether a piece is fit to ship.

import { existsSync, readdirSync, readFileSync, realpathSync, statSync } from "node:fs";
import { join, sep } from "node:path";
import { parse } from "yaml";
import { parseCatalog, type ThemeAlias } from "./core/catalog.ts";

export type Kind = "palettes" | "pairings" | "scales";
export const KINDS: Kind[] = ["palettes", "pairings", "scales"];

export class ThemeError extends Error {}

// ── colors ──────────────────────────────────────────────────────────────

export type RGB = [number, number, number];

export function hex(s: string): RGB {
  const m = /^#([0-9a-f]{6})$/i.exec(s);
  if (!m) throw new ThemeError(`${JSON.stringify(s)} is not a color like #9a3412`);
  return [0, 2, 4].map((i) => parseInt(m[1]!.slice(i, i + 2), 16)) as RGB;
}

export function toHex(c: RGB): string {
  return "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
}

// The same as CSS `color-mix(in srgb, a p%, b)`.
export function mix(a: RGB, b: RGB, p: number): RGB {
  return a.map((v, i) => v * p + b[i]! * (1 - p)) as RGB;
}

function luminance(c: RGB): number {
  const [r, g, b] = c.map((v) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

// WCAG 2 contrast ratio, from 1 to 21.
export function contrast(a: RGB, b: RGB): number {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
  return (x! + 0.05) / (y! + 0.05);
}

// ── the pieces ──────────────────────────────────────────────────────────

const COLOR_KEYS = ["paper", "ink", "accent", "muted", "rule", "tint"] as const;
const DARK_KEYS = ["paper", "ink", "accent"] as const;

export type Palette = {
  name: string;
  description: string;
  scheme: "light" | "dark";
  // A dark palette's light twin, which theme-switch turns the page to. A dark
  // palette with none has no light side, and the switch is not drawn.
  twin?: string;
  // Every color slot, filled: the given ones and the derived ones.
  colors: Record<string, string>;
  shadow: { color: string; strength: number };
};

// An oblique face is a variable font with a slant axis, standing in for an
// italic: `slant` is how far it leans, in degrees.
// `range`: the characters the file draws (a font split by script, as Google
// serves one), when it is not every one.
export type Face = { family: string; file: string; style: "normal" | "italic" | "oblique"; weight: [number, number]; slant?: number; range?: string };

export type Pairing = {
  name: string;
  description: string;
  faces: Face[];
  preload: string[];
  body: string[];
  display: string[];
  mono: string[];
  weight: { body: number; strong: number; heading: number; display: number };
  leading: { body: number; heading: number; display: number };
  tracking: { body: string; display: string; label: string };
  labels: "uppercase" | "none";
  numerals: "oldstyle" | "lining";
  quote: "italic" | "normal";
  // "slanted": the body font has no italic, and the browser's slant of the
  // upright is the emphasis, as in the theme it came from.
  italic: "face" | "slanted";
  ornament: string;
  code: string;
  // Buttons, labels, navigation and forms: often a sans beside a serif.
  ui: string[];
  headingCase: "none" | "uppercase";
  // Links in the writing: always underlined, or only on hover.
  linkLine: "always" | "hover";
};

export type Scale = {
  name: string;
  description: string;
  screen: [number, number];
  body: [number, number];
  ratio: [number, number];
  steps: [number, number];
  space: (number | [number, number])[];
  measure: string;
  wide: string;
  radius: string;
  // The width of lines and borders, and the corners of buttons and inputs
  // (a pill is 999px).
  border: string;
  controlRadius: string;
  // How lines between things are drawn: some themes dash or dot them.
  rules: "solid" | "dashed" | "dotted";
};

// A skin, optionally: the theme's own small CSS layer, drawn after the parts,
// for what the slots cannot say (assets/css/skins/<skin>.css). Slots only.
export type Theme = { name: string; description: string; palette: string; pairing: string; scale: string; skin?: string };

type Raw = Record<string, unknown>;

function need(raw: Raw, key: string, where: string): unknown {
  if (raw[key] === undefined) throw new ThemeError(`${where}: missing "${key}"`);
  return raw[key];
}
const str = (raw: Raw, key: string, where: string) => {
  const v = need(raw, key, where);
  if (typeof v !== "string") throw new ThemeError(`${where}: "${key}" should be text`);
  return v;
};
const num = (raw: Raw, key: string, where: string) => {
  const v = need(raw, key, where);
  if (typeof v !== "number") throw new ThemeError(`${where}: "${key}" should be a number`);
  return v;
};
const pair = (raw: Raw, key: string, where: string): [number, number] => {
  const v = need(raw, key, where);
  if (!Array.isArray(v) || v.length !== 2 || v.some((n) => typeof n !== "number")) {
    throw new ThemeError(`${where}: "${key}" should be two numbers, smallest screen first: [18, 20]`);
  }
  return v as [number, number];
};
const list = (raw: Raw, key: string, where: string): string[] => {
  const v = need(raw, key, where);
  if (!Array.isArray(v) || v.some((s) => typeof s !== "string")) throw new ThemeError(`${where}: "${key}" should be a list of names`);
  return v as string[];
};
const oneOf = <T extends string>(raw: Raw, key: string, where: string, allowed: readonly T[]): T => {
  const v = str(raw, key, where);
  if (!allowed.includes(v as T)) throw new ThemeError(`${where}: "${key}" should be one of ${allowed.join(", ")}`);
  return v as T;
};
const section = (raw: Raw, key: string, where: string): Raw => {
  const v = need(raw, key, where);
  if (!v || typeof v !== "object" || Array.isArray(v)) throw new ThemeError(`${where}: "${key}" should be a group of settings`);
  return v as Raw;
};

const sameAs = (a: RGB, b: RGB) => a.every((v, i) => v === b[i]);

export function parsePalette(name: string, raw: Raw): Palette {
  const where = `palettes/${name}.yaml`;
  const scheme = oneOf(raw, "scheme", where, ["light", "dark"] as const);
  const c: Record<string, RGB> = {};
  for (const k of COLOR_KEYS) c[k] = hex(str(raw, k, where));
  const dark = section(raw, "dark", where);
  for (const k of DARK_KEYS) c[`dark-${k}`] = hex(str(dark, k, `${where} dark`));
  // What a palette may leave out, worked out from what it gives. Each can
  // be set by hand instead, under the same name.
  // In order: later ones may read earlier ones.
  const derived: Record<string, () => RGB> = {
    raised: () => c.paper!,
    link: () => c.ink!,
    heading: () => c.ink!,
    "code-paper": () => c.tint!,
    "code-ink": () => c.ink!,
    // Comments and keywords in code. On the tint they are the page's own
    // muted and accent; a code block of its own color (a dark block on a
    // light page) needs its own, or they vanish into it.
    "code-muted": () => sameAs(c["code-paper"]!, c.tint!) ? c.muted! : mix(c["code-ink"]!, c["code-paper"]!, 0.62),
    "code-accent": () => sameAs(c["code-paper"]!, c.tint!) ? c.accent! : c["code-ink"]!,
    // The colors of notices and marks: what went well, what to watch, what
    // could do harm. Left out, they lean on the ink and the accent.
    positive: () => c.ink!,
    warning: () => c.accent!,
    danger: () => c.accent!,
    "accent-tint": () => mix(c.accent!, c.paper!, 0.08),
    "positive-tint": () => mix(c.positive!, c.paper!, 0.08),
    "warning-tint": () => mix(c.warning!, c.paper!, 0.08),
    "danger-tint": () => mix(c.danger!, c.paper!, 0.08),
    // Links and headings in dark. Left out, they are the dark band's ink.
    "dark-link": () => c["dark-ink"]!,
    "dark-heading": () => c["dark-ink"]!,
    // A colored ground some themes give a sidebar or header, which stays in
    // dark mode. Left out, it is the dark band.
    band: () => c["dark-paper"]!,
    "band-ink": () => c["dark-ink"]!,
    "dark-muted": () => mix(c["dark-ink"]!, c["dark-paper"]!, 0.68),
    "dark-rule": () => mix(c["dark-ink"]!, c["dark-paper"]!, 0.2),
    "dark-tint": () => mix(c["dark-ink"]!, c["dark-paper"]!, 0.09),
    // A raised box in dark, which is the dark tint unless the theme has its own.
    "dark-raised": () => c["dark-tint"]!,
    "dark-accent-tint": () => mix(c["dark-accent"]!, c["dark-paper"]!, 0.12),
    // On the dark ground a notice color is lifted toward the light ink, or
    // is the dark band's accent when it was the page's accent.
    "dark-positive": () => sameAs(c.positive!, c.ink!) ? c["dark-ink"]! : mix(c.positive!, c["dark-ink"]!, 0.45),
    "dark-warning": () => sameAs(c.warning!, c.accent!) ? c["dark-accent"]! : mix(c.warning!, c["dark-ink"]!, 0.45),
    "dark-danger": () => sameAs(c.danger!, c.accent!) ? c["dark-accent"]! : mix(c.danger!, c["dark-ink"]!, 0.45),
    "dark-positive-tint": () => mix(c["dark-positive"]!, c["dark-paper"]!, 0.12),
    "dark-warning-tint": () => mix(c["dark-warning"]!, c["dark-paper"]!, 0.12),
    "dark-danger-tint": () => mix(c["dark-danger"]!, c["dark-paper"]!, 0.12),
  };
  for (const [k, make] of Object.entries(derived)) {
    const given = k.startsWith("dark-") ? dark[k.slice(5)] : raw[k];
    c[k] = given === undefined ? make() : hex(String(given));
  }
  const shadow = (raw.shadow ?? {}) as Raw;
  if (raw.twin !== undefined && scheme !== "dark") throw new ThemeError(`${where}: only a dark palette names a light twin`);
  const colors = Object.fromEntries(Object.entries(c).map(([k, v]) => [k, toHex(v)]));
  return {
    name,
    description: str(raw, "description", where),
    scheme,
    ...(raw.twin === undefined ? {} : { twin: str(raw, "twin", where) }),
    colors,
    shadow: {
      color: shadow.color === undefined ? (scheme === "light" ? colors.ink! : "#000000") : toHex(hex(String(shadow.color))),
      strength: shadow.strength === undefined ? 1 : num(shadow, "strength", `${where} shadow`),
    },
  };
}

export function parsePairing(name: string, raw: Raw): Pairing {
  const where = `pairings/${name}.yaml`;
  // No faces is the reader's own fonts (a system font stack): nothing to
  // fetch, so the fastest page there is.
  const facesRaw = need(raw, "faces", where);
  if (!Array.isArray(facesRaw)) throw new ThemeError(`${where}: "faces" should list the font files, or be [] for the reader's own fonts`);
  const faces = facesRaw.map((f: Raw, i) => {
    const w = `${where} faces[${i}]`;
    const weight = typeof f.weight === "number" ? [f.weight, f.weight] as [number, number] : pair(f, "weight", w);
    const style = oneOf(f, "style", w, ["normal", "italic", "oblique"] as const);
    return { family: str(f, "family", w), file: str(f, "file", w), style, weight, ...(style === "oblique" ? { slant: num(f, "slant", w) } : {}), ...(f.range === undefined ? {} : { range: str(f, "range", w) }) };
  });
  const weight = section(raw, "weight", where), leading = section(raw, "leading", where), tracking = section(raw, "tracking", where);
  return {
    name,
    description: str(raw, "description", where),
    faces,
    preload: list(raw, "preload", where),
    body: list(raw, "body", where),
    display: raw.display === "body" ? list(raw, "body", where) : list(raw, "display", where),
    mono: list(raw, "mono", where),
    weight: {
      body: num(weight, "body", where), strong: num(weight, "strong", where),
      heading: num(weight, "heading", where), display: num(weight, "display", where),
    },
    leading: { body: num(leading, "body", where), heading: num(leading, "heading", where), display: num(leading, "display", where) },
    tracking: { body: tracking.body === undefined ? "0em" : str(tracking, "body", where), display: str(tracking, "display", where), label: str(tracking, "label", where) },
    labels: oneOf(raw, "labels", where, ["uppercase", "none"] as const),
    numerals: oneOf(raw, "numerals", where, ["oldstyle", "lining"] as const),
    quote: oneOf(raw, "quote", where, ["italic", "normal"] as const),
    italic: raw.italic === undefined ? "face" : oneOf(raw, "italic", where, ["face", "slanted"] as const),
    ornament: str(raw, "ornament", where),
    code: str(raw, "code", where),
    ui: raw.ui === undefined || raw.ui === "body" ? list(raw, "body", where) : list(raw, "ui", where),
    headingCase: raw.headings === undefined ? "none" : oneOf(raw, "headings", where, ["none", "uppercase"] as const),
    linkLine: raw.links === undefined ? "always" : oneOf(raw, "links", where, ["always", "hover"] as const),
  };
}

export function parseScale(name: string, raw: Raw): Scale {
  const where = `scales/${name}.yaml`;
  const steps = pair(raw, "steps", where);
  const space = need(raw, "space", where);
  if (!Array.isArray(space) || space.some((s) => typeof s !== "number" && !(Array.isArray(s) && s.length === 2))) {
    throw new ThemeError(`${where}: "space" should be a list of sizes in rem, or [smallest, largest] pairs`);
  }
  return {
    name,
    description: str(raw, "description", where),
    screen: pair(raw, "screen", where),
    body: pair(raw, "body", where),
    ratio: pair(raw, "ratio", where),
    steps,
    space: space as Scale["space"],
    measure: str(raw, "measure", where),
    wide: str(raw, "wide", where),
    radius: str(raw, "radius", where),
    border: raw.border === undefined ? "1px" : str(raw, "border", where),
    controlRadius: raw.controls === undefined ? str(raw, "radius", where) : str(raw, "controls", where),
    rules: raw.rules === undefined ? "solid" : oneOf(raw, "rules", where, ["solid", "dashed", "dotted"] as const),
  };
}

export type Catalog = {
  dir: string;
  slots: string[];
  themes: Record<string, Theme>;
  // Old names, each a theme in a palette (theme-aliases.yaml).
  aliases: Record<string, ThemeAlias>;
  palettes: Record<string, Palette>;
  pairings: Record<string, Pairing>;
  scales: Record<string, Scale>;
};

const readYaml = (path: string): Raw => (parse(readFileSync(path, "utf8")) ?? {}) as Raw;

export function load(dir: string): Catalog {
  const slots = readYaml(join(dir, "catalog.yaml")).slots as string[];
  const read = <T>(kind: Kind, make: (name: string, raw: Raw) => T) => {
    const out: Record<string, T> = {};
    const folder = join(dir, "themes", kind);
    for (const f of existsSync(folder) ? readdirSync(folder).sort() : []) {
      if (f.endsWith(".yaml")) out[f.slice(0, -5)] = make(f.slice(0, -5), readYaml(join(folder, f)));
    }
    return out;
  };
  const themesRaw = readYaml(join(dir, "themes.yaml"));
  const themes: Record<string, Theme> = {};
  for (const [name, t] of Object.entries(themesRaw)) {
    const r = t as Raw, where = `themes.yaml ${name}`;
    themes[name] = {
      name, description: str(r, "description", where), palette: str(r, "palette", where), pairing: str(r, "pairing", where), scale: str(r, "scale", where),
      ...(r.skin === undefined ? {} : { skin: str(r, "skin", where) }),
    };
  }
  const aliasFile = join(dir, "theme-aliases.yaml");
  const aliases: Record<string, ThemeAlias> = {};
  for (const [name, a] of Object.entries(existsSync(aliasFile) ? readYaml(aliasFile) : {})) {
    const r = a as Raw, where = `theme-aliases.yaml ${name}`;
    aliases[name] = { theme: str(r, "theme", where), ...(r.palette === undefined ? {} : { palette: str(r, "palette", where) }) };
  }
  return { dir, slots, themes, aliases, palettes: read("palettes", parsePalette), pairings: read("pairings", parsePairing), scales: read("scales", parseScale) };
}

// ── CSS ─────────────────────────────────────────────────────────────────

const round = (n: number, places = 4) => String(Number(n.toFixed(places)));
const rem = (px: number) => `${round(px / 16)}rem`;

// A size that grows from `min` px on the smallest screen to `max` px on the
// largest, the way Utopia's fluid scales do.
export function fluid(min: number, max: number, [s0, s1]: [number, number]): string {
  if (min === max) return rem(min);
  const slope = (max - min) / (s1 - s0);
  const intercept = min - slope * s0;
  return `clamp(${rem(min)}, ${round(intercept / 16, 3)}rem + ${round(slope * 100, 3)}vw, ${rem(max)})`;
}

// A CSS string literal, with anything outside ASCII escaped.
// A CSS escape ends at the first character that is not a hex digit, so a
// space is added after one only when the next character would run on.
export function cssString(s: string): string {
  const chars = [...s];
  let out = "";
  chars.forEach((ch, i) => {
    if (ch.codePointAt(0)! > 126) {
      out += `\\${ch.codePointAt(0)!.toString(16)}`;
      if (/[0-9a-f\s]/i.test(chars[i + 1] ?? "")) out += " ";
    } else out += ch === '"' || ch === "\\" ? `\\${ch}` : ch;
  });
  return `"${out}"`;
}

const family = (names: string[]) => names.map((n) => (/^[a-z-]+$/i.test(n) ? n : `"${n}"`)).join(", ");

const header = (kind: Kind, name: string, what: string) =>
  `/* ${what}\n   Made by \`bun scripts/theme.ts build\` from themes/${kind}/${name}.yaml.\n   Edit that file, not this one. */\n`;

const block = (vars: [string, string][], extra = "") =>
  `:root {\n${extra}${vars.map(([k, v]) => `  --${k}: ${v};`).join("\n")}\n}\n`;

const paletteVars = (p: Palette): [string, string][] => {
  const sc = hex(p.shadow.color).join(" "), k = p.shadow.strength;
  const a = (n: number) => round(Math.min(1, n * k), 3);
  return [
    ...Object.entries(p.colors),
    ["shadow-soft", `0 1px 2px rgb(${sc} / ${a(0.06)}), 0 2px 8px rgb(${sc} / ${a(0.05)})`],
    ["shadow-deep", `0 2px 4px rgb(${sc} / ${a(0.06)}), 0 16px 40px rgb(${sc} / ${a(0.14)})`],
  ];
};

// A dark palette with a twin carries the twin whole, for when theme-switch
// turns the page light (base.css leaves a dark palette's page as it is when
// the switch says dark).
export function paletteCss(p: Palette, twin?: Palette): string {
  let css = header("palettes", p.name, `${p.name}: ${p.description}.`) + "\n" + block(paletteVars(p), `  color-scheme: ${p.scheme};\n\n`);
  if (twin) {
    const vars = paletteVars(twin).map(([k, v]) => `  --${k}: ${v};`).join("\n");
    css += `\n/* Its light twin, ${twin.name}: ${twin.description}. */\n:root[data-theme="light"] {\n  color-scheme: light;\n\n${vars}\n}\n`;
  }
  return css;
}

// `base`: where the font files are, from the CSS. A site's own theme keeps
// its fonts in a folder of its own.
export function pairingCss(p: Pairing, base = "../fonts/"): string {
  const format = (file: string) => (/\.ttf$/i.test(file) ? "truetype" : /\.otf$/i.test(file) ? "opentype" : "woff2");
  const faces = p.faces.map((f) =>
    `@font-face {\n  font-family: "${f.family}";\n  src: url("${base}${f.file}") format("${format(f.file)}");\n  font-weight: ${f.weight[0] === f.weight[1] ? f.weight[0] : f.weight.join(" ")};\n  font-style: ${f.style === "oblique" ? `oblique 0deg ${f.slant}deg` : f.style};\n${f.range ? `  unicode-range: ${f.range};\n` : ""}  font-display: swap;\n}\n`).join("");
  const vars: [string, string][] = [
    ["font-body", family(p.body)],
    ["font-display", family(p.display)],
    ["font-mono", family(p.mono)],
    ["font-ui", family(p.ui)],
    ["weight-body", String(p.weight.body)],
    ["weight-strong", String(p.weight.strong)],
    ["weight-heading", String(p.weight.heading)],
    ["weight-display", String(p.weight.display)],
    ["leading-body", String(p.leading.body)],
    ["leading-heading", String(p.leading.heading)],
    ["leading-display", String(p.leading.display)],
    ["tracking-body", p.tracking.body],
    ["tracking-display", p.tracking.display],
    ["tracking-label", p.tracking.label],
    ["label-case", p.labels],
    ["numerals", `${p.numerals}-nums`],
    ["quote-style", p.quote],
    ["ornament", cssString(p.ornament)],
    ["code-size", p.code],
    ["heading-case", p.headingCase],
    ["link-line", p.linkLine === "always" ? "underline" : "none"],
  ];
  return header("pairings", p.name, `${p.name}: ${p.description}.`) + "\n" + faces + "\n" + block(vars);
}

// Small print (captions, dates, labels) is never set under this, in px,
// however steep a scale's ratio.
export const SMALLEST = 13;

export function scaleCss(s: Scale): string {
  const vars: [string, string][] = [];
  for (let i = s.steps[0]; i <= s.steps[1]; i++) {
    const [min, max] = [s.body[0] * s.ratio[0] ** i, s.body[1] * s.ratio[1] ** i].map((px) => (i < 0 ? Math.max(px, SMALLEST) : px));
    vars.push([`step-${i}`, fluid(min!, max!, s.screen)]);
  }
  s.space.forEach((v, i) => vars.push([`space-${i + 1}`, Array.isArray(v) ? fluid(v[0] * 16, v[1] * 16, s.screen) : `${v}rem`]));
  vars.push(["measure", s.measure], ["wide", s.wide], ["radius", s.radius], ["border", s.border], ["control-radius", s.controlRadius], ["rule-style", s.rules]);
  const what = `${s.name}: ${s.description}. Body ${s.body[0]}px to ${s.body[1]}px, ratio ${s.ratio[0]} to ${s.ratio[1]}, from a ${s.screen[0]}px to a ${s.screen[1]}px screen.`;
  return header("scales", s.name, what) + "\n" + block(vars);
}

// Every generated file, by its path under the catalog folder.
export function outputs(cat: Catalog): Record<string, string> {
  const out: Record<string, string> = {};
  for (const p of Object.values(cat.palettes)) out[`assets/css/palettes/${p.name}.css`] = paletteCss(p, p.twin ? cat.palettes[p.twin] : undefined);
  for (const p of Object.values(cat.pairings)) out[`assets/css/pairings/${p.name}.css`] = pairingCss(p);
  for (const s of Object.values(cat.scales)) out[`assets/css/scales/${s.name}.css`] = scaleCss(s);
  return out;
}

// ── checks ──────────────────────────────────────────────────────────────

export type Problem = { where: string; message: string; level: "error" | "warning" };

const AA = 4.5;

// Which text sits on which ground, by slot. `inside` says where on the page
// the pair is drawn, for the message.
const TEXT_PAIRS: [string, string, string][] = [
  ["ink", "paper", "the writing"],
  ["link", "paper", "links"],
  ["link", "tint", "links in a tinted box"],
  ["link", "accent-tint", "links in a note callout"],
  ["heading", "paper", "headings"],
  ["code-ink", "code-paper", "code blocks"],
  ["code-muted", "code-paper", "comments in code blocks"],
  ["code-accent", "code-paper", "keywords in code blocks"],
  ["positive", "paper", "marks for what went well"],
  ["warning", "paper", "warnings"],
  ["danger", "paper", "dangers"],
  ["positive", "positive-tint", "a tip's label"],
  ["warning", "warning-tint", "a warning's label"],
  ["danger", "danger-tint", "a danger's label"],
  ["ink", "danger-tint", "a danger callout"],
  ["muted", "paper", "bylines, captions, dates"],
  ["accent", "paper", "links on hover, footnote marks, labels"],
  ["ink", "tint", "a tinted box, code"],
  ["muted", "tint", "a callout's label"],
  ["accent", "tint", "keywords in code"],
  ["muted", "raised", "captions in a raised box"],
  ["ink", "accent-tint", "a note callout"],
  ["accent", "accent-tint", "a note callout's label"],
  ["ink", "raised", "a raised box"],
  ["heading", "tint", "a heading in a tinted box"],
  ["heading", "raised", "a heading in a raised box"],
  ["ink", "positive-tint", "a tip callout"],
  ["ink", "warning-tint", "a warning callout"],
  ["link", "positive-tint", "links in a tip callout"],
  ["link", "warning-tint", "links in a warning callout"],
  ["link", "danger-tint", "links in a danger callout"],
  ["paper", "ink", "a filled button"],
  ["paper", "accent", "a filled button, on hover"],
  ["dark-ink", "dark-paper", "a dark band"],
  ["band-ink", "band", "writing on a colored sidebar or header"],
  ["dark-link", "dark-paper", "links in a dark band"],
  ["dark-link", "dark-tint", "links in a tinted box in a dark band"],
  ["dark-heading", "dark-paper", "headings in a dark band"],
  ["dark-ink", "dark-raised", "a raised box in a dark band"],
  ["dark-muted", "dark-raised", "captions in a raised box in a dark band"],
  ["dark-muted", "dark-paper", "captions in a dark band"],
  ["dark-accent", "dark-paper", "quote marks, ornaments and links in a dark band"],
  ["dark-ink", "dark-tint", "a tinted box in a dark band"],
  ["dark-muted", "dark-tint", "code comments in a dark band"],
  ["dark-accent", "dark-tint", "keywords in code in a dark band"],
  ["dark-ink", "dark-accent-tint", "a note callout in a dark band"],
  ["dark-accent", "dark-accent-tint", "a note callout's label in a dark band"],
  ["dark-paper", "dark-accent", "a filled button in a dark band, on hover"],
  ["dark-heading", "dark-tint", "a heading in a tinted box in a dark band"],
  ["dark-ink", "dark-positive-tint", "a tip callout in a dark band"],
  ["dark-ink", "dark-warning-tint", "a warning callout in a dark band"],
  ["dark-ink", "dark-danger-tint", "a danger callout in a dark band"],
  ["dark-link", "dark-positive-tint", "links in a tip callout in a dark band"],
  ["dark-link", "dark-warning-tint", "links in a warning callout in a dark band"],
  ["dark-link", "dark-danger-tint", "links in a danger callout in a dark band"],
  ["dark-positive", "dark-paper", "marks for what went well in a dark band"],
  ["dark-link", "dark-accent-tint", "links in a note callout in a dark band"],
  ["dark-link", "dark-raised", "links in a raised box in a dark band"],
  ["dark-positive", "dark-positive-tint", "a tip's label in a dark band"],
  ["dark-warning", "dark-warning-tint", "a warning's label in a dark band"],
  ["dark-danger", "dark-danger-tint", "a danger's label in a dark band"],
  ["positive", "tint", "a mark for what went well in a tinted box"],
  ["warning", "tint", "a warning mark in a tinted box"],
  ["danger", "tint", "a danger mark in a tinted box"],
  ["positive", "raised", "a mark for what went well in a raised box"],
  ["warning", "raised", "a warning mark in a raised box"],
  ["danger", "raised", "a danger mark in a raised box"],
  ["muted", "accent-tint", "captions in a note callout"],
  ["muted", "positive-tint", "captions in a tip callout"],
  ["muted", "warning-tint", "captions in a warning callout"],
  ["muted", "danger-tint", "captions in a danger callout"],
  ["dark-muted", "dark-accent-tint", "captions in a note callout in a dark band"],
  ["dark-warning", "dark-paper", "warnings in a dark band"],
  ["dark-danger", "dark-paper", "dangers in a dark band"],
  ["accent", "raised", "labels and marks in a raised box"],
  ["link", "raised", "links in a raised box"],
];

// Grounds that must read as different from the page, not just be different.
const APART: [string, string, number, string][] = [
  ["tint", "paper", 1.05, "a tinted box would not show against the page"],
  ["rule", "paper", 1.25, "rules and borders would be too faint to see"],
  ["dark-rule", "dark-paper", 1.15, "rules in a dark band would be too faint to see"],
];

export function checkPalette(p: Palette): Problem[] {
  const out: Problem[] = [];
  const where = `palettes/${p.name}.yaml`;
  const c = (k: string) => hex(p.colors[k]!);
  for (const [fg, bg, inside] of TEXT_PAIRS) {
    const r = contrast(c(fg), c(bg));
    if (r < AA) out.push({ where, level: "error", message: `${fg} on ${bg} (${inside}) has contrast ${r.toFixed(2)}, below ${AA}` });
  }
  // A code block's file name sits on the code's ground with a little of its ink
  // mixed in (parts/code.css), so that ground is not a slot of its own.
  for (const [fg, bg] of [["code-ink", "code-paper"], ["dark-ink", "dark-tint"]] as const) {
    const r = contrast(c(fg), mix(c(fg), c(bg), 0.08));
    if (r < AA) out.push({ where, level: "error", message: `${fg} on ${bg} (the name of a file above code, on a ground 8% toward the ink) has contrast ${r.toFixed(2)}, below ${AA}` });
  }
  for (const [a, b, min, why] of APART) {
    const r = contrast(c(a), c(b));
    if (r < min) out.push({ where, level: "warning", message: `${a} and ${b} are ${r.toFixed(2)} apart, under ${min}: ${why}` });
  }
  // On a dark page the band is another dark ground, so it can sit closer.
  const band = contrast(c("dark-paper"), c("paper")), least = p.scheme === "dark" ? 1.1 : 1.6;
  if (band < least) out.push({ where, level: "warning", message: `dark-paper and paper are ${band.toFixed(2)} apart, under ${least}: a dark band would not stand out from the page` });
  if (p.scheme === "dark" && contrast(c("paper"), [0, 0, 0]) > contrast(c("paper"), [255, 255, 255])) {
    out.push({ where, level: "warning", message: `scheme is dark, but paper is a light color` });
  }
  return out;
}

// ── the solver ──────────────────────────────────────────────────────────

// OKLab, for moving a color's lightness and nothing else.
const lin = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const gam = (v: number) => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

function toOklch(c: RGB): [number, number, number] {
  const [r, g, b] = c.map((v) => lin(v / 255)) as RGB;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [L, Math.hypot(A, B), Math.atan2(B, A)];
}

function fromOklab(L: number, A: number, B: number): [number, number, number] {
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

// The color at lightness L with the hue kept, and as much of the chroma as
// fits in sRGB.
function fromOklch(L: number, C: number, h: number): RGB {
  const at = (c: number) => fromOklab(L, c * Math.cos(h), c * Math.sin(h));
  const fits = (v: number[]) => v.every((x) => x >= -1e-6 && x <= 1 + 1e-6);
  let lo = 0, hi = C;
  if (!fits(at(C))) {
    for (let i = 0; i < 24; i++) {
      const mid = (lo + hi) / 2;
      if (fits(at(mid))) lo = mid;
      else hi = mid;
    }
  } else lo = C;
  return at(lo).map((v) => Math.round(gam(Math.min(1, Math.max(0, v))) * 255)) as RGB;
}

// What a slot is worked out from, when the palette does not give it: the
// given color that moves it. Grounds (paper, tint) are never moved.
const SOURCE: Record<string, string> = {
  link: "ink", heading: "ink", "code-ink": "ink", positive: "ink", "code-muted": "muted", "code-accent": "accent", warning: "accent", danger: "accent",
  "dark-link": "dark.ink", "dark-heading": "dark.ink", "band-ink": "dark.ink", "dark-muted": "dark.ink", "dark-positive": "dark.ink",
  "dark-warning": "dark.accent", "dark-danger": "dark.accent",
};
const GROUNDS = new Set(["paper", "tint", "raised", "code-paper", "accent-tint", "positive-tint", "warning-tint", "danger-tint", "dark-paper", "dark-tint", "dark-raised", "dark-accent-tint", "dark-positive-tint", "dark-warning-tint", "dark-danger-tint", "band"]);
// The order colors are moved in: the writing first, then notices, then the dark band.
const MOVE_ORDER = ["ink", "muted", "accent", "link", "heading", "code-ink", "code-muted", "code-accent", "positive", "warning", "danger", "dark.ink", "dark.muted", "dark.accent", "dark.link", "dark.heading", "dark.positive", "dark.warning", "dark.danger", "band-ink"];

// A palette's given colors, nudged until checkPalette finds no error: each
// failing text color is made lighter or darker, its hue kept, one small step
// at a time, in a fixed order. No model, and the same answer every time. A
// palette with no error comes back as it was given.
export function solvePalette(raw: Raw, name = "draft"): Raw {
  const errors = (r: Raw) => checkPalette(parsePalette(name, r)).filter((p) => p.level === "error");
  if (errors(raw).length === 0) return raw;
  const out: Raw = structuredClone(raw);
  const dark = () => (out.dark ?? {}) as Raw;
  const get = (key: string): string | undefined => (key.startsWith("dark.") ? dark()[key.slice(5)] : out[key]) as string | undefined;
  const set = (key: string, v: string) => {
    if (key.startsWith("dark.")) out.dark = { ...dark(), [key.slice(5)]: v };
    else out[key] = v;
  };
  // A slot as given: a dark one is dark.<key>.
  const given = (slot: string): string | undefined => {
    const key = slot.startsWith("dark-") ? `dark.${slot.slice(5)}` : slot;
    if (get(key) !== undefined) return key;
    return SOURCE[slot] && get(SOURCE[slot]!) !== undefined ? SOURCE[slot] : undefined;
  };
  const stuck = new Set<string>();
  for (let step = 0; step < 400; step++) {
    const left = errors(out);
    if (left.length === 0) return out;
    // Each error, as the color to move and the one to move away from.
    const moves = left.flatMap((p) => {
      const m = /^(\S+) on (\S+) /.exec(p.message);
      if (!m) return [];
      const [fg, bg] = [m[1]!, m[2]!];
      const colors = parsePalette(name, out).colors;
      // Paper on ink or on the accent (a filled button): the button moves.
      const mover = GROUNDS.has(fg) && !GROUNDS.has(bg) ? given(bg) : given(fg);
      if (!mover || stuck.has(mover)) return [];
      const other = mover === given(bg) && GROUNDS.has(fg) ? colors[fg]! : colors[bg]!;
      return [{ mover, away: other }];
    }).sort((a, b) => MOVE_ORDER.indexOf(a.mover) - MOVE_ORDER.indexOf(b.mover));
    const next = moves[0];
    if (!next) return out;
    const c = hex(get(next.mover)!);
    const [L, C, h] = toOklch(c);
    const darker = luminance(c) <= luminance(hex(next.away));
    const L2 = Math.min(1, Math.max(0, L + (darker ? -0.015 : 0.015)));
    const moved = toHex(fromOklch(L2, C, h));
    if (moved === toHex(c) && (L2 === 0 || L2 === 1)) {
      stuck.add(next.mover);
      continue;
    }
    set(next.mover, moved === toHex(c) ? toHex(fromOklch(L2 + (darker ? -0.01 : 0.01), C, h)) : moved);
  }
  return out;
}

// A dark palette's light side, for a theme with no light twin of its own:
// light grounds and dark writing in the dark page's hue, its accent's hue
// darkened to read, and the dark page itself as the band. Solved, so it has
// no contrast error. No model, and the same answer every time.
export function lightTwin(darkRaw: Raw): Raw {
  const dark = parsePalette("dark", { description: "dark", ...darkRaw }).colors;
  const [, paperC, paperH] = toOklch(hex(dark.paper!));
  const [, accentC, accentH] = toOklch(hex(dark.accent!));
  // The page's hue, a little of it: a gray dark page gives a near-white one.
  const tone = Math.min(Math.max(paperC, 0.006), 0.03);
  const at = (L: number, C: number, h: number) => toHex(fromOklch(L, C, h));
  const raw: Raw = {
    description: typeof darkRaw.description === "string" ? darkRaw.description : "a light twin",
    scheme: "light",
    paper: at(0.975, tone * 0.6, paperH),
    ink: at(0.25, tone, paperH),
    accent: at(0.5, Math.min(accentC, 0.16), accentH),
    muted: at(0.5, tone, paperH),
    rule: at(0.87, tone, paperH),
    tint: at(0.94, tone, paperH),
    dark: { paper: dark.paper, ink: dark.ink, accent: dark.accent },
  };
  return solvePalette(raw, "light");
}

export function checkPairing(p: Pairing, fontsDir: string): Problem[] {
  const out: Problem[] = [];
  const where = `pairings/${p.name}.yaml`;
  for (const f of p.faces) {
    if (!existsSync(join(fontsDir, f.file))) out.push({ where, level: "error", message: `no font file ${f.file} in static/fonts/` });
  }
  for (const f of p.preload) {
    if (!p.faces.some((x) => x.file === f)) out.push({ where, level: "error", message: `preload names ${f}, which is not one of the faces` });
  }
  // A weight with no face to draw it is faked by the browser, or rounded to
  // the nearest face, and the page looks wrong in a way that is hard to see.
  if (p.faces.length === 0) return out;
  const families = new Set(p.faces.map((f) => f.family));
  const first = (names: string[]) => names.find((n) => families.has(n));
  const uses: [string, number, "normal" | "italic"][] = [
    ["body", p.weight.body, "normal"],
    ["body", p.weight.strong, "normal"],
    ["display", p.weight.heading, "normal"],
    ["display", p.weight.display, "normal"],
  ];
  if (p.italic === "face") uses.push(["body", p.weight.body, "italic"]);
  for (const [role, w, style] of uses) {
    const fam = first(role === "body" ? p.body : p.display);
    if (!fam) {
      out.push({ where, level: "warning", message: `the ${role} font has no face here, so the reader's own fonts are used` });
      continue;
    }
    // A slant axis stands in for an italic.
    const ok = p.faces.some((f) => f.family === fam && (f.style === style || (style === "italic" && f.style === "oblique")) && f.weight[0] <= w && w <= f.weight[1]);
    if (!ok) out.push({ where, level: style === "italic" ? "warning" : "error", message: `${fam} has no ${style} face at weight ${w}; the browser would fake it` });
  }
  if (!p.preload.length) out.push({ where, level: "warning", message: `nothing is preloaded, so the first screen may draw in a fallback font` });
  return out;
}

export function checkScale(s: Scale): Problem[] {
  const out: Problem[] = [];
  const where = `scales/${s.name}.yaml`;
  if (s.body[0] < 16) out.push({ where, level: "warning", message: `body text under 16px on a phone is hard to read` });
  if (s.screen[0] >= s.screen[1]) out.push({ where, level: "error", message: `screen should go from the smallest to the largest` });
  if (s.steps[0] > -1 || s.steps[1] < 4) out.push({ where, level: "error", message: `steps should run from -1 to at least 4; the parts use all of them` });
  return out;
}

// The CSS a catalog's parts and page are written in may read slots and its
// own local variables, and never a literal color, font or weight: those
// belong to themes.
// `also`: custom properties set elsewhere, such as in a part's HTML
// (style="--angle: 40deg"), which are the part's own, not slots.
// Elements a Markdown writer makes. A skin's rule for one reaches every
// part that draws the same element unless it is scoped to the prose
// (:where(.flow, .prose) > …) or names the part.
const PROSE_ELEMENTS = new Set(["h1", "h2", "h3", "h4", "h5", "h6", "p", "ul", "ol", "li", "blockquote", "table", "thead", "tbody", "tr", "th", "td", "pre", "img", "hr", "figure", "figcaption"]);

// Splits at commas, or at combinators, outside parentheses.
function splitTop(s: string, at: RegExp): string[] {
  const parts: string[] = [];
  let depth = 0, cur = "";
  for (const ch of s) {
    if (ch === "(") depth++;
    else if (ch === ")") depth--;
    if (depth === 0 && at.test(ch)) { parts.push(cur); cur = ""; continue; }
    cur += ch;
  }
  return parts.concat(cur).map((p) => p.trim()).filter(Boolean);
}

// Each rule's selectors with the line it starts on, from CSS whose comments
// are already blanked. At-rules that hold rules (@media) are walked into.
function selectors(css: string): { line: number; selector: string }[] {
  const out: { line: number; selector: string }[] = [];
  let prelude = "", start = 0, line = 1, skip = 0;
  for (const ch of css) {
    if (ch === "\n") line++;
    if (skip) {
      if (ch === "{") skip++;
      else if (ch === "}") skip--;
      continue;
    }
    if (ch === "{") {
      const p = prelude.trim();
      prelude = "";
      if (p.startsWith("@")) continue;
      for (const sel of splitTop(p, /,/)) out.push({ line: start, selector: sel });
      skip = 1;
    } else if (ch === "}" || ch === ";") prelude = "";
    else {
      if (!prelude.trim() && /\S/.test(ch)) start = line;
      prelude += ch;
    }
  }
  return out;
}

// An SVG ornament in a site's own theme: a mask filled with a slot, so it
// follows the palette and the dark band. Its picture is a data address, at
// most this long, that reaches nothing.
export const MASK_CAP = 4096;

// Why a mask's data address is refused, or undefined when it may stay.
export function maskProblem(address: string): string | undefined {
  const m = /^data:image\/svg\+xml(;(?:utf8|charset=utf-8))?,([\s\S]*)$/i.exec(address);
  if (!m) return "a mask's picture is a data:image/svg+xml address, not base64";
  if (address.length > MASK_CAP) return `an SVG mask over ${MASK_CAP} characters`;
  let svg: string;
  try {
    svg = decodeURIComponent(m[2]!);
  } catch {
    svg = m[2]!;
  }
  const bad = ["<image", "<script", "href", "url("].find((w) => svg.toLowerCase().includes(w));
  return bad ? `an SVG mask holding ${bad.replace(/^</, "")}` : undefined;
}

// The CSS with each mask's SVG data address blanked, keeping lines and
// columns: the colors that draw a mask's shape are not the page's. One that
// may not stay is blanked too, and said instead.
function withoutMasks(css: string, path: string, out: Problem[]): string {
  let text = css;
  const re = /url\(\s*("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')\s*\)/g;
  for (const m of [...css.matchAll(re)]) {
    const address = m[1]!.slice(1, -1);
    if (!/^data:image\/svg\+xml/i.test(address)) continue;
    // The property the address is the value of: back to the last ; { or }.
    const before = text.slice(0, m.index);
    const from = Math.max(before.lastIndexOf(";"), before.lastIndexOf("{"), before.lastIndexOf("}")) + 1;
    const property = /^\s*([a-z-]+)\s*:/i.exec(before.slice(from))?.[1]?.toLowerCase();
    if (!property || !["mask", "mask-image", "-webkit-mask", "-webkit-mask-image"].includes(property)) continue;
    const problem = maskProblem(address);
    if (problem) out.push({ where: `${path}:${css.slice(0, m.index).split("\n").length}`, level: "error", message: problem });
    text = text.slice(0, m.index) + m[0].replace(/[^\n]/g, " ") + text.slice(m.index + m[0].length);
  }
  return text;
}

// A site's own theme may name its writer's pictures, served from
// /theme-assets/<slug>/: only a file in that theme's assets/ folder, a
// picture, no larger than ASSET_CAP, the path never leaving the folder.
export const ASSET_CAP = 512 * 1024;
export function assetProblem(address: string, assets: { slug: string; dir: string }): string | undefined {
  const prefix = `/theme-assets/${assets.slug}/`;
  if (!address.startsWith(prefix)) return "an asset of another theme; name one in this theme's assets/";
  const rel = address.slice(prefix.length);
  if (!rel || rel.split("/").some((p) => p === "" || p === "." || p === "..") || /[\\?#%]/.test(rel)) return "an asset path that leaves the theme's assets/";
  if (!/\.(svg|png|jpe?g|webp)$/i.test(rel)) return "an asset that is not SVG, PNG, JPEG or WebP";
  const file = join(assets.dir, rel);
  let size: number;
  try {
    const real = realpathSync(file);
    if (!real.startsWith(realpathSync(assets.dir) + sep)) return "an asset path that leaves the theme's assets/";
    const st = statSync(real);
    if (!st.isFile()) return `no ${rel} in the theme's assets/`;
    size = st.size;
  } catch {
    return `no ${rel} in the theme's assets/`;
  }
  if (size > ASSET_CAP) return `an asset over ${ASSET_CAP / 1024} KB`;
  return undefined;
}

function withoutAssets(css: string, path: string, out: Problem[], assets: { slug: string; dir: string }): string {
  let text = css;
  const re = /url\(\s*(?:"([^"\n]*)"|'([^'\n]*)'|([^)\s"']+))\s*\)/g;
  for (const m of [...css.matchAll(re)]) {
    const address = m[1] ?? m[2] ?? m[3] ?? "";
    if (!address.startsWith("/theme-assets/")) continue;
    // Said once: a refused asset is not also "fetches from a url".
    const problem = assetProblem(address, assets);
    if (problem) out.push({ where: `${path}:${css.slice(0, m.index).split("\n").length}`, level: "error", message: problem });
    text = text.slice(0, m.index) + m[0].replace(/[^\n]/g, " ") + text.slice(m.index + m[0].length);
  }
  return text;
}

// `masks`: a site's own theme may draw ornaments as SVG masks (withoutMasks);
// the catalog's CSS may not. `assets`: it may name its own pictures.
export function lint(cat: Catalog, files: Record<string, string>, also: Iterable<string> = [], opts: { masks?: boolean; assets?: { slug: string; dir: string } } = {}): Problem[] {
  const out: Problem[] = [];
  const slots = new Set(cat.slots);
  for (const [path, css] of Object.entries(files)) {
    const local = new Set([...css.matchAll(/(--[a-z0-9-]+)\s*:/g)].map((m) => m[1]!.slice(2)).concat([...also]));
    // Comments are blanked whole, over as many lines as they run, keeping
    // the line numbers: "a solid black band" in one is not a color.
    // Strings are matched too, so a "/*" inside one starts no comment.
    const uncommented = css.replace(/"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|\/\*[\s\S]*?\*\//g, (m) => (m.startsWith("/*") ? m.replace(/[^\n]/g, " ") : m));
    const masked = opts.masks ? withoutMasks(uncommented, path, out) : uncommented;
    const blanked = opts.assets ? withoutAssets(masked, path, out, opts.assets) : masked;
    const lines = blanked.split("\n");
    // A skin, or a slice of a site's own theme's skin.
    if (/(^|\/)(assets\/css\/skins|slices)\//.test(path)) {
      const bare = blanked.replace(/"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'/g, (m) => m[0] + " ".repeat(m.length - 2) + m[0]);
      for (const { line, selector } of selectors(bare)) {
        if (/[.#[]/.test(selector)) continue;
        const last = splitTop(selector, /[\s>+~]/).at(-1) ?? "";
        const element = last.split(":")[0]!.toLowerCase();
        if (PROSE_ELEMENTS.has(element)) out.push({ where: `${path}:${line}`, level: "error", message: `a bare ${element}; scope it to the prose or name the part` });
      }
    }
    lines.forEach((line, i) => {
      const where = `${path}:${i + 1}`;
      const code = line.replace(/\/\*.*?\*\//g, "");
      for (const m of code.matchAll(/var\(--([a-z0-9-]+)/g)) {
        if (!slots.has(m[1]!) && !local.has(m[1]!)) out.push({ where, level: "error", message: `--${m[1]} is not a slot in catalog.yaml` });
      }
      // Nothing fetched from elsewhere: pictures and fonts come with the
      // catalog, and a drafted skin may not reach back to its site.
      if (/\burl\(|@import\b/i.test(code)) out.push({ where, level: "error", message: `fetches from a url; the catalog brings its own files` });
      if (/#[0-9a-f]{3,8}\b|\b(rgba?|hsla?|oklch|oklab)\(|\b(white|black)\b(?!-)/i.test(code)) {
        out.push({ where, level: "error", message: `a literal color; use a slot` });
      }
      if (/font-weight:\s*\d/.test(code)) out.push({ where, level: "error", message: `a literal font weight; use a weight slot` });
      if (/font-family:(?!\s*(var\(|inherit))/.test(code)) out.push({ where, level: "error", message: `a literal font; use a font slot` });
    });
  }
  return out;
}

export function check(cat: Catalog): Problem[] {
  const out: Problem[] = [];
  for (const [name, t] of Object.entries(cat.themes)) {
    const where = `themes.yaml ${name}`;
    if (!cat.palettes[t.palette]) out.push({ where, level: "error", message: `no palette "${t.palette}" in themes/palettes/` });
    if (!cat.pairings[t.pairing]) out.push({ where, level: "error", message: `no pairing "${t.pairing}" in themes/pairings/` });
    if (!cat.scales[t.scale]) out.push({ where, level: "error", message: `no scale "${t.scale}" in themes/scales/` });
    if (t.skin && !existsSync(join(cat.dir, "assets/css/skins", `${t.skin}.css`))) {
      out.push({ where, level: "error", message: `no skin "${t.skin}" in assets/css/skins/` });
    }
  }
  for (const [name, a] of Object.entries(cat.aliases)) {
    const where = `theme-aliases.yaml ${name}`;
    if (cat.themes[name]) out.push({ where, level: "error", message: `"${name}" is a theme too` });
    if (!cat.themes[a.theme]) out.push({ where, level: "error", message: `no theme "${a.theme}" in themes.yaml` });
    if (a.palette && !cat.palettes[a.palette]) out.push({ where, level: "error", message: `no palette "${a.palette}" in themes/palettes/` });
  }
  for (const p of Object.values(cat.palettes)) {
    out.push(...checkPalette(p));
    if (!p.twin) continue;
    const twin = cat.palettes[p.twin], where = `palettes/${p.name}.yaml`;
    if (!twin) out.push({ where, level: "error", message: `no palette "${p.twin}" in themes/palettes/ for its twin` });
    else if (twin.scheme !== "light") out.push({ where, level: "error", message: `its twin ${p.twin} is not a light palette` });
  }
  for (const p of Object.values(cat.pairings)) out.push(...checkPairing(p, join(cat.dir, "static/fonts")));
  for (const s of Object.values(cat.scales)) out.push(...checkScale(s));

  // Together, one of each kind fills every slot, and nothing else.
  const defined = (css: string) => new Set([...css.matchAll(/^\s*--([a-z0-9-]+):/gm)].map((m) => m[1]!));
  const one = <T>(r: Record<string, T>) => Object.values(r)[0];
  const [pal, pai, sca] = [one(cat.palettes), one(cat.pairings), one(cat.scales)];
  if (pal && pai && sca) {
    const filled = new Set([...defined(paletteCss(pal)), ...defined(pairingCss(pai)), ...defined(scaleCss(sca))]);
    for (const s of cat.slots) if (!filled.has(s)) out.push({ where: "catalog.yaml", level: "error", message: `no piece fills the slot "${s}"` });
    for (const s of filled) if (!cat.slots.includes(s)) out.push({ where: "catalog.yaml", level: "error", message: `"${s}" is filled by a theme but is not listed in slots` });
  }

  // Every part that holds writing must carry a starter `body`.
  const parsed = parseCatalog(readFileSync(join(cat.dir, "catalog.yaml"), "utf8"));
  for (const [partName, part] of Object.entries(parsed.parts)) {
    if (!part.empty && part.children && !part.body) {
      out.push({ where: "catalog.yaml", level: "error", message: `${partName} holds writing and has no body` });
    }
  }

  const cssDir = join(cat.dir, "assets/css");
  const shared: Record<string, string> = { "assets/css/base.css": readFileSync(join(cssDir, "base.css"), "utf8") };
  for (const f of readdirSync(join(cssDir, "parts")).sort()) shared[`assets/css/parts/${f}`] = readFileSync(join(cssDir, "parts", f), "utf8");
  const skins = join(cssDir, "skins");
  for (const f of existsSync(skins) ? readdirSync(skins).sort() : []) shared[`assets/css/skins/${f}`] = readFileSync(join(skins, f), "utf8");
  out.push(...lint(cat, shared));

  for (const [path, css] of Object.entries(outputs(cat))) {
    const file = join(cat.dir, path);
    if (!existsSync(file) || readFileSync(file, "utf8") !== css) {
      out.push({ where: path, level: "error", message: `out of date; run bun scripts/theme.ts build` });
    }
  }
  return out;
}

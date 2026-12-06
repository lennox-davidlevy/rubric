// The site's theme, chosen in rubric.md with one line: `::: theme paper`, and
// a piece swapped with `palette=`, `pairing=` or `scale=`. It is chosen from a
// list in the editor, by looking; words after `theme` (`::: theme warm and
// bookish`) only put that list in order. The line has no body and no closing
// `:::`.

import type { Diagnostic } from "./diagnostic.ts";
import type { ThemeAlias, ThemeNames } from "./catalog.ts";

export const THEME = "theme";
export const PIECES = ["palette", "pairing", "scale"] as const;
export type Piece = (typeof PIECES)[number];

export interface ThemeChoice {
  // The combination, from themes.yaml. Left out, the site's own (hugo.toml).
  name?: string;
  palette?: string;
  pairing?: string;
  scale?: string;
}

export interface ThemeLine {
  choice: ThemeChoice;
  // Words in place of a name, to order the list by.
  words?: string;
}

// A choice with an old name (theme-aliases.yaml) read as its theme, starting
// in the alias's palette; a palette given in the choice still wins.
export function resolveTheme(choice: ThemeChoice, aliases: Record<string, ThemeAlias> | undefined): ThemeChoice {
  const alias = choice.name !== undefined && aliases && Object.hasOwn(aliases, choice.name) ? aliases[choice.name]! : undefined;
  if (!alias) return choice;
  return { ...choice, name: alias.theme, ...(choice.palette === undefined && alias.palette ? { palette: alias.palette } : {}) };
}

const named = (themes: ThemeNames, name: string) => themes.themes.includes(name) || (!!themes.aliases && Object.hasOwn(themes.aliases, name));

// Whether a line's text (after the colons) is a theme line: it starts with
// the word `theme`, alone or followed by a space.
export function isThemeLine(text: string, themes: ThemeNames | undefined): boolean {
  return themes !== undefined && /^theme(\s|$)/.test(text);
}

// `text` starts at column `col` of line `line`.
export function parseThemeLine(text: string, col: number, line: number, themes: ThemeNames): { theme: ThemeLine; problems: Diagnostic[] } {
  const choice: ThemeChoice = {};
  const problems: Diagnostic[] = [];
  const words: string[] = [];
  for (const m of text.slice(THEME.length).matchAll(/\S+/g)) {
    const token = m[0];
    const start = col + THEME.length + m.index;
    const at = { line, start, end: start + token.length };
    const eq = token.indexOf("=");
    // A piece's name without its "=" yet, after a theme's name, is that
    // setting being typed; among words (`large scale editorial`) it's a word.
    const typing = eq < 0 && (PIECES as readonly string[]).includes(token) && words.length === 1 && named(themes, words[0]!);
    if (eq < 0 && !typing) {
      words.push(token);
      continue;
    }
    const key = eq < 0 ? token : token.slice(0, eq), value = eq < 0 ? "" : token.slice(eq + 1);
    if (!(PIECES as readonly string[]).includes(key)) {
      problems.push({ ...at, code: "unknown-setting", message: `Theme takes ${PIECES.join(", ")}` });
    } else if (choice[key as Piece] !== undefined) {
      problems.push({ ...at, code: "duplicate-setting", message: `${key} given twice` });
    } else if (!themes[key as Piece].includes(value)) {
      problems.push({ ...at, code: "value-not-allowed", message: value === "" ? `Missing ${key}` : `Unknown ${key} "${value}"` });
    } else {
      choice[key as Piece] = value;
    }
  }
  const said = words.join(" ");
  if (words.length === 1 && named(themes, said)) return { theme: { choice: resolveTheme({ name: said, ...choice }, themes.aliases) }, problems };
  return { theme: { choice, ...(said ? { words: said } : {}) }, problems };
}

export function formatThemeLine(choice: ThemeChoice): string {
  return [THEME, choice.name, ...PIECES.filter((p) => choice[p]).map((p) => `${p}=${choice[p]}`)].filter(Boolean).join(" ");
}

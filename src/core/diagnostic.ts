// Lines and columns are 0-based, as in the language-server protocol.
// Everything Rubric reports is a warning: nothing it finds blocks the writer.

export type Code =
  | "unknown-part"
  | "unfinished-part"
  | "unfinished-setting"
  | "unknown-setting"
  | "duplicate-setting"
  | "value-not-allowed"
  | "unclosed-block"
  | "stray-closer"
  | "no-children"
  // A frame part (header, footer…) in a page, or a part for the writing in
  // rubric.md: each is chosen in its own place.
  | "wrong-place"
  // A part or setting another skin adds: kept, not drawn, never an error.
  | "other-skin"
  // A variant the site no longer has (removed, or never made): the line
  // draws as its part, and keeps the setting.
  | "gone-variant"
  // An altered picture (`media=`) the site no longer has in static/media/:
  // the figure draws its own picture.
  | "gone-media"
  // A `::: theme` line with no theme chosen yet: the list opens on it.
  | "theme-unpicked"
  // A second `::: theme` line in rubric.md; the first is the one used.
  | "second-theme"
  // Front matter that does not parse, as while a line of it is half typed.
  | "bad-front-matter"
  // A name in front matter `hide` that is no frame part in the catalog.
  | "unknown-hide"
  // A word in a frame part's `on=` that is no kind of page (home, pages,
  // posts), or one the part may not show on.
  | "unknown-scope"
  // Workspace diagnostics: drafting lines, missing files/settings, and Jev answers.
  | "new-part"
  | "drafting"
  | "draft-ready"
  | "draft-failed"
  // A figure whose picture is being altered, ready to keep, or failed (Alter image…).
  | "altering"
  | "alter-ready"
  | "alter-failed"
  | "missing-file"
  // A site address (`/about/`) the site has no page or file at.
  | "broken-link"
  // A link to a page that is still a draft, from one that will be published.
  | "draft-link"
  // An address with no scheme that names another site (`dumbbunny.io`).
  | "bare-domain"
  | "needs-setting"
  | "jev-error"
  | "left-at-default"
  | "beyond-part"
  | "nothing-fits"
  | "unsettled";

export interface Diagnostic {
  line: number;
  start: number;
  end: number;
  code: Code;
  message: string;
}

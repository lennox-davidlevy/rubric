// Everything the language server does, with no protocol in it: the document
// flow from lsp.md, ghost text, completion and hover. main.ts wires it to the
// editor. Works from the text the editor holds, never from the saved file, and
// only ever writes content/, .rubric/ and nothing the writer edits.

import { randomUUID } from "node:crypto";
import { existsSync, readFileSync, statSync, unlinkSync } from "node:fs";
import { appendFile, copyFile, mkdir, readFile, readdir, rename, rm, unlink, writeFile } from "node:fs/promises";
import { join, relative } from "node:path";
import { pathToFileURL } from "node:url";
import {
  applyRefine, atPlace, Cache, isPlain, resolveAlias, splitRefine, SCOPE, scopeAllowed, scopeDefault, scopeOf, scopeValue, scopeWords, fixesFor, frontMatterProblem, liveContent, settingsOf, formatPlain, frame, FRAME_PAGE, framePage, parsePlain, preprocess, refineWords, scan, lines as splitLines,
  formatThemeLine, PIECES, THEME, THRESHOLDS, writeWhole, MEDIA, MEDIA_PART, type Fix, type Piece, drawnForm, partOrVariant, PLAIN, VARIANT, variantOf, type DrawAs,
  headerLines, linkProblems, makeRoutes, type RoutePage, type Routes,
  type Catalog, type Code, type Diagnostic, type Directive, type PlainForm, type Refine, type Entry, type JevErrorKind, type PageKind, type Part, type Place, type Refined, type Resolution, type Resolve, type Setting, type ThemeChoice,
} from "../core/index.ts";
import { builtInUndrawable, catalogFiles, changeable, DRAFT_INDEX, frameChangeable, DRAFT_LOGS, draftKey, DRAFTS, keepLocal, keepTake, makeGlobal, ownKey, putAway, readDrafts, setEverywhere, shownTake, takesFor, variantKey, variantsOf, wrapperHtml, writeHugoTree, type DraftState } from "../parts.ts";
import { backfillWebm } from "../media.ts";
import { openSite, pageKind, pagePath, type Site } from "../site.ts";
import { adoptTheme, DRAFT_THEME, removeTheme, siteThemeFiles, withThemeLine } from "../site-themes.ts";
import { Studio } from "./studio.ts";
import type { Ref, RefTools } from "./references.ts";
import type { FontFetch } from "./fonts.ts";
import { LOG, newDraft, runDraft, saveState, type Harness } from "./draft.ts";
import { ALTER_MODES, Alterations, previewKey, type AlterMode, type AlterOptions, type AlterView, type FigurePicture } from "./alter.ts";
import { brief as shortDrafter, type Drafter, type HarnessName, type Mode, type DrafterNote } from "./harness.ts";
import { themeList, type SiteThemeList, type ThemeList, type ThemeRanker } from "./themes.ts";
import { removeSample, SAMPLE_URL, writeSample } from "./sample.ts";
import { libraryList, partUses, PREVIEW_URL, removePreview, writePreview, type LibraryEntry } from "./library.ts";
import { fileExists, isSiteAddress, pictures } from "./files.ts";
import { editSiteFrame, keepFrameText, readSiteFrame, type FrameEditRequest, type SiteFrame } from "./frame.ts";
import { listSitePages, pageUrl, type SitePages } from "./pages.ts";
import { readRoutePages, routeOptions, routePage, staticFile } from "./routes.ts";

export type Resolver = (directive: string, page: PageKind) => Promise<{ resolution: Resolution; model: string }>;

// The second pass: words after a pinned part's ":", asked only about that part.
export type Refiner = (words: string, part: string, page: PageKind) => Promise<{ refined?: Refined; error?: string; errorKind?: JevErrorKind; model: string }>;

export type Severity = "warning" | "information" | "hint";
export interface NoteFix {
  title: string;
  range: { start: { line: number; character: number }; end: { line: number; character: number } };
  newText: string;
}

export interface Note extends Diagnostic {
  code: Code;
  severity: Severity;
  // For the editor to draw: a `new:` line's draft state, a `jev-error` kind, or a one-edit fix.
  data?: {
    status?: string; name?: string; by?: string; started?: number; shown?: string;
    take?: number; takes?: number; earlier?: number; close?: number; of?: string; variant?: true;
    noTool?: true; kind?: JevErrorKind; fix?: NoteFix;
  };
}

export interface Ghost {
  // Inserted at the end of the line, which is where it is shown.
  text: string;
  line: number;
  character: number;
  // The line as it should read once accepted: the editor replaces the whole
  // line with it. Accepting puts the part in place of the words, which have
  // done their job; the ghost text only shows what is picked.
  replace?: string;
  // A closing ":::" the editor takes away on accepting: the block's, when the
  // part picked takes nothing inside.
  drop?: number;
  // Accepting asks for a new part to be drafted: the line becomes a `new:`
  // line, and the editor then asks the server to start.
  build?: true;
  // Accepting leaves the line as it is and opens the part's menu, where
  // Change… starts with the words after its ":".
  change?: true;
}

// What the editor shows and does for a `::: new:` line.
// How long a `new:` line's menu waits for Jev to say what is near its words.
const NEAR_WAIT_MS = 700;
// How long a finished draft's record waits for what Jev says its words ask for.
const TRAITS_WAIT_MS = 1000;

export interface DraftView {
  words: string;
  // The newest draft for these words, if there is one.
  status?: DraftState["status"];
  name?: string;
  message?: string;
  // A finished draft drawn in the preview while another is being made.
  shown?: string;
  // The newest draft's log, a path, to follow what it does.
  log?: string;
  // Which take is on screen, from 1, of how many finished ones.
  take?: number;
  takes?: number;
  // When there are several: each take, oldest first, so take 1 is the
  // first; when it was finished, what drafted it, and what a reroll asked
  // it to change. `original` is the site's part as it was kept.
  list?: { at: number; by?: string; change?: string; original?: true }[];
  // Finished takes for these words the writer cancelled before, which can
  // be brought back instead of drafting again.
  earlier?: number;
  // Before anything is drafted: parts the writer already has that are near
  // the words, their own first, to look at in the preview and use instead.
  near?: { name: string; description: string; own: boolean }[];
  // On a line of the site's own part: its name, whose takes these are, and
  // how many other blocks on the site's pages use it.
  of?: string;
  uses?: { blocks: number; pages: number };
  // `of` is the catalog's part (`catalog`), which changes only into a
  // variant; or a variant of a part: the part, the variant's own name,
  // whether every line of the part that sets none draws it, and whether the
  // part is the catalog's.
  catalog?: true;
  variant?: { of: string; name: string; everywhere?: true; catalog?: true };
  // The takes are of a new variant of this part, for the words after the
  // line's ":", which stay there until it is kept or the writer goes back.
  newVariant?: string;
  // Words after ":" on that line, the change a reroll asks for, and the
  // column of the ":", where the line is cut once the reroll starts.
  change?: { words: string; colon: number };
  // A `new:` line's take on screen: its settings, to judge it by before
  // keeping it.
  settings?: PartSetting[];
  // The writer's default drafter, in a few words, for the menu, and the
  // tool that runs it as the writer reads it.
  drafter?: string;
  drafterTool?: string;
  // The same in parts, for the app's note: tool, model, effort and the
  // model's efforts least first; or the stand-in, which has none of them.
  drafterNote?: DrafterNote | { standIn: true };
  // True when no drafting tool is installed.
  noTool?: true;
}

function jevErrorKind(message: string, kind?: JevErrorKind): JevErrorKind {
  if (kind) return kind;
  if (message.includes("TYPESAFE_API_KEY is not set")) return "missing";
  if (/\b401\b|\b403\b|refused the key/i.test(message)) return "refused";
  return "unreachable";
}

function jevErrorMessage(error: { message: string; kind: JevErrorKind }): string {
  if (error.kind === "refused") return "Jev refused the key";
  if (error.kind === "missing") return error.message;
  return `could not reach Jev: ${error.message.replace(/^could not reach Jev: /, "")}`;
}

// What the editor puts in place of the `new:` line once the writer chose.
export interface DraftDone {
  replace?: string;
  // The block's closer, which goes when the part takes nothing inside.
  drop?: number;
  // A kept part's name and its settings with their values, for the editor
  // to say what the part can do now that it is one.
  part?: { name: string; settings: { name: string; values: string[] }[] };
  error?: string;
  version?: number;
  // A site's part removed: where its files went.
  removed?: string;
  // The whole document's new text, in place of `replace`: a frame part kept
  // in rubric.md takes the place of the block it stands for.
  text?: string;
}

export interface Completion {
  label: string;
  detail: string;
  kind: "part" | "setting" | "value" | "file";
  // Replaces [start, end) on the line.
  start: number;
  end: number;
  newText: string;
  // What the editor matches the typed text against, when not newText.
  filterText?: string;
}

// A Markdown picture up to the cursor, with its address so far: ![alt](/ima
const PICTURE_BEFORE = /!\[[^\]]*\]\(\s*<?([^)\s>]*)$/;
const PICTURES = /!\[[^\]]*\]\(\s*<?([^)\s>]+)/g;
// A file's address alone on a line in a block, as a PDF, video or audio part
// takes it: /files/route.pdf. One with no extension is a page's.
const BARE_FILE = /^\s*(\/[^\s/][^\s]*\.[A-Za-z0-9]+)\s*$/;

// A block with nothing in it yet, and what its part starts with: the
// opening line, the closer, and the starter's lines.
export interface Starter {
  line: number;
  close: number;
  // The opening line as it was, so the editor never fills another block
  // that has moved into its place.
  opener: string;
  part: string;
  body: string[];
}

// A line placing one of the site's own parts, which the accept key can
// redraft, keep or remove; and how many takes it has on screen.
export interface OwnLine {
  line: number;
  opener: string;
  part: string;
  takes?: number;
  catalog?: true;
  // The variant of the part the line draws, by its own name.
  variant?: string;
  // A catalog part that can't have variants.
  fixed?: true;
}

interface Doc {
  text: string;
  rel: string;
  page: PageKind;
  version?: number;
  // The line the last edit was on, which is asked about only after a pause.
  editing?: number;
  // The pick the writer has moved to with the next-pick key, drawn in place
  // of the first until they accept it, change the line or stop looking.
  chosen?: { words: string; plain: string };
  // Words whose `new:` line the writer cancelled: nothing is offered or
  // drawn for them until no line holds them any more.
  cancelled?: Set<string>;
}

export interface Options {
  // The longest the writer pauses on a words line before it is sent to Jev.
  // Leaving the line, Esc, or the accept key with nothing shown sends it at
  // once (askNow). Once the server has seen enough of the writer's typing,
  // the pause is fitted to it: a quarter again the gap the writer leaves
  // between keys nine times in ten, never under minIdleMs.
  idleMs?: number;
  minIdleMs?: number;
  // Each edit to a words line, for `rubric watch` to have logged, so the pause can
  // be tuned on real typing (scripts/pause.ts).
  onEdit?: (edit: { t: number; line: number; words: string; pause: number }) => void;
  // How long a ghost text request waits for an answer before giving up.
  waitMs?: number;
  // How long after the last change the page is drawn to content/, so a burst
  // of keystrokes is one write. Hugo and the browser add about 215 ms after
  // the write. This was 300 ms while a stale preview was blamed on drawing
  // too often; the real cause was Hugo's dev server answering a reload with
  // 304 when two builds fell in the same second, fixed by the site's no-store
  // header (testing/hugo.toml).
  drawMs?: number;
  // Asks the second pass; without one, words after a ":" are never asked.
  refiner?: Refiner;
  // The site was opened again, from hugo.toml or rubric.md's theme line: its
  // skin may bring other parts, which the editor needs to know about.
  onReload?: (site: Site) => void;
  // Drafts a new part: Claude Code in the server, the stub in tests.
  harness?: Harness;
  // A draft started or finished, for the editor to say so.
  onDraft?: (state: DraftState) => void;
  // A page's empty blocks and their parts' starters, whenever they change,
  // so the editor can show what the preview shows faded, and fill it in.
  onStarters?: (file: string, starters: Starter[], own: OwnLine[]) => void;
  // A page's text was drawn into content/, with its count of lines, and
  // whether the file Hugo reads changed: the live preview's cursor waits
  // for a page drawn from as many lines as its own text has.
  onWrote?: (rel: string, lines: number, changed: boolean) => void;
  // Which tool and model draft, recorded with each draft.
  // The drafter, the writer's default or the one chosen for a draft, in
  // full, for the record, and in a few words, for the menu ("sonnet, low"),
  // plus the resolved drafter so the draft keeps it if the default changes.
  drafter?: (use?: Drafter) => { full: string; short: string; tool?: string; note?: DrafterNote | { standIn: true }; drafter?: Drafter } | undefined;
  // Whether any drafting tool is installed and available to draft new parts.
  hasDrafter?: () => boolean;
  // How drafts are asked for, when each starts: with tools unless "fast",
  // one turn with the files in the reply; by the drafter, whose tool may
  // draft one way only.
  mode?: (use?: Drafter) => Mode;
  // What a request for a new part needs, asked of Jev beside its first
  // draft, for the record only.
  traits?: (words: string) => Promise<Record<string, number>>;
  // How a figure's picture is altered (alter.ts), and when a take of one
  // started, finished or went away.
  alter?: AlterOptions;
  onAlter?: () => void;
  // The Theme Studio (studio.ts): its drafter, how references and fonts are
  // had, and when its state changed.
  studio?: { harness: Harness; refTools: RefTools | "stub"; fontFetch?: FontFetch; onChange?: () => void };
}

// Only shown, before the pick in the ghost text: accepting replaces the words.
const ARROW = " -> ";

export class Workspace {
  // Replaced by reload() when hugo.toml changes, as when the theme does.
  site: Site;
  #cache: Cache;
  #resolver: Resolver;
  #publish: (file: string, notes: Note[], version?: number) => void;
  #docs = new Map<string, Doc>();
  #written = new Map<string, string>();
  #inflight = new Map<string, Promise<void>>();
  #errors = new Map<string, { message: string; kind: JevErrorKind }>();
  #timers = new Map<string, ReturnType<typeof setTimeout>>();
  #draws = new Map<string, ReturnType<typeof setTimeout>>();
  #idleMs: number;
  #minIdleMs: number;
  #onEdit: Options["onEdit"];
  // The writer's recent gaps between keys on a words line, and the last edit.
  #gaps: number[] = [];
  #lastEdit: { file: string; line: number; t: number } | undefined;
  #waitMs: number;
  #drawMs: number;
  #refiner: Refiner | undefined;
  #onReload: Options["onReload"];
  #harness: Harness | undefined;
  #onDraft: Options["onDraft"];
  #onStarters: Options["onStarters"];
  #onWrote: Options["onWrote"];
  #starters = new Map<string, string>();
  #drafter: Options["drafter"];
  #hasDrafter: Options["hasDrafter"];
  #mode: Options["mode"];
  #traits: Options["traits"];
  #onAlter: Options["onAlter"];
  // The takes of figures' pictures being altered.
  alter: Alterations;
  // The theme being made in the Theme Studio, if any.
  #studio: Studio | undefined;
  // Every draft on disk, by id, and the runs in flight, by words.
  #drafts = new Map<string, DraftState>();
  #running = new Map<string, { id: string; stop: AbortController; started: Promise<void>; done: Promise<void> }>();
  // The site's pages for the link check, by uri, and the table made from
  // them: read once, then kept until a page is added, removed, opened,
  // closed or has its front matter changed, so typing reads no file.
  #routeFiles: Map<string, RoutePage> | undefined;
  #routeTable: Routes | undefined;
  #routeGen = 0;
  #fronts = new Map<string, string>();
  // This server's list of open pages in .rubric/open/, for the others.
  #claim = `${process.pid}-${randomUUID().slice(0, 8)}.json`;

  constructor(site: Site, cache: Cache, resolver: Resolver, publish: (file: string, notes: Note[], version?: number) => void, opts: Options = {}) {
    this.site = site;
    this.#cache = cache;
    this.#resolver = resolver;
    this.#publish = publish;
    this.#idleMs = opts.idleMs ?? 600;
    this.#minIdleMs = Math.min(opts.minIdleMs ?? 300, this.#idleMs);
    this.#onEdit = opts.onEdit;
    this.#waitMs = opts.waitMs ?? 5000;
    this.#drawMs = opts.drawMs ?? 100;
    this.#refiner = opts.refiner;
    this.#onReload = opts.onReload;
    this.#harness = opts.harness;
    this.#onDraft = opts.onDraft;
    this.#onStarters = opts.onStarters;
    this.#onWrote = opts.onWrote;
    this.#drafter = opts.drafter;
    this.#hasDrafter = opts.hasDrafter;
    this.#mode = opts.mode;
    this.#traits = opts.traits;
    this.#onAlter = opts.onAlter;
    this.alter = new Alterations(site.root, { ...opts.alter, onChange: () => void this.#altered() });
    // Kept videos from before the VP9 copy get one, then the pages draw it.
    void backfillWebm(site.root).then(async (made) => { if (made.length > 0) await this.#altered(); });
    const studio = opts.studio;
    if (studio) {
      this.#studio = new Studio({
        site: () => this.site,
        harness: studio.harness,
        drafter: (use) => this.#drafter?.(use)?.drafter,
        mode: (use) => this.#mode?.(use) ?? "fast",
        refTools: studio.refTools,
        ...(studio.fontFetch ? { fontFetch: studio.fontFetch } : {}),
        changed: () => studio.onChange?.(),
        show: async (take) => {
          await this.#tree(true);
          await this.previewTheme(take ? { name: DRAFT_THEME } : undefined);
        },
      });
    }
    // A draft left half made by a server that stopped will never finish.
    for (const d of readDrafts(site.root)) {
      this.#drafts.set(d.id, d.status === "drafting" ? { ...d, status: "failed", message: "the editor closed while it was being drafted" } : d);
    }
  }

  #forgetRoutes(): void {
    this.#routeFiles = undefined;
    this.#routeTable = undefined;
    this.#routeGen++;
  }

  async #routes(): Promise<Routes> {
    if (this.#routeTable) return this.#routeTable;
    if (!this.#routeFiles) {
      const gen = this.#routeGen;
      const pages = await readRoutePages(this.site, (f) => this.#docs.get(f)?.text);
      if (gen !== this.#routeGen) return this.#routes();
      this.#routeFiles = new Map(pages.map((p) => [p.uri, p]));
      // An open page not saved yet is one too.
      for (const [file, doc] of this.#docs) {
        const page = doc.page === "site" ? undefined : routePage(this.site, file, doc.text);
        if (page) this.#routeFiles.set(page.uri, page);
      }
    }
    this.#routeTable = makeRoutes([...this.#routeFiles.values()], { publish: false, ...routeOptions(this.site.root) });
    return this.#routeTable;
  }

  // An open page's front matter changed: its entry is read again from the text.
  #frontChanged(file: string, text: string): void {
    const front = /^(?:---|\+\+\+)\r?\n[\s\S]*?\r?\n(?:---|\+\+\+)/.exec(text)?.[0] ?? "";
    if (this.#fronts.get(file) === front) return;
    this.#fronts.set(file, front);
    if (!this.#routeFiles) return;
    const page = routePage(this.site, file, text);
    if (!page) return;
    const was = this.#routeFiles.get(page.uri);
    if (was && JSON.stringify(was) === JSON.stringify(page)) return;
    this.#routeFiles.set(page.uri, page);
    this.#routeTable = undefined;
  }

  #canDraft(): boolean {
    return Boolean(this.#harness) && (this.#hasDrafter ? this.#hasDrafter() : true);
  }

  // Drops cached Jev errors (after a key change) and re-asks open documents.
  clearJevErrors(): void {
    if (this.#errors.size === 0) return;
    this.#errors.clear();
    for (const file of this.#docs.keys()) {
      this.#drawSoon(file);
      this.#askAll(file);
    }
  }

  // The decision model changed: every open page drawn and asked again, its
  // lines answered from what that model said before or asked of it.
  deciderChanged(): void {
    this.#errors.clear();
    for (const file of this.#docs.keys()) {
      this.#drawSoon(file);
      this.#askAll(file);
    }
  }

  // Writes content/ for every page on disk, from the cache only. Run once at
  // start, so the preview is whole before any page is opened.
  // A page open in another editor is that editor's server's to draw.
  async buildAll(): Promise<void> {
    // What's going is taken away once the pages are drawn without it.
    await this.#tree(false);
    const elsewhere = await this.#openElsewhere();
    const mine = (file: string) => !this.#docs.has(file) && !elsewhere.has(file);
    const files = (await readdir(this.site.pages, { recursive: true })).filter((f) => f.endsWith(".md"));
    for (const f of files) {
      const file = join(this.site.pages, f);
      if (mine(file)) await this.#write(f, pageKind(f), await readFile(file, "utf8"));
    }
    const rubric = join(this.site.root, "rubric.md");
    if (mine(rubric)) await this.#write("rubric.md", "site", await readFile(rubric, "utf8").catch(() => ""));
  }

  // A page saved by an editor with no server, or changed on disk some other
  // way: drawn again from disk, unless an editor holds it open. A page gone
  // takes its content with it.
  async fromDisk(file: string): Promise<void> {
    if (!relative(this.site.pages, file).startsWith("..")) this.#forgetRoutes();
    const rubric = join(this.site.root, "rubric.md");
    const rel = file === rubric ? "rubric.md" : relative(this.site.pages, file);
    if (rel.startsWith("..") || !rel.endsWith(".md") || this.#docs.has(file) || (await this.#openElsewhere()).has(file)) return;
    const text = await readFile(file, "utf8").catch(() => undefined);
    if (text !== undefined) {
      await this.#write(rel, rel === "rubric.md" ? "site" : pageKind(rel), text);
    } else if (rel !== "rubric.md") {
      const target = join(this.site.content, rel);
      this.#written.delete(target);
      await rm(target, { force: true });
    }
  }

  // Each Neovim runs its own server, and each draws every page it doesn't
  // have open from disk: when it starts, and on every theme switch. Without
  // this, a page open with unsaved changes in one editor was drawn from disk
  // by another's server, and its preview lost them until the next keystroke.
  // So each server lists its open pages in .rubric/open/, and leaves the
  // pages another live server lists alone.
  get #claims(): string {
    return join(this.site.root, ".rubric/open");
  }

  #claimOpen(): Promise<void> {
    const list = JSON.stringify({ pid: process.pid, files: [...this.#docs.keys()] }) + "\n";
    return writeWhole(join(this.#claims, this.#claim), list, join(this.site.root, ".rubric/tmp")).catch(() => {});
  }

  async #openElsewhere(): Promise<Set<string>> {
    const open = new Set<string>();
    const names = await readdir(this.#claims).catch(() => [] as string[]);
    for (const name of names) {
      if (name === this.#claim || !name.endsWith(".json")) continue;
      const path = join(this.#claims, name);
      try {
        const { pid, files } = JSON.parse(await readFile(path, "utf8")) as { pid: number; files: string[] };
        if (alive(pid)) for (const f of files) open.add(f);
        else await unlink(path);
      } catch {}
    }
    return open;
  }

  // The server is stopping: its pages are no longer open anywhere, its
  // drafts stop, and the sample post and the part's preview go with it.
  dispose(): void {
    for (const r of this.#running.values()) r.stop.abort();
    this.#studio?.dispose();
    if (this.#sampleWrite) {
      const open = [...this.#docs.keys()];
      removeSample(this.site, open);
      void this.#sampleWrite.finally(() => removeSample(this.site, open));
    }
    // And the Parts screen's preview page.
    if (this.#previewWrite || this.#previewing) {
      const open = [...this.#docs.keys()];
      removePreview(this.site, open);
      void this.#previewWrite?.finally(() => removePreview(this.site, open));
    }
    try {
      unlinkSync(join(this.#claims, this.#claim));
    } catch {}
  }

  // The site again, after hugo.toml changed: a new theme may bring another
  // skin, so other parts and settings. Every page is drawn again with it, and
  // open pages' lines are asked about in it; answers are kept per skin, so
  // lines already asked in it cost nothing.
  async reload(site: Site): Promise<void> {
    this.site = site;
    this.#forgetRoutes();
    this.#onReload?.(site);
    this.#errors.clear();
    this.#written.clear();
    await this.buildAll();
    for (const file of this.#docs.keys()) {
      await this.#render(file);
      this.#askAll(file);
    }
    await this.#tree(true);
  }

  // .rubric/hugo/ for the site as it is: its parts, the pictures being
  // altered, its own themes and the studio's take being looked at.
  async #tree(prune: boolean): Promise<void> {
    const take = this.#studio?.shownTake();
    const themes = siteThemeFiles([
      ...Object.values(this.site.themes).map((t) => ({ as: t.slug, theme: t })),
      ...(take ? [{ as: DRAFT_THEME, theme: take.theme, fonts: take.fonts }] : []),
    ]);
    await writeHugoTree(this.site.root, this.site.own, prune, undefined, this.alter.previews(), themes).catch(() => {});
  }

  // The Theme Studio: the draft's state, or an action on it (rubric/studio).
  // Each answer that is the draft carries `more`: every other part a theme
  // may style (More parts).
  async studio(p: Parameters<Workspace["studioAction"]>[0]): Promise<object | null> {
    const out = await this.studioAction(p);
    return out && "status" in out && this.#studio ? { ...out, more: this.#studio.moreParts() } : out;
  }

  async studioAction(p: { action?: string; words?: string; refs?: Ref[]; fonts?: string; fontFiles?: string[]; ornaments?: string; note?: string; to?: number; name?: string; drafter?: Drafter; component?: { part?: string; action?: string; note?: string }; slug?: string }): Promise<object | null> {
    const studio = this.#studio;
    if (!studio) return { error: "No studio" };
    switch (p.action) {
      case undefined: return studio.state();
      case "create": return studio.create(p);
      case "reroll": return studio.reroll(p);
      case "take": return typeof p.to === "number" ? studio.take(p.to) : { error: "No take named" };
      case "name": return typeof p.name === "string" ? studio.name(p.name) : { error: "No name" };
      case "stop": return studio.stop();
      case "discard": return studio.discard();
      case "component": return studio.component({ ...p.component, ...(p.drafter ? { drafter: p.drafter } : {}) });
      case "apply": return studio.apply(p.drafter ? { drafter: p.drafter } : {});
      case "edit": {
        const theme = p.slug ? this.site.themes[p.slug] : undefined;
        if (!theme) return { error: "No such theme" };
        return studio.edit(theme);
      }
      case "remove": {
        const slug = p.slug ?? "";
        if (!this.site.themes[slug]) return { error: "No such theme" };
        // The theme the site is drawn in stays.
        if (slug === (this.lineTheme ?? this.site.fallback.name)) return { error: "Theme in use" };
        await removeTheme(this.site.root, slug);
        await this.#reopen();
        return { removed: slug };
      }
      case "keep": {
        const kept = await studio.keep();
        if ("error" in kept) return kept;
        // An edited theme is written back where it was; the line stays.
        if ("edited" in kept) {
          await this.#reopen();
          await this.previewTheme(undefined);
          return { kept: kept.slug, name: kept.name, edited: true };
        }
        // The line names the theme: written here unless an editor holds
        // rubric.md, which then puts it in its own text.
        const held = this.#docs.has(this.#rubric) || (await this.#openElsewhere()).has(this.#rubric);
        if (!held) {
          const text = await readFile(this.#rubric, "utf8").catch(() => "");
          await writeWhole(this.#rubric, withThemeLine(text, kept.slug, this.site.catalog), join(this.site.root, ".rubric/tmp"));
        }
        this.lineTheme = kept.slug;
        await this.#reopen();
        await this.previewTheme(undefined);
        return { kept: kept.slug, name: kept.name, ...(held ? { line: `theme ${kept.slug}` } : {}) };
      }
      default: return { error: `No action "${p.action}"` };
    }
  }

  // The count of lines in a page's text as the editor has it.
  lines(file: string): number | undefined {
    const doc = this.#docs.get(file);
    return doc ? splitLines(doc.text).length : undefined;
  }

  // The open file whose page is `rel` (its file as Hugo knows it, as `cursor` says it).
  fileOf(rel: string): string | undefined {
    for (const [file, doc] of this.#docs) if (doc.rel === rel && doc.page !== "site") return file;
    return undefined;
  }

  // Where the writer's cursor is, for the live preview to follow: the page's
  // file as Hugo knows it, its address, and the line. Nothing for rubric.md,
  // which is not a page of its own.
  cursor(file: string, line: number): { source: string; url: string; line: number } | undefined {
    const doc = this.#docs.get(file);
    if (!doc || doc.page === "site") return undefined;
    return { source: doc.rel, url: pageUrl(doc.rel, doc.text), line };
  }

  // The parts a line can be in this kind of file: the frame in rubric.md,
  // the parts for the writing in a page.
  #place(page: PageKind): Place {
    return page === "site" ? "site" : "writing";
  }

  #parts(page: PageKind): Catalog["parts"] {
    return atPlace(this.site.catalog, this.#place(page)).parts;
  }

  isPage(file: string): boolean {
    return pagePath(this.site, file) !== undefined;
  }

  async open(file: string, text: string, version?: number): Promise<void> {
    const rel = pagePath(this.site, file);
    if (rel === undefined) return;
    this.#docs.set(file, { text, rel, page: pageKind(rel), ...(version === undefined ? {} : { version }) });
    this.#forgetRoutes();
    this.#fronts.delete(file);
    await this.#claimOpen();
    await this.#render(file);
    // Lines on disk are finished; ask about them now.
    this.#askAll(file);
  }

  async change(file: string, text: string, version?: number): Promise<void> {
    const doc = this.#docs.get(file);
    if (!doc) return this.open(file, text, version);
    doc.editing = firstChangedLine(doc.text, text);
    doc.text = text;
    if (doc.page !== "site") this.#frontChanged(file, text);
    if (version !== undefined) doc.version = version;
    // A part looked at on a line was for the text as it was.
    if (this.#lineAs?.file === file) this.#lineAs = undefined;
    // Accepted or reworded: the line no longer holds the words it was for.
    if (doc.chosen && !scan(text, this.site.catalog).directives.some((d) => d.kind === "words" && d.words === doc.chosen!.words)) {
      doc.chosen = undefined;
    }
    if (doc.cancelled?.size) {
      const held = new Set(scan(text, this.site.catalog).directives.flatMap((d) => (d.words === undefined ? [] : [d.words])));
      for (const w of doc.cancelled) if (!held.has(w)) doc.cancelled.delete(w);
    }
    this.#timeEdit(file, doc);
    this.#drawSoon(file);
    // Half-typed words are not worth an answer: the line being edited waits
    // for a pause, and every other line has been left, so is finished.
    this.#askAll(file, doc.editing);
    this.#schedule(file);
  }

  // The writer says the line is done (Esc, or the accept key before any ghost
  // text): ask now rather than after the pause. The ghost text request
  // Neovim already has open is answered as soon as Jev is.
  askNow(file: string): void {
    if (!this.#docs.has(file)) return;
    clearTimeout(this.#timers.get(file));
    this.#timers.delete(file);
    this.#askAll(file);
  }

  // The writer moved to another pick (index from 0), or stopped looking at
  // one (no index): the page shows what the ghost text shows. Never written
  // to the cache or the file; only accepting does that.
  choose(file: string, line: number, index?: number): void {
    const doc = this.#docs.get(file);
    if (!doc) return;
    const d = this.#directiveAt(doc, line);
    const hit = d?.kind === "words" && d.words !== undefined ? this.#cache.get(this.site.catalog, doc.page, d.words) : undefined;
    const pick = index === undefined ? undefined : hit?.candidates[index];
    if (!pick && !doc.chosen) return;
    if (pick) doc.chosen = { words: d!.words!, plain: pick.plain };
    else doc.chosen = undefined;
    this.#drawSoon(file);
  }

  // How long to wait for a pause on the line being typed: fitted to the
  // writer once there are enough gaps to go on, the most otherwise.
  pause(): number {
    if (this.#gaps.length < 20) return this.#idleMs;
    const sorted = [...this.#gaps].sort((a, b) => a - b);
    const p90 = sorted[Math.floor(0.9 * (sorted.length - 1))]!;
    return Math.round(Math.min(this.#idleMs, Math.max(this.#minIdleMs, 1.25 * p90)));
  }

  #timeEdit(file: string, doc: Doc): void {
    const line = doc.editing;
    const d = line === undefined ? undefined : this.#directiveAt(doc, line);
    if (line === undefined || d?.kind !== "words" || d.line !== line || d.words === undefined) {
      this.#lastEdit = undefined;
      return;
    }
    const t = Date.now();
    const last = this.#lastEdit;
    // Only gaps within one burst of typing on one line: a longer one is the
    // writer stopping, which is what the pause is for.
    if (last && last.file === file && last.line === line && t - last.t < 2000) {
      this.#gaps.push(t - last.t);
      if (this.#gaps.length > 200) this.#gaps.shift();
    }
    this.#lastEdit = { file, line, t };
    this.#onEdit?.({ t, line, words: d.words, pause: this.pause() });
  }

  // A closed page is drawn from disk again, so unsaved edits leave the preview.
  async close(file: string): Promise<void> {
    const doc = this.#docs.get(file);
    if (!doc) return;
    this.#docs.delete(file);
    this.#forgetRoutes();
    this.#fronts.delete(file);
    if (this.#lineAs?.file === file) this.#lineAs = undefined;
    // Opened again, its starters are sent again.
    this.#starters.delete(file);
    await this.#claimOpen();
    clearTimeout(this.#timers.get(file));
    this.#timers.delete(file);
    clearTimeout(this.#draws.get(file));
    this.#draws.delete(file);
    try {
      await this.#write(doc.rel, doc.page, await readFile(file, "utf8"));
    } catch {
      if (doc.rel !== "rubric.md" && !existsSync(file)) {
        const target = join(this.site.content, doc.rel);
        this.#written.delete(target);
        await rm(target, { force: true });
      }
    }
    this.#publish(file, [], doc.version);
  }

  // Asks, waits for every answer in flight, and draws every pending page.
  // For tests and shutdown.
  async settle(): Promise<void> {
    for (const t of this.#timers.values()) clearTimeout(t);
    for (const file of this.#timers.keys()) this.#askAll(file);
    this.#timers.clear();
    while (this.#inflight.size > 0 || this.#draws.size > 0) {
      await Promise.all(this.#inflight.values());
      for (const [file, t] of this.#draws) {
        clearTimeout(t);
        this.#draws.delete(file);
        await this.#render(file);
      }
    }
    // And the site opened again in a theme the line changed to.
    while (this.#retheming) await this.#retheming;
  }

  // Ghost text for a words line: the plain form each candidate would pin,
  // best first. The answer comes once the writer pauses or leaves the line,
  // so this waits for it, but gives up if the line changes first: a pick for
  // words that are no longer there would be pinned onto the wrong ones.
  async ghost(file: string, line: number): Promise<Ghost[]> {
    const ghosts = await this.#ghost(file, line);
    // Neovim goes back to the first pick with every answer, so the page does.
    const doc = this.#docs.get(file);
    if (doc?.chosen) {
      doc.chosen = undefined;
      this.#drawSoon(file);
    }
    return ghosts;
  }

  async #ghost(file: string, line: number): Promise<Ghost[]> {
    const doc = this.#docs.get(file);
    const at = doc && this.#directiveAt(doc, line);
    // On a site's own part, words after ":" are a reroll's change, from its menu.
    if (doc && at?.plain && at.refine) return this.#ownOnly(at.plain.part) ? [] : this.#refineGhost(file, line);
    const words = () => {
      const d = this.#docs.get(file) && this.#directiveAt(this.#docs.get(file)!, line);
      return d?.kind === "words" ? d.words : undefined;
    };
    const asked = words();
    if (!doc || asked === undefined || doc.cancelled?.has(asked)) return [];
    // A part's setting still being typed is not words to resolve.
    if (this.#typingSetting(splitLines(doc.text)[line] ?? "")) return [];

    const key = this.#key(doc.page, asked);
    const lookup = () => this.#cache.get(this.site.catalog, doc.page, asked);
    let hit = lookup();
    for (const end = Date.now() + this.#waitMs; !hit && Date.now() < end; hit = lookup()) {
      if (words() !== asked || (this.#errors.has(key) && !this.#inflight.has(key))) return [];
      await new Promise((r) => setTimeout(r, 25));
    }
    if (!hit || words() !== asked) return [];

    const lineText = splitLines(doc.text)[line] ?? "";
    const end = lineText.length;
    const sep = lineText.endsWith(" ") ? ARROW.trimStart() : ARROW;
    const lead = opener(lineText);
    // Nothing in the catalog fits: offer to draft a part for the words, a
    // frame part in rubric.md, with a harness to draft it.
    if (hit.outcome === "nothing-fits") {
      if (!this.#canDraft()) return [];
      return [{ text: `${sep}draft a new part`, line, character: end, replace: `${lead} new: ${asked}`, build: true }];
    }
    // An empty block gets the part's starter body with the pin, so the writer
    // sees what the part expects; a block with anything in it gets nothing.
    const d = this.#directiveAt(doc, line);
    const empty = d?.close !== undefined && splitLines(doc.text).slice(line + 1, d.close).every((l) => l.trim() === "");
    return hit.candidates.map((c) => {
      const part = this.site.catalog.parts[c.part];
      const body = empty ? part?.body?.replace(/\n+$/, "") : undefined;
      // Anything written inside stays, as writing after the part, as the
      // preview drew it before accepting.
      const drop = part?.empty && d?.close !== undefined ? { drop: d.close } : {};
      return { text: `${sep}${c.plain}${body ? `\n${body}` : ""}`, line, character: end, replace: `${lead} ${c.plain}`, ...drop };
    });
  }

  // Ghost text for words after a pin's ":": the settings they would change,
  // shown at the end of the line. Accepting rewrites the pin and drops the
  // words, and any before an arrow: the pin then says all they asked.
  // Nothing when the pin already says what the words ask.
  async #refineGhost(file: string, line: number): Promise<Ghost[]> {
    const current = () => {
      const doc = this.#docs.get(file);
      const d = doc && this.#directiveAt(doc, line);
      return doc && d?.plain && d.refine && d.problems.length === 0 ? { doc, d, plain: d.plain, refine: d.refine } : undefined;
    };
    const first = current();
    if (!first || refineWords(first.refine.words) === "") return [];
    const part = first.plain.part;
    const words = refineWords(first.refine.words);
    // The words are a variant's change, being drafted.
    if (this.#draftsFor(variantKey(part, words)).length > 0) return [];
    const key = this.#rkey(part, words);
    const same = () => {
      const c = current();
      return c !== undefined && c.plain.part === part && refineWords(c.refine.words) === words;
    };
    const lookup = () => this.#cache.getRefine(this.site.catalog, part, words);
    let hit = lookup();
    for (const end = Date.now() + this.#waitMs; !hit && Date.now() < end; hit = lookup()) {
      if (!same() || (this.#errors.has(key) && !this.#inflight.has(key))) return [];
      await new Promise((r) => setTimeout(r, 25));
    }
    const now = current();
    if (!hit || !now || !same()) return [];

    const lineText = splitLines(now.doc.text)[line] ?? "";
    // The words set nothing the part has, and Jev is sure of it, or sure they
    // ask for more than its settings say (a setting it was unsure of, alone,
    // gets its note instead): they ask for a change to the part itself, which
    // a draft makes, when the site can have its own drawing of it. Accepting
    // opens its menu; nothing is drafted until Change… is chosen.
    if (Object.keys(hit.settings).length === 0 && (hit.unsettled.length === 0 || hit.beyond > THRESHOLDS.yes)) {
      const sep = lineText.endsWith(" ") ? "" : " ";
      const drafts = this.#canDraft() && this.#ownPart(now.doc, now.d);
      return [drafts
        ? { text: `${sep}⇒ change ${part}`, line, character: lineText.length, replace: lineText, change: true }
        : { text: `${sep}⇒ nothing ${part} can set`, line, character: lineText.length, replace: lineText }];
    }
    const next = applyRefine(now.plain, hit, this.site.catalog);
    const before = formatPlain(now.plain);
    const after = formatPlain(next);
    if (after === before) return [];
    const was = new Map(now.plain.settings.map((s) => [s.key, s.value]));
    const changes = [
      ...next.settings.filter((s) => was.get(s.key) !== s.value).map((s) => `${s.key}=${s.value}`),
      ...now.plain.settings.filter((s) => !next.settings.some((n) => n.key === s.key)).map((s) => `${s.key} back to default`),
    ];
    const sep = lineText.endsWith(" ") ? "" : " ";
    return [{
      text: `${sep}⇒ ${changes.join(" ")}`,
      line,
      character: lineText.length,
      replace: `${opener(lineText)} ${after}`,
    }];
  }

  // ── New parts (docs/plan.md, step 7) ─────────────────────────────────

  // The drafts for a line, newest first, by its key: a `new:` line's words,
  // or ownKey() of the site's part a line redrafts.
  #draftsFor(key: string): DraftState[] {
    return [...this.#drafts.values()].filter((d) => draftKey(d) === key).sort((a, b) => b.started - a.started);
  }

  // The finished draft the preview draws for a line: the take on screen.
  #shown(key: string): DraftState | undefined {
    return shownTake(this.#drafts.values(), key);
  }

  #takes(key: string): { take?: number; takes?: number } {
    const takes = takesFor(this.#drafts.values(), key);
    const shown = this.#shown(key);
    return shown ? { take: takes.indexOf(shown) + 1, takes: takes.length } : {};
  }

  // The takes to choose between, for the editor's list.
  #takeList(key: string): Pick<DraftView, "list"> {
    const takes = takesFor(this.#drafts.values(), key);
    if (takes.length < 2) return {};
    return {
      list: takes.map((d) => ({
        // When it was started, which is what they are ordered by.
        at: d.started,
        ...(d.drafter ? { by: `${shortDrafter({ ...d.drafter, harness: d.drafter.harness as HarnessName })}${d.mode === "tools" ? ", tools" : ""}` } : {}),
        ...(d.change ? { change: d.change } : {}),
        ...(d.original ? { original: true as const } : {}),
      })),
    };
  }

  // Finished takes for these words whose last word in the record is that
  // they were cancelled, and whose folder is still there.
  #earlier(words: string): string[] {
    const index = this.#index();
    return [...index.entries()].filter(([id, e]) =>
      e.of === undefined && e.variant === undefined && e.words === words && e.status === "ready" && e.outcome === "cancelled" && !this.#drafts.has(id) && existsSync(join(this.site.root, DRAFT_LOGS, id, "part.yaml")),
    ).map(([id]) => id);
  }

  // Each draft's last line in the record, read again only when it changed.
  #indexCache: { mtime: number; entries: Map<string, { words?: string; status?: string; outcome?: string; of?: string; variant?: string }> } | undefined;
  #index(): Map<string, { words?: string; status?: string; outcome?: string; of?: string; variant?: string }> {
    const file = join(this.site.root, DRAFT_INDEX);
    let mtime: number;
    try {
      mtime = statSync(file).mtimeMs;
    } catch {
      return new Map();
    }
    if (this.#indexCache?.mtime === mtime) return this.#indexCache.entries;
    const entries = new Map<string, { words?: string; status?: string; outcome?: string; of?: string; variant?: string }>();
    for (const line of readFileSync(file, "utf8").split("\n")) {
      try {
        const e = JSON.parse(line) as { id?: string; words?: string; status?: string; outcome?: string; of?: string };
        if (e.id) entries.set(e.id, e);
      } catch {}
    }
    this.#indexCache = { mtime, entries };
    return entries;
  }

  #newLine(file: string, line: number): { doc: Doc; d: Directive } | undefined {
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    return doc && d?.kind === "new" && d.words !== undefined ? { doc, d } : undefined;
  }

  // A line drafts are for: a `new:` line, by its words, or a line placing
  // one of the site's own parts, whose takes keep its name.
  #draftLine(file: string, line: number): { doc: Doc; d: Directive; key: string; words: string; of?: string; variant?: string } | undefined {
    const at = this.#newLine(file, line);
    if (at) return { ...at, key: at.d.words!, words: at.d.words! };
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    const own = doc && d ? this.#lineDrafts(doc, d) : undefined;
    return own ? { doc: doc!, d: d!, ...own } : undefined;
  }

  // What the drafts on a placed line are for: a new variant of its part,
  // while takes of one are drafting or on screen for the words after its
  // ":"; else other takes of the part the line draws. `of` is that part.
  #lineDrafts(doc: Pick<Doc, "page">, d: Directive): { key: string; words: string; of: string; variant?: string } | undefined {
    const of = this.#ownPart(doc, d);
    if (of === undefined) return undefined;
    const words = d.refine ? refineWords(d.refine.words) : "";
    const base = d.plain!.part;
    if (words !== "" && this.#draftsFor(variantKey(base, words)).length > 0) return { key: variantKey(base, words), words, of, variant: base };
    return { key: ownKey(of), words: this.site.own[of]?.part.description ?? this.site.catalog.parts[of]?.description ?? of, of };
  }

  // The part a line draws, if the site has it or can make a variant of it:
  // the site's own parts and their variants, and the catalog's parts in the
  // writing. By its name alone: a take on screen may lack a setting the line
  // sets, and the line must stay the part's, to keep, cycle or go back.
  #ownPart(doc: Pick<Doc, "page">, d: Directive): string | undefined {
    const form = d.plain;
    // A part in the other place is left as text: nothing to change.
    if (!form || this.site.catalog.parts[form.part]?.place !== this.#place(doc.page)) return undefined;
    const name = drawnForm(form, this.site.catalog).part;
    if (name !== form.part) return this.#isOwn(name) ? name : undefined;
    return this.#isOwn(name) || changeable(this.site.shared, name, this.site.themeDir) ? name : undefined;
  }

  // The site's own part, or a variant of a part, kept in parts/.
  #isOwn(name: string): boolean {
    return this.site.own[name]?.part.origin === "site";
  }

  // What the line's part is, for the menu: the catalog's, or a variant.
  #kind(of: string): Pick<DraftView, "catalog" | "variant"> {
    if (!this.#isOwn(of)) return { catalog: true };
    const own = this.site.own[of]!.part;
    if (own.variant === undefined) return {};
    return { variant: { of: own.variant, name: of.slice(own.variant.length + 2), ...(own.everywhere ? { everywhere: true as const } : {}), ...(this.#isOwn(own.variant) ? {} : { catalog: true as const }) } };
  }

  // The line as it reads with its part's variant set to `value`, and the
  // words after its ":" dropped unless `keepWords`.
  #withVariant(doc: Doc, d: Directive, value: string, keepWords = false): string {
    const text = splitLines(doc.text)[d.line] ?? "";
    const form = d.plain!;
    const def = this.site.catalog.parts[form.part]?.settings[VARIANT];
    const settings = form.settings.filter((s) => s.key !== VARIANT).map((s) => ({ key: s.key, value: s.value }));
    if (value !== (def?.type === "choice" ? def.default : PLAIN)) settings.push({ key: VARIANT, value });
    const words = keepWords && d.refine ? ` ${text.slice(d.refine.colon)}` : "";
    return `${opener(text)} ${formatPlain({ part: form.part, settings })}${words}`;
  }

  // A part of the site's own: Jev knows nothing of it, so words after its
  // ":" are a reroll's change.
  #ownOnly(name: string): boolean {
    return this.#isOwn(name);
  }

  // How many blocks on the site's pages place `name`, besides the one at
  // `line` of `file`: open pages as the editor holds them, the rest from disk.
  async #uses(name: string, file: string, line: number): Promise<{ blocks: number; pages: number }> {
    let blocks = 0;
    let pages = 0;
    const files = (await readdir(this.site.pages, { recursive: true }).catch(() => [] as string[])).filter((f) => f.endsWith(".md")).map((f) => join(this.site.pages, f));
    for (const f of files) {
      const text = this.#docs.get(f)?.text ?? (await readFile(f, "utf8").catch(() => ""));
      const n = scan(text, this.site.catalog).directives.filter((d) => d.plain && drawnForm(d.plain, this.site.catalog).part === name && !(f === file && d.line === line)).length;
      blocks += n;
      if (n > 0) pages++;
    }
    return { blocks, pages };
  }

  // The site's part as it is kept, as the first of its takes, so the writer
  // can go back to it from the others; the catalog's, when the site has no
  // drawing of its own.
  // For a new variant (`variant`, the part it is of), the first take is the
  // line's part as drawn now, `name`, which the line then draws as itself.
  async #original(key: string, name: string, words: string, variant?: string): Promise<void> {
    if (takesFor(this.#drafts.values(), key).length > 0) return;
    const { dir, state } = await newDraft(this.site.root, words, undefined, variant === undefined ? name : undefined, variant);
    if (existsSync(join(this.site.root, "parts", name))) {
      for (const f of ["part.yaml", "part.html", "part.css"]) {
        const from = join(this.site.root, "parts", name, f);
        if (existsSync(from)) await copyFile(from, join(dir, f));
      }
    } else {
      // As the site shows it: the skin's own drawing, when it has one.
      const files = catalogFiles(this.site.themeDir, name, this.site.skin);
      if (!files) throw new Error(`the catalog has no ${name}`);
      // A drawing a draft could not keep (it fetches or reads files) is
      // started as a part that draws it inside itself instead.
      const wrap = variant !== undefined && builtInUndrawable(this.site.themeDir, name);
      for (const [f, text] of [["part.yaml", files.yaml], ["part.html", wrap ? wrapperHtml(name, name).trim() : files.html], ["part.css", wrap ? "" : files.css]] as const) await writeFile(join(dir, f), text + "\n");
    }
    const at = state.started - 1;
    // Which variant every line draws is the site's to say, never a take's.
    if (variant !== undefined) {
      const yaml = join(dir, "part.yaml");
      await writeFile(yaml, (await readFile(yaml, "utf8")).replace(/^everywhere:.*\n?/m, ""));
    }
    const kept: DraftState = { ...state, status: "ready", name, original: true, started: at, finished: at };
    await saveState(this.site.root)(kept);
    this.#drafts.set(kept.id, kept);
  }

  // What the `new:` line at `line` has: no draft yet, one being made, one to
  // look at, one that failed, or a part the catalog has already.
  draft(file: string, line: number): DraftView | undefined {
    const at = this.#draftLine(file, line);
    if (!at) return undefined;
    const { words, key } = at;
    const latest = this.#draftsFor(key)[0];
    const shown = this.#shown(key);
    const dinfo = this.#drafter?.();
    return {
      words,
      ...(at.of !== undefined ? { of: at.of, ...this.#kind(at.of) } : {}),
      ...(at.variant !== undefined ? { newVariant: at.variant } : {}),
      ...(dinfo ? { drafter: dinfo.short, ...(dinfo.tool ? { drafterTool: dinfo.tool } : {}), ...(dinfo.note ? { drafterNote: dinfo.note } : {}) } : {}),
      ...(!this.#canDraft() ? { noTool: true as const } : {}),
      ...(at.of !== undefined && at.d.refine && refineWords(at.d.refine.words) !== "" ? { change: { words: refineWords(at.d.refine.words), colon: at.d.refine.colon } } : {}),
      // A ready line names the take on screen, which is the one Keep keeps.
      ...(latest ? { status: latest.status, ...((latest.status === "ready" ? shown?.name : latest.name) ? { name: latest.status === "ready" ? shown!.name : latest.name } : {}), ...(latest.message ? { message: latest.message } : {}) } : {}),
      ...(shown?.name && shown !== latest && latest?.status !== "ready" ? { shown: shown.name } : {}),
      ...(at.of === undefined && latest?.status === "ready" && shown?.name ? (() => {
        const settings = Object.entries(partOrVariant(this.site.catalog, shown.name)?.settings ?? {}).map(([k, x]) => settingView(k, x));
        return settings.length ? { settings } : {};
      })() : {}),
      ...(latest ? { log: join(this.site.root, DRAFTS, latest.id, LOG) } : {}),
      ...this.#takes(key),
      ...this.#takeList(key),
      ...(latest || at.of !== undefined ? {} : (() => {
        const earlier = this.#earlier(words).length;
        return earlier ? { earlier } : {};
      })()),
      ...(latest || at.of !== undefined ? {} : (() => {
        const near = this.#near(at.doc.page, words);
        return near.length ? { near } : {};
      })()),
    };
  }

  // Parts the writer already has that Jev's answer for the words puts near
  // them: the ones drafted from words first (the site's own, and those kept
  // for every theme), then the catalog's, each in Jev's order.
  // From the answer already cached for the line; nothing is asked here.
  // Read from the Choice alone, whatever the outcome: "nothing fits" is
  // when a draft is offered, and it is often a part that is close but not
  // it (snow behind a heading, with a rain window kept: the Choice gave it
  // 0.99 and its fit 0.18).
  #near(page: PageKind, words: string): NonNullable<DraftView["near"]> {
    const hit = words ? this.#cache.get(this.site.catalog, page, words) : undefined;
    if (!hit) return [];
    const parts = this.site.catalog.parts;
    const near = Object.entries(hit.parts)
      .filter(([name, p]) => p >= THRESHOLDS.near && Object.hasOwn(parts, name) && parts[name]!.origin !== "draft")
      .sort((a, b) => b[1] - a[1])
      .slice(0, THRESHOLDS.nearMost)
      .map(([name]) => ({ name, description: parts[name]!.description, own: parts[name]!.origin === "site" || parts[name]!.drafted === true }));
    return [...near.filter((n) => n.own), ...near.filter((n) => !n.own)];
  }

  // The part the writer is looking at for a `new:` line, from the list of
  // near ones: the preview draws it where the line is. No part: back to the
  // line as it was.
  // On an empty line, or a line of words placing no part, the part is drawn
  // there with its closer (`#lineAs`), for the app's Insert part… and the
  // menu on a line of words.
  #peek: { words: string; part: string } | undefined;
  #lineAs: { file: string; line: number; part: string } | undefined;
  peek(file: string, line: number, part?: string): void {
    const at = this.#newLine(file, line);
    const known = part !== undefined && Object.hasOwn(this.site.catalog.parts, part);
    const next = at && known ? { words: at.d.words!, part: part! } : undefined;
    const doc = this.#docs.get(file);
    const d = doc && !at ? this.#directiveAt(doc, line) : undefined;
    const blank = doc && (splitLines(doc.text)[line] ?? "").trim() === "";
    const lineAs = !at && known && doc && (blank || d?.kind === "words") ? { file, line, part: part! } : undefined;
    const same = this.#peek?.words === next?.words && this.#peek?.part === next?.part;
    const sameLine = this.#lineAs?.file === lineAs?.file && this.#lineAs?.line === lineAs?.line && this.#lineAs?.part === lineAs?.part;
    if (same && sameLine) return;
    const was = this.#lineAs?.file;
    this.#peek = next;
    this.#lineAs = lineAs;
    if (!same) for (const f of this.#docs.keys()) this.#drawSoon(f);
    else for (const f of new Set([was, lineAs?.file])) if (f) this.#drawSoon(f);
  }

  // The part a line places, for the editor's menu on it: its name, whose it
  // is, how many blocks use it, and its settings with their values, its own
  // first in the catalog's order and then the look settings. With `set`, the
  // line with that setting given (dropped when it is the default), as
  // `replace`; nothing is written. A line that places no part: undefined.
  // A setting still being typed at the line's end (`::: quote si`,
  // `::: quote size=`) is left out, so the part is still known while it is.
  async part(file: string, line: number, set?: { name: string; value: string }): Promise<PartView | { replace: string } | { error: string } | undefined> {
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    const typing = doc && d && !d.plain ? this.#typedForm(splitLines(doc.text)[line] ?? "") : undefined;
    const form = d?.plain ?? typing?.form;
    const refine = d?.plain ? d.refine : typing?.refine;
    const catalog = this.site.catalog;
    if (!doc || !d || !form || !Object.hasOwn(catalog.parts, form.part) || catalog.parts[form.part]!.origin === "draft") return undefined;
    const drawn = drawnForm(form, catalog).part;
    const def = catalog.parts[form.part]!;
    // With the settings the variant it draws adds, or the take on screen.
    const take = d.plain ? this.#drawAs(d, d.plain)?.part : undefined;
    const variant = variantOf(catalog, form.part, form.settings, take);
    const own = Object.entries({ ...def.settings, ...variant?.settings });
    const look = def.place === "writing" ? Object.entries(catalog.look) : [];
    const given = new Map(form.settings.map((s) => [s.key, s.value]));
    // Where a frame part shows: a list of kinds of page, its default leaving none.
    if (set && set.name === SCOPE && def.place === "site") {
      const value = scopeValue(catalog, form.part, set.value.split(",").map((k) => k.trim()));
      const at = form.settings.findIndex((x) => x.key === SCOPE);
      const settings = form.settings.filter((x) => x.key !== SCOPE).map((x) => ({ key: x.key, value: x.value }));
      if (value !== undefined) settings.splice(at >= 0 ? at : settings.length, 0, { key: SCOPE, value });
      const text = splitLines(doc.text)[line] ?? "";
      const words = refine ? ` ${text.slice(refine.colon)}` : "";
      return { replace: `${opener(text)} ${formatPlain({ part: form.part, settings })}${words}` };
    }
    if (set) {
      const found = [...own, ...look].find(([k]) => k === set.name)?.[1];
      if (!found) return { error: `${form.part} has no setting "${set.name}"` };
      const allowed = valuesOf(found);
      if (allowed ? !allowed.includes(set.value) : found.type === "number" ? set.value !== "" && !Number.isFinite(Number(set.value)) : set.value.includes('"')) {
        return { error: `"${set.value}" is not allowed for ${set.name}` };
      }
      const drop = set.value === defaultOf(found) || (!allowed && set.value === "");
      const at = form.settings.findIndex((x) => x.key === set.name);
      const settings = form.settings.map((x) => ({ key: x.key, value: x.value }));
      if (drop && at >= 0) settings.splice(at, 1);
      else if (!drop && at >= 0) settings[at] = { key: set.name, value: set.value };
      else if (!drop) settings.push({ key: set.name, value: set.value });
      const text = splitLines(doc.text)[line] ?? "";
      const words = refine ? ` ${text.slice(refine.colon)}` : "";
      return { replace: `${opener(text)} ${formatPlain({ part: form.part, settings })}${words}` };
    }
    const view = (name: string, x: Setting): PartSetting => settingView(name, x, given.get(name));
    const kind = this.#kind(drawn);
    const uses = await this.#uses(drawn, file, -1);
    return {
      name: form.part,
      kind: kind.variant ? "variant" : kind.catalog ? "catalog" : "own",
      ...(kind.variant ? { variant: { of: kind.variant.of, name: kind.variant.name, everywhere: kind.variant.everywhere === true } } : {}),
      uses,
      ...(def.place === "site" ? {
        place: "site" as const,
        scope: { value: scopeOf(catalog, form.part, given.get(SCOPE)), default: scopeDefault(catalog, form.part), allowed: scopeAllowed(catalog, form.part) },
      } : {}),
      settings: own.map(([k, x]) => view(k, x)),
      look: look.map(([k, x]) => view(k, x)),
      ...(form.part === MEDIA_PART && d.plain ? (() => {
        const picture = this.figure(file, line);
        return picture ? { alter: this.alter.view(picture) } : {};
      })() : {}),
      ...(d.close !== undefined ? { close: d.close } : {}),
    };
  }

  // Every `.md` under `pages/`, reading open documents from the editor's
  // unsaved text and the rest from disk on each call.
  async pages(): Promise<SitePages> {
    return listSitePages(this.site, (file) => this.#docs.get(file)?.text);
  }

  // The frame around every page and every post, from rubric.md (open editor
  // text when held, else disk).
  async frame(): Promise<SiteFrame> {
    const file = this.#rubric;
    const doc = this.#docs.get(file);
    const text = doc?.text ?? (await readFile(file, "utf8").catch(() => ""));
    const choices = new Set(frameChangeable(this.site.shared, this.site.themeDir));
    return readSiteFrame(pathToFileURL(file).href, text, this.site.catalog, this.#resolve("site", doc?.chosen), (name) => choices.has(name));
  }

  // Works out an edit to rubric.md (on/off, settings, or header links) and
  // returns the whole new text without writing to disk.
  async frameEdit(req: FrameEditRequest): Promise<{ text: string } | { error: string }> {
    const file = this.#rubric;
    const doc = this.#docs.get(file);
    const text = doc?.text ?? (await readFile(file, "utf8").catch(() => ""));
    return editSiteFrame(text, this.site.catalog, this.#resolve("site", doc?.chosen), req);
  }

  // The parts a writer can put on a line of the page: the site's own first,
  // then the catalog's for the page's kind in its groups. With words, in
  // Jev's order, the ones under the near threshold left out; with none, Jev
  // is asked nothing.
  async parts(file: string, words?: string): Promise<{ parts: PartEntry[] } | { error: string }> {
    const doc = this.#docs.get(file);
    const page: PageKind = doc?.page ?? (file === this.#rubric ? "site" : pageKind(relative(this.site.pages, file)));
    const catalog = atPlace(this.site.catalog, page === "site" ? "site" : "writing");
    // In rubric.md, grouped by where each shows, the parts already there in use.
    const framed = page === "site" ? await this.frame() : undefined;
    const used = framed ? new Set([...framed.page, ...framed.post].filter((p) => p.on).map((p) => p.name)) : undefined;
    const entry = ([name, p]: [string, Part]): PartEntry => used
      ? { name, description: p.description, group: scopeDefault(catalog, name).length === 1 ? FRAME_GROUPS[1] : FRAME_GROUPS[0], ...(used.has(name) ? { inUse: true as const } : {}), ...(p.empty ? { empty: true as const } : {}) }
      : p.origin === "site"
      ? { name, description: p.description, own: true, ...(p.empty ? { empty: true as const } : {}) }
      : { name, description: p.description, ...(p.group ? { group: p.group } : {}), ...(p.empty ? { empty: true as const } : {}) };
    const all = Object.entries(catalog.parts);
    const wanted = words?.trim();
    if (used) {
      if (wanted) return this.#rankedParts(page, wanted, catalog, entry);
      const rank = (name: string) => (scopeDefault(catalog, name).length === 1 ? 1 : 0);
      return { parts: all.map((e, i) => ({ e, i })).sort((a, b) => rank(a.e[0]) - rank(b.e[0]) || a.i - b.i).map(({ e }) => entry(e)) };
    }
    if (!wanted) {
      const order = this.site.catalog.groups ?? [];
      const rank = (p: Part) => (p.group && order.includes(p.group) ? order.indexOf(p.group) : order.length);
      const theirs = all.filter(([, p]) => p.origin !== "site").map((e, i) => ({ e, i })).sort((a, b) => rank(a.e[1]) - rank(b.e[1]) || a.i - b.i).map(({ e }) => e);
      return { parts: [...all.filter(([, p]) => p.origin === "site"), ...theirs].map(entry) };
    }
    return this.#rankedParts(page, wanted, catalog, entry);
  }

  async #rankedParts(page: PageKind, wanted: string, catalog: Catalog, entry: (e: [string, Part]) => PartEntry): Promise<{ parts: PartEntry[] } | { error: string }> {
    await this.#ask(page, wanted);
    const hit = this.#cache.get(this.site.catalog, page, wanted);
    if (!hit) return { error: this.#errors.get(this.#key(page, wanted))?.message ?? "no answer for the words" };
    const ranked = Object.entries(hit.parts)
      .filter(([name, p]) => p >= THRESHOLDS.near && Object.hasOwn(catalog.parts, name))
      .sort((a, b) => b[1] - a[1])
      .map(([name]) => entry([name, catalog.parts[name]!]));
    return { parts: ranked };
  }

  // The Parts screen's list (library.ts): every part the site can use, with
  // no Jev call. With words, the parts for the writing in Jev's order for
  // the open file's kind of page (a post when none), as parts() answers them.
  async library(file?: string, words?: string): Promise<{ parts: LibraryEntry[] } | { error: string }> {
    const uses = await partUses(this.site, (f) => this.#docs.get(f)?.text);
    const all = libraryList(this.site, uses);
    const wanted = words?.trim();
    if (!wanted) return { parts: all };
    const doc = file ? this.#docs.get(file) : undefined;
    const kind: PageKind = doc?.page ?? (file && !relative(this.site.pages, file).startsWith("..") ? pageKind(relative(this.site.pages, file)) : "post");
    const page: PageKind = kind === "site" ? "post" : kind;
    await this.#ask(page, wanted);
    const hit = this.#cache.get(this.site.catalog, page, wanted);
    if (!hit) return { error: this.#errors.get(this.#key(page, wanted))?.message ?? "no answer for the words" };
    const byName = new Map(all.map((e) => [e.name, e]));
    const parts = Object.entries(hit.parts)
      .filter(([name, p]) => p >= THRESHOLDS.near && byName.get(name)?.place === "writing")
      .sort((a, b) => b[1] - a[1])
      .map(([name]) => byName.get(name)!);
    return { parts };
  }

  // Remove on a part of the site's own, by name: as remove() does for a
  // line. Its variants go with it, its takes are forgotten, and every open
  // document is drawn again, its lines for it now unknown.
  async libraryRemove(name: string): Promise<{ removed: string } | { error: string }> {
    if (!this.#isOwn(name)) return { error: `${name} is not one of the site's own parts` };
    const gone = [name, ...variantsOf(this.site.root, name)];
    for (const n of gone) await this.#stop(ownKey(n), "the part was removed");
    // The preview page of a part going would name a shortcode Hugo no longer has.
    await this.#previewWrite;
    if (this.#previewing !== undefined && gone.includes(this.#previewing)) {
      this.#previewing = undefined;
      removePreview(this.site, this.#docs.keys());
    }
    let removed: string;
    try {
      removed = await putAway(this.site.root, name);
      for (const v of gone.slice(1)) await putAway(this.site.root, v);
    } catch (err) {
      return { error: (err as Error).message };
    }
    for (const n of gone) for (const d of this.#draftsFor(ownKey(n))) await this.#forget(d.id, "the part was removed");
    await this.#reopen();
    return { removed };
  }

  // The Parts screen looks at `name` alone on its preview page, or (none)
  // is closed and the page goes. Answers the page's address.
  async libraryPreview(name?: string): Promise<{ url?: string } | { error: string }> {
    await this.#previewWrite;
    if (!name) {
      this.#previewing = undefined;
      removePreview(this.site, this.#docs.keys());
      return {};
    }
    const write = writePreview(this.site, name, this.#docs.keys());
    this.#previewWrite = write.then(() => {}, () => {});
    const drawn = await write.catch((err: Error) => err);
    if (drawn instanceof Error) return { error: drawn.message };
    if (drawn === undefined) return { error: `no part named ${name}` };
    if (!drawn) return {};
    this.#previewing = name;
    return { url: PREVIEW_URL };
  }

  #previewWrite: Promise<void> | undefined;
  #previewing: string | undefined;

  // draft(), and for a line of the site's own part, how many other blocks
  // on the site use it, which removing it would leave unknown.
  // A `new:` line with nothing drafted is asked of Jev here, when the writer
  // opens its menu, and not as it is typed: the answer is only the parts
  // near its words, to look at before drafting. Words typed before `new:`
  // were asked already, and cost nothing. The menu waits for the answer only
  // so long; without it, it opens with no such parts.
  async look(file: string, line: number): Promise<DraftView | undefined> {
    const at = this.#newLine(file, line);
    if (at && at.d.words && !this.#draftsFor(at.d.words)[0] && !this.#cache.get(this.site.catalog, at.doc.page, at.d.words)) {
      await Promise.race([this.#ask(at.doc.page, at.d.words), new Promise((r) => setTimeout(r, NEAR_WAIT_MS))]);
    }
    const view = this.draft(file, line);
    return view?.of !== undefined && !view.catalog && view.newVariant === undefined ? { ...view, uses: await this.#uses(view.of, file, line) } : view;
  }

  // Moves the preview to the next take (step 1) or the one before (-1),
  // round; or to take `to`, counted from 1, oldest first.
  async take(file: string, line: number, step: number, to?: number): Promise<DraftView | undefined> {
    const at = this.#draftLine(file, line);
    if (!at) return undefined;
    const takes = takesFor(this.#drafts.values(), at.key);
    const shown = this.#shown(at.key);
    if (takes.length < 2 || !shown) return this.draft(file, line);
    const next = to !== undefined ? takes[to - 1] : takes[(takes.indexOf(shown) + step + takes.length * 10) % takes.length]!;
    if (!next) return this.draft(file, line);
    if (next === shown) return this.draft(file, line);
    // Later than the take on screen, even within one millisecond, so two
    // moves in a row always end on the second.
    const chosen: DraftState = { ...next, chosen: Math.max(Date.now(), Math.max(shown.chosen ?? 0, shown.finished ?? shown.started) + 1) };
    this.#drafts.set(chosen.id, chosen);
    await saveState(this.site.root)(chosen);
    await this.#reopen();
    for (const f of this.#docs.keys()) this.#drawSoon(f);
    return this.draft(file, line);
  }

  // The takes cancelled before for these words, back on the line.
  async restore(file: string, line: number): Promise<DraftView | undefined> {
    const at = this.#newLine(file, line);
    if (!at) return undefined;
    await mkdir(join(this.site.root, DRAFTS), { recursive: true });
    for (const id of this.#earlier(at.d.words!)) {
      const from = join(this.site.root, DRAFT_LOGS, id);
      const to = join(this.site.root, DRAFTS, id);
      let state: DraftState;
      try {
        state = JSON.parse(await readFile(join(from, "state.json"), "utf8")) as DraftState;
        await rename(from, to);
      } catch {
        continue;
      }
      this.#drafts.set(id, state);
      await appendFile(join(this.site.root, DRAFT_INDEX), JSON.stringify({ id, words: state.words, status: state.status, name: state.name, outcome: "brought back" }) + "\n").catch(() => {});
    }
    await this.#reopen();
    for (const f of this.#docs.keys()) this.#drawSoon(f);
    return this.draft(file, line);
  }

  // Starts a draft for the `new:` line at `line`. A reroll passes what to
  // change ("" for another take); the draft shown stays until the new one is
  // ready.
  // `drafter` drafts this one alone, in place of the writer's default.
  // `variant` starts a new variant of the line's part, for the words after
  // its ":", which it starts from as its change.
  async build(file: string, line: number, opts: { change?: string; drafter?: Drafter; variant?: boolean } = {}): Promise<DraftView | undefined> {
    const at = this.#draftLine(file, line);
    if (!at || !this.#harness) return this.draft(file, line);
    if (!opts.drafter && !this.#canDraft()) return this.draft(file, line);
    let { words, key, variant } = at;
    const { of } = at;
    let change = opts.change;
    if (opts.variant && variant === undefined) {
      const asked = at.d.refine ? refineWords(at.d.refine.words) : "";
      if (of === undefined || asked === "") return this.draft(file, line);
      variant = at.d.plain!.part;
      words = asked;
      key = variantKey(variant, asked);
      change ??= asked;
    }
    // A catalog part changes only into a variant of it.
    if (variant === undefined && of !== undefined && !this.#isOwn(of)) return this.draft(file, line);
    const runKey = key;
    if (words.trim() === "") return this.draft(file, line);
    // One already starting or running: say where it is, once it has started.
    // One being stopped is waited out, and then this one starts: asked for
    // again before the tool has gone, the draft would otherwise never start.
    for (let already = this.#running.get(runKey); already; already = this.#running.get(runKey)) {
      await already.started;
      if (!already.stop.signal.aborted) return this.draft(file, line);
      await already.done.catch(() => {});
      if (this.#running.get(runKey) === already) this.#running.delete(runKey);
    }
    // Taken at once, before anything is awaited, so a second request for the
    // same words while this one starts finds it.
    const stop = new AbortController();
    let started!: () => void;
    const ready = new Promise<void>((r) => (started = r));
    const run = { id: "", stop, started: ready, done: ready as Promise<void> };
    this.#running.set(runKey, run);
    const src = splitLines(at.doc.text);
    const inside = at.d.close === undefined ? "" : src.slice(at.d.line + 1, at.d.close).join("\n");
    let made: Awaited<ReturnType<typeof newDraft>>;
    let previous: DraftState | undefined;
    // Snapshot the resolved drafter with its mode before any await, so a
    // default change while the draft starts never mismatches mode and tool.
    const resolved = this.#drafter?.(opts.drafter);
    const use = opts.drafter ?? resolved?.drafter;
    try {
      // Another take of a site's part starts from the take on screen, the
      // part as kept at first; a new variant, from the line's part as drawn.
      if (of !== undefined) await this.#original(key, of, words, variant);
      previous = change !== undefined || of !== undefined ? this.#shown(key) : undefined;
      made = await newDraft(this.site.root, words, resolved?.full, variant === undefined ? of : undefined, variant);
    } catch (err) {
      this.#running.delete(runKey);
      started();
      throw err;
    }
    const { dir, state } = made;
    run.id = state.id;
    const save = saveState(this.site.root);
    await save(state);
    this.#drafts.set(state.id, state);
    this.#onDraft?.(state);
    const site = this.site;
    const mode = this.#mode?.(use) ?? "tools";
    // A fast draft never stops to ask whether the catalog has the part; the
    // small model is asked beside it, for the line's note to say so if it
    // does. Words typed before `new:` were asked already.
    const cachedAsk = this.#cache.get(site.catalog, at.doc.page, words);
    if (mode === "fast" && of === undefined && !cachedAsk) void this.#ask(at.doc.page, words);
    const nearest = (() => {
      if (!cachedAsk) return undefined;
      const top = Object.entries(cachedAsk.parts).sort((a, b) => b[1] - a[1])[0];
      if (!top || top[1] < 0.35) return undefined;
      const part = site.catalog.parts[top[0]];
      return part && part.origin !== "site" && part.origin !== "draft" ? top[0] : undefined;
    })();
    // What the words ask for: asked once beside the first draft (carried by
    // takes), awaited briefly (<= 350 ms) to route curated craft examples and
    // structural brief hints without noticeably delaying the draft. A new
    // variant's first take asks the same of its change, on the same budget;
    // its later takes carry the answer.
    const carried = (previous ?? this.#shown(key))?.traits;
    const firstVariantTake = variant !== undefined && previous?.original === true && !!change?.trim();
    const traits: Promise<Record<string, number> | undefined> = carried ? Promise.resolve(carried)
      : !this.#traits ? Promise.resolve(undefined)
      : of === undefined ? this.#traits(words).catch(() => undefined)
      : firstVariantTake ? this.#traits(change!).catch(() => undefined)
      : Promise.resolve(undefined);
    run.done = (async () => {
      let end: DraftState;
      try {
        const routedTraits = carried ?? (previous && !firstVariantTake ? undefined : await Promise.race([
          traits,
          new Promise<undefined>((r) => setTimeout(() => r(undefined), 350)),
        ]));
        end = await runDraft(site, dir, state, {
          words, inside,
          ...(previous ? { previous: { dir: join(this.site.root, DRAFTS, previous.id), change: change ?? "", ...(previous.original ? { original: true } : {}) } } : {}),
          ...(variant !== undefined ? { variant } : of !== undefined ? { of } : {}),
          ...(at.doc.page === "site" && variant === undefined && of === undefined ? { frame: true } : {}),
          ...(routedTraits ? { traits: routedTraits } : {}),
          ...(nearest ? { nearest } : {}),
          ...(previous?.session ? { resume: previous.session } : {}),
          ...(use ? { use } : {}),
          mode,
        }, this.#harness!, stop.signal, save);
      } catch (err) {
        end = { ...state, status: "failed", message: (err as Error).message, finished: Date.now() };
        await save(end).catch(() => {});
      }
      if (this.#running.get(runKey) === run) this.#running.delete(runKey);
      // Stopped: cancel took it away already.
      if (!this.#drafts.has(state.id)) return;
      this.#drafts.set(state.id, end);
      // A new take joins the ones before it and goes on screen; drafts that
      // failed go to the record.
      if (end.status === "ready") {
        for (const old of this.#draftsFor(key)) if (old.id !== end.id && old.status === "failed") await this.#forget(old.id, "replaced");
      }
      await this.#reopen();
      this.#onDraft?.(end);
      // After the draft is on screen, and only while it is still this
      // take: an answer that is late by then is left out.
      const asked = await Promise.race([traits, new Promise<undefined>((r) => setTimeout(() => r(undefined), TRAITS_WAIT_MS))]);
      if (asked && this.#drafts.get(state.id) === end) {
        const kept = { ...end, traits: asked };
        this.#drafts.set(state.id, kept);
        await save(kept).catch(() => {});
      }
    })();
    started();
    for (const f of this.#docs.keys()) this.#drawSoon(f);
    return this.draft(file, line);
  }

  // The writer keeps the draft shown for the line: the site's own part, or,
  // with `global`, the catalog's, for every theme. The line becomes the part.
  async keep(file: string, line: number, global: boolean): Promise<DraftDone> {
    const own = this.#draftLine(file, line);
    if (own?.variant !== undefined) return this.#keepVariant(file, line, global);
    if (own?.of !== undefined) return this.#isOwn(own.of) ? this.#keepOwn(own.key, own.of, global) : { error: "there is no take to keep on this line" };
    const at = this.#newLine(file, line);
    const shown = at && this.#shown(at.d.words!);
    if (!at || !shown?.name) return { error: "there is no draft to keep on this line" };
    const dir = join(this.site.root, DRAFTS, shown.id);
    const lead = opener(splitLines(at.doc.text)[line] ?? "");
    const framed = at.doc.page === "site";
    if (global && framed) return { error: "a frame part is this site's own" };
    let version: number | undefined;
    try {
      if (global) version = await makeGlobal(this.site.themeDir, dir, shown.name);
      else await keepLocal(this.site.root, dir, shown.name);
    } catch (err) {
      return { error: (err as Error).message };
    }
    await this.#stop(at.d.words!, "dropped");
    for (const d of this.#draftsFor(at.d.words!)) await this.#forget(d.id, d.id === shown.id ? (global ? "kept for every theme" : "kept for the site") : "another take was kept");
    await this.#reopen();
    if (framed) {
      const doc = this.#docs.get(file) ?? at.doc;
      const text = keepFrameText(doc.text, line, at.d.close, shown.name, this.site.catalog, this.#resolve("site", doc.chosen));
      return { text, part: this.#kept(shown.name) };
    }
    return {
      replace: `${lead} ${shown.name}`, ...this.#drop(at.d, shown.name), ...(version === undefined ? {} : { version }),
      part: this.#kept(shown.name),
    };
  }

  // A kept part's name and settings, for the editor to say what it can do.
  #kept(name: string): NonNullable<DraftDone["part"]> {
    const settings = Object.entries(partOrVariant(this.site.catalog, name)?.settings ?? {}).map(([name, def]) => ({
      name,
      values: def.type === "choice" ? Object.keys(def.values) : def.type === "level" ? Object.keys(def.levels) : def.type === "flag" ? ["true", "false"] : [],
    }));
    return { name, settings };
  }

  // Keeps the take of a new variant on screen in parts/<part>--<name>/, and
  // the line asks for it; the words after its ":" have done their job. The
  // line's part as it was, on screen, is going back.
  async #keepVariant(file: string, line: number, global: boolean): Promise<DraftDone> {
    if (global) return { error: "a variant is this site's own" };
    const at = this.#draftLine(file, line)!;
    const shown = this.#shown(at.key);
    if (!shown?.name || shown.original) return this.cancel(file, line);
    try {
      const everywhere = this.#everywhereOf(at.variant!);
      await keepLocal(this.site.root, join(this.site.root, DRAFTS, shown.id), shown.name);
      await setEverywhere(this.site.root, at.variant!, everywhere);
    } catch (err) {
      return { error: (err as Error).message };
    }
    await this.#stop(at.key, "dropped");
    for (const d of this.#draftsFor(at.key)) await this.#forget(d.id, d.id === shown.id ? "kept as a variant" : d.original ? "kept as it was" : "another take was kept");
    await this.#reopen();
    const now = this.#draftLine(file, line);
    const d = now?.d ?? at.d;
    return { replace: this.#withVariant(now?.doc ?? at.doc, d, shown.name.slice(at.variant!.length + 2)), part: this.#kept(at.variant!) };
  }

  // The variant of `of` every line of it draws, if one is: kept as it is
  // through a take or a new variant, whatever the take's part.yaml says.
  #everywhereOf(of: string): string | undefined {
    return Object.entries(this.site.own).find(([, o]) => o.part.origin === "site" && o.part.variant === of && o.part.everywhere)?.[0];
  }

  // The line's part with no variant (`plain`), keeping the words after its ":".
  plain(file: string, line: number): DraftDone {
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    if (!doc || !d?.plain) return { error: "this line places no part" };
    return { replace: this.#withVariant(doc, d, PLAIN, true) };
  }

  // The line's variant drawn for every line of its part that sets none, or,
  // with `on` false, none of them.
  async everywhere(file: string, line: number, on: boolean): Promise<DraftDone> {
    const at = this.#draftLine(file, line);
    const of = at?.of !== undefined && at.variant === undefined ? this.site.own[at.of]?.part.variant : undefined;
    if (of === undefined) return { error: "this line is not a variant" };
    try {
      await setEverywhere(this.site.root, of, on ? at!.of : undefined);
    } catch (err) {
      return { error: (err as Error).message };
    }
    await this.#reopen();
    return {};
  }

  // Keeps the take of a site's part on screen, under the same name, so every
  // page with it changes; or, with `global`, puts it in the catalog for every
  // theme, and the site's copy goes to the record. The line stays.
  async #keepOwn(key: string, of: string, global: boolean): Promise<DraftDone> {
    const shown = this.#shown(key);
    const dir = shown ? join(this.site.root, DRAFTS, shown.id) : join(this.site.root, "parts", of);
    let version: number | undefined;
    // A variant is this site's: the catalog has its part already.
    if (global && this.site.own[of]?.part.variant !== undefined) return { error: "a variant is this site's own" };
    if (global && this.site.own[of]?.part.place === "site") return { error: "a frame part is this site's own" };
    try {
      if (global) {
        version = await makeGlobal(this.site.themeDir, dir, of);
        await putAway(this.site.root, of).catch((err: Error) => {
          throw new Error(`${of} is in the catalog now, version ${version}, but parts/${of} could not be moved out of the site, so both have it; move it yourself: ${err.message}`);
        });
      } else if (shown && !shown.original) {
        const variant = this.site.own[of]?.part.variant;
        const everywhere = variant !== undefined ? this.#everywhereOf(variant) : undefined;
        await keepTake(this.site.root, dir, of);
        if (variant !== undefined) await setEverywhere(this.site.root, variant, everywhere);
      }
    } catch (err) {
      return { error: (err as Error).message };
    }
    await this.#stop(key, "dropped");
    for (const d of this.#draftsFor(key)) {
      await this.#forget(d.id, d.id !== shown?.id ? "another take was kept" : global ? "kept for every theme" : d.original ? "kept as it was" : "kept for the site");
    }
    await this.#reopen();
    return { ...(version === undefined ? {} : { version }), part: this.#kept(of) };
  }

  // Takes a site's own part away: its takes go, and its files go to the
  // record (.rubric/logs/removed/), not deleted. The lines using it stay,
  // and say the part is unknown.
  async remove(file: string, line: number): Promise<DraftDone> {
    const at = this.#draftLine(file, line);
    if (at?.of === undefined || at.variant !== undefined || !this.#isOwn(at.of)) return { error: "this line is not one of the site's own parts" };
    await this.#stop(at.key, "the part was removed");
    let removed: string;
    try {
      removed = await putAway(this.site.root, at.of);
      // Its variants go with it: they are drawings of it.
      for (const v of variantsOf(this.site.root, at.of)) await putAway(this.site.root, v);
    } catch (err) {
      return { error: (err as Error).message };
    }
    for (const d of this.#draftsFor(at.key)) await this.#forget(d.id, "the part was removed");
    const variant = this.site.own[at.of]?.part.variant;
    await this.#reopen();
    // A variant's own line goes back to its part, which still draws.
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    if (variant !== undefined && doc && d?.plain?.part === variant) return { removed, replace: this.#withVariant(doc, d, PLAIN, true) };
    return { removed };
  }

  // The writer doesn't want a new part: every draft for the line goes, and
  // the line goes back to words.
  async cancel(file: string, line: number): Promise<DraftDone> {
    const own = this.#draftLine(file, line);
    // A new variant: back to the line's part as it was, without the words.
    if (own?.variant !== undefined) {
      await this.#stop(own.key, "cancelled");
      for (const d of this.#draftsFor(own.key)) await this.#forget(d.id, d.original ? "kept as it was" : "cancelled");
      await this.#reopen();
      for (const f of this.#docs.keys()) this.#drawSoon(f);
      const text = splitLines(own.doc.text)[line] ?? "";
      return { replace: own.d.refine ? text.slice(0, own.d.refine.colon).trimEnd() : text };
    }
    // Another take of a site's part: back to the part as it was kept.
    if (own?.of !== undefined) {
      await this.#stop(own.key, "cancelled");
      for (const d of this.#draftsFor(own.key)) await this.#forget(d.id, d.original ? "kept as it was" : "cancelled");
      await this.#reopen();
      for (const f of this.#docs.keys()) this.#drawSoon(f);
      return {};
    }
    const at = this.#newLine(file, line);
    if (!at) return { error: "this is not a new: line" };
    const words = at.d.words!;
    await this.#stop(words, "cancelled");
    for (const d of this.#draftsFor(words)) await this.#forget(d.id, "cancelled");
    (at.doc.cancelled ??= new Set()).add(words);
    await this.#reopen();
    return { replace: `${opener(splitLines(at.doc.text)[line] ?? "")} ${words}` };
  }

  // Taking too long: only the draft being made stops. A draft already made
  // for the line stays, to keep or reroll, and the line stays as it is.
  async stop(file: string, line: number): Promise<DraftDone> {
    const at = this.#draftLine(file, line);
    if (!at) return { error: "this line has no draft" };
    await this.#stop(at.key, "stopped");
    // A site's part with no other take than itself is just the part again.
    const left = this.#draftsFor(at.key);
    if (at.of !== undefined && left.every((d) => d.original)) for (const d of left) await this.#forget(d.id, "kept as it was");
    await this.#reopen();
    for (const f of this.#docs.keys()) this.#drawSoon(f);
    return {};
  }

  // One of the catalog's parts near the words, chosen by the writer from
  // the list, in place of the line.
  async use(file: string, line: number, part: string): Promise<DraftDone> {
    const at = this.#newLine(file, line);
    if (!at) return { error: "no new part is asked for on this line" };
    // The list is closed either way: the preview stops drawing its part.
    this.peek(file, line);
    if (!this.#near(at.doc.page, at.d.words!).some((n) => n.name === part)) return { error: `${part} is not one of the parts near this line` };
    return { replace: `${opener(splitLines(at.doc.text)[line] ?? "")} ${part}`, ...this.#drop(at.d, part) };
  }

  // A part that takes nothing inside has no block, so the `new:` line's closer goes.
  #drop(d: Directive, part: string): { drop?: number } {
    return this.site.catalog.parts[part]?.empty && d.close !== undefined ? { drop: d.close } : {};
  }

  // Waits for every draft in flight. For tests.
  async drafted(): Promise<void> {
    while (this.#running.size > 0) await Promise.all([...this.#running.values()].map((r) => r.done));
    await this.settle();
  }

  async #stop(key: string, outcome: string): Promise<void> {
    const run = this.#running.get(key);
    if (!run) return;
    run.stop.abort();
    // A run still starting has no id yet; its work starts once it has one.
    for (let waited: Promise<void> | undefined; waited !== run.done; ) {
      waited = run.done;
      this.#drafts.delete(run.id);
      await waited.catch(() => {});
    }
    if (this.#running.get(key) === run) this.#running.delete(key);
    await this.#forget(run.id, outcome);
  }

  // The writer is done with a draft: it leaves the drafts, and goes, whole,
  // to the drafts' log with what became of it, and a line in the index.
  async #forget(id: string, outcome: string): Promise<void> {
    this.#drafts.delete(id);
    if (!id) return;
    const root = this.site.root;
    const from = join(root, DRAFTS, id);
    const state = await readFile(join(from, "state.json"), "utf8").then((t) => JSON.parse(t) as DraftState).catch(() => undefined);
    try {
      await mkdir(join(root, DRAFT_LOGS), { recursive: true });
      // Brought back once and cancelled again: the newer copy replaces it.
      await rm(join(root, DRAFT_LOGS, id), { recursive: true, force: true });
      await rename(from, join(root, DRAFT_LOGS, id));
    } catch {
      await rm(from, { recursive: true, force: true });
    }
    if (!state) return;
    const line = {
      id, words: state.words, ...(state.of !== undefined ? { of: state.of } : {}), ...(state.variant !== undefined ? { variant: state.variant } : {}), by: state.by, status: state.status, name: state.name, message: state.message, outcome,
      started: new Date(state.started).toISOString(),
      seconds: state.finished ? Math.round((state.finished - state.started) / 1000) : undefined,
      // What it took, to study the tools and the brief by.
      kind: state.kind, change: state.change, traits: state.traits, mode: state.mode, drafter: state.drafter, brief: state.brief, runs: state.runs,
      // Passed the checks the first time they ran; nothing when they never did.
      firstTry: state.refused === undefined ? undefined : state.refused === 0,
      resumed: state.resumed, ...state.stats,
    };
    await appendFile(join(root, DRAFT_INDEX), JSON.stringify(line) + "\n").catch(() => {});
  }

  // The site again, with its own parts and drafts as they are now on disk.
  async #reopen(): Promise<void> {
    try {
      await this.reload(await openSite(this.site.root, this.lineTheme));
    } catch {}
  }

  // A note on each figure line with an active, ready, or failed picture
  // alteration, for the editor's gutter, status bar, and clock.
  #alterNotes(doc: Doc): Note[] {
    const src = splitLines(doc.text);
    return scan(doc.text, this.site.catalog).directives.flatMap((d): Note[] => {
      if (d.plain?.part !== MEDIA_PART) return [];
      const key = this.#pictureKey(d.plain, d.close === undefined ? "" : src.slice(d.line + 1, d.close).join("\n"));
      if (!key) return [];
      const takes = this.alter.takes(key);
      if (takes.length === 0) return [];
      const last = takes.at(-1)!;
      const at = { line: d.line, start: 0, end: src[d.line]!.length };
      if (last.status === "running") {
        return [{ ...at, code: "altering" as const, severity: "information" as const, message: "altering", data: { started: last.started } }];
      }
      const ready = takes.filter((t) => t.status === "ready");
      if (ready.length > 0) {
        return [{ ...at, code: "alter-ready" as const, severity: "information" as const, message: "altered image ready", data: { takes: ready.length } }];
      }
      if (last.status === "failed") {
        return [{ ...at, code: "alter-failed" as const, severity: "warning" as const, message: last.message ?? "alter failed", data: { status: "failed", ...(last.message ? { message: last.message } : {}) } }];
      }
      return [];
    });
  }

  // A note on each `new:` line saying where its draft is.
  #newNotes(doc: Doc): Note[] {
    const src = splitLines(doc.text);
    const notes: Note[] = [];
    for (const d of scan(doc.text, this.site.catalog).directives) {
      if (d.kind !== "new") continue;
      const at = { line: d.line, start: 0, end: src[d.line]!.length };
      const words = d.words ?? "";
      const newest = this.#draftsFor(words)[0];
      const shown = this.#shown(words);
      // A ready line is about the take on screen, which is the one Keep keeps.
      const latest = newest?.status === "ready" && shown ? shown : newest;
      const showing = shown?.name ? `; ${shown.name} in the preview meanwhile` : "";
      // The block's last line, for the editor to mark the whole block.
      const close = d.close === undefined ? {} : { close: d.close };
      // What a ready draft can be set to, to judge it by before keeping it.
      const settings = latest?.status === "ready" && latest.name ? this.#kept(latest.name).settings : [];
      const sets = settings.length ? `. Settings: ${settings.map((t) => (t.values.length ? `${t.name}=${t.values.join("|")}` : `${t.name}=`)).join(" ")}` : "";
      const data = latest
        ? { data: { status: latest.status, ...(latest.name ? { name: latest.name } : {}), ...(latest.by ? { by: latest.by } : {}), started: latest.started, ...(shown?.name && shown !== latest ? { shown: shown.name } : {}), ...(latest.status === "failed" && latest.message ? { message: latest.message } : {}), ...this.#takes(words), ...close, ...(settings.length ? { settings } : {}) } }
        : { data: { status: "none", ...close, ...(() => {
          const earlier = words ? this.#earlier(words).length : 0;
          return earlier ? { earlier } : {};
        })() } };
      const here = { ...at, ...data };
      // The catalog's part the small model would place for the words, said
      // beside the draft and never in its way: it is sometimes too eager.
      const hit = words ? this.#cache.get(this.site.catalog, doc.page, words) : undefined;
      const part = hit?.outcome === "placed" ? hit.candidates[0]?.part : undefined;
      const near = part && this.site.catalog.parts[part] && this.site.catalog.parts[part]!.origin !== "draft" && part !== latest?.name
        ? `. Similar in the catalog: ${part}` : "";
      if (words === "") notes.push({ ...here, code: "new-part", severity: "information", message: "new: needs words after it" });
      else if (!this.#canDraft()) notes.push({ ...at, data: { ...here.data, noTool: true }, code: "new-part", severity: "information", message: "no drafting tool" });
      else if (!latest) notes.push({ ...here, code: "new-part", severity: "information", message: `new part: the accept key drafts it${near}` });
      else if (latest.status === "drafting") notes.push({ ...here, code: "drafting", severity: "information", message: `drafting${showing}${near}` });
      else if (latest.status === "ready") notes.push({ ...here, code: "draft-ready", severity: "information", message: `${latest.name} drafted, in the preview: the accept key keeps, rerolls or cancels${sets}${near}` });
      else notes.push({ ...here, code: "draft-failed", severity: "warning", message: `draft failed: ${latest.message ?? "no reason given"}. The accept key retries${showing}` });
    }
    // A site's own part being redrafted, or a new variant of a part: where
    // its takes are.
    for (const d of scan(doc.text, this.site.catalog).directives) {
      const own = this.#lineDrafts(doc, d);
      if (own === undefined) continue;
      const { key, variant } = own;
      const of = variant ?? own.of;
      const newest = this.#draftsFor(key)[0];
      if (!newest) continue;
      const shown = this.#shown(key);
      const latest = newest.status === "ready" && shown ? shown : newest;
      const here = {
        line: d.line, start: 0, end: src[d.line]!.length,
        data: {
          status: latest.status, name: variant !== undefined ? latest.name ?? of : of, of, ...(variant !== undefined ? { variant: true as const } : {}), ...(latest.by ? { by: latest.by } : {}), started: latest.started,
          ...(shown && shown !== latest ? { shown: shown.original ? "the kept one" : `take ${this.#takes(key).take}` } : {}),
          ...(latest.status === "failed" && latest.message ? { message: latest.message } : {}),
          ...this.#takes(key), ...(d.close === undefined ? {} : { close: d.close }),
        },
      };
      const what = variant !== undefined ? `a variant of ${of}` : `a take of ${of}`;
      if (latest.status === "drafting") notes.push({ ...here, code: "drafting", severity: "information", message: `drafting ${what}` });
      else if (latest.status === "ready") notes.push({ ...here, code: "draft-ready", severity: "information", message: `${shown?.original ? `${own.of} as ${variant !== undefined ? "it is" : "kept"}` : what}, in the preview: the accept key keeps, rerolls or goes back` });
      else notes.push({ ...here, code: "draft-failed", severity: "warning", message: `${what} failed: ${latest.message ?? "no reason given"}. The accept key retries or goes back` });
    }
    return notes;
  }

  // Completion of the plain form, on a line starting with ::: : the parts, then a part's settings, then a setting's values. Words
  // get nothing, by design: words are for Jev. An image setting's value, and
  // the address in a Markdown picture, get the site's pictures.
  complete(file: string, line: number, character: number): Completion[] {
    const doc = this.#docs.get(file);
    if (!doc) return [];
    if (scan(doc.text, this.site.catalog).code.has(line)) return [];
    const lineText = splitLines(doc.text)[line] ?? "";
    const picture = PICTURE_BEFORE.exec(lineText.slice(0, character));
    if (picture) return this.#pictures(picture[1]!, character - picture[1]!.length, character, false);
    const colons = /^:{3,}/.exec(lineText);
    if (!colons || character < colons[0].length) return [];

    const seg = lineText.slice(colons[0].length, character);
    // Words after a lone ":" are for Jev.
    if (/(^|\s):(\s|$)/.test(seg)) return [];
    const body = seg.trimStart();
    const bodyStart = character - body.length;
    const parts = this.#parts(doc.page);

    // The first token: a part name, or `theme` in rubric.md.
    if (!/\s/.test(body)) {
      const theme = doc.page === "site" && this.site.catalog.themes && THEME.startsWith(body)
        ? [{ label: THEME, detail: "the whole site's look, chosen from a list", kind: "part" as const, start: bodyStart, end: character, newText: THEME }]
        : [];
      return [...theme, ...Object.entries(parts)
        .filter(([name]) => name.startsWith(body))
        .map(([name, p]) => ({ label: name, detail: p.description, kind: "part" as const, start: bodyStart, end: character, newText: name }))];
    }

    const [first] = body.split(/\s+/);
    // The theme line, for an editor with no list of its own: the themes, and
    // the pieces after `palette=`, `pairing=` or `scale=`.
    const names = this.site.catalog.themes;
    if (first === THEME && names && doc.page === "site") {
      const token = body.split(/\s+/).at(-1)!;
      const tokenStart = character - token.length;
      const eq = token.indexOf("=");
      if (eq < 0) {
        return [
          ...names.themes.filter((n) => n.startsWith(token)).map((n) => ({ label: n, detail: "theme", kind: "value" as const, start: tokenStart, end: character, newText: n })),
          ...PIECES.filter((p) => p.startsWith(token)).map((p) => ({ label: `${p}=`, detail: `swap the theme's ${p}`, kind: "setting" as const, start: tokenStart, end: character, newText: `${p}=` })),
        ];
      }
      const key = token.slice(0, eq) as Piece;
      return (PIECES.includes(key) ? names[key] : [])
        .filter((n) => n.startsWith(token.slice(eq + 1)))
        .map((n) => ({ label: n, detail: key, kind: "value" as const, start: tokenStart + eq + 1, end: character, newText: n }));
    }
    // Settings and values are offered for any part, so a part in the wrong
    // place still reads as what it is; its diagnostic says where it goes.
    const all = this.site.catalog.parts;
    const part = first !== undefined && Object.hasOwn(all, first) ? all[first] : undefined;
    if (!part) return [];

    const token = /\S*$/.exec(body)![0];
    const tokenStart = character - token.length;
    const eq = token.indexOf("=");
    // The settings on the line besides the one typed, which say the variant it draws.
    const given = [...body.slice(0, body.length - token.length).matchAll(/([a-z][a-z0-9-]*)=("[^"]*"|\S+)/g)].map((m) => ({ key: m[1]!, value: m[2]!.replace(/^"|"$/g, "") }));
    const d = this.#directiveAt(doc, line);
    const take = d?.plain ? this.#drawAs(d, d.plain)?.part : undefined;
    if (eq === -1) {
      const used = new Set([...body.matchAll(/([a-z][a-z0-9-]*)=/g)].map((m) => m[1]));
      return Object.entries(settingsOf(this.site.catalog, first!, given, take))
        .filter(([name]) => !used.has(name) && name.startsWith(token))
        .map(([name, s]) => ({
          label: name,
          detail: name === SCOPE && part.place === "site" ? "where it shows" : s.type === "choice" || s.type === "level" ? `${s.type}, default ${s.default}` : s.type,
          kind: "setting",
          start: tokenStart,
          end: character,
          newText: `${name}=`,
        }));
    }

    const key = token.slice(0, eq);
    const typed = token.slice(eq + 1);
    const defs = settingsOf(this.site.catalog, first!, given, take);
    const def = Object.hasOwn(defs, key) ? defs[key] : undefined;
    // Where a frame part shows: the kinds it may show on not yet named, after the last comma.
    if (key === SCOPE && def && part.place === "site") {
      const comma = typed.lastIndexOf(",");
      const last = typed.slice(comma + 1);
      const named = new Set(scopeWords(typed.slice(0, comma + 1)).map((w) => w.word));
      const words: Record<string, string> = { home: "the home page", pages: "other pages and lists", posts: "posts" };
      return scopeAllowed(this.site.catalog, first!)
        .filter((k) => !named.has(k) && k.startsWith(last))
        .map((k) => ({ label: k, detail: words[k]!, kind: "value" as const, start: tokenStart + eq + 1 + comma + 1, end: character, newText: k }));
    }
    if (def?.type === "image") return this.#pictures(typed, tokenStart + eq + 1, character, true);
    const values =
      def?.type === "choice" ? def.values
      : def?.type === "level" ? def.levels
      : def?.type === "flag" ? { true: def.true ?? "yes", false: def.false ?? "no" }
      : {};
    return Object.entries(values)
      .filter(([v]) => v.startsWith(typed))
      .map(([v, description]) => ({ label: v, detail: description, kind: "value", start: tokenStart + eq + 1, end: character, newText: v }));
  }

  // The site's pictures whose address starts with what is typed. A setting's
  // value is quoted, so a value with a space in it still reads as one.
  #pictures(typed: string, start: number, end: number, quote: boolean): Completion[] {
    const prefix = typed.replace(/^"/, "");
    return pictures(this.site)
      .filter((p) => p.startsWith(prefix))
      .map((p) => {
        const newText = quote ? `"${p}"` : p;
        return { label: p, detail: "picture", kind: "file" as const, start, end, newText, ...(quote && !typed.startsWith('"') ? { filterText: p } : {}) };
      });
  }

  // Markdown for the line under the cursor: what a words line became and why,
  // or what a plain form's part and settings mean.
  hover(file: string, line: number): string | undefined {
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    if (!doc || !d) return undefined;
    const { parts } = this.site.catalog;

    if (d.plain && Object.hasOwn(parts, d.plain.part)) {
      const part = parts[d.plain.part]!;
      const out = [`**${d.plain.part}**: ${part.description}`];
      const defs = settingsOf(this.site.catalog, d.plain.part, d.plain.settings, this.#drawAs(d, d.plain)?.part);
      for (const s of d.plain.settings) {
        const def = defs[s.key];
        const meaning =
          def?.type === "choice" ? def.values[s.value]
          : def?.type === "level" ? def.levels[s.value]
          : undefined;
        out.push(`- \`${s.key}=${s.value}\`${meaning ? `: ${meaning}` : ""}`);
      }
      if (d.refine && refineWords(d.refine.words) !== "") {
        const hit = this.#cache.getRefine(this.site.catalog, d.plain.part, d.refine.words);
        out.push("", `After the colon, "${d.refine.words}": ${
          hit ? `asked; ${this.#refineSummary(d.plain.part, hit)}`
          : "waiting for Jev"}.`);
      }
      return out.join("\n");
    }

    if (d.kind !== "words" || d.words === undefined || doc.cancelled?.has(d.words)) return undefined;
    const hit = this.#cache.get(this.site.catalog, doc.page, d.words);
    if (!hit) {
      const error = this.#errors.get(this.#key(doc.page, d.words));
      return error ? (error.kind === "refused" ? "**Jev key refused.**" : `**Could not reach Jev.** ${error.message}`) : "Waiting for Jev.";
    }
    const ranked = Object.entries(hit.parts).sort((a, b) => b[1] - a[1]).map(([p, v]) => `${p} ${v.toFixed(2)}`).join(", ");
    const head =
      hit.outcome === "placed" ? `**Placed** as \`${hit.candidates[0]!.plain}\``
      : hit.outcome === "unsettled" ? `**Not sure** what this asks for: ${hit.candidates.map((c) => `\`${c.plain}\``).join(" or ")}`
      : "**Nothing in the catalog fits.**";
    const out = [head, "", `Fits ${hit.fits.toFixed(2)}. Parts: ${ranked}.`];
    for (const c of hit.candidates) {
      if (c.unsettled.length) out.push(`\`${c.part}\`: left at the default, since the line may or may not ask for it: ${c.unsettled.join(", ")}.`);
    }
    if (hit.outcome === "placed" && hit.candidates[1]) out.push(`Also close: \`${hit.candidates[1].plain}\`.`);
    out.push("", `Answered by ${hit.model}.`);
    return out.join("\n");
  }

  // Settings the words may ask for but no value clearly matches: say so, with
  // the values there are, rather than quietly keep the default.
  #unsettledMessage(partName: string, unsettled: string[]): string {
    const part = this.site.catalog.parts[partName];
    const each = unsettled.map((name) => {
      const def = part ? settingsOf(this.site.catalog, partName)[name] : undefined;
      const values = def?.type === "choice" ? Object.keys(def.values) : def?.type === "level" ? Object.keys(def.levels) : def?.type === "flag" ? ["true", "false"] : [];
      const at = def?.type === "choice" || def?.type === "level" ? ` (left at ${def.default})` : "";
      return values.length ? `${name} can be ${values.join(", ")}${at}` : name;
    });
    return `no value clearly matches what this asks of the ${partName}: ${each.join("; ")}`;
  }

  // Words after a ":" that ask more than the part's settings can say: what
  // was taken, then every value the part has, so the writer sees how near
  // the nearest is. "hard shadow" becomes shadow=deep, and the note says
  // deep is as far as shadow goes.
  #beyondMessage(partName: string, hit: Refined): string {
    const defs = settingsOf(this.site.catalog, partName);
    const took = Object.entries(hit.settings).map(([k, v]) => `${k}=${v}`);
    const offers = Object.entries(defs).flatMap(([name, def]) => {
      const values = def.type === "choice" ? Object.keys(def.values) : def.type === "level" ? Object.keys(def.levels) : def.type === "flag" ? ["true", "false"] : [];
      return values.length ? [`${name} ${values.join(", ")}`] : [];
    });
    const head = took.length ? `took ${took.join(" ")}, but some of this asks for more` : "this asks for more";
    return `${head} than ${partName}'s settings can say. ${offers.length ? `${partName} offers ${offers.join("; ")}` : `${partName} has no settings`}`;
  }

  // A `:::` line whose last token is a setting still being typed (a key, or
  // a key and "="): the part and settings before it, when they are one.
  #typedForm(text: string): { form: PlainForm; refine?: Refine; token: string } | undefined {
    const m = /^(\s*:{3,}\s*)(.*)$/.exec(text);
    if (!m) return undefined;
    const split = splitRefine(m[2]!, m[1]!.length);
    // One setting still being typed, anywhere after the part's name: blanked,
    // so the settings after it keep their columns.
    const tokens = [...split.plain.matchAll(/[a-z][a-z0-9-]*="[^"]*"|\S+/g)];
    for (const t of tokens.slice(1)) {
      if (!/^[a-z][a-z0-9-]*=?$/.test(t[0])) continue;
      const rest = split.plain.slice(0, t.index) + " ".repeat(t[0].length) + split.plain.slice(t.index + t[0].length);
      const form = parsePlain(rest, m[1]!.length);
      if (!isPlain(form, this.site.catalog)) continue;
      return { form: resolveAlias(form, this.site.catalog), ...(split.refine ? { refine: split.refine } : {}), token: t[0] };
    }
    return undefined;
  }

  // A part's setting being typed, by the start of a setting's name (`si`) or
  // its `=` (`size=`): not words for Jev. A word no setting starts with
  // (`::: steps please`) is still words.
  #typingSetting(text: string): boolean {
    const typed = this.#typedForm(text);
    if (!typed) return false;
    const names = Object.keys(settingsOf(this.site.catalog, typed.form.part, typed.form.settings));
    return typed.token.endsWith("=") ? names.includes(typed.token.slice(0, -1)) : names.some((n) => n.startsWith(typed.token));
  }

  #directiveAt(doc: Doc, line: number): Directive | undefined {
    return scan(doc.text, this.site.catalog).directives.find((d) => d.line === line);
  }

  #key(page: PageKind, words: string): string {
    return JSON.stringify([page, words]);
  }

  #rkey(part: string, words: string): string {
    return JSON.stringify(["refine", part, refineWords(words)]);
  }

  #refineSummary(part: string, hit: Refined): string {
    const said = Object.entries(hit.settings).map(([k, v]) => `${k}=${v}`);
    const out = [said.length ? `the words ask for ${said.join(" ")}` : "the words ask for no setting"];
    if (hit.unsettled.length) out.push(this.#unsettledMessage(part, hit.unsettled));
    if (hit.beyond > THRESHOLDS.yes) out.push(`some of it asks for more than ${part}'s settings can say`);
    return out.join("; ");
  }

  #schedule(file: string): void {
    clearTimeout(this.#timers.get(file));
    this.#timers.set(file, setTimeout(() => {
      this.#timers.delete(file);
      this.#askAll(file);
    }, this.pause()));
  }

  #askAll(file: string, except?: number): void {
    const doc = this.#docs.get(file);
    if (!doc) return;
    const lines = splitLines(doc.text);
    for (const d of scan(doc.text, this.site.catalog).directives) {
      if (
        d.kind === "words" && d.line !== except && d.words !== undefined && !this.#cache.get(this.site.catalog, doc.page, d.words) &&
        !this.#typingSetting(lines[d.line] ?? "")
      ) {
        void this.#ask(doc.page, d.words);
      }
      // Words after a ":" only once the writer has changed them, never on
      // opening a page, and only for a pin with nothing wrong in it.
      if (
        this.#refiner && d.plain && d.refine && d.line !== except && d.problems.length === 0 &&
        refineWords(d.refine.words) !== "" && Object.hasOwn(this.site.catalog.parts, d.plain.part) && !this.#ownOnly(d.plain.part) &&
        !this.#cache.getRefine(this.site.catalog, d.plain.part, d.refine.words)
      ) {
        void this.#askRefine(doc.page, d.plain.part, d.refine.words);
      }
    }
  }

  // The second pass, one request per distinct part and words in flight.
  #askRefine(page: PageKind, part: string, words: string): Promise<void> {
    const key = this.#rkey(part, words);
    const running = this.#inflight.get(key);
    if (running) return running;
    const done = (async () => {
      try {
        const { refined, error, errorKind, model } = await this.#refiner!(refineWords(words), part, page);
        if (!refined) {
          const message = error ?? "no answer";
          this.#errors.set(key, { message, kind: jevErrorKind(message, errorKind) });
        } else {
          this.#errors.delete(key);
          this.#cache.setRefine(this.site.catalog, part, words, refined, model);
          await this.#cache.save(this.site.cache);
        }
      } catch (err) {
        const message = (err as Error).message;
        this.#errors.set(key, { message, kind: jevErrorKind(message) });
      } finally {
        this.#inflight.delete(key);
      }
      for (const file of this.#docs.keys()) this.#drawSoon(file);
    })();
    this.#inflight.set(key, done);
    return done;
  }

  // One request per distinct line in flight. An answer is cached, an error is
  // remembered for the diagnostic, and every open page is drawn again.
  #ask(page: PageKind, words: string): Promise<void> {
    const key = this.#key(page, words);
    const running = this.#inflight.get(key);
    if (running) return running;
    const done = (async () => {
      try {
        const { resolution, model } = await this.#resolver(words, page);
        if (resolution.outcome === "error") {
          this.#errors.set(key, { message: resolution.message, kind: jevErrorKind(resolution.message, resolution.kind) });
        } else {
          this.#errors.delete(key);
          this.#cache.set(this.site.catalog, page, words, resolution, model);
          await this.#cache.save(this.site.cache);
        }
      } catch (err) {
        const message = (err as Error).message;
        this.#errors.set(key, { message, kind: jevErrorKind(message) });
      } finally {
        this.#inflight.delete(key);
      }
      for (const file of this.#docs.keys()) this.#drawSoon(file);
    })();
    this.#inflight.set(key, done);
    return done;
  }

  // Draws the page once changes pause, so a burst of keystrokes is one
  // rebuild and one reload, not one each.
  #drawSoon(file: string): void {
    clearTimeout(this.#draws.get(file));
    this.#draws.set(file, setTimeout(() => {
      this.#draws.delete(file);
      void this.#render(file);
    }, this.#drawMs));
  }

  async #render(file: string): Promise<void> {
    const doc = this.#docs.get(file);
    if (!doc) return;
    // The text drawn, which the starters are read against: the writer may
    // type on while it's written.
    const text = doc.text;
    // Its version, which the notes are published under.
    const version = doc.version;
    // A part looked at on an empty line or a line of words: drawn there, its
    // closer added, while the notes and starters stay those of the text.
    const as = this.#lineAs?.file === file ? this.#lineAs : undefined;
    if (as) {
      const lines = splitLines(text);
      const was = lines[as.line];
      // Only while the line is still empty or still a line of words.
      const d = was === undefined ? undefined : this.#directiveAt(doc, as.line);
      if (was !== undefined && (was.trim() === "" || d?.kind === "words")) {
        const head = `${was.trim() === "" ? ":::" : opener(was)} ${as.part}`;
        const block = this.site.catalog.parts[as.part]?.empty || was.trim() !== "" ? [head] : [head, ":::"];
        lines.splice(as.line, 1, ...block);
        // Counted as the writer's text: the cursor is in its lines.
        await this.#write(doc.rel, doc.page, lines.join("\n"), doc.chosen, doc.cancelled, splitLines(text).length);
        return;
      }
    }
    const { entries, diagnostics } = await this.#write(doc.rel, doc.page, text, doc.chosen, doc.cancelled);
    const routes = await this.#routes();
    const place = this.#place(doc.page);
    this.#sendStarters(file, { ...doc, text }, entries);
    this.#publish(file, [
      ...diagnostics.map((d): Note => {
        const fix = fixesFor(text, this.site.catalog, place, d).find((f) => f.preferred);
        return {
          ...d,
          severity: d.code === "other-skin" || d.code === "theme-unpicked" ? "information" : "warning",
          ...(fix ? { data: { fix: toNoteFix(fix) } } : {}),
        };
      }),
      ...this.#wordsNotes(doc, entries),
      ...this.#neededNotes(doc, entries),
      ...this.#refineNotes(doc),
      ...this.#fileNotes(doc),
      ...this.#linkNotes(doc, routes),
      ...this.#newNotes(doc),
      ...this.#alterNotes(doc),
    ].sort((a, b) => a.line - b.line || a.start - b.start), version);
  }

  // One-edit fixes for core diagnostics intersecting `range` (LSP codeAction).
  codeActions(file: string, range: { start: { line: number; character: number }; end: { line: number; character: number } }): Fix[] {
    const doc = this.#docs.get(file);
    if (!doc) return [];
    const place = this.#place(doc.page);
    const out = doc.page === "site"
      ? frame(doc.text, this.site.catalog, this.#resolve("site", doc.chosen), this.#drawAs).output
      : preprocess(doc.text, this.site.catalog, this.#resolve(doc.page, doc.chosen, doc.cancelled), "writing", this.#drawIn(doc.text));
    const actions: Fix[] = [];
    for (const d of out.diagnostics) {
      if (d.line < range.start.line || d.line > range.end.line) continue;
      if (d.line === range.start.line && d.end < range.start.character) continue;
      if (d.line === range.end.line && d.start > range.end.character) continue;
      actions.push(...fixesFor(doc.text, this.site.catalog, place, d));
    }
    // Only an address missing https:// has a fix, and it needs no table.
    const loose = makeRoutes([], { publish: false, unchecked: true });
    for (const d of linkProblems(doc.text, scan(doc.text, this.site.catalog).code, { routes: loose, hasFile: () => true, draft: true })) {
      if (d.line < range.start.line || d.line > range.end.line) continue;
      if (d.line === range.start.line && d.end < range.start.character) continue;
      if (d.line === range.end.line && d.start > range.end.character) continue;
      actions.push(...fixesFor(doc.text, this.site.catalog, place, d));
    }
    return actions;
  }

  // The empty blocks of a page whose parts have a starter.
  starters(file: string): Starter[] {
    const doc = this.#docs.get(file);
    return doc ? this.#startersOf(doc, preprocess(doc.text, this.site.catalog, this.#resolve(doc.page, doc.chosen, doc.cancelled)).entries) : [];
  }

  #startersOf(doc: Doc, entries: Entry[]): Starter[] {
    if (doc.page === "site") return [];
    const src = splitLines(doc.text);
    const out: Starter[] = [];
    for (const e of entries) {
      if (!e.placed || !e.plain || e.close === undefined) continue;
      const name = e.plain.split(/\s/)[0]!;
      const body = this.site.catalog.parts[name]?.body;
      if (!body) continue;
      if (!src.slice(e.line + 1, e.close).every((l) => l.trim() === "")) continue;
      out.push({ line: e.line, close: e.close, opener: src[e.line]!, part: name, body: body.replace(/\n+$/, "").split("\n") });
    }
    return out;
  }

  #sendStarters(file: string, doc: Doc, entries: Entry[]): void {
    if (!this.#onStarters) return;
    const starters = this.#startersOf(doc, entries);
    const own = this.#ownLines(doc);
    const key = JSON.stringify([starters, own]);
    if (this.#starters.get(file) === key) return;
    this.#starters.set(file, key);
    this.#onStarters(file, starters, own);
  }

  // The lines of a page placing the site's own parts.
  ownLines(file: string): OwnLine[] {
    const doc = this.#docs.get(file);
    return doc ? this.#ownLines(doc) : [];
  }

  #ownLines(doc: Doc): OwnLine[] {
    const src = splitLines(doc.text);
    return scan(doc.text, this.site.catalog).directives.flatMap((d): OwnLine[] => {
      const own = this.#lineDrafts(doc, d);
      if (own === undefined) {
        // A catalog part that can't have variants: the editor says so.
        const part = d.plain?.part;
        return part !== undefined && this.site.catalog.parts[part]?.place === this.#place(doc.page) && Object.hasOwn(this.site.catalog.parts, part) && !this.#isOwn(part) && !changeable(this.site.shared, part, this.site.themeDir)
          ? [{ line: d.line, opener: src[d.line]!, part, catalog: true as const, fixed: true as const }]
          : [];
      }
      const { takes } = this.#takes(own.key);
      // By the part the line names, which the editor finds it by.
      const variant = this.site.own[own.of]?.part.variant;
      return [{ line: d.line, opener: src[d.line]!, part: d.plain!.part, ...(takes ? { takes } : {}), ...(this.#isOwn(own.of) ? {} : { catalog: true as const }), ...(variant !== undefined ? { variant: own.of.slice(variant.length + 2) } : {}) }];
    });
  }

  // A line with a new variant's take on screen, for the words after its
  // ":", draws that take; the line's part as it was draws as itself.
  #drawAs: DrawAs = (d, form) => {
    const words = d.refine ? refineWords(d.refine.words) : "";
    const shown = words ? this.#shown(variantKey(form.part, words)) : undefined;
    return shown?.name && !shown.original ? { ...form, part: shown.name, settings: form.settings.filter((s) => s.key !== VARIANT) } : undefined;
  };

  // The same, for drawing the page `text` into content/: a figure with a
  // take of its picture on screen draws that too.
  #drawIn(text: string): DrawAs {
    return (d, form) => this.#drawAs(d, form) ?? this.#mediaTake(d, form, text);
  }

  // A figure whose picture has a take on screen draws that take, as the
  // variant it draws.
  #mediaTake(d: Directive, form: PlainForm, text: string): PlainForm | undefined {
    if (form.part !== MEDIA_PART) return undefined;
    const src = splitLines(text);
    const key = this.#pictureKey(form, d.close === undefined ? "" : src.slice(d.line + 1, d.close).join("\n"));
    const take = key ? this.alter.drawn(key) : undefined;
    if (!take?.file && take?.status !== "running") return undefined;
    const settings = form.settings.filter((s) => s.key !== MEDIA).map((s) => ({ ...s }));
    return drawnForm({ ...form, settings: [...settings, { key: MEDIA, value: previewKey(take.id), keySpan: form.partSpan, valueSpan: form.partSpan }] as PlainForm["settings"] }, this.site.catalog);
  }

  // The first Markdown image address inside a block, with or without <…> for spaces.
  #firstImage(inside: string): string | undefined {
    const m = /!\[[^\]]*\]\(\s*(?:<([^>]+)>|([^)\s]+))/.exec(inside);
    return m ? (m[1] ?? m[2]) : undefined;
  }

  // The key a figure's takes are found by: its kept media, else its picture.
  #pictureKey(form: PlainForm, inside: string): string | undefined {
    const media = form.settings.find((s) => s.key === MEDIA)?.value;
    if (media && Object.hasOwn(this.site.media, media)) return `media:${media}`;
    const src = this.#firstImage(inside);
    return src ? `src:${src}` : undefined;
  }

  // A figure line's picture: what a take of it starts from and keeps as
  // its original. Undefined for a line that is no figure.
  figure(file: string, line: number): FigurePicture | undefined {
    const doc = this.#docs.get(file);
    const d = doc && this.#directiveAt(doc, line);
    if (!doc || !d?.plain || d.plain.part !== MEDIA_PART) return undefined;
    const src = splitLines(doc.text);
    const inside = d.close === undefined ? "" : src.slice(d.line + 1, d.close).join("\n");
    const key = this.#pictureKey(d.plain, inside);
    const address = this.#firstImage(inside);
    const onDisk = (a: string | undefined) => {
      if (!a || !a.startsWith("/")) return undefined;
      let path = a.replace(/[?#].*$/, "");
      try {
        path = decodeURIComponent(path);
      } catch {}
      for (const dir of this.site.static) {
        const at = join(dir, path);
        try {
          if (statSync(at).isFile()) return at;
        } catch {}
      }
      return undefined;
    };
    const media = d.plain.settings.find((s) => s.key === MEDIA)?.value;
    const kept = media && Object.hasOwn(this.site.media, media) ? this.site.media[media]! : undefined;
    const picture = onDisk(address);
    if (kept) {
      // An edited photo is edited again; a moving one starts from its original.
      const source = kept.kind === "image" ? kept.file : kept.original ?? picture;
      return { key: key!, ...(source ? { source } : {}), ...(kept.original ?? picture ? { original: kept.original ?? picture } : {}), of: kept.name };
    }
    if (!key) return { key: `line:${file}:${line}` };
    return { key, ...(picture ? { source: picture, original: picture } : {}) };
  }

  // Alter image… on a figure line: its takes as they are, or an action on
  // them. Keep answers with the line to put in its place.
  async alterLine(file: string, line: number, p: { action?: "build" | "reroll" | "take" | "keep" | "cancel"; mode?: string; prompt?: string; to?: number; asNew?: boolean; drafter?: Drafter }): Promise<AlterView | { replace: string; name: string; view: AlterView } | { error: string } | undefined> {
    const picture = this.figure(file, line);
    if (!picture) return undefined;
    switch (p.action) {
      case "build":
      case "reroll": {
        const last = this.alter.takes(picture.key).at(-1);
        const mode = (ALTER_MODES as readonly string[]).includes(p.mode ?? "") ? p.mode as AlterMode : last?.mode;
        const prompt = p.prompt?.trim() || last?.prompt || "";
        if (!mode) return { error: "No mode" };
        const started = await this.alter.start(picture, mode, prompt, p.drafter);
        if ("error" in started) return started;
        break;
      }
      case "take":
        this.alter.take(picture.key, Number.isInteger(p.to) ? Math.max(0, p.to!) : 0);
        break;
      case "cancel":
        await this.alter.cancel(picture.key);
        break;
      case undefined:
        return this.alter.view(picture);
      case "keep": {
        const kept = await this.alter.keep(picture.key, p.asNew === true);
        if ("error" in kept) return kept;
        await this.#reopen();
        const set = await this.part(file, line, { name: MEDIA, value: kept.name });
        const view = this.alter.view(this.figure(file, line) ?? picture);
        const ok = set && "replace" in set;
        // Write data/media.json now so the kept media exists before the editor
        // applies `replace`, but skip redrawing `file` itself while its line
        // still lacks `media=<name>` (the editor's didChange draws it once).
        await this.#altered(ok ? file : undefined);
        return ok ? { replace: set.replace, name: kept.name, view } : { error: "The line could not take it" };
      }
    }
    await this.#altered();
    return this.alter.view(picture);
  }

  // A take started, finished or went away: the preview draws it.
  async #altered(skip?: string): Promise<void> {
    await this.#tree(true);
    for (const f of this.#docs.keys()) if (f !== skip) this.#drawSoon(f);
    this.#onAlter?.();
  }

  // The cache's lookup, with the pick the writer has moved to in its place,
  // and nothing for words whose draft was cancelled.
  #resolve(page: PageKind, chosen: Doc["chosen"], cancelled?: Set<string>): Resolve {
    const cached = this.#cache.resolver(this.site.catalog, page);
    return (words, kind) => {
      // A `new:` line draws its finished draft, while the writer looks at it.
      if (kind === "new") {
        const name = this.#peek?.words === words ? this.#peek.part : this.#shown(words)?.name;
        return name && Object.hasOwn(this.site.catalog.parts, name) ? parsePlain(name) : undefined;
      }
      if (cancelled?.has(words)) return undefined;
      return chosen?.words === words ? parsePlain(chosen.plain) : cached(words);
    };
  }

  async #write(rel: string, page: PageKind, text: string, chosen?: Doc["chosen"], cancelled?: Set<string>, lines?: number) {
    if (page === "site") return this.#writeFrame(text, chosen);
    const out = preprocess(text, this.site.catalog, this.#resolve(page, chosen, cancelled), "writing", this.#drawIn(text));
    // Half-typed front matter is never handed to Hugo; the page it last read
    // stays until the front matter parses again.
    const broken = frontMatterProblem(text);
    if (broken) out.diagnostics.unshift(broken);
    // Renders overlap (a keystroke, an answer arriving), so each file is
    // written whole and in order, through a folder Hugo does not watch.
    const tmp = join(this.site.root, ".rubric/tmp");
    const target = join(this.site.content, rel);
    const sidecar = join(this.site.root, ".rubric/sidecar", `${rel}.json`);
    const writes = [writeWhole(sidecar, JSON.stringify(out.entries, null, 2) + "\n", tmp)];
    // The live preview's markers and starters: the editor's content/ is a
    // preview; `rubric build` writes the page without them.
    const running = (key: string) => this.#draftsFor(key)[0]?.status === "drafting";
    const content = liveContent(text, out, this.site.catalog, running, (d) => {
      if (d.kind === "new") return running(d.words ?? "");
      if (d.plain?.part === MEDIA_PART) {
        const src = splitLines(text);
        const key = this.#pictureKey(d.plain, d.close === undefined ? "" : src.slice(d.line + 1, d.close).join("\n"));
        if (key && this.alter.takes(key).some((t) => t.status === "running")) return true;
      }
      const own = this.#lineDrafts({ page }, d);
      return own !== undefined && running(own.key);
    });
    const changed = !broken && this.#written.get(target) !== content;
    if (changed) {
      this.#written.set(target, content);
      writes.push(writeWhole(target, content, tmp));
    }
    await Promise.all(writes);
    if (!broken) this.#onWrote?.(rel, lines ?? splitLines(text).length, changed);
    return out;
  }

  // rubric.md becomes the frame page, a list the layout draws around every
  // page; Hugo reads it but never publishes it. It carries the theme too: the
  // one the writer is looking at in the editor's list, else the theme line's.
  // A new theme on the line may bring another skin, so the site is opened
  // again in it, as when hugo.toml changes.
  async #writeFrame(text: string, chosen?: Doc["chosen"]) {
    this.#frame = { text, ...(chosen ? { chosen } : {}) };
    const { entries, output } = frame(text, this.site.catalog, this.#resolve("site", chosen), this.#drawAs);
    // The writer chose the theme they were looking at: the line has it now.
    if (this.#themePreview && formatThemeLine(this.#themePreview) === formatThemeLine(output.theme ?? {})) this.#themePreview = undefined;
    const tmp = join(this.site.root, ".rubric/tmp");
    const target = join(this.site.content, FRAME_PAGE);
    const page = framePage(entries, this.#themePreview ?? output.theme);
    const writes = [writeWhole(join(this.site.root, ".rubric/sidecar/rubric.md.json"), JSON.stringify(output.entries, null, 2) + "\n", tmp)];
    if (this.#written.get(target) !== page) {
      this.#written.set(target, page);
      writes.push(writeWhole(target, page, tmp));
    }
    await Promise.all(writes);
    if (output.theme?.name !== this.lineTheme) {
      this.lineTheme = output.theme?.name;
      const wanted = this.lineTheme ?? this.site.fallback.name;
      if (wanted !== this.site.theme || this.site.themes[wanted]?.shelf) void this.#retheme();
    }
    return output;
  }

  // The theme rubric.md's line names, if it names one; hugo.toml's is used
  // without one.
  lineTheme: string | undefined;
  #frame: { text: string; chosen?: Doc["chosen"] } | undefined;
  #themePreview: ThemeChoice | undefined;
  #retheming: Promise<void> | undefined;

  async #retheme(): Promise<void> {
    if (this.#retheming) return this.#retheming;
    this.#retheming = (async () => {
      try {
        let site = await openSite(this.site.root, this.lineTheme);
        // A theme from the shared shelf the line names: copied into the
        // site's themes/, so the site stands alone.
        if (site.themes[site.theme]?.shelf && (await adoptTheme(site.root, site.theme))) site = await openSite(this.site.root, this.lineTheme);
        if (site.theme !== this.site.theme || site.themes[site.theme]?.shelf !== this.site.themes[site.theme]?.shelf) await this.reload(site);
      } catch {}
    })();
    try {
      await this.#retheming;
    } finally {
      this.#retheming = undefined;
    }
    // The line may have changed again while the site was opened.
    const wanted = this.lineTheme ?? this.site.fallback.name;
    if (wanted !== this.site.theme) await this.#retheme();
  }

  // The writer is looking at a theme in the editor's list: every page is
  // drawn in it, until they choose one (and the line says so) or close the
  // list (undefined).
  async previewTheme(choice: ThemeChoice | undefined | null): Promise<void> {
    this.#themePreview = choice ?? undefined;
    // The list closed. An editor with no hold on rubric.md (the app) may have
    // just written its choice there, faster than the watcher passes it on:
    // read the file now, or the old theme is drawn for a moment between the
    // one looked at and the one chosen.
    if (!choice && this.#frame && !this.#docs.has(this.#rubric)) {
      const text = await readFile(this.#rubric, "utf8").catch(() => undefined);
      if (text !== undefined && !(await this.#openElsewhere()).has(this.#rubric)) this.#frame = { text };
    }
    if (this.#frame) await this.#writeFrame(this.#frame.text, this.#frame.chosen);
  }

  get #rubric(): string {
    return join(this.site.root, "rubric.md");
  }

  // Everything the editor's list shows, and the order to show it in: the
  // words on the theme line at `line`, if any, put the likely ones first.
  async themes(file: string, line?: number, rank?: ThemeRanker): Promise<ThemeList | undefined> {
    const doc = this.#docs.get(file);
    const d = doc && line !== undefined ? this.#directiveAt(doc, line) : undefined;
    const list = await this.#ordered(themeList(this.site), d?.kind === "theme" ? d.theme?.words : undefined, rank);
    if (d?.kind === "theme") list.current = d.theme!.choice;
    return list;
  }

  // The same list for an editor with no rubric.md open (the app): the
  // site's theme as drawn, the order by `words`, whether the site has a
  // post, and the sample post's address, drawn into content/ for the page.
  async siteThemes(words?: string, rank?: ThemeRanker): Promise<SiteThemeList> {
    const text = this.#docs.get(this.#rubric)?.text ?? (await readFile(this.#rubric, "utf8").catch(() => ""));
    const line = scan(text, this.site.catalog).directives.find((d) => d.kind === "theme")?.theme?.choice;
    const list = await this.#ordered(themeList(this.site), words?.trim() || undefined, rank);
    const post = await this.#hasPost();
    // Drawn on every request, so one a crashed server left is made current.
    await this.#sampleWrite;
    await (this.#sampleWrite = writeSample(this.site, this.#docs.keys()));
    // A line that names a theme takes nothing from hugo.toml; one that only
    // swaps a piece swaps it on hugo.toml's theme, swaps and all.
    const current = line?.name ? line : { ...this.site.fallback, ...line };
    return { ...list, current, post, sample: SAMPLE_URL };
  }

  // Whether the site has a post: a page under pages/posts/, on disk or open.
  async #hasPost(): Promise<boolean> {
    const posts = join(this.site.pages, "posts");
    for (const file of this.#docs.keys()) if (!relative(posts, file).startsWith("..") && file.endsWith(".md") && !file.endsWith("_index.md")) return true;
    const files = await readdir(posts, { recursive: true }).catch(() => [] as string[]);
    return files.some((f) => f.endsWith(".md") && !f.endsWith("_index.md"));
  }

  // The sample's last write, finished before it is taken away.
  #sampleWrite: Promise<void> | undefined;

  async #ordered(list: ThemeList, words: string | undefined, rank?: ThemeRanker): Promise<ThemeList> {
    if (!words || !rank) return list;
    try {
      // The site's own themes stay first, unranked: the ranker knows the catalog's only.
      const own = list.themes.filter((t) => t.custom);
      const order = await rank(words, list.themes.filter((t) => !t.custom));
      list.themes = [...own, ...list.themes.filter((t) => !t.custom).sort((a, b) => (order[b.name] ?? 0) - (order[a.name] ?? 0))];
      list.ranked = words;
    } catch (err) {
      list.error = (err as Error).message;
    }
    return list;
  }

  // A picture address at the site's root that no static file answers, in an
  // image setting or a Markdown picture. The page still draws; the picture
  // is just missing from it.
  #fileNotes(doc: Doc): Note[] {
    const s = scan(doc.text, this.site.catalog);
    const src = splitLines(doc.text);
    const notes: Note[] = [];
    const check = (line: number, start: number, address: string) => {
      if (isSiteAddress(address) && !fileExists(this.site, address)) {
        notes.push({ line, start, end: start + address.length, code: "missing-file", severity: "warning", message: `no file at ${address} in static/` });
      }
    };
    const fences = new Set<number>();
    const inside = new Set<number>();
    for (const d of s.directives) {
      fences.add(d.line);
      if (d.close !== undefined) fences.add(d.close);
      for (let l = d.line + 1; l < (d.close ?? d.line + 1); l++) inside.add(l);
      const part = d.plain && Object.hasOwn(this.site.catalog.parts, d.plain.part) ? this.site.catalog.parts[d.plain.part]! : undefined;
      for (const set of d.plain?.settings ?? []) {
        if (part?.settings[set.key]?.type !== "image") continue;
        // A quoted value's span includes its quotes.
        const quoted = src[d.line]![set.valueSpan.start] === '"';
        check(d.line, set.valueSpan.start + (quoted ? 1 : 0), set.value);
      }
    }
    src.forEach((text, line) => {
      if (s.code.has(line) || fences.has(line)) return;
      for (const m of text.matchAll(PICTURES)) check(line, m.index + m[0].length - m[1]!.length, m[1]!);
      const bare = inside.has(line) ? BARE_FILE.exec(text) : null;
      if (bare) check(line, text.indexOf(bare[1]!), bare[1]!);
    });
    return notes;
  }

  // Links with nothing at their site address, to a draft from a page that
  // will be published, or missing https://; the preview has drafts, so a
  // link to one is no broken link here.
  #linkNotes(doc: Doc, routes: Routes): Note[] {
    const text = doc.text;
    const uri = pathToFileURL(join(doc.page === "site" ? this.site.root : this.site.pages, doc.rel)).href;
    const draft = doc.page !== "site" && (this.#routeFiles?.get(uri)?.draft ?? false);
    const header = doc.page === "site" ? headerLines(text, this.site.catalog) : undefined;
    const place = this.#place(doc.page);
    return linkProblems(text, scan(text, this.site.catalog).code, { routes, hasFile: staticFile(this.site), draft, ...(header ? { header } : {}) }).map((d) => {
      const fix = fixesFor(text, this.site.catalog, place, d).find((f) => f.preferred);
      return { ...d, severity: "warning", ...(fix ? { data: { fix: toNoteFix(fix) } } : {}) };
    });
  }

  // A placed part missing a setting it needs, such as a form with nowhere to
  // send: it draws, but does not work. The site's [params.rubric] may give
  // the value for every page.
  #neededNotes(doc: Doc, entries: Entry[]): Note[] {
    const src = splitLines(doc.text);
    const notes: Note[] = [];
    for (const e of entries) {
      const form = e.placed && e.plain ? parsePlain(e.plain) : undefined;
      const part = form && this.site.catalog.parts[form.part];
      if (!form || !part) continue;
      for (const [key, def] of Object.entries(part.settings)) {
        if (def.type !== "text" || !def.needed || def.default) continue;
        if (form.settings.some((s) => s.key === key && s.value.trim() !== "")) continue;
        const fromSite = def.site ? this.site.params[def.site] : undefined;
        if (typeof fromSite === "string" && fromSite.trim() !== "") continue;
        const where = def.site ? `, or \`${def.site} = "…"\` under [params.rubric] in hugo.toml for every page` : "";
        notes.push({
          line: e.line, start: 0, end: src[e.line]!.length, code: "needs-setting", severity: "warning",
          message: `${form.part} does not work yet: ${key} is not set (${def.needed}). Set ${key}= on the line${where}`,
        });
      }
    }
    return notes;
  }

  // What the second pass found, as notes on the words after the ":": a
  // setting the words speak to with no value that clearly matches, and a
  // request no setting can meet.
  #refineNotes(doc: Doc): Note[] {
    const src = splitLines(doc.text);
    const notes: Note[] = [];
    for (const d of scan(doc.text, this.site.catalog).directives) {
      if (!d.plain || !d.refine || refineWords(d.refine.words) === "" || this.#ownOnly(d.plain.part)) continue;
      if (this.#draftsFor(variantKey(d.plain.part, refineWords(d.refine.words))).length > 0) continue;
      const at = { line: d.line, start: d.refine.start, end: src[d.line]!.length };
      const part = d.plain.part;
      const hit = this.#cache.getRefine(this.site.catalog, part, d.refine.words);
      const error = this.#errors.get(this.#rkey(part, d.refine.words));
      if (error && !hit) {
        notes.push({ ...at, code: "jev-error", severity: "warning", message: jevErrorMessage(error), data: { kind: error.kind } });
        continue;
      }
      if (!hit) continue;
      if (hit.unsettled.length) notes.push({ ...at, code: "left-at-default", severity: "information", message: this.#unsettledMessage(part, hit.unsettled) });
      if (hit.beyond > THRESHOLDS.yes) notes.push({ ...at, code: "beyond-part", severity: "information", message: this.#beyondMessage(part, hit) });
    }
    return notes;
  }

  // What Jev said about each words line, as a note on the line.
  #wordsNotes(doc: Doc, entries: Entry[]): Note[] {
    const src = splitLines(doc.text);
    const notes: Note[] = [];
    for (const e of entries) {
      if (e.kind !== "words" || e.words === undefined || doc.cancelled?.has(e.words)) continue;
      const at = { line: e.line, start: 0, end: src[e.line]!.length };
      const error = this.#errors.get(this.#key(doc.page, e.words));
      const hit = this.#cache.get(this.site.catalog, doc.page, e.words);
      if (error && !hit) notes.push({ ...at, code: "jev-error", severity: "warning", message: jevErrorMessage(error), data: { kind: error.kind } });
      else if (hit?.outcome === "nothing-fits") {
        // rubric.md is asked only about the frame, so a line for the writing
        // fits nothing there; say where it would go.
        const message = doc.page === "site"
          ? "nothing for the frame fits; rubric.md holds only what goes around every page, and parts for the writing go in a page"
          : "nothing in the catalog fits";
        notes.push({ ...at, code: "nothing-fits", severity: "warning", message });
      }
      else if (hit?.outcome === "unsettled") notes.push({ ...at, code: "unsettled", severity: "information", message: `not sure what this asks for: ${hit.candidates.map((c) => c.plain).join(" or ")}` });
      else if (hit?.outcome === "placed" && hit.candidates[0]!.unsettled.length) {
        notes.push({ ...at, code: "left-at-default", severity: "information", message: this.#unsettledMessage(hit.candidates[0]!.part, hit.candidates[0]!.unsettled) });
      }
    }
    return notes;
  }
}

// The first line that differs between two versions of a page: where the edit
// was. Enter at the end of a line puts it on the new line, which leaves the
// line above.
// What starts a directive line, kept when accepting rewrites it: the indent
// and the colons, which may be more than three in a nested block.
function opener(line: string): string {
  return /^\s*:{3,}/.exec(line)?.[0] ?? ":::";
}

function toNoteFix(f: Fix): NoteFix {
  return {
    title: f.title,
    range: {
      start: { line: f.edit.startLine, character: f.edit.startChar },
      end: { line: f.edit.endLine, character: f.edit.endChar },
    },
    newText: f.edit.newText,
  };
}

function firstChangedLine(before: string, after: string): number {
  const a = splitLines(before);
  const b = splitLines(after);
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return i;
}

// Whether a process is still running. EPERM means it is, as someone else's.
function alive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (err) {
    return (err as NodeJS.ErrnoException).code === "EPERM";
  }
}

// A setting as the editor's menu on a part shows it.
export interface PartSetting {
  name: string;
  type: Setting["type"];
  values?: string[];
  default?: string;
  // What the line sets, if it sets it.
  value?: string;
}

// A placed part, for the editor's menu on its line (`rubric/part`).
export interface PartView {
  name: string;
  // The catalog's part, the site's own, or a variant of a part.
  kind: "catalog" | "own" | "variant";
  variant?: { of: string; name: string; everywhere: boolean };
  // Every block on the site's pages that draws it, this one with them.
  uses: { blocks: number; pages: number };
  // A frame part, in rubric.md: never kept for every theme.
  place?: "site";
  // A frame part's kinds of page: where its line shows it, where it shows
  // by default, and where it may show.
  scope?: { value: string[]; default: string[]; allowed: string[] };
  settings: PartSetting[];
  look: PartSetting[];
  // The block's closing line, when it has one: removing the part takes it
  // with the opening line and leaves the writing between.
  close?: number;
  // A figure's picture: its takes in Alter image….
  alter?: AlterView;
}

// A part to put on a line (`rubric/parts`): a site's own has no group.
// rubric.md's insert list's groups: where a frame part shows by default.
export const FRAME_GROUPS = ["Every page", "Every post"] as const;

export interface PartEntry {
  name: string;
  description: string;
  own?: true;
  group?: string;
  // In rubric.md: on the page already.
  inUse?: true;
  // Takes nothing inside: placed without a closer.
  empty?: true;
}

// The values a choice, level or flag takes; none for the rest.
function valuesOf(x: Setting): string[] | undefined {
  return x.type === "choice" ? Object.keys(x.values) : x.type === "level" ? Object.keys(x.levels) : x.type === "flag" ? ["true", "false"] : undefined;
}

function settingView(name: string, x: Setting, value?: string): PartSetting {
  const values = valuesOf(x);
  const dflt = defaultOf(x);
  return { name, type: x.type, ...(values ? { values } : {}), ...(dflt !== undefined ? { default: dflt } : {}), ...(value !== undefined ? { value } : {}) };
}

function defaultOf(x: Setting): string | undefined {
  return x.type === "flag" ? String(x.default ?? false) : x.default === undefined ? undefined : String(x.default);
}

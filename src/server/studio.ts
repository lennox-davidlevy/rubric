// The Theme Studio's server side: a theme drafted from the writer's words and
// references in one call to the drafter (fast, no tools), checked and fixed
// here, and looked at in the page as `rubric-draft` until it is kept.
//
// The draft (one a site, never committed) is .rubric/themes/draft/:
//   brief.json   what the writer asked for
//   refs/NN.png  the references as pictures; dna.json a website's measures
//   log          what happened, a line a step
//   state.json   the takes and the one shown
//   takes/<n>/   each take, shaped as a kept theme (src/site-themes.ts)
// Keep copies the shown take into themes/<slug>/.

import { existsSync, readFileSync, readdirSync } from "node:fs";
import { appendFile, copyFile, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { parse, stringify } from "yaml";
import { parseCatalog } from "../core/index.ts";
import type { Site } from "../site.ts";
import { DRAFT_THEME, readTheme, reservedNames, slugFor, themeName, themeProblems, keepTheme, type FontMode, type Ornaments, type SiteTheme } from "../site-themes.ts";
import { load, parsePairing, parsePalette, parseScale, solvePalette, ThemeError, type Catalog } from "../theme.ts";
import type { Harness } from "./draft.ts";
import { fileFamilies, families, resolveFonts, type FontFetch } from "./fonts.ts";
import { imageMode, NO_IMAGES, type Drafter, type Mode } from "./harness.ts";
import { bundle, stubBundle, type Ref, type RefProblem, type RefTools } from "./references.ts";

export const STUDIO = ".rubric/themes/draft";
export const COMPONENTS = ["header", "prose", "quote", "callout", "figure", "cards", "table", "code", "footer"] as const;

export type StudioStatus = "drafting" | "ready" | "failed";
export interface StudioRef extends Ref { problem?: string; fix?: string }
export interface StudioBrief { words: string; refs: StudioRef[]; fonts: FontMode; fontFiles?: string[]; ornaments: Ornaments }
export interface TakeInfo { n: number; name: string; description: string; colors: Record<string, string>; fonts: string; scheme: string }
export interface StudioState {
  status: StudioStatus;
  // What a run is doing: `Reading reference`, `Drafting theme`, `Checking theme`.
  phase?: string;
  started?: number;
  message?: string;
  brief: StudioBrief;
  takes: TakeInfo[];
  // The take looked at, by number.
  shown?: number;
}

export interface StudioDeps {
  site(): Site;
  harness: Harness;
  // The drafter a run uses, and how it drafts (fast or with tools).
  drafter(use?: Drafter): Drafter | undefined;
  mode(use?: Drafter): Mode;
  refTools: RefTools | "stub";
  fontFetch?: FontFetch;
  // The state changed: the editors ask again.
  changed(): void;
  // The page shows this take as rubric-draft, or the site's own theme again.
  show(take: { theme: SiteTheme; fonts: string } | undefined): Promise<void>;
}

const SWATCHES = ["paper", "ink", "accent", "muted", "rule", "tint"];

export class Studio {
  #deps: StudioDeps;
  #run: { stop: AbortController; done: Promise<void> } | undefined;
  #state: StudioState | null | undefined;

  constructor(deps: StudioDeps) {
    this.#deps = deps;
  }

  get #root(): string {
    return this.#deps.site().root;
  }
  get #dir(): string {
    return join(this.#root, STUDIO);
  }

  // The draft as it is, or null with none. A run cut short by a stopped
  // server is a failure.
  state(): StudioState | null {
    if (this.#state === undefined) {
      try {
        const s = JSON.parse(readFileSync(join(this.#dir, "state.json"), "utf8")) as StudioState;
        if (s.status === "drafting" && !this.#run) Object.assign(s, { status: "failed", message: "stopped" });
        this.#state = s;
      } catch {
        this.#state = null;
      }
    }
    return this.#state;
  }

  async #save(s: StudioState | null, tell = true): Promise<void> {
    this.#state = s;
    if (s) {
      await mkdir(this.#dir, { recursive: true });
      await writeFile(join(this.#dir, "state.json"), JSON.stringify(s, null, 2) + "\n");
    }
    if (tell) this.#deps.changed();
  }

  async #log(line: string): Promise<void> {
    await appendFile(join(this.#dir, "log"), `${new Date().toISOString()} ${line}\n`).catch(() => {});
  }

  // The take shown, for the Hugo tree: drawn as rubric-draft, its fonts in a
  // folder of the take's own.
  shownTake(): { theme: SiteTheme; fonts: string } | undefined {
    const s = this.state();
    if (!s || s.shown === undefined) return undefined;
    try {
      return { theme: readTheme(join(this.#dir, "takes", String(s.shown)), DRAFT_THEME), fonts: `custom/${DRAFT_THEME}/${s.shown}` };
    } catch {
      return undefined;
    }
  }

  async create(p: { words?: string; refs?: Ref[]; fonts?: string; fontFiles?: string[]; ornaments?: string; drafter?: Drafter }): Promise<StudioState | { error: string }> {
    if (this.#run) return { error: "A theme is drafting" };
    const words = (p.words ?? "").trim();
    const refs = (p.refs ?? []).filter((r) => r && ["url", "pdf", "image"].includes(r.kind) && typeof r.value === "string" && r.value.trim())
      .map((r) => ({ kind: r.kind, value: r.value.trim(), ...(r.pages ? { pages: String(r.pages) } : {}) }));
    if (!words && refs.length === 0) return { error: "Nothing to draw from" };
    const fonts: FontMode = p.fonts === "built-in" || p.fonts === "files" ? p.fonts : "auto";
    const ornaments: Ornaments = p.ornaments === "none" || p.ornaments === "rich" ? p.ornaments : "subtle";
    const fontFiles = fonts === "files" ? (p.fontFiles ?? []).filter((f) => typeof f === "string" && existsSync(f)) : undefined;
    // One draft a site: a new brief starts it again.
    await rm(this.#dir, { recursive: true, force: true });
    await mkdir(this.#dir, { recursive: true });
    const brief: StudioBrief = { words, refs, fonts, ornaments, ...(fontFiles ? { fontFiles } : {}) };
    await writeFile(join(this.#dir, "brief.json"), JSON.stringify(brief, null, 2) + "\n");
    const s: StudioState = { status: "drafting", phase: refs.length ? "Reading reference" : "Drafting theme", started: Date.now(), brief, takes: [] };
    await this.#save(s, false);
    this.#start(1, undefined, p.drafter, true);
    return s;
  }

  async reroll(p: { note?: string; drafter?: Drafter }): Promise<StudioState | { error: string }> {
    const s = this.state();
    if (!s) return { error: "No theme drafted" };
    if (this.#run) return { error: "A theme is drafting" };
    const n = Math.max(0, ...s.takes.map((t) => t.n), ...this.#takeFolders()) + 1;
    const next: StudioState = { ...s, status: "drafting", phase: "Drafting theme", started: Date.now() };
    delete next.message;
    await this.#save(next, false);
    this.#start(n, p.note?.trim() || "", p.drafter, false);
    return next;
  }

  #takeFolders(): number[] {
    const dir = join(this.#dir, "takes");
    return existsSync(dir) ? readdirSync(dir).map(Number).filter((n) => Number.isInteger(n)) : [];
  }

  async take(to: number): Promise<StudioState | { error: string }> {
    const s = this.state();
    if (!s || !s.takes.some((t) => t.n === to)) return { error: "No such take" };
    if (s.shown === to) return s;
    await this.#save({ ...s, shown: to }, false);
    await this.#deps.show(this.shownTake());
    return this.state()!;
  }

  async name(name: string): Promise<StudioState | { error: string }> {
    const s = this.state();
    const shown = s?.takes.find((t) => t.n === s.shown);
    const clean = name.replace(/\s+/g, " ").trim().slice(0, 60);
    if (!s || !shown) return { error: "No take shown" };
    if (!clean) return { error: "No name" };
    const file = join(this.#dir, "takes", String(shown.n), "theme.yaml");
    const meta = (parse(await readFile(file, "utf8")) ?? {}) as Record<string, unknown>;
    await writeFile(file, stringify({ ...meta, name: clean }));
    await this.#save({ ...s, takes: s.takes.map((t) => (t.n === shown.n ? { ...t, name: clean } : t)) }, false);
    return this.state()!;
  }

  async stop(): Promise<StudioState | { error: string } | null> {
    const run = this.#run;
    if (run) {
      run.stop.abort();
      await run.done;
    }
    return this.state();
  }

  // The shown take as the site's own theme, named in rubric.md by the caller.
  async keep(): Promise<{ slug: string; name: string } | { error: string }> {
    const s = this.state();
    const shown = s?.takes.find((t) => t.n === s.shown);
    if (!s || !shown) return { error: "No take shown" };
    if (this.#run) return { error: "A theme is drafting" };
    const site = this.#deps.site();
    const taken = new Set([...reservedNames(site.themeDir), ...(existsSync(join(site.root, "themes")) ? readdirSync(join(site.root, "themes")) : [])]);
    const slug = slugFor(shown.name, taken);
    await keepTheme(site.root, join(this.#dir, "takes", String(shown.n)), slug);
    await this.#log(`kept take ${shown.n} as themes/${slug}`);
    await rm(this.#dir, { recursive: true, force: true });
    this.#state = null;
    return { slug, name: shown.name };
  }

  async discard(): Promise<null> {
    await this.stop();
    await rm(this.#dir, { recursive: true, force: true });
    await this.#save(null);
    await this.#deps.show(undefined);
    return null;
  }

  dispose(): void {
    this.#run?.stop.abort();
  }

  #start(n: number, note: string | undefined, use: Drafter | undefined, first: boolean): void {
    const stop = new AbortController();
    const done = this.#take(n, note, use, first, stop.signal).catch(async (err) => {
      const s = this.state();
      if (s) await this.#save({ ...s, status: "failed", message: (err as Error).message, phase: undefined });
    }).finally(() => {
      this.#run = undefined;
    });
    this.#run = { stop, done };
    this.#deps.changed();
  }

  async #phase(phase: string): Promise<void> {
    const s = this.state();
    if (s && s.phase !== phase) await this.#save({ ...s, phase });
  }

  async #fail(message: string): Promise<void> {
    await this.#log(`failed: ${message}`);
    const s = this.state()!;
    const next: StudioState = { ...s, status: "failed", message };
    delete next.phase;
    await this.#save(next);
  }

  // One take: the references (first take only), one call, the checks, one fix
  // call if they refuse it, then the take shown.
  async #take(n: number, note: string | undefined, use: Drafter | undefined, first: boolean, signal: AbortSignal): Promise<void> {
    const site = this.#deps.site();
    const s = this.state()!;
    const dir = this.#dir;
    const brief = s.brief;
    if (first && brief.refs.length) {
      await this.#log(`reading ${brief.refs.length} reference${brief.refs.length === 1 ? "" : "s"}`);
      const tools = this.#deps.refTools;
      const got = tools === "stub"
        ? await stubBundle(brief.refs, dir, /\boffline\b/i.test(brief.words))
        : await bundle(brief.refs, dir, tools);
      if (signal.aborted) return this.#fail("stopped");
      const refs = brief.refs.map((r, i) => {
        const p = got.problems.find((x: RefProblem) => x.index === i);
        const { problem: _, fix: __, ...plain } = r;
        return p ? { ...plain, problem: p.message, ...(p.fix ? { fix: p.fix } : {}) } : plain;
      });
      if ("dna" in got && got.dna) await writeFile(join(dir, "dna.json"), JSON.stringify(got.dna) + "\n");
      const now = this.state()!;
      await this.#save({ ...now, brief: { ...now.brief, refs } }, false);
      await writeFile(join(dir, "brief.json"), JSON.stringify({ ...brief, refs }, null, 2) + "\n");
      if (got.images.length === 0 && !brief.words) return this.#fail("No reference could be read");
    }
    await this.#phase("Drafting theme");
    const images = existsSync(join(dir, "refs")) ? readdirSync(join(dir, "refs")).filter((f) => /\.(png|jpe?g|webp)$/i.test(f)).sort() : [];
    const drafter = this.#deps.drafter(use);
    let mode: Mode = "fast";
    if (images.length && drafter) {
      const how = imageMode(drafter, "fast");
      if (!how) return this.#fail(NO_IMAGES);
      mode = how;
    }
    // The run's own folder: the brief and the pictures, side by side.
    const run = join(dir, "run");
    await rm(run, { recursive: true, force: true });
    await mkdir(run, { recursive: true });
    for (const f of images) await copyFile(join(dir, "refs", f), join(run, f));
    const takeDir = join(dir, "takes", String(n));
    await rm(takeDir, { recursive: true, force: true });
    await mkdir(join(takeDir, "slices"), { recursive: true });
    const cat = load(site.themeDir);
    const shownDir = s.shown !== undefined ? join(dir, "takes", String(s.shown)) : undefined;
    const previous = note !== undefined && shownDir ? readTakeFiles(shownDir) : undefined;
    const dna = existsSync(join(dir, "dna.json")) ? readFileSync(join(dir, "dna.json"), "utf8").trim() : undefined;
    const text = studioBrief(site, cat, brief, { n, images, mode, ...(dna ? { dna } : {}), ...(previous ? { previous, note: note ?? "" } : {}) });
    await writeFile(join(run, "brief.md"), text);
    await writeFile(join(takeDir, "brief.md"), text);
    await this.#log(`take ${n}: ${note ? `change: ${note}` : note === "" ? "another take" : "first take"}`);

    let prompt = mode === "fast" ? text : TOOLS_PROMPT;
    let files: Record<string, string> = {};
    for (let attempt = 0; attempt < 2; attempt++) {
      const ran = await this.#deps.harness(run, prompt, signal, (line) => void this.#log(line), use, undefined, mode, { images, ...(mode === "tools" ? { files: ["reply.md"] } : {}) });
      if (signal.aborted) return this.#fail("stopped");
      if (ran.error) return this.#fail(ran.error);
      const reply = mode === "tools" ? await readFile(join(run, "reply.md"), "utf8").catch(() => "") : ran.reply ?? "";
      files = { ...files, ...parseThemeReply(reply) };
      if (!Object.keys(files).length) {
        if (attempt === 1) return this.#fail("The reply had no files");
        prompt = fixThemePrompt(text, files, ["the reply had no files in it: each file comes after a line naming it, such as `=== palette.yaml`"]);
        continue;
      }
      await this.#phase("Checking theme");
      const problems = await this.#build(takeDir, files, brief, cat, (line) => void this.#log(line));
      if (problems.length === 0) break;
      await this.#log(`the checks refused it:\n${problems.map((p) => `- ${p}`).join("\n")}`);
      if (attempt === 1) return this.#fail(problems[0]!);
      await this.#phase("Drafting theme");
      prompt = fixThemePrompt(text, files, problems);
      if (mode === "tools") await writeFile(join(run, "brief.md"), prompt);
    }
    await rm(run, { recursive: true, force: true });
    // The name: the reply's, if it is a name and not the writer's words; else
    // one made from the words.
    const meta = (parse(readFileSync(join(takeDir, "theme.yaml"), "utf8")) ?? {}) as Record<string, unknown>;
    const said = typeof meta.name === "string" ? meta.name.trim() : "";
    const count = said.split(/\s+/).filter(Boolean).length;
    const opening = brief.words.toLowerCase().replace(/\s+/g, " ");
    const name = said && count >= 2 && count <= 4 && !opening.startsWith(said.toLowerCase()) ? said : themeName(brief.words);
    await writeFile(join(takeDir, "theme.yaml"), stringify({ ...meta, name, fonts: brief.fonts, ornaments: brief.ornaments, words: brief.words }));
    const t = readTheme(takeDir, DRAFT_THEME);
    const info: TakeInfo = {
      n, name, description: t.description, scheme: t.palette.scheme,
      colors: Object.fromEntries(SWATCHES.map((k) => [k, t.palette.colors[k]!])),
      fonts: families(t.pairing).join(" · "),
    };
    // Drawn first, then said ready: whoever asks then sees it in the page.
    const now = this.state()!;
    await this.#save({ ...now, takes: [...now.takes.filter((x) => x.n !== n), info].sort((a, b) => a.n - b.n), shown: n }, false);
    await this.#deps.show(this.shownTake());
    const next: StudioState = { ...this.state()!, status: "ready" };
    delete next.phase;
    delete next.message;
    await this.#log(`ready: take ${n}, ${name}`);
    await this.#save(next);
  }

  // The reply's files into the take's folder, made whole and checked, in
  // order: fonts, the pieces read, the palette solved, the fonts, the CSS and
  // the scale checked. Gives what is still wrong.
  async #build(takeDir: string, files: Record<string, string>, brief: StudioBrief, cat: Catalog, log: (line: string) => void): Promise<string[]> {
    const yaml = (f: string): Record<string, unknown> => {
      try {
        const v = parse(files[f] ?? "") as unknown;
        return v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
      } catch (err) {
        throw new ThemeError(`${f} is not YAML: ${(err as Error).message.split("\n")[0]}`);
      }
    };
    try {
      const meta = yaml("theme.yaml");
      const description = typeof meta.description === "string" && meta.description.trim() ? meta.description.trim() : themeName(brief.words);
      await rm(join(takeDir, "slices"), { recursive: true, force: true });
      await rm(join(takeDir, "fonts"), { recursive: true, force: true });
      await mkdir(join(takeDir, "slices"), { recursive: true });
      for (const [f, text] of Object.entries(files)) if (f.startsWith("slices/")) await writeFile(join(takeDir, f), text);
      const pairingRaw = await resolveFonts({ ...yaml("pairing.yaml"), description }, takeDir, {
        mode: brief.fonts, cat, ...(this.#deps.fontFetch ? { fetch: this.#deps.fontFetch } : {}),
        ...(brief.fontFiles ? { files: brief.fontFiles } : {}),
        ...(typeof meta.pairing === "string" ? { pairing: meta.pairing } : {}), log,
      });
      const paletteRaw = { ...yaml("palette.yaml"), description };
      const scaleRaw = { ...yaml("scale.yaml"), description };
      // Read once to say what does not parse, before anything is moved.
      parsePalette(DRAFT_THEME, paletteRaw);
      parsePairing(DRAFT_THEME, pairingRaw);
      parseScale(DRAFT_THEME, scaleRaw);
      const solved = solvePalette(paletteRaw, DRAFT_THEME);
      if (solved !== paletteRaw) log("palette: nudged for contrast");
      const { pairing: _, ...kept } = meta;
      await writeFile(join(takeDir, "theme.yaml"), stringify({ ...kept, description }));
      await writeFile(join(takeDir, "palette.yaml"), stringify(solved));
      await writeFile(join(takeDir, "pairing.yaml"), stringify(pairingRaw));
      await writeFile(join(takeDir, "scale.yaml"), stringify(scaleRaw));
      return themeProblems(readTheme(takeDir, DRAFT_THEME), cat);
    } catch (err) {
      return [(err as Error).message];
    }
  }
}

// What a drafter with tools is told: the brief is in its folder, and its
// reply goes in one file there.
const TOOLS_PROMPT = "Read brief.md in this folder and look at the pictures it names, in this folder. Write your whole reply, exactly as the brief asks for it, into reply.md in this folder, and write nothing else.";

const THEME_FILE = /^=== (theme\.yaml|palette\.yaml|pairing\.yaml|scale\.yaml|slices\/[a-z0-9-]+\.css)\s*$/;

// A reply's files, each after a line naming it. Words before the first, and
// a code fence around a file, are dropped.
export function parseThemeReply(reply: string): Record<string, string> {
  const files: Record<string, string[]> = {};
  let now: string[] | undefined;
  for (const line of reply.replace(/\r\n/g, "\n").split("\n")) {
    const file = THEME_FILE.exec(line.trim())?.[1];
    if (file) now = files[file] = [];
    else now?.push(line);
  }
  return Object.fromEntries(Object.entries(files)
    .map(([f, lines]) => [f, lines.join("\n").trim().replace(/^```[\w-]*\n/, "").replace(/(^|\n)```$/, "").trim()] as const)
    .filter(([, text]) => text !== "")
    .map(([f, text]) => [f, `${text}\n`]));
}

// A take's files as a reply has them, for a change against it.
export function readTakeFiles(dir: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const f of ["theme.yaml", "palette.yaml", "pairing.yaml", "scale.yaml"]) {
    if (!existsSync(join(dir, f))) continue;
    let text = readFileSync(join(dir, f), "utf8");
    if (f === "pairing.yaml") {
      // Its faces are the fonts fetched for it, not the model's to write.
      const raw = (parse(text) ?? {}) as Record<string, unknown>;
      delete raw.faces;
      delete raw.preload;
      text = stringify(raw);
    }
    if (f === "theme.yaml") {
      const raw = (parse(text) ?? {}) as Record<string, unknown>;
      text = stringify({ name: raw.name, description: raw.description });
    }
    out[f] = text;
  }
  const slices = join(dir, "slices");
  for (const f of existsSync(slices) ? readdirSync(slices).sort() : []) out[`slices/${f}`] = readFileSync(join(slices, f), "utf8");
  return out;
}

const asReply = (files: Record<string, string>) => Object.entries(files).map(([f, text]) => `=== ${f}\n${text.trim()}`).join("\n");

export function fixThemePrompt(briefText: string, files: Record<string, string>, problems: string[]): string {
  return `${briefText}
## The checks refused your theme

${Object.keys(files).length ? `This is the theme:\n\n${asReply(files)}\n\n` : ""}What is wrong with it:

${problems.map((p) => `- ${p}`).join("\n")}

Fix that and change nothing else. Reply as above, with each file you change, whole; leave out a file that stays as it is.
`;
}

// The classes a component's CSS is written against, read from the catalog's
// own part CSS: `.part-quote`, `.part-header-nav`, ….
function componentClasses(themeDir: string): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const c of COMPONENTS) {
    if (c === "prose") continue;
    const file = join(themeDir, "assets/css/parts", `${c}.css`);
    const css = existsSync(file) ? readFileSync(file, "utf8") : "";
    out[c] = [...new Set([...css.matchAll(new RegExp(`\\.part-${c}(?:-[a-z0-9-]+)?`, "g"))].map((m) => m[0]))].slice(0, 8);
  }
  return out;
}

const stripComments = (yaml: string) => yaml.split("\n").map((l) => l.replace(/\s+#\s.*$/, "")).filter((l) => l.trim() && !l.trim().startsWith("#")).join("\n");

// The brief for one take: what the writer asked for, what is to be written,
// and the rules the checks hold it to.
export function studioBrief(site: Pick<Site, "themeDir">, cat: Catalog, brief: StudioBrief, take: { n: number; images: string[]; mode: Mode; dna?: string; previous?: Record<string, string>; note?: string }): string {
  const example = (kind: string, name: string) => stripComments(readFileSync(join(site.themeDir, "themes", kind, `${name}.yaml`), "utf8"));
  const pairingExample = example("pairings", "source-serif").split("\n").filter((l) => !/^(faces:|preload:|\s+- \{ family)/.test(l)).join("\n");
  const classes = componentClasses(site.themeDir);
  const parts = Object.keys(parseCatalog(readFileSync(join(site.themeDir, "catalog.yaml"), "utf8")).parts);
  const shown = (f: string, i: number) => `${f} (${["the first", "the second", "the third", "the fourth"][i] ?? "another"} picture)`;
  const fonts = brief.fonts === "built-in"
    ? `Choose one of these built-in pairings by name, in theme.yaml as \`pairing: <name>\`, and write no pairing.yaml:\n\n${Object.values(cat.pairings).map((p) => `- ${p.name}: ${p.description}`).join("\n")}`
    : brief.fonts === "files"
    ? `The writer gave their own fonts: ${fileFamilies(brief.fontFiles ?? []).join(", ") || "(none could be read)"}. Use these families in pairing.yaml, first in each list; write no faces or preload.`
    : "Name the fonts by family, from Google Fonts: they are fetched and served with the site. Write no faces or preload.";
  const ornaments = {
    none: "None: no ornaments; rules, borders and type only.",
    subtle: "Subtle: one or two small ornaments at most (a mark before a quote, a divider), drawn as SVG masks.",
    rich: "Rich: a few ornaments (corner pieces, dividers, a mark on headings), drawn as SVG masks.",
  }[brief.ornaments];
  return `# A theme for a Rubric website

This is take ${take.n}. Make a theme: the site's colors (palette.yaml), its fonts and how they are set (pairing.yaml), its sizes and widths (scale.yaml), and a small skin of CSS (slices/<component>.css) for what those cannot say. Reply with the files, each after a line naming it, and nothing else.

## What the writer wants

> ${brief.words.replace(/\n+/g, " ") || "(no words: the pictures say it)"}

${take.images.length ? `## References

${take.images.map(shown).join(", ")}${take.mode === "tools" ? ", in this folder: read each one" : ", shown with this brief"}.
${take.dna ? `\nMeasured from the website, as computed styles by role:\n\n\`\`\`json\n${take.dna}\n\`\`\`\n` : ""}
Draw on their feel: color, type, proportion, rules and ornament. Copy no words, logo, picture or font file from them.
` : ""}${take.previous ? `## The take the writer is looking at

${asReply(take.previous)}

${take.note ? `The writer asks for this change to the whole theme: "${take.note}". Make it, and keep the rest of the take as it is.` : "The writer wants another take: a different theme for the same words, not this one again."}
` : ""}
## The files

=== theme.yaml
name: a short name for the theme, two to four words, not the writer's words
description: one sentence for a list of themes
${brief.fonts === "built-in" ? "pairing: the built-in pairing's name\n" : ""}
=== palette.yaml — every color as "#rrggbb". \`dark\` is the dark band (a header, footer or sidebar ground) and dark mode. Contrast is corrected after, so choose by feel. For example (Paper):
${example("palettes", "paper")}
${brief.fonts === "built-in" ? "" : `
=== pairing.yaml — for example:
${pairingExample}
`}
=== scale.yaml — sizes in px, space in rem; rules is solid, dashed or dotted; border and controls are optional. For example:
${example("scales", "reading")}

=== slices/<component>.css — one file a component you style. Components and their classes:
- prose: the writing; elements scoped as \`:where(.flow, .prose) > h2\`, never bare
${Object.entries(classes).map(([c, list]) => `- ${c}: ${list.join(", ")}`).join("\n")}
- base: anything page-wide (body, main.flow)

Other parts have classes \`.part-<name>\` too: ${parts.filter((p) => !(COMPONENTS as readonly string[]).includes(p)).slice(0, 40).join(", ")}.

## Fonts

${fonts}

## Ornaments

${ornaments}${brief.ornaments === "none" ? "" : ` An ornament is an element or pseudo-element filled with a slot and shaped by an SVG: \`background: var(--accent); -webkit-mask-image: url("data:image/svg+xml,…"); mask-image: url("data:image/svg+xml,…");\` with the SVG URL-encoded, drawn in fill='black', under 4096 characters, holding no href, image, script or url(.`}

## Rules the CSS is checked against

- Colors, fonts and weights come from slots only, as \`var(--slot)\`: no literal color (no #hex, rgb(), white or black), no font-family or font-weight but a slot.
- No url( and no @import, except an ornament's mask.
- A rule for an element the writer makes (p, h2, blockquote, table, …) is scoped to the prose or names a part.
- The slots: ${cat.slots.join(", ")}.
`;
}

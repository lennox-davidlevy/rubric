// Alter image…: a figure's picture edited (Photo), brought to life (Motion)
// or redrawn as an animated drawing (Vector) by the drafting tools, a take
// at a time, looked at in the preview and kept in static/media/<name>/
// (src/media.ts). Takes live in .rubric/media/drafts/<id>/ until kept or
// cancelled. The tools run as drafts do (harness.ts): in a folder of their
// own, with no shell; a Motion script is run here, by Rubric, in a folder of
// its own with nothing of the writer's in its environment.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { appendFile, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { extractMediaName, freeMediaName, keepMedia, makeWebm, MEDIA_DRAFTS, MEDIA_LOGS, mediaName, runAnimate, uniqueMediaName, validateMediaImage, validateMediaSvg, validateMediaVideo, type MediaKind, type MediaPreview } from "../media.ts";
import { draftLog, PROMPT, type Harness } from "./draft.ts";
import { describe, imageMode, NO_IMAGES, type Drafter, type Mode } from "./harness.ts";

export const ALTER_MODES = ["photo", "motion", "vector"] as const;
export type AlterMode = (typeof ALTER_MODES)[number];

// What a take is made of, for each mode.
const OUTPUT: Record<AlterMode, string> = { photo: "media.png", motion: "animate.py", vector: "media.svg" };

export interface AlterTake {
  id: string;
  // The picture's identity: `media:<name>` for a kept one being changed
  // again, `src:<address>` for a picture in the block.
  key: string;
  mode: AlterMode;
  prompt: string;
  status: "running" | "ready" | "failed";
  started: number;
  finished?: number;
  message?: string;
  // The take's file in its folder (media.webp…), once ready.
  file?: string;
  kind?: MediaKind;
  // Descriptive kebab-case slug suggested by the drafter (e.g. `astartes-burning-banner`).
  name?: string;
  // The picture shown to the tool, and the one kept as original.<ext>.
  source: string;
  original?: string;
  // The kept media being changed, when the line names one.
  of?: string;
  // When the writer moved to this take, the latest move winning.
  chosen?: number;
  drafter?: string;
}

// What a figure line's picture is, for its menu and its takes.
export interface FigurePicture {
  key: string;
  // Absolute paths; none when the block has no picture on this site.
  source?: string;
  original?: string;
  of?: string;
}

export interface AlterView {
  // Why it cannot be altered, when it can't.
  why?: string;
  // Whether Antigravity is there for Photo.
  photo: boolean;
  status: "none" | "running" | "ready" | "failed";
  started?: number;
  message?: string;
  mode?: AlterMode;
  prompt?: string;
  // The takes ready, and the one on screen (0: the original).
  takes: number;
  take: number;
  of?: string;
}

export interface AlterOptions {
  harness?: Harness;
  stub?: boolean;
  // The writer's drafter, and how it drafts.
  drafter?: () => Drafter | undefined;
  mode?: (d: Drafter) => Mode;
  // Whether Antigravity is installed.
  agy?: () => boolean;
  // A take finished, while no one waited for it.
  onChange?: () => void;
  delayMs?: number;
}

// The key a take of `picture` is found by in the preview: a name a site's
// media can never have.
export function previewKey(id: string): string {
  return `_take-${id}`;
}

export class Alterations {
  #root: string;
  #opts: AlterOptions;
  #takes = new Map<string, AlterTake>();
  #running = new Map<string, AbortController>();
  // Keys the writer moved back to the original picture on.
  #original = new Set<string>();

  constructor(root: string, opts: AlterOptions = {}) {
    this.#root = root;
    this.#opts = opts;
    const dir = join(root, MEDIA_DRAFTS);
    for (const id of existsSync(dir) ? readdirSync(dir) : []) {
      try {
        const t = JSON.parse(readFileSync(join(dir, id, "state.json"), "utf8")) as AlterTake;
        this.#takes.set(id, t.status === "running" ? { ...t, status: "failed", message: "the editor closed while it ran" } : t);
      } catch {}
    }
  }

  // Every take of a picture, oldest first.
  takes(key: string): AlterTake[] {
    return [...this.#takes.values()].filter((t) => t.key === key).sort((a, b) => a.started - b.started);
  }

  #ready(key: string): AlterTake[] {
    return this.takes(key).filter((t) => t.status === "ready");
  }

  // The take on screen: the one moved to last, else the newest ready one;
  // none when the writer is looking at the original.
  shown(key: string): AlterTake | undefined {
    if (this.#original.has(key)) return undefined;
    const ready = this.#ready(key);
    return ready.reduce<AlterTake | undefined>((best, t) => (!best || (t.chosen ?? t.finished ?? 0) > (best.chosen ?? best.finished ?? 0) ? t : best), undefined);
  }

  // The take a figure draws in the preview: one being made (dimmed, over
  // what was on screen), else the one on screen.
  drawn(key: string): AlterTake | undefined {
    return this.takes(key).find((t) => t.status === "running") ?? this.shown(key);
  }

  // The takes on screen, for the preview (data/media.json).
  previews(): MediaPreview[] {
    const keys = new Set([...this.#takes.values()].map((t) => t.key));
    return [...keys].flatMap((k): MediaPreview[] => {
      const running = this.takes(k).find((r) => r.status === "running");
      const t = this.shown(k);
      const original = t?.original && existsSync(t.original) ? { original: t.original } : {};
      if (running) {
        const under = t?.file ? join(this.#dir(t.id), t.file) : running.source;
        // Its own folder, so the finished take is never mistaken for it.
        return [{ key: previewKey(running.id), id: `${running.id}-pending`, file: under, pending: true }];
      }
      return t?.file ? [{ key: previewKey(t.id), id: t.id, file: join(this.#dir(t.id), t.file), ...original }] : [];
    });
  }

  view(picture: FigurePicture): AlterView {
    const photo = this.#opts.stub === true || (this.#opts.agy?.() ?? false);
    const takes = this.takes(picture.key);
    const last = takes.at(-1);
    const ready = this.#ready(picture.key);
    const shown = this.shown(picture.key);
    return {
      ...(picture.source ? {} : { why: "No local picture" }),
      photo,
      status: last ? (last.status === "running" ? "running" : ready.length ? "ready" : last.status) : "none",
      ...(last ? { started: last.started, mode: last.mode, prompt: last.prompt } : {}),
      ...(last?.status === "failed" && last.message ? { message: last.message } : {}),
      takes: ready.length,
      take: shown ? ready.indexOf(shown) + 1 : 0,
      ...(picture.of ? { of: picture.of } : {}),
    };
  }

  #dir(id: string): string {
    return join(this.#root, MEDIA_DRAFTS, id);
  }

  async #save(t: AlterTake): Promise<void> {
    if (!this.#takes.has(t.id)) return;
    this.#takes.set(t.id, t);
    await writeFile(join(this.#dir(t.id), "state.json"), JSON.stringify(t, null, 2) + "\n").catch(() => {});
  }

  // Starts a take of `picture`. A reroll is another start with the last
  // take's mode and words, or new words.
  async start(picture: FigurePicture, mode: AlterMode, prompt: string, use?: Drafter): Promise<AlterTake | { error: string }> {
    if (!picture.source || !existsSync(picture.source)) return { error: "No local picture" };
    const words = prompt.trim();
    if (!words) return { error: "No words" };
    if (this.takes(picture.key).some((t) => t.status === "running")) return { error: "Already running" };
    const id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
    const dir = this.#dir(id);
    await mkdir(dir, { recursive: true });
    const ext = extname(picture.source).toLowerCase() || ".png";
    await copyFile(picture.source, join(dir, `source${ext}`));
    const d = use ?? this.#opts.drafter?.();
    const t: AlterTake = {
      id, key: picture.key, mode, prompt: words, status: "running", started: Date.now(),
      source: picture.source, ...(picture.original ? { original: picture.original } : {}), ...(picture.of ? { of: picture.of } : {}),
      ...(this.#opts.stub ? { drafter: "Test" } : d ? { drafter: describe(mode === "photo" ? photoDrafter(d) : d) } : {}),
    };
    this.#takes.set(id, t);
    this.#original.delete(picture.key);
    await this.#save(t);
    const stop = new AbortController();
    this.#running.set(id, stop);
    void (async () => {
      let end: AlterTake;
      try {
        const made = await this.#make(t, dir, `source${ext}`, d, stop.signal);
        end = "error" in made
          ? { ...t, status: "failed", message: made.error, finished: Date.now() }
          : { ...t, status: "ready", file: made.file, kind: made.kind, ...(made.name ? { name: made.name } : {}), finished: Date.now() };
      } catch (e) {
        end = { ...t, status: "failed", message: (e as Error).message, finished: Date.now() };
      }
      this.#running.delete(id);
      if (!this.#takes.has(id)) return;
      await this.#save(end);
      await appendFile(join(this.#root, MEDIA_LOGS), JSON.stringify({ id, key: t.key, mode, prompt: words, status: end.status, message: end.message, seconds: Math.round(((end.finished ?? Date.now()) - t.started) / 100) / 10, drafter: t.drafter }) + "\n").catch(() => {});
      this.#opts.onChange?.();
    })();
    return t;
  }

  // What the tool made for a take, checked, in its folder.
  async #make(t: AlterTake, dir: string, source: string, d: Drafter | undefined, signal: AbortSignal): Promise<{ file: string; kind: MediaKind; name?: string } | { error: string }> {
    const { log, flush } = draftLog(dir, t.started);
    try {
      if (this.#opts.stub) return await stubMake(t, dir, source, signal, this.#opts.delayMs ?? 50);
      const harness = this.#opts.harness;
      if (!harness) return { error: "No drafting tool" };
      if (t.mode === "photo") {
        if (!(this.#opts.agy?.() ?? false)) return { error: "Install Antigravity to edit photos" };
        const agy = photoDrafter(d);
        const ran = await harness(dir, photoPrompt(source, t.prompt), signal, log, agy, undefined, "tools", { images: [source], photo: true });
        if (ran.error) return { error: ran.error };
        const checked = await checkPhoto(dir);
        if ("error" in checked) return checked;
        const name = extractMediaName(ran.reply);
        return name ? { ...checked, name } : checked;
      }
      if (!d) return { error: "No drafting tool" };
      const how = imageMode(d, this.#opts.mode?.(d) ?? "tools");
      if (!how) return { error: NO_IMAGES };
      const size = await pictureSize(join(dir, source));
      const brief = t.mode === "motion" ? motionBrief(source, size, t.prompt, how) : vectorBrief(source, size, t.prompt, how);
      await writeFile(join(dir, "brief.md"), brief);
      const out = OUTPUT[t.mode];
      let problems: string[] = [];
      // The first try, then one more with what was wrong with it.
      for (let attempt = 0; attempt < 2; attempt++) {
        const prompt = attempt === 0
          ? (how === "fast" ? brief : PROMPT)
          : fixAlterPrompt(how === "fast" ? brief : undefined, out, readText(join(dir, out)), problems);
        if (attempt > 0) log(`trying again: ${problems[0] ?? "it did not work"}`);
        const ran = await harness(dir, prompt, signal, log, d, undefined, how, { images: [source], files: [out] });
        if (ran.error) return { error: ran.error };
        if (how === "fast") {
          const text = fileFromReply(ran.reply ?? "", out);
          if (text === undefined) {
            problems = [`the reply had no ${out}`];
            continue;
          }
          await writeFile(join(dir, out), text);
        }
        if (!existsSync(join(dir, out))) {
          problems = [`no ${out} was written`];
          continue;
        }
        const made = t.mode === "vector" ? await checkSvg(dir) : await runMotion(dir, source, signal);
        if ("file" in made) {
          const name = extractMediaName(readText(join(dir, out))) ?? extractMediaName(ran.reply);
          return name ? { ...made, name } : made;
        }
        problems = made.problems;
        if (signal.aborted) return { error: "stopped" };
      }
      return { error: problems[0] ?? "it did not work" };
    } finally {
      await flush();
    }
  }

  // Moves the preview to take `to`, counted from 1 oldest first, or to the
  // original (0).
  take(key: string, to: number): void {
    const ready = this.#ready(key);
    if (to === 0) {
      this.#original.add(key);
    } else {
      const t = ready[to - 1];
      if (!t) return;
      this.#original.delete(key);
      const latest = Math.max(Date.now(), ...ready.map((r) => (r.chosen ?? r.finished ?? 0) + 1));
      void this.#save({ ...t, chosen: latest });
      this.#takes.set(t.id, { ...t, chosen: latest });
    }
  }

  // Keeps the take on screen: into static/media/<name>/, the media it
  // changes when there is one and `asNew` is not asked, else a new name
  // from its words. Every take of the picture goes. Gives the name.
  async keep(key: string, asNew = false): Promise<{ name: string; archived?: string } | { error: string }> {
    const t = this.shown(key);
    if (!t?.file) return { error: "No take to keep" };
    const name = t.of && !asNew && mediaName(t.of)
      ? t.of
      : t.name
        ? uniqueMediaName(this.#root, t.name)
        : freeMediaName(this.#root, t.prompt, [], t.of ?? t.original ?? t.source);
    const kept = await keepMedia(this.#root, { name, media: join(this.#dir(t.id), t.file), ...(t.original ? { original: t.original } : {}), inPlace: name === t.of });
    await appendFile(join(this.#root, MEDIA_LOGS), JSON.stringify({ id: t.id, key, kept: name, ...kept }) + "\n").catch(() => {});
    await this.#forget(key);
    return { name, ...kept };
  }

  // Stops a take running and drops every take of the picture.
  async cancel(key: string): Promise<void> {
    await this.#forget(key);
  }

  async #forget(key: string): Promise<void> {
    for (const t of this.takes(key)) {
      this.#running.get(t.id)?.abort();
      this.#running.delete(t.id);
      this.#takes.delete(t.id);
      await rm(this.#dir(t.id), { recursive: true, force: true });
    }
    this.#original.delete(key);
  }

  // Stops every take running, as the server stops.
  stopAll(): void {
    for (const s of this.#running.values()) s.abort();
  }

  // Whether any take is running, for a test to wait on.
  get busy(): boolean {
    return this.#running.size > 0;
  }
}

// The drafter a Photo runs with: the writer's when it is Antigravity's,
// else Antigravity with its own defaults.
export function photoDrafter(d: Drafter | undefined): Drafter {
  return d?.harness === "antigravity" ? d : { harness: "antigravity" };
}

function readText(path: string): string | undefined {
  try {
    return readFileSync(path, "utf8");
  } catch {
    return undefined;
  }
}

// The picture's size, by ffprobe, for the brief.
async function pictureSize(path: string): Promise<{ width: number; height: number } | undefined> {
  try {
    const proc = Bun.spawn(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "json", path], { stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(10_000) });
    const [out] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
    const s = (JSON.parse(out) as { streams?: { width?: number; height?: number }[] }).streams?.[0];
    return s?.width && s.height ? { width: s.width, height: s.height } : undefined;
  } catch {
    return undefined;
  }
}

// ─── Briefs ────────────────────────────────────────────────────────────────

export function photoPrompt(source: string, words: string): string {
  return [
    `Edit the photo ${source} in this folder as the writer asks: "${words}".`,
    `Hand it to the image-generator subagent with ${source} as its input image, asking for the same photo with only that change, at the same framing and size.`,
    "Do nothing else: no other tools and no files written.",
    "End your reply with one line `Name: <2-4-word-kebab-slug>` describing the subject and edit (for example `Name: forest-autumn-leaves`), never generic words like `photo` or `edit`.",
  ].join(" ");
}

function sizeLine(source: string, size: { width: number; height: number } | undefined): string {
  return size ? `${source} is ${size.width}×${size.height} pixels.` : `${source} is the picture.`;
}

function replyRule(out: string, mode: Mode): string {
  return mode === "fast"
    ? `Reply with a line \`=== ${out}\` and then the whole file, and nothing else.`
    : `Write ${out} in this folder and nothing else. Do not run anything.`;
}

export function motionBrief(source: string, size: { width: number; height: number } | undefined, words: string, mode: Mode): string {
  return `# Bring a picture to life

${sizeLine(source, size)} It is a photo on a website. Write a Python script, animate.py, that turns it into a short video that loops seamlessly, moving as the writer asks:

> ${words}

The script runs with Python 3, NumPy and this helper only (no Pillow, OpenCV, SciPy or other libraries; no network; no other files):

- \`from rubric_anim import load_rgb, bilinear_warp, save_mp4\`
- \`load_rgb("${source}")\`: the picture as an H×W×3 uint8 array.
- \`bilinear_warp(img, dx, dy)\`: img sampled at (x + dx, y + dy), smoothly; dx and dy are H×W float arrays or numbers, in pixels.
- \`save_mp4(frames, "media.mp4", fps=24)\`: writes the video from a list or generator of H×W×3 uint8 frames; at most 8 seconds and 192 frames.

Keep the motion subtle and where the writer says, and the rest of the picture still. Put a short descriptive kebab-case name on the first line of animate.py as \`# name: <2-4-word-kebab-slug>\` naming the subject and motion (for example \`# name: astartes-burning-banner\` or \`# name: forest-drifting-leaves\` — never generic words like \`animation\` or \`lets-add\`). Write a seamless loop of N = 96 to 144 frames (4 to 6 seconds at fps=24 — never exceed 192 frames). Every effect—warps, glows, smoke, embers, sparks—must be strictly periodic over N frames: use t = i / N for i in range(N) (never linspace(0, 1, N) or i / (N - 1)), use only integer harmonics k = 1, 2, 3, … in sin(2π·k·t) and cos(2π·k·t) (no fractional frequencies), never call np.random inside the frame loop (pre-generate all particle/noise seeds once before the loop), and wrap every moving particle's progress with (phase0 + k * t) % 1.0 fading smoothly to 0 at 0.0 and 1.0 so frame N equals frame 0 with zero jump or blink. Keep the picture's framing; scale it down to at most 1280 pixels wide first if it is wider (np slicing or bilinear_warp, nothing else).

${replyRule("animate.py", mode)}
`;
}

export function vectorBrief(source: string, size: { width: number; height: number } | undefined, words: string, mode: Mode): string {
  return `# Redraw a picture as an animated drawing

${sizeLine(source, size)} It is a picture on a website. Redraw it as one animated SVG illustration that looks like it, moving as the writer asks:

> ${words}

- One \`<svg>\` element with a viewBox of the picture's shape${size ? ` (0 0 ${size.width} ${size.height})` : ""}, containing a \`<!-- name: <2-4-word-kebab-slug> -->\` comment naming the subject and style (for example \`<!-- name: forest-woodcut-sway -->\`).
- Its own literal colors, taken from the picture; shapes and paths only, no raster images.
- Motion with CSS @keyframes in a \`<style>\` inside it, or SMIL \`<animate>\`, looping seamlessly.
- A \`@media (prefers-reduced-motion: reduce)\` rule that stops the motion.
- No \`<script>\`, no on… attributes, no javascript:, no \`<foreignObject>\`, no data: addresses, and no href, src or url() to anything outside the drawing.
- At most 256 KB.

${replyRule("media.svg", mode)}
`;
}

export function fixAlterPrompt(brief: string | undefined, out: string, was: string | undefined, problems: string[]): string {
  const said = problems.map((p) => `- ${p}`).join("\n");
  if (brief === undefined) {
    return `${out} in this folder did not work:\n\n${said}\n\nFix ${out} in this folder. Read brief.md for what it must do. Write only ${out}. Do not run anything.`;
  }
  return `${brief}\n\nYour last ${out} did not work:\n\n${said}\n\n${was ? `It was:\n\n=== ${out}\n${was}\n\n` : ""}Reply with the whole corrected file the same way.`;
}

// The file named `out` in a fast reply: after its `=== out` line, up to the
// next such line, without a code fence around it. A reply with no such line
// but one drawing, or one fenced script, is taken as that.
export function fileFromReply(reply: string, out: string): string | undefined {
  const unfence = (t: string) => t.replace(/^\s*```[a-z]*\s*\n/i, "").replace(/\n\s*```\s*$/, "").trim() + "\n";
  const lines = reply.split("\n");
  const at = lines.findIndex((l) => l.trim() === `=== ${out}`);
  if (at >= 0) {
    const rest = lines.slice(at + 1);
    const end = rest.findIndex((l) => /^=== \S+\s*$/.test(l));
    return unfence((end >= 0 ? rest.slice(0, end) : rest).join("\n"));
  }
  if (out.endsWith(".svg")) return /<svg\b[\s\S]*<\/svg>/i.exec(reply)?.[0];
  const fenced = /```(?:python|py)?\s*\n([\s\S]*?)```/i.exec(reply)?.[1];
  return fenced ? fenced.trim() + "\n" : undefined;
}

// ─── Checks and the Motion run ─────────────────────────────────────────────

async function checkPhoto(dir: string): Promise<{ file: string; kind: MediaKind } | { error: string }> {
  const made = readdirSync(dir).find((f) => /^media\.(png|jpe?g|webp)$/i.test(f));
  if (!made) return { error: "No picture was made" };
  const bytes = new Uint8Array(await readFile(join(dir, made)));
  const ok = validateMediaImage(bytes);
  if ("error" in ok) return { error: ok.error };
  const file = `media.${ok.ext}`;
  if (file !== made) {
    await writeFile(join(dir, file), bytes);
    await rm(join(dir, made), { force: true });
  }
  return { file, kind: "image" };
}

async function checkSvg(dir: string): Promise<{ file: string; kind: MediaKind } | { problems: string[] }> {
  const problems = validateMediaSvg(readText(join(dir, "media.svg")) ?? "");
  return problems.length ? { problems } : { file: "media.svg", kind: "svg" };
}

// Runs animate.py in a folder of its own with the source picture, and
// keeps the video it wrote once checked.
async function runMotion(dir: string, source: string, signal: AbortSignal): Promise<{ file: string; kind: MediaKind } | { problems: string[] }> {
  const work = await mkdtemp(join(tmpdir(), "rubric-motion-"));
  try {
    await copyFile(join(dir, "animate.py"), join(work, "animate.py"));
    await copyFile(join(dir, source), join(work, source));
    const ran = await runAnimate(work, { signal });
    if (ran.error) return { problems: [`animate.py failed:\n${ran.error}`] };
    const problems = await validateMediaVideo(join(work, "media.mp4"));
    if (problems.length) return { problems };
    const webm = await makeWebm(join(work, "media.mp4"), signal);
    if (webm) return { problems: [webm] };
    await copyFile(join(work, "media.mp4"), join(dir, "media.mp4"));
    await copyFile(join(work, "media.webm"), join(dir, "media.webm"));
    return { file: "media.mp4", kind: "video" };
  } finally {
    await rm(work, { recursive: true, force: true });
  }
}

// ─── The stand-in (--stub) ─────────────────────────────────────────────────

// A slow, breathing zoom: real Python, NumPy and ffmpeg, no tool asked.
export const STUB_ANIMATE = `import numpy as np
from rubric_anim import load_rgb, bilinear_warp, save_mp4

img = load_rgb("SOURCE")
step = max(1, img.shape[1] // 640)
img = img[::step, ::step]
h, w = img.shape[:2]
ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
N = 48
frames = []
for i in range(N):
    s = 0.015 * (1 - np.cos(2 * np.pi * i / N)) / 2
    frames.append(bilinear_warp(img, (w / 2 - xs) * s, (h / 2 - ys) * s))
save_mp4(frames, "media.mp4", fps=24)
`;

function stubSvg(size: { width: number; height: number } | undefined, words: string): string {
  const w = size?.width ?? 400;
  const h = size?.height ?? 300;
  const r = Math.round(Math.min(w, h) / 4);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" role="img"><title>${words.replace(/[<&>"]/g, "")}</title><style>@keyframes float{50%{transform:translateY(${Math.round(h / 30)}px)}} .sun{animation:float 4s ease-in-out infinite} @media (prefers-reduced-motion: reduce){.sun{animation:none}}</style><rect width="${w}" height="${h}" fill="#e8dcc4"/><path d="M0 ${Math.round(h * 0.7)} Q${Math.round(w / 2)} ${Math.round(h * 0.55)} ${w} ${Math.round(h * 0.7)} V${h} H0Z" fill="#6b8f5e"/><circle class="sun" cx="${Math.round(w * 0.7)}" cy="${Math.round(h * 0.35)}" r="${r}" fill="#d9822b"/></svg>\n`;
}

// Deterministic, valid takes at no cost: Photo is the picture in gray (by
// ffmpeg), Motion a slow zoom run through the real Motion runner, Vector a
// small animated landscape. Words with "failing" fail; with "broken", a
// Motion script fails once and the retry mends it.
async function stubMake(t: AlterTake, dir: string, source: string, signal: AbortSignal, delayMs: number): Promise<{ file: string; kind: MediaKind } | { error: string }> {
  const words = t.prompt.toLowerCase();
  await new Promise((r) => setTimeout(r, words.includes("slow") ? delayMs * 20 : delayMs));
  if (signal.aborted) return { error: "stopped" };
  if (words.includes("failing")) return { error: "the harness could not run (stub)" };
  if (t.mode === "photo") {
    const proc = Bun.spawn(["ffmpeg", "-v", "error", "-y", "-i", join(dir, source), "-vf", "hue=s=0", "-frames:v", "1", join(dir, "media.png")], { stdout: "ignore", stderr: "ignore", stdin: "ignore", signal });
    if ((await proc.exited) !== 0) return { error: "ffmpeg could not read the picture" };
    return checkPhoto(dir);
  }
  if (t.mode === "vector") {
    await writeFile(join(dir, "media.svg"), stubSvg(await pictureSize(join(dir, source)), t.prompt));
    const made = await checkSvg(dir);
    return "file" in made ? made : { error: made.problems[0]! };
  }
  const good = STUB_ANIMATE.replace("SOURCE", source);
  await writeFile(join(dir, "animate.py"), words.includes("broken") ? `raise RuntimeError("broken on purpose")\n` : good);
  let made = await runMotion(dir, source, signal);
  if ("problems" in made && words.includes("broken")) {
    await writeFile(join(dir, "animate.py"), good);
    made = await runMotion(dir, source, signal);
  }
  return "file" in made ? made : { error: made.problems[0]! };
}

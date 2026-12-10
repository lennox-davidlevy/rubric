// A site's altered pictures: one folder a picture in static/media/<name>/,
// holding original.<ext> (the picture it was made from) and media.<ext>
// (the edited photo, the animated drawing or the looping video). A
// `::: figure media=<name>` line draws it; Hugo reads them through
// data/media.json in .rubric/hugo/. Takes not yet kept live in
// .rubric/media/drafts/, and what a keep replaced in .rubric/media/history/,
// both outside static/ so nothing unkept is ever published.

import { existsSync, readdirSync, statSync } from "node:fs";
import { copyFile, mkdir, readdir, rename, rm, stat } from "node:fs/promises";
import { extname, join } from "node:path";
import { NAME } from "./core/index.ts";

export const MEDIA_DIR = "static/media";
export const MEDIA_DRAFTS = ".rubric/media/drafts";
export const MEDIA_HISTORY = ".rubric/media/history";
export const MEDIA_LOGS = ".rubric/logs/media.jsonl";
// Where a take being looked at is served from in the preview only.
export const PREVIEW_DIR = "static/_rubric-media";

export type MediaKind = "image" | "svg" | "video";

export const MEDIA_TYPES: Record<string, { kind: MediaKind; mime: string }> = {
  avif: { kind: "image", mime: "image/avif" },
  gif: { kind: "image", mime: "image/gif" },
  webp: { kind: "image", mime: "image/webp" },
  png: { kind: "image", mime: "image/png" },
  jpg: { kind: "image", mime: "image/jpeg" },
  jpeg: { kind: "image", mime: "image/jpeg" },
  svg: { kind: "svg", mime: "image/svg+xml" },
  mp4: { kind: "video", mime: "video/mp4" },
  webm: { kind: "video", mime: "video/webm" },
};
export const ORIGINAL_TYPES = ["jpg", "jpeg", "png", "webp", "avif", "gif"];

// The limits a take is held to.
export const IMAGE_MAX = 15 * 1024 * 1024;
export const SVG_MAX = 256 * 1024;
export const VIDEO_MAX = 8 * 1024 * 1024;

export interface MediaEntry {
  name: string;
  kind: MediaKind;
  mime: string;
  // Absolute paths on disk.
  file: string;
  original?: string;
  // A video's VP9 copy (`webmBeside`).
  webm?: string;
}

// What data/media.json says of one: site addresses.
export interface MediaData {
  file: string;
  kind: MediaKind;
  mime: string;
  original?: string;
  // A video's VP9 copy, listed before `file`.
  webm?: string;
  // A take being made, drawn dimmed in the preview only.
  pending?: true;
}

// The value a figure line names no altered picture with.
export const ORIGINAL = "original";

export function mediaName(name: string): boolean {
  return NAME.test(name) && name !== ORIGINAL;
}

function findFile(dir: string, base: string, exts: readonly string[]): string | undefined {
  for (const ext of exts) {
    const f = join(dir, `${base}.${ext}`);
    if (existsSync(f)) return f;
  }
  return undefined;
}

// Every kept altered picture in static/media/, and what is wrong with any
// folder there that is not one.
export function readMedia(root: string): { kept: Record<string, MediaEntry>; problems: string[] } {
  const dir = join(root, MEDIA_DIR);
  const kept: Record<string, MediaEntry> = {};
  const problems: string[] = [];
  if (!existsSync(dir)) return { kept, problems };
  for (const name of readdirSync(dir).sort()) {
    const at = join(dir, name);
    if (!statSync(at).isDirectory()) continue;
    if (!mediaName(name)) {
      problems.push(`static/media/${name}: not a name a figure can use`);
      continue;
    }
    const file = findFile(at, "media", Object.keys(MEDIA_TYPES));
    if (!file) {
      problems.push(`static/media/${name}: no media file`);
      continue;
    }
    const type = MEDIA_TYPES[extname(file).slice(1)]!;
    const original = findFile(at, "original", ORIGINAL_TYPES);
    const webm = webmBeside(file);
    kept[name] = { name, ...type, file, ...(original ? { original } : {}), ...(webm ? { webm } : {}) };
  }
  return { kept, problems };
}

// A take being looked at, drawn in the preview under its own key.
export interface MediaPreview {
  key: string;
  id: string;
  file: string;
  original?: string;
  // A take still being made: `file` is what is on screen meanwhile.
  pending?: true;
}

// The files Hugo needs for altered pictures, by path under .rubric/hugo/:
// data/media.json, and a copy of each take being looked at under
// static/_rubric-media/<id>/ (copies maps a path to the file it copies).
export function mediaHugoFiles(kept: Record<string, MediaEntry>, previews: readonly MediaPreview[] = []): { text: Record<string, string>; copies: Record<string, string> } {
  const data: Record<string, MediaData> = {};
  const copies: Record<string, string> = {};
  for (const [name, m] of Object.entries(kept)) {
    data[name] = {
      file: `/media/${name}/${baseName(m.file)}`,
      kind: m.kind,
      mime: m.mime,
      ...(m.original ? { original: `/media/${name}/${baseName(m.original)}` } : {}),
      ...(m.webm ? { webm: `/media/${name}/${baseName(m.webm)}` } : {}),
    };
  }
  for (const p of previews) {
    const ext = extname(p.file).slice(1);
    const type = MEDIA_TYPES[ext];
    if (!type) continue;
    const at = `${PREVIEW_DIR}/${p.id}`;
    copies[`${at}/media.${ext}`] = p.file;
    let original: string | undefined;
    if (p.original) {
      original = `${at}/original${extname(p.original)}`;
      copies[original] = p.original;
    }
    const webm = webmBeside(p.file);
    if (webm) copies[`${at}/media.webm`] = webm;
    data[p.key] = {
      file: `/${at.slice("static/".length)}/media.${ext}`,
      ...type,
      ...(p.pending ? { pending: true as const } : {}),
      ...(original ? { original: `/${original.slice("static/".length)}` } : {}),
      ...(webm ? { webm: `/${at.slice("static/".length)}/media.webm` } : {}),
    };
  }
  return { text: { "data/media.json": JSON.stringify(data, null, 2) + "\n" }, copies };
}

function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

// ─── Checks ────────────────────────────────────────────────────────────────

// A raster picture: PNG, JPEG or WebP by its first bytes, not empty, not
// too big.
export function validateMediaImage(bytes: Uint8Array): { ext: "png" | "jpg" | "webp"; mime: string } | { error: string } {
  if (bytes.length === 0) return { error: "the picture is empty" };
  if (bytes.length > IMAGE_MAX) return { error: `the picture is over ${IMAGE_MAX / 1024 / 1024} MB` };
  const at = (i: number, s: number[]) => s.every((b, k) => bytes[i + k] === b);
  if (at(0, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) return { ext: "png", mime: "image/png" };
  if (at(0, [0xff, 0xd8, 0xff])) return { ext: "jpg", mime: "image/jpeg" };
  if (at(0, [0x52, 0x49, 0x46, 0x46]) && at(8, [0x57, 0x45, 0x42, 0x50])) return { ext: "webp", mime: "image/webp" };
  return { error: "not a PNG, JPEG or WebP picture" };
}

// An animated drawing: what is wrong with it, none when it may be published.
// Its own colors are its own; anything that runs, reaches elsewhere or
// carries a raster is not allowed.
export function validateMediaSvg(text: string): string[] {
  const problems: string[] = [];
  const size = new TextEncoder().encode(text).length;
  if (size > SVG_MAX) problems.push(`it is over ${SVG_MAX / 1024} KB`);
  const svg = /<svg\b[^>]*>/i.exec(text);
  if (!svg || !/<\/svg>\s*$/i.test(text.trim())) problems.push("it is not one <svg> element");
  else if (!/\sviewBox\s*=\s*["'][^"']+["']/.test(svg[0])) problems.push("its <svg> has no viewBox");
  if (/<script\b/i.test(text)) problems.push("it has a <script>");
  if (/<foreignObject\b/i.test(text)) problems.push("it has a <foreignObject>");
  if (/\son[a-z]+\s*=/i.test(text)) problems.push("it has an on… event attribute");
  if (/javascript\s*:/i.test(text)) problems.push("it has a javascript: address");
  if (/data\s*:\s*image\//i.test(text)) problems.push("it embeds a raster picture");
  // Any address that leaves the drawing: an href, src or url() that is not
  // a #fragment. The SVG namespace itself is a name, not a link.
  const refs = [...text.matchAll(/(?:href|src)\s*=\s*["']([^"']*)["']|url\(\s*["']?([^"')]*)["']?\s*\)/gi)].map((m) => (m[1] ?? m[2] ?? "").trim());
  if (refs.some((r) => r !== "" && !r.startsWith("#"))) problems.push("it links outside itself");
  if (/@import\b/i.test(text)) problems.push("it imports a stylesheet");
  if (!/@keyframes\b/i.test(text) && !/<(animate|animateTransform|animateMotion|set)\b/i.test(text)) problems.push("it does not move: no @keyframes or SMIL animation");
  if (!/prefers-reduced-motion\s*:\s*reduce/i.test(text)) problems.push("it has no prefers-reduced-motion: reduce rule");
  return problems;
}

// A looping video: H.264 in yuv420p, not empty, not too big, by ffprobe.
export async function validateMediaVideo(path: string): Promise<string[]> {
  const s = await stat(path).catch(() => undefined);
  if (!s || s.size === 0) return ["no media.mp4 was written"];
  if (s.size > VIDEO_MAX) return [`media.mp4 is over ${VIDEO_MAX / 1024 / 1024} MB`];
  try {
    const proc = Bun.spawn(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,pix_fmt", "-of", "json", path], { stdout: "pipe", stderr: "pipe", stdin: "ignore", signal: AbortSignal.timeout(15_000) });
    const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
    if (code !== 0) return ["media.mp4 is not a video ffprobe can read"];
    const stream = (JSON.parse(out) as { streams?: { codec_name?: string; pix_fmt?: string }[] }).streams?.[0];
    if (stream?.codec_name !== "h264") return ["media.mp4 is not H.264"];
    if (stream.pix_fmt !== "yuv420p") return ["media.mp4 is not yuv420p"];
    return [];
  } catch {
    return ["ffprobe could not read media.mp4"];
  }
}

// A video's VP9 WebM copy beside its H.264 MP4, when there is one. The app's
// page is Chromium without H.264, which plays only the copy; other browsers
// take either, the copy first.
export function webmBeside(file: string): string | undefined {
  if (extname(file).toLowerCase() !== ".mp4") return undefined;
  const webm = `${file.slice(0, -4)}.webm`;
  return existsSync(webm) ? webm : undefined;
}

// Writes the VP9 copy of the H.264 MP4 at `mp4` beside it, whole or not at
// all. Gives what went wrong, if anything.
export async function makeWebm(mp4: string, signal: AbortSignal = AbortSignal.timeout(120_000)): Promise<string | undefined> {
  const out = `${mp4.slice(0, -4)}.webm`;
  const part = `${out}.part`;
  try {
    const proc = Bun.spawn(
      ["ffmpeg", "-v", "error", "-y", "-i", mp4, "-an", "-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "33", "-deadline", "good", "-cpu-used", "4", "-row-mt", "1", "-pix_fmt", "yuv420p", "-f", "webm", part],
      { stdout: "ignore", stderr: "pipe", stdin: "ignore", signal },
    );
    const [err, code] = await Promise.all([new Response(proc.stderr).text(), proc.exited]);
    if (code !== 0) return `ffmpeg could not make the WebM copy: ${err.trim().split("\n").at(-1) ?? code}`;
    await rename(part, out);
    return undefined;
  } catch (e) {
    return `ffmpeg could not make the WebM copy: ${e instanceof Error ? e.message : e}`;
  } finally {
    await rm(part, { force: true });
  }
}

// Makes the VP9 copy of every kept MP4 that has none, one at a time. Gives the
// names that got one.
export async function backfillWebm(root: string): Promise<string[]> {
  const made: string[] = [];
  for (const m of Object.values(readMedia(root).kept)) {
    if (m.mime !== "video/mp4" || m.webm) continue;
    if (!(await makeWebm(m.file))) made.push(m.name);
  }
  return made;
}

// ─── Keeping ───────────────────────────────────────────────────────────────

// Keeps a take as static/media/<name>/: its media file, and the picture it
// was made from as original.<ext>. When <name> is there already (`inPlace`),
// what it held is moved to .rubric/media/history/<name>-<time>/ first, and
// its original stays the original.
export async function keepMedia(root: string, opts: { name: string; media: string; original?: string; inPlace?: boolean; now?: number }): Promise<{ archived?: string }> {
  const { name } = opts;
  if (!mediaName(name)) throw new Error(`"${name}" is not a media name`);
  const target = join(root, MEDIA_DIR, name);
  let archived: string | undefined;
  let keptOriginal: string | undefined;
  if (existsSync(target)) {
    if (!opts.inPlace) throw new Error(`static/media/${name} already exists`);
    archived = join(root, MEDIA_HISTORY, `${name}-${opts.now ?? Date.now()}`);
    await mkdir(archived, { recursive: true });
    for (const f of await readdir(target)) {
      if (f.startsWith("original.")) {
        await copyFile(join(target, f), join(archived, f));
        keptOriginal = f;
      } else await rename(join(target, f), join(archived, f));
    }
  }
  await mkdir(target, { recursive: true });
  const ext = extname(opts.media).slice(1).toLowerCase();
  if (!MEDIA_TYPES[ext]) throw new Error(`.${ext} is not a media file`);
  await copyFile(opts.media, join(target, `media.${ext}`));
  const webm = webmBeside(opts.media);
  if (webm) await copyFile(webm, join(target, "media.webm"));
  if (!keptOriginal && opts.original && existsSync(opts.original)) {
    await copyFile(opts.original, join(target, `original${extname(opts.original).toLowerCase()}`));
  }
  return archived ? { archived } : {};
}

const GENERIC_STEMS = new Set(["source", "media", "image", "img", "photo", "picture", "original", "untitled", "animation", "video", "svg"]);
const FILLER_WORDS = new Set([
  "a", "an", "the", "this", "that", "these", "those", "his", "her", "its", "their", "my", "our", "your",
  "make", "turn", "into", "it", "of", "on", "to", "and", "or", "with", "in", "for", "from", "by", "at", "as",
  "is", "be", "are", "do", "does", "can", "would", "should", "could", "here", "there", "also", "so", "too",
  "up", "out", "off", "about", "lets", "let", "s", "add", "give", "some", "more", "please", "want",
  "picture", "image", "photo", "video", "svg", "drawing", "animation", "animate", "animated", "motion",
  "look", "like", "very", "really", "just", "bit", "little", "subtle", "slightly", "create", "change", "edit",
  "version", "life", "alive", "movement", "moving", "move",
]);

function sourceStem(source: string | undefined): string | undefined {
  if (!source) return undefined;
  const base = baseName(source).replace(/\.[^.]+$/, "").toLowerCase();
  const cleaned = base.replace(/(?:[-_]\d+)+$/, "").replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
  if (!cleaned || !/^[a-z]/.test(cleaned) || GENERIC_STEMS.has(cleaned)) return undefined;
  return cleaned.split("-").slice(0, 2).join("-");
}

// A descriptive kebab-case name returned by a drafter (`# name: ...`,
// `<!-- name: ... -->`, `Name: ...`, or `<title>...</title>`), normalized.
export function extractMediaName(text: string | undefined): string | undefined {
  if (!text) return undefined;
  const raw =
    /(?:^|\n)[ \t]*#[ \t]*name[ \t]*:[ \t]*([a-zA-Z0-9][a-zA-Z0-9 \t_-]{1,60})/i.exec(text)?.[1] ??
    /<!--[ \t]*name[ \t]*:[ \t]*([a-zA-Z0-9][a-zA-Z0-9 \t_-]{1,60})[ \t]*-->/i.exec(text)?.[1] ??
    /(?:^|\n)[ \t]*name[ \t]*:[ \t]*([a-zA-Z0-9][a-zA-Z0-9 \t_-]{1,60})[ \t]*(?:\n|$)/i.exec(text)?.[1] ??
    /<title>[ \t]*([^<\n]{2,60})[ \t]*<\/title>/i.exec(text)?.[1];
  if (!raw) return undefined;
  const parts = raw.toLowerCase().replace(/[^a-z0-9\s-]/g, " ").split(/[\s-]+/).filter(Boolean).slice(0, 4);
  const slug = parts.join("-").replace(/^[^a-z]+/, "");
  if (!slug || GENERIC_STEMS.has(slug) || !mediaName(slug)) return undefined;
  return slug;
}

// Reserves `slug` (or `slug-2`, `slug-3`, ...) in static/media/ without altering its words.
export function uniqueMediaName(root: string, slug: string, taken: Iterable<string> = []): string {
  let base = slug.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "").replace(/^[^a-z]+/, "") || "media";
  if (!mediaName(base)) base = `media-${base}`.replace(/[^a-z0-9-]/g, "");
  const used = new Set(taken);
  let name = base;
  for (let n = 2; used.has(name) || existsSync(join(root, MEDIA_DIR, name)); n++) name = `${base}-${n}`;
  return name;
}

// A self-explanatory name for a new folder in static/media/ from words (and
// optionally the source picture's filename), never one already taken.
export function freeMediaName(root: string, words: string, taken: Iterable<string> = [], source?: string): string {
  const stem = sourceStem(source);
  const stemWords = new Set(stem ? stem.split("-") : []);
  const meaningful = words
    .toLowerCase()
    .replace(/[^a-z0-9\s-]/g, " ")
    .split(/[\s-]+/)
    .filter((w) => w && !FILLER_WORDS.has(w) && !stemWords.has(w));
  const parts = stem
    ? [...stem.split("-"), ...meaningful.slice(0, 2)]
    : meaningful.slice(0, 3);
  const base = parts.join("-").replace(/^[^a-z]+/, "") || "media";
  return uniqueMediaName(root, base, taken);
}

export async function removeDir(path: string): Promise<void> {
  await rm(path, { recursive: true, force: true });
}

// ─── Motion ────────────────────────────────────────────────────────────────

// The helper a Motion script imports: NumPy and ffmpeg only, since the
// machine may have no Pillow, OpenCV or SciPy.
export const RUBRIC_ANIM = String.raw`"""rubric_anim: load a picture, warp it, and write a looping MP4.

Only NumPy and ffmpeg are used.
"""
import json
import subprocess

import numpy as np

MAX_SECONDS = 8
MAX_FRAMES = 192


def load_rgb(path):
    """The picture at path as an H x W x 3 uint8 array."""
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0",
         "-show_entries", "stream=width,height", "-of", "json", path],
        check=True, capture_output=True, text=True)
    s = json.loads(probe.stdout)["streams"][0]
    w, h = int(s["width"]), int(s["height"])
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", path, "-frames:v", "1",
         "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        check=True, capture_output=True).stdout
    return np.frombuffer(raw, dtype=np.uint8)[: w * h * 3].reshape(h, w, 3).copy()


def bilinear_warp(img, dx, dy):
    """img sampled at (x + dx, y + dy), smoothly, clamped at the edges.

    dx and dy are H x W float arrays (or scalars) of pixel offsets.
    """
    h, w = img.shape[:2]
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    x = np.clip(xs + np.asarray(dx, dtype=np.float32), 0, w - 1)
    y = np.clip(ys + np.asarray(dy, dtype=np.float32), 0, h - 1)
    x0 = np.floor(x).astype(np.int32)
    y0 = np.floor(y).astype(np.int32)
    x1 = np.minimum(x0 + 1, w - 1)
    y1 = np.minimum(y0 + 1, h - 1)
    fx = (x - x0)[..., None]
    fy = (y - y0)[..., None]
    src = img.astype(np.float32)
    top = src[y0, x0] * (1 - fx) + src[y0, x1] * fx
    bottom = src[y1, x0] * (1 - fx) + src[y1, x1] * fx
    return np.clip(top * (1 - fy) + bottom * fy + 0.5, 0, 255).astype(np.uint8)


def _close_loop(buf):
    """Guarantees a seamless loop between the last and first frame.

    Already-periodic clips pass through untouched. Duplicate end frames
    (from linspace(0, 1, N)) drop their repeated last frame. Non-periodic
    clips smoothly overlap-blend their tail onto their head with a cosine
    crossfade so the wrap step matches normal frame-to-frame motion.
    """
    n = len(buf)
    if n < 12:
        return buf
    sy = max(1, buf[0].shape[0] // 64)
    sx = max(1, buf[0].shape[1] // 64)
    small = [f[::sy, ::sx].astype(np.float32) for f in buf]
    diffs = [float(np.mean(np.abs(small[i + 1] - small[i]))) for i in range(n - 1)]
    med = float(np.median(diffs)) if diffs else 0.0
    seam = float(np.mean(np.abs(small[0] - small[-1])))
    if med > 0.1 and seam < 0.25 * med:
        return buf[:-1]
    if seam <= max(0.35, 1.6 * med):
        return buf
    k = min(24, max(8, n // 5))
    m = n - k
    out = []
    for j in range(k):
        t = (j + 1) / (k + 1)
        w = 0.5 - 0.5 * np.cos(np.pi * t)
        a = buf[m + j].astype(np.float32)
        b = buf[j].astype(np.float32)
        out.append(np.clip(a * (1.0 - w) + b * w + 0.5, 0, 255).astype(np.uint8))
    out.extend(buf[k:m])
    return out


def save_mp4(frames, out_path, fps=24):
    """Writes frames (H x W x 3 uint8 arrays) as an H.264 MP4 that loops.

    At most 8 seconds and 192 frames; odd sizes lose their last row or column.
    """
    fps = max(1, min(int(fps), 60))
    limit = min(MAX_FRAMES, MAX_SECONDS * fps)
    buf = []
    h = w = 0
    for frame in frames:
        if len(buf) >= limit:
            break
        f = np.asarray(frame, dtype=np.uint8)
        if not buf:
            h, w = f.shape[0] - f.shape[0] % 2, f.shape[1] - f.shape[1] % 2
        buf.append(np.ascontiguousarray(f[:h, :w, :3]))
    if not buf:
        raise RuntimeError("no frames to write to " + out_path)
    buf = _close_loop(buf)
    proc = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo",
         "-pix_fmt", "rgb24", "-s", "%dx%d" % (w, h), "-r", str(fps),
         "-i", "-", "-an", "-c:v", "libx264", "-pix_fmt", "yuv420p",
         "-bf", "0", "-g", str(fps), "-tune", "fastdecode",
         "-crf", "23", "-movflags", "+faststart", out_path],
        stdin=subprocess.PIPE)
    try:
        for f in buf:
            proc.stdin.write(f.tobytes())
    finally:
        proc.stdin.close()
        proc.wait()
    if proc.returncode != 0:
        raise RuntimeError("ffmpeg could not write " + out_path)
    return len(buf)
`;

// The python3 that has NumPy: the first on the PATH that imports it, then
// the system's. Asked once.
let pythonFound: Promise<string | undefined> | undefined;
export function numpyPython(): Promise<string | undefined> {
  pythonFound ??= (async () => {
    const candidates = [...new Set([...(process.env.PATH ?? "").split(":").filter(Boolean).map((d) => join(d, "python3")), "/usr/bin/python3"])].filter((p) => existsSync(p));
    for (const p of candidates) {
      try {
        const proc = Bun.spawn([p, "-I", "-c", "import numpy"], { stdout: "ignore", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(10_000) });
        if ((await proc.exited) === 0) return p;
      } catch {}
    }
    return undefined;
  })();
  return pythonFound;
}

// Runs animate.py in `work` (which holds it, rubric_anim.py and the source
// picture) with a time limit and an environment holding nothing of the
// writer's: no keys, no home. Gives what it printed to stderr on failure.
export async function runAnimate(work: string, opts: { timeoutMs?: number; signal?: AbortSignal } = {}): Promise<{ error?: string }> {
  const python = await numpyPython();
  if (!python) return { error: "Install NumPy for Motion" };
  await Bun.write(join(work, "rubric_anim.py"), RUBRIC_ANIM);
  const stop = AbortSignal.any([AbortSignal.timeout(opts.timeoutMs ?? 60_000), ...(opts.signal ? [opts.signal] : [])]);
  const env = { PATH: "/usr/local/bin:/usr/bin:/bin", HOME: work, TMPDIR: work, LANG: "C.UTF-8", PYTHONDONTWRITEBYTECODE: "1", PYTHONNOUSERSITE: "1" };
  try {
    // -I: the script's folder is not searched first, so only rubric_anim is ours.
    const proc = Bun.spawn([python, "-I", "-c", "import sys; sys.path.insert(0, '.'); exec(compile(open('animate.py').read(), 'animate.py', 'exec'))"], { cwd: work, env, stdout: "ignore", stderr: "pipe", stdin: "ignore", signal: stop });
    const [err, code] = await Promise.all([new Response(proc.stderr).text(), proc.exited]);
    if (stop.aborted) return { error: opts.signal?.aborted ? "stopped" : "animate.py took too long" };
    if (code !== 0) return { error: err.trim().split("\n").slice(-12).join("\n") || `animate.py exited with ${code}` };
    return {};
  } catch (e) {
    return { error: (e as Error).message };
  }
}

export function fileSize(path: string): number {
  try {
    return statSync(path).size;
  } catch {
    return 0;
  }
}

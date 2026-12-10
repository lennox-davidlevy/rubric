// Altered pictures (src/media.ts): what static/media/ holds, the checks a
// take is held to, keeping one, the figure's media setting, and how Hugo
// draws each kind in a figure and in a variant of it.

import { describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { formatPlain, missingSettings, parsePlain, preprocess, refineQuestions, validatePlain, withMedia, type Catalog } from "../src/core/index.ts";
import { hugoPath } from "../src/hugo.ts";
import { backfillWebm, extractMediaName, freeMediaName, keepMedia, makeWebm, MEDIA_HISTORY, mediaHugoFiles, numpyPython, readMedia, runAnimate, uniqueMediaName, validateMediaImage, validateMediaSvg, validateMediaVideo } from "../src/media.ts";
import { writeHugoTree } from "../src/parts.ts";
import { openSite } from "../src/site.ts";
import { siteArgs } from "./testing-site.ts";

const root = join(import.meta.dir, "..");
const hugo = hugoPath();

// A 4×4 PNG, as ffmpeg writes one.
export const PNG = Uint8Array.from(Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAACXBIWXMAAAABAAAAAQBPJcTWAAAAFElEQVR4nGM0SJnOAAMsDEgANwcAO58BOZRyak8AAAAASUVORK5CYII=", "base64"));

export const SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><style>@keyframes s{to{transform:rotate(1turn)}} circle{animation:s 4s infinite} @media (prefers-reduced-motion: reduce){circle{animation:none}}</style><circle cx="5" cy="5" r="4" fill="#c33"/></svg>`;

function tmp(name: string): string {
  return mkdtempSync(join(tmpdir(), `rubric-media-${name}-`));
}

function putMedia(site: string, name: string, file: string, body: string | Uint8Array, original = true): void {
  const dir = join(site, "static/media", name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, file), body);
  if (original) writeFileSync(join(dir, "original.png"), PNG);
}

describe("checks", () => {
  test("a picture is taken by its first bytes", () => {
    expect(validateMediaImage(PNG)).toMatchObject({ ext: "png" });
    expect(validateMediaImage(Uint8Array.from([0xff, 0xd8, 0xff, 0xe0]))).toMatchObject({ ext: "jpg" });
    expect(validateMediaImage(new TextEncoder().encode("RIFF\0\0\0\0WEBPVP8 "))).toMatchObject({ ext: "webp" });
    expect(validateMediaImage(new Uint8Array())).toHaveProperty("error");
    expect(validateMediaImage(new TextEncoder().encode("<svg/>"))).toHaveProperty("error");
  });

  test("an animated drawing with its own colors passes", () => {
    expect(validateMediaSvg(SVG)).toEqual([]);
    expect(validateMediaSvg(SVG.replace(/<style>.*<\/style>/, `<animate attributeName="r" values="3;4;3" dur="2s" repeatCount="indefinite"/><style>@media (prefers-reduced-motion: reduce){*{animation:none}}</style>`))).toEqual([]);
  });

  test("anything that runs, reaches out or carries a raster is refused", () => {
    const bad = [
      SVG.replace("<circle", "<script>alert(1)</script><circle"),
      SVG.replace("<circle", `<circle onload="x()"`),
      SVG.replace("<circle", `<a href="javascript:x()"/><circle`),
      SVG.replace("<circle", "<foreignObject/><circle"),
      SVG.replace("<circle", `<image href="https://example.com/a.png"/><circle`),
      SVG.replace("<circle", `<image href="data:image/png;base64,AAAA"/><circle`),
      SVG.replace("fill=\"#c33\"", `fill="url(https://x.test/a#g)"`),
      SVG.replace(` viewBox="0 0 10 10"`, ""),
      SVG.replace(/@keyframes s\{[^}]*\}\}/, "").replace("animation:s 4s infinite", ""),
      SVG.replace("prefers-reduced-motion: reduce", "min-width: 1px"),
      `<svg viewBox="0 0 1 1">${"x".repeat(300 * 1024)}</svg>`,
    ];
    for (const svg of bad) expect(validateMediaSvg(svg).length).toBeGreaterThan(0);
  });
});

describe("static/media", () => {
  test("each folder with a media file is one, of its kind, with its original", () => {
    const site = tmp("read");
    try {
      putMedia(site, "plate", "media.webp", "x");
      putMedia(site, "flames", "media.mp4", "x", false);
      putMedia(site, "sketch", "media.svg", SVG);
      mkdirSync(join(site, "static/media/empty"), { recursive: true });
      mkdirSync(join(site, "static/media/Bad_Name"), { recursive: true });
      const { kept, problems } = readMedia(site);
      expect(Object.keys(kept)).toEqual(["flames", "plate", "sketch"]);
      expect(kept.plate).toMatchObject({ kind: "image", mime: "image/webp" });
      expect(kept.plate!.original).toEndWith("original.png");
      expect(kept.flames).toMatchObject({ kind: "video" });
      expect(kept.flames!.original).toBeUndefined();
      expect(kept.sketch!.kind).toBe("svg");
      expect(problems).toHaveLength(2);
    } finally {
      rmSync(site, { recursive: true, force: true });
    }
  });

  test("keeping again moves what was there to the history and keeps the original", async () => {
    const site = tmp("keep");
    try {
      const src = join(site, "src");
      mkdirSync(src);
      writeFileSync(join(src, "first.png"), PNG);
      writeFileSync(join(src, "photo.jpg"), "orig");
      writeFileSync(join(src, "drawing.svg"), SVG);
      await keepMedia(site, { name: "dog", media: join(src, "first.png"), original: join(src, "photo.jpg") });
      expect(readdirSync(join(site, "static/media/dog")).sort()).toEqual(["media.png", "original.jpg"]);
      await expect(keepMedia(site, { name: "dog", media: join(src, "drawing.svg") })).rejects.toThrow();
      const { archived } = await keepMedia(site, { name: "dog", media: join(src, "drawing.svg"), original: join(src, "first.png"), inPlace: true, now: 7 });
      expect(readdirSync(join(site, "static/media/dog")).sort()).toEqual(["media.svg", "original.jpg"]);
      expect(archived).toBe(join(site, MEDIA_HISTORY, "dog-7"));
      expect(readdirSync(archived!).sort()).toEqual(["media.png", "original.jpg"]);
      expect(readMedia(site).kept.dog!.kind).toBe("svg");
    } finally {
      rmSync(site, { recursive: true, force: true });
    }
  });

  test("a video's VP9 copy goes with it when kept, into the media data before the MP4, and into a preview's", async () => {
    const site = tmp("webm");
    try {
      const take = join(site, "take");
      mkdirSync(take);
      writeFileSync(join(take, "media.mp4"), "mp4");
      writeFileSync(join(take, "media.webm"), "webm");
      await keepMedia(site, { name: "flames", media: join(take, "media.mp4") });
      expect(readdirSync(join(site, "static/media/flames")).sort()).toEqual(["media.mp4", "media.webm"]);
      const { kept } = readMedia(site);
      expect(kept.flames!.file).toEndWith("media.mp4");
      const data = (files: ReturnType<typeof mediaHugoFiles>) => JSON.parse(files.text["data/media.json"]!);
      expect(data(mediaHugoFiles(kept)).flames).toMatchObject({ file: "/media/flames/media.mp4", webm: "/media/flames/media.webm" });
      const preview = mediaHugoFiles({}, [{ key: "k", id: "t1", file: join(take, "media.mp4") }]);
      expect(data(preview).k.webm).toBe("/_rubric-media/t1/media.webm");
      expect(preview.copies["static/_rubric-media/t1/media.webm"]).toBe(join(take, "media.webm"));
      writeFileSync(join(take, "only.mp4"), "mp4");
      expect(data(mediaHugoFiles({}, [{ key: "k", id: "t2", file: join(take, "only.mp4") }])).k.webm).toBeUndefined();
    } finally {
      rmSync(site, { recursive: true, force: true });
    }
  });

  test("a new name comes from the words, skips filler, uses the source stem, and is never one already taken", () => {
    const site = tmp("name");
    try {
      putMedia(site, "flames-sword", "media.mp4", "x");
      expect(freeMediaName(site, "Animate the flames on his sword!")).toBe("flames-sword-2");
      expect(freeMediaName(site, "flames sword")).toBe("flames-sword-2");
      expect(freeMediaName(site, "Lets add animation to this picture, glowing embers", [], "/images/astartes-02.png")).toBe("astartes-glowing-embers");
      expect(freeMediaName(site, "Lets give some life to this image", [], "/images/astartes.png")).toBe("astartes");
      expect(freeMediaName(site, "   ")).toBe("media");
      expect(freeMediaName(site, "original")).not.toBe("original");
      expect(extractMediaName("# name: astartes-burning-banner\nimport numpy as np\n")).toBe("astartes-burning-banner");
      expect(extractMediaName("<svg viewBox='0 0 10 10'><!-- name: forest-woodcut-sway --></svg>")).toBe("forest-woodcut-sway");
      expect(extractMediaName("Done.\nName: Plate Herb Garnish\n")).toBe("plate-herb-garnish");
      expect(extractMediaName("<svg><title>Golden Autumn Path</title></svg>")).toBe("golden-autumn-path");
      expect(extractMediaName("# name: animation\n")).toBeUndefined();
      expect(extractMediaName("# name: original\n")).toBeUndefined();
      expect(uniqueMediaName(site, "flames-sword")).toBe("flames-sword-2");
    } finally {
      rmSync(site, { recursive: true, force: true });
    }
  });
});

describe("the figure's media setting", () => {
  async function catalog(): Promise<Catalog> {
    const site = tmp("cat");
    try {
      writeFileSync(join(site, "hugo.toml"), `theme = "universal"\nthemesDir = ${JSON.stringify(join(root, "catalogs"))}\n`);
      writeFileSync(join(site, "rubric.md"), "");
      putMedia(site, "flames", "media.mp4", "x");
      return (await openSite(site)).catalog;
    } finally {
      rmSync(site, { recursive: true, force: true });
    }
  }

  test("a site with kept media lists them on the figure, and nothing else gains it", async () => {
    const c = await catalog();
    const media = c.parts.figure!.settings.media;
    expect(media?.type === "choice" && Object.keys(media.values)).toEqual(["original", "flames"]);
    expect(Object.entries(c.parts).filter(([, p]) => Object.hasOwn(p.settings, "media")).map(([n]) => n)).toEqual(["figure"]);
    expect(withMedia(c, [])).toBe(c);
  });

  test("Jev is never asked about it", async () => {
    const c = await catalog();
    expect(Object.keys(refineQuestions(c, "figure")).some((k) => k.includes("media"))).toBe(false);
  });

  test("a variant of the figure kept before it is not missing it", async () => {
    const c = await catalog();
    const was = c.parts.figure!;
    expect(missingSettings(was, { ...was, settings: { width: was.settings.width! } })).toEqual([]);
  });

  test("a name the site no longer has is gone-media, and the figure draws its own picture", async () => {
    const c = await catalog();
    const line = (t: string) => validatePlain(parsePlain(t)!, c, 0);
    expect(line("figure media=flames")).toEqual([]);
    expect(line("figure media=gone").map((d) => d.code)).toEqual(["gone-media"]);
    expect(line("quote media=flames").map((d) => d.code)).toEqual(["unknown-setting"]);
    const out = preprocess("::: figure width=wide media=gone\n![A](/images/a.jpg)\n:::\n", c);
    expect(out.diagnostics.map((d) => d.code)).toEqual(["gone-media"]);
    expect(out.content).toContain(`{{< figure width="wide" >}}`);
    expect(out.content).not.toContain("gone");
    // With no kept media at all, the same.
    const none = withMedia({ ...c, parts: { ...c.parts, figure: { ...c.parts.figure!, settings: { width: c.parts.figure!.settings.width! } } } }, []);
    expect(validatePlain(parsePlain("figure media=flames")!, none, 0).map((d) => d.code)).toEqual(["gone-media"]);
    expect(formatPlain(parsePlain("figure media=flames")!)).toBe("figure media=flames");
  });
});

// Hugo draws each kind: an edited photo in place of the block's picture (and
// opening larger), a drawing or video with the original kept for reduced
// motion and no zoom link, a variant of the figure doing the same, and an
// empty block drawing the media alone.
test.skipIf(!hugo)("Hugo draws each kind of media in the figure and its variants", async () => {
  const site = tmp("hugo");
  try {
    writeFileSync(join(site, "hugo.toml"), readFileSync(join(root, "testing/hugo.toml"), "utf8").replace(/^\[params\.rubric\][\s\S]*?(?=\n\[languages)/m, "").replace(/^\[languages[\s\S]*$/m, "") + `\ntheme = "universal"\nthemesDir = ${JSON.stringify(join(root, "catalogs"))}\n`);
    putMedia(site, "plate", "media.webp", "x");
    putMedia(site, "flames", "media.mp4", "x");
    putMedia(site, "flames", "media.webm", "x");
    putMedia(site, "sketch", "media.svg", SVG, false);
    // A variant of the figure that wraps the image link in its own frame, as drafted variants do.
    const v = join(site, "parts/figure--framed");
    mkdirSync(v, { recursive: true });
    writeFileSync(join(v, "part.yaml"), "name: figure--framed\nvariant: figure\ndescription: A framed picture.\nplace: writing\nchildren: true\nscript: false\nsettings: {}\n");
    writeFileSync(join(v, "part.html"), '{{- $h := string .inner -}}{{- if not (findRE `<a[^>]*>\\s*<img` $h) }}{{- $h = replaceRE `(<img[^>]*\\ssrc="([^"]*)"[^>]*>)` `<a class="part-figure-zoom" href="$2">$1</a>` $h 1 }}{{- end -}}{{- $h = replaceRE `(<p>\\s*<a[^>]*>\\s*<img[^>]*>\\s*</a>\\s*</p>)` `<div class="gx-frame">$1<i class="gx-spike"></i></div>` $h 1 -}}<figure class="part part-figure framed">{{ $h | safeHTML }}</figure>\n');
    await writeHugoTree(site, { "figure--framed": { dir: v, part: { description: "", place: "writing", children: true, script: false, settings: {}, variant: "figure" } } });
    mkdirSync(join(site, "content/posts"), { recursive: true });
    const page = (body: string) => ["---", "title: P", "---", "", body].join("\n");
    writeFileSync(join(site, "content/posts/photo.md"), page(`{{< figure media="plate" >}}\n![A plate](/images/plate.jpg)\n\nDinner.\n{{< /figure >}}`));
    writeFileSync(join(site, "content/posts/video.md"), page(`{{< figure media="flames" width="full" >}}\n![The emperor](/images/emperor.jpg)\n{{< /figure >}}`));
    writeFileSync(join(site, "content/posts/svg.md"), page(`{{< figure--framed media="sketch" >}}\n![A dog](/images/dog.jpg)\n{{< /figure--framed >}}`));
    writeFileSync(join(site, "content/posts/empty.md"), page(`{{< figure media="flames" >}}\nOnly a caption.\n{{< /figure >}}`));
    writeFileSync(join(site, "content/posts/plain.md"), page(`{{< figure >}}\n![A cat](/images/cat.jpg)\n{{< /figure >}}`));
    const build = Bun.spawnSync([hugo!, "--quiet", ...siteArgs(site), "-d", join(site, "public")]);
    expect(build.stderr.toString()).toBe("");
    const html = (p: string) => readFileSync(join(site, "public/posts", p, "index.html"), "utf8");

    const photo = html("photo");
    expect(photo).toContain(`data-media-kind="image"`);
    expect(photo).toMatch(/<a class="part-figure-zoom" href="\/media\/plate\/media\.webp"><span class="part-figure-media" data-media-kind="image"><img class="part-figure-altered" src="\/media\/plate\/media\.webp" alt="A plate"><\/span><\/a>/);
    expect(photo).not.toContain("/images/plate.jpg");

    const video = html("video");
    expect(video).toMatch(/<video class="part-figure-motion" autoplay loop muted playsinline poster="\/media\/flames\/original\.png"[^>]*><source src="\/media\/flames\/media\.webm" type="video\/webm"><source src="\/media\/flames\/media\.mp4" type="video\/mp4">/);
    expect(video).toContain(`<img class="part-figure-still" src="/media/flames/original.png" alt="The emperor">`);
    expect(video).not.toContain("part-figure-zoom");
    const css = /href="(\/css\/[^"]+\.css)"/.exec(video)![1]!;
    expect(readFileSync(join(site, "public", css), "utf8")).toMatch(/prefers-reduced-motion: reduce\)\s*\{\s*\.part-figure-media:has\(\.part-figure-still\) \.part-figure-motion/);

    const svg = html("svg");
    expect(svg).toContain(`class="part part-figure framed"`);
    expect(svg).toContain(`<div class="gx-frame">`);
    expect(svg).toContain(`<i class="gx-spike"></i>`);
    expect(svg).toContain(`<img class="part-figure-motion" src="/media/sketch/media.svg" alt="A dog">`);
    expect(svg).not.toContain("part-figure-zoom");
    // No original kept: the block's own picture is the still.
    expect(svg).toContain(`<img class="part-figure-still" src="/images/dog.jpg" alt="A dog">`);

    const empty = html("empty");
    expect(empty).toContain(`<source src="/media/flames/media.mp4"`);
    expect(empty).toContain("Only a caption.");

    expect(html("plain")).not.toContain("part-figure-media");
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// The VP9 copy is a real VP9 WebM, made for a kept MP4 that has none, once.
test.skipIf(!Bun.which("ffmpeg") || !Bun.which("ffprobe"))("a kept MP4 with no VP9 copy gets one, once, and a broken one gets none", async () => {
  const site = tmp("backfill");
  try {
    const dir = join(site, "static/media/flames");
    mkdirSync(dir, { recursive: true });
    const made = Bun.spawnSync(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=64x64:rate=12", "-t", "0.5", "-c:v", "libx264", "-pix_fmt", "yuv420p", join(dir, "media.mp4")]);
    expect(made.exitCode).toBe(0);
    putMedia(site, "broken", "media.mp4", "not a video");
    expect(await backfillWebm(site)).toEqual(["flames"]);
    const probe = Bun.spawnSync(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "csv=p=0", join(dir, "media.webm")]);
    expect(probe.stdout.toString().trim()).toBe("vp9");
    expect(readdirSync(join(site, "static/media/broken")).sort()).toEqual(["media.mp4", "original.png"]);
    expect(await makeWebm(join(site, "static/media/broken/media.mp4"))).toContain("WebM");
    expect(await backfillWebm(site)).toEqual([]);
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});

// The helper a Motion script imports writes a real looping video.
const python = await numpyPython();
test.skipIf(!python || !Bun.which("ffmpeg"))("rubric_anim warps a picture into an H.264 yuv420p MP4", async () => {
  const work = tmp("anim");
  try {
    writeFileSync(join(work, "source.png"), PNG);
    writeFileSync(join(work, "animate.py"), [
      "import numpy as np",
      "from rubric_anim import load_rgb, bilinear_warp, save_mp4",
      "img = load_rgb('source.png')",
      "img = np.repeat(np.repeat(img, 9, axis=0), 9, axis=1)",
      "frames = [bilinear_warp(img, np.sin(t / 4) * 0.5, 0) for t in range(12)]",
      "save_mp4(frames, 'media.mp4', fps=12)",
    ].join("\n"));
    expect(await runAnimate(work)).toEqual({});
    expect(await validateMediaVideo(join(work, "media.mp4"))).toEqual([]);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

test.skipIf(!python || !Bun.which("ffmpeg"))("rubric_anim closes non-periodic seams, drops duplicate end frames, and keeps periodic loops intact", async () => {
  const work = tmp("anim-loop");
  try {
    writeFileSync(join(work, "animate.py"), [
      "import json, numpy as np",
      "from rubric_anim import save_mp4",
      "h, w = 32, 32",
      "ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)",
      "# 1. Deliberately non-periodic linear ramp -> must be overlap-closed.",
      "drift = [np.clip(np.stack([xs * 4 + i * 2.5, ys * 4, np.full((h, w), 80)], -1), 0, 255).astype(np.uint8) for i in range(60)]",
      "n_drift = save_mp4(drift, 'drift.mp4', fps=24)",
      "# 2. Strictly periodic sine wave -> must stay exact length.",
      "N = 48",
      "per = [np.clip(np.stack([128 + 50 * np.sin(2 * np.pi * i / N + xs / 8), ys * 4, np.full((h, w), 90)], -1), 0, 255).astype(np.uint8) for i in range(N)]",
      "n_per = save_mp4(per, 'per.mp4', fps=24)",
      "# 3. Duplicate end frame (linspace(0, 1, N)) -> drops 1 frame.",
      "dup = [np.clip(np.stack([128 + 50 * np.sin(2 * np.pi * t + xs / 8), ys * 4, np.full((h, w), 90)], -1), 0, 255).astype(np.uint8) for t in np.linspace(0, 1, N)]",
      "n_dup = save_mp4(dup, 'dup.mp4', fps=24)",
      "open('out.json', 'w').write(json.dumps({'drift': n_drift, 'per': n_per, 'dup': n_dup}))",
    ].join("\n"));
    expect(await runAnimate(work)).toEqual({});
    const counts = JSON.parse(readFileSync(join(work, "out.json"), "utf8")) as { drift: number; per: number; dup: number };
    expect(counts.drift).toBeLessThan(60);
    expect(counts.per).toBe(48);
    expect(counts.dup).toBe(47);
    expect(await validateMediaVideo(join(work, "drift.mp4"))).toEqual([]);
    // Decode drift.mp4 back and confirm the wrap seam is no larger than normal motion.
    const raw = Bun.spawnSync(["ffmpeg", "-v", "error", "-i", join(work, "drift.mp4"), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
    const bytes = new Uint8Array(raw.stdout);
    const frameBytes = 32 * 32 * 3;
    const n = bytes.length / frameBytes;
    const diff = (a: number, b: number) => {
      let s = 0;
      for (let i = 0; i < frameBytes; i++) s += Math.abs(bytes[a * frameBytes + i]! - bytes[b * frameBytes + i]!);
      return s / frameBytes;
    };
    const steps = Array.from({ length: n - 1 }, (_, i) => diff(i, i + 1)).sort((a, b) => a - b);
    const med = steps[Math.floor(steps.length / 2)]!;
    const seam = diff(0, n - 1);
    expect(seam).toBeLessThanOrEqual(Math.max(1.5, 2.0 * med));
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

test.skipIf(!python)("a script that fails gives what it said, for the retry", async () => {
  const work = tmp("anim-bad");
  try {
    writeFileSync(join(work, "animate.py"), "raise ValueError('no frames here')\n");
    const { error } = await runAnimate(work);
    expect(error).toContain("ValueError");
    expect(existsSync(join(work, "media.mp4"))).toBe(false);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

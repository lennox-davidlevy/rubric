// Alter image… with the stand-in (src/server/alter.ts): a figure's picture
// altered in each mode, looked at in the preview, its takes moved between,
// kept into static/media/, changed again in place with what it replaced in
// the history, and kept as new. No tool is asked and nothing is paid for.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Cache } from "../src/core/index.ts";
import { MEDIA_DRAFTS, MEDIA_HISTORY, numpyPython } from "../src/media.ts";
import { HUGO_TREE } from "../src/parts.ts";
import { Alterations, fileFromReply, photoDrafter, type AlterView } from "../src/server/alter.ts";
import { AGY_PHOTO_GATE, claudeInput, command, imageMode, NO_IMAGES, pickPhoto, toolHarness } from "../src/server/harness.ts";
import { Workspace, type Note } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";

const repo = join(import.meta.dir, "..");
const ready = Boolean(Bun.which("ffmpeg")) && Boolean(await numpyPython());
let dir: string;
let ws: Workspace;
let notes: Note[] = [];
const page = () => join(dir, "pages/posts/p.md");
const text = (head: string, body = "![A plate](/images/plate.png)\n\nDinner.") => `---\ntitle: P\n---\n\n${head}\n${body}\n:::\n`;

async function until(f: () => boolean, ms = 15_000): Promise<void> {
  const end = Date.now() + ms;
  while (!f()) {
    if (Date.now() > end) throw new Error("timed out");
    await new Promise((r) => setTimeout(r, 20));
  }
}

async function alter(p: Parameters<Workspace["alterLine"]>[2] = {}): Promise<AlterView> {
  const v = await ws.alterLine(page(), 4, p);
  if (!v || "error" in v) throw new Error(v ? v.error : "no figure");
  return "view" in v ? v.view : v;
}

async function settled(): Promise<AlterView> {
  await until(() => !ws.alter.busy);
  return alter();
}

beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), "rubric-alter-"));
  writeFileSync(join(dir, "hugo.toml"), `theme = "universal"\nthemesDir = ${JSON.stringify(join(repo, "catalogs"))}\n`);
  writeFileSync(join(dir, "rubric.md"), "");
  mkdirSync(join(dir, "static/images"), { recursive: true });
  mkdirSync(join(dir, "pages/posts"), { recursive: true });
  if (ready) Bun.spawnSync(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc=s=64x48", "-frames:v", "1", join(dir, "static/images/plate.png")]);
  writeFileSync(page(), text("::: figure"));
  const site = await openSite(dir);
  ws = new Workspace(site, await Cache.load(site.cache), () => new Promise(() => {}), (_f, n) => (notes = n), { drawMs: 5, alter: { stub: true, delayMs: 5 } });
  await ws.open(page(), text("::: figure"));
});

afterAll(() => {
  ws?.alter.stopAll();
  ws?.dispose();
  rmSync(dir, { recursive: true, force: true });
});

describe.skipIf(!ready)("with the stand-in", () => {
  test("a figure with no picture on the site cannot be altered", async () => {
    await ws.change(page(), text("::: figure", "![A cat](https://example.com/cat.jpg)"));
    expect((await alter()).why).toBeDefined();
    expect(await ws.alterLine(page(), 4, { action: "build", mode: "photo", prompt: "blond hair" })).toHaveProperty("error");
    await ws.change(page(), text("::: figure"));
    expect((await alter()).why).toBeUndefined();
  });

  test("Photo, then a Motion reroll that mends itself once, then the takes, the preview and Keep", async () => {
    expect((await alter({ action: "build", mode: "photo", prompt: "add garnish" })).status).toBe("running");
    let v = await settled();
    expect(v).toMatchObject({ status: "ready", takes: 1, take: 1, photo: true });
    // The take is in the preview, outside static/.
    const data = () => JSON.parse(readFileSync(join(dir, HUGO_TREE, "data/media.json"), "utf8")) as Record<string, { kind: string; file: string }>;
    const [key] = Object.keys(data());
    expect(data()[key!]!.kind).toBe("image");
    expect(existsSync(join(dir, HUGO_TREE, "static", data()[key!]!.file.slice(1)))).toBe(true);
    await until(() => readFileSync(join(dir, "content/posts/p.md"), "utf8").includes(`media="${key}"`));

    // "broken": the first script fails and the one retry mends it.
    await alter({ action: "reroll", mode: "motion", prompt: "subtle movement, broken" });
    expect(await settled()).toMatchObject({ status: "ready", takes: 2, take: 2, mode: "motion" });
    await until(() => notes.some((n) => n.code === "alter-ready"));
    expect(notes.find((n) => n.code === "alter-ready")).toMatchObject({ line: 4, code: "alter-ready" });
    expect(Object.values(data()).map((m) => m.kind)).toEqual(["video"]);

    expect((await alter({ action: "take", to: 1 })).take).toBe(1);
    expect(Object.values(data()).map((m) => m.kind)).toEqual(["image"]);
    expect((await alter({ action: "take", to: 0 })).take).toBe(0);
    expect(Object.keys(data())).toEqual([]);
    await alter({ action: "take", to: 2 });

    const kept = await ws.alterLine(page(), 4, { action: "keep" });
    expect(kept && "replace" in kept && kept.replace).toBe("::: figure media=plate-broken");
    expect(readdirSync(join(dir, "static/media/plate-broken")).sort()).toEqual(["media.mp4", "media.webm", "original.png"]);
    expect(readdirSync(join(dir, MEDIA_DRAFTS))).toEqual([]);
    expect(ws.site.media["plate-broken"]?.kind).toBe("video");
  });

  test("a kept one changed again updates in place, the old one in the history; Keep as new makes another", async () => {
    await ws.change(page(), text("::: figure media=plate-broken"));
    let v = await alter();
    expect(v).toMatchObject({ status: "none", of: "plate-broken" });
    await alter({ action: "build", mode: "vector", prompt: "a sketch" });
    v = await settled();
    expect(v).toMatchObject({ status: "ready", takes: 1 });
    const kept = await ws.alterLine(page(), 4, { action: "keep" });
    expect(kept && "replace" in kept && kept.replace).toBe("::: figure media=plate-broken");
    expect(readdirSync(join(dir, "static/media/plate-broken")).sort()).toEqual(["media.svg", "original.png"]);
    const history = readdirSync(join(dir, MEDIA_HISTORY));
    expect(history).toHaveLength(1);
    expect(readdirSync(join(dir, MEDIA_HISTORY, history[0]!)).sort()).toEqual(["media.mp4", "media.webm", "original.png"]);

    await alter({ action: "build", mode: "photo", prompt: "warmer" });
    await settled();
    const asNew = await ws.alterLine(page(), 4, { action: "keep", asNew: true });
    expect(asNew && "replace" in asNew && asNew.replace).toBe("::: figure media=plate-broken-warmer");
    expect(readdirSync(join(dir, "static/media")).sort()).toEqual(["plate-broken", "plate-broken-warmer"]);
    expect(ws.site.media["plate-broken"]?.kind).toBe("svg");
  });

  test("a failed take says why, and Cancel takes every take away", async () => {
    await ws.change(page(), text("::: figure"));
    await alter({ action: "build", mode: "vector", prompt: "failing" });
    expect(await settled()).toMatchObject({ status: "failed", takes: 0 });
    await until(() => notes.some((n) => n.code === "alter-failed"));
    expect(notes.find((n) => n.code === "alter-failed")).toMatchObject({ line: 4, code: "alter-failed" });
    expect((await alter()).message).toBeDefined();
    expect((await alter({ action: "cancel" })).status).toBe("none");
    expect(readdirSync(join(dir, MEDIA_DRAFTS))).toEqual([]);
  });

  test("a figure naming media the site does not have draws its own picture", async () => {
    await ws.change(page(), text("::: figure media=gone"));
    await until(() => !readFileSync(join(dir, "content/posts/p.md"), "utf8").includes("gone") && readFileSync(join(dir, "content/posts/p.md"), "utf8").includes("{{< figure >}}"));
  });
});

describe("the tools", () => {
  test("each tool is shown a picture its own way, or not at all", () => {
    const tmp = mkdtempSync(join(tmpdir(), "rubric-alter-cmd-"));
    const img = join(tmp, "source.png");
    writeFileSync(img, "png");
    expect(command({ harness: "codex" }, "p", undefined, "fast", undefined, [img]).args).toContain("--image");
    expect(command({ harness: "opencode" }, "p", undefined, "fast", undefined, [img]).args).toEqual(expect.arrayContaining(["--file", img]));
    expect(command({ harness: "pi" }, "p", undefined, "fast", undefined, [img]).args).toContain(`@${img}`);
    const c = command({ harness: "claude" }, "p", undefined, "fast", undefined, [img]);
    expect(c.args).toEqual(expect.arrayContaining(["--input-format", "stream-json", "--tools", ""]));
    expect(c.stdin).toBeDefined();
    // Antigravity has no flag for one: with tools only.
    expect(imageMode({ harness: "antigravity" }, "fast")).toBe("tools");
    expect(imageMode({ harness: "codex" }, "tools")).toBe("fast");
    expect(imageMode({ harness: "claude" }, "fast")).toBe("fast");
    expect(photoDrafter({ harness: "claude", model: "opus" })).toEqual({ harness: "antigravity" });
    rmSync(tmp, { recursive: true, force: true });
  });

  test("Claude Code's input carries the picture and the words as one message", () => {
    const tmp = mkdtempSync(join(tmpdir(), "rubric-alter-in-"));
    try {
      writeFileSync(join(tmp, "s.png"), "png");
      const msg = JSON.parse(claudeInput("make it move", [join(tmp, "s.png")]));
      expect(msg.message.content.map((c: { type: string }) => c.type)).toEqual(["image", "text"]);
      expect(msg.message.content[0].source).toMatchObject({ type: "base64", media_type: "image/png", data: Buffer.from("png").toString("base64") });
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  test("a drafter that cannot be shown a picture the way asked says so", async () => {
    const tmp = mkdtempSync(join(tmpdir(), "rubric-alter-no-"));
    try {
      const r = await toolHarness(() => ({ harness: "antigravity" }))(tmp, "p", new AbortController().signal, () => {}, undefined, undefined, "fast", { images: ["s.png"] });
      expect(r.error).toBe(NO_IMAGES);
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  // The Photo gate, as Antigravity runs it before each tool.
  test("the Photo gate allows reading the picture and the image-generator, and nothing else", async () => {
    const tmp = mkdtempSync(join(tmpdir(), "rubric-gate-"));
    try {
      writeFileSync(join(tmp, "gate.ts"), AGY_PHOTO_GATE);
      writeFileSync(join(tmp, "source.png"), "x");
      const ask = (name: string, args: Record<string, unknown>) => {
        const r = Bun.spawnSync([process.execPath, join(tmp, "gate.ts")], { stdin: Buffer.from(JSON.stringify({ cwd: tmp, toolCall: { name, args } })) });
        return (JSON.parse(r.stdout.toString()) as { decision: string }).decision;
      };
      expect(ask("view_file", { AbsolutePath: join(tmp, "source.png") })).toBe("allow");
      expect(ask("invoke_subagent", { TypeName: "image-generator", Prompt: "blond" })).toBe("allow");
      expect(ask("generate_image", { Prompt: "blond", ImagePaths: [join(tmp, "source.png")] })).toBe("allow");
      expect(ask("generate_image", { Prompt: "x", ImagePaths: ["/etc/passwd"] })).toBe("deny");
      expect(ask("invoke_subagent", { TypeName: "DeepCoder" })).toBe("deny");
      expect(ask("view_file", { AbsolutePath: "/etc/passwd" })).toBe("deny");
      expect(ask("write_file", { TargetFile: join(tmp, "x.txt") })).toBe("deny");
      expect(ask("run_command", { CommandLine: "ls" })).toBe("deny");
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  test("the picture a Photo run made is found, never the one it was shown or a log copy", async () => {
    const tmp = mkdtempSync(join(tmpdir(), "rubric-pick-"));
    try {
      const since = Date.now();
      mkdirSync(join(tmp, "own/.gemini/brain/c1/.system_generated/logs/media"), { recursive: true });
      mkdirSync(join(tmp, "work"));
      writeFileSync(join(tmp, "work/source.png"), "x");
      writeFileSync(join(tmp, "own/.gemini/brain/c1/.system_generated/logs/media/step_1_media_0.jpg"), "x");
      expect(await pickPhoto([join(tmp, "own"), join(tmp, "work")], since, "", ["source.png"])).toBeUndefined();
      writeFileSync(join(tmp, "own/.gemini/brain/c1/garnish_1.png"), "x");
      expect(await pickPhoto([join(tmp, "own"), join(tmp, "work")], since, "", ["source.png"])).toEndWith("garnish_1.png");
      expect(await pickPhoto([join(tmp, "work")], since, "", ["source.png"])).toBeUndefined();
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  test("a fast reply's file is read with or without its fence", () => {
    expect(fileFromReply("=== animate.py\n```python\nprint(1)\n```\n", "animate.py")).toBe("print(1)\n");
    expect(fileFromReply("Here:\n<svg viewBox=\"0 0 1 1\"></svg>\nDone", "media.svg")).toBe(`<svg viewBox="0 0 1 1"></svg>`);
    expect(fileFromReply("nothing", "animate.py")).toBeUndefined();
  });

  test("takes left running by a server that stopped are failed when it starts again", () => {
    const tmp = mkdtempSync(join(tmpdir(), "rubric-alter-left-"));
    try {
      mkdirSync(join(tmp, MEDIA_DRAFTS, "a1"), { recursive: true });
      writeFileSync(join(tmp, MEDIA_DRAFTS, "a1/state.json"), JSON.stringify({ id: "a1", key: "src:/x.png", mode: "photo", prompt: "p", status: "running", started: 1, source: "/x.png" }));
      const a = new Alterations(tmp);
      expect(a.view({ key: "src:/x.png", source: "/x.png" }).status).toBe("failed");
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });
});

describe.skipIf(!ready)("while a take is made", () => {
  test("a figure whose picture path has spaces in angle brackets is found", async () => {
    const spaced = join(dir, "static/images/low tide.png");
    writeFileSync(spaced, readFileSync(join(dir, "static/images/plate.png")));
    await ws.change(page(), `---\ntitle: Test\n---\n\n::: figure\n![](</images/low tide.png>)\n:::\n`);
    const p = ws.figure(page(), 4);
    expect(p?.source).toBe(spaced);
  });

  test("the figure is drawn dimmed in the preview, keeping its real media kind, and its line says since when", async () => {
    await ws.change(page(), text("::: figure"));
    await alter({ action: "build", mode: "vector", prompt: "slow drawing" });
    const data = JSON.parse(readFileSync(join(dir, HUGO_TREE, "data/media.json"), "utf8")) as Record<string, { kind: string; pending?: boolean }>;
    expect(Object.entries(data).filter(([k]) => k.startsWith("_take-")).map(([, m]) => [m.kind, m.pending])).toEqual([["image", true]]);
    await until(() => notes.some((n) => n.code === "altering" && n.line === 4 && typeof n.data?.started === "number"));
    await settled();
    await until(() => !notes.some((n) => n.code === "altering"));
    await ws.alterLine(page(), 4, { action: "cancel" });
  });
});

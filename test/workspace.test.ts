// The server's behavior with the stub resolver, in a temporary copy of the
// slice site: content follows the buffer, notes on lines, ghost text,
// completion and hover.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Cache } from "../src/core/index.ts";
import { stubResolver } from "../src/server/stub.ts";
import { Workspace, type Note, type Resolver } from "../src/server/workspace.ts";
import { openSite } from "../src/site.ts";
import { newSite } from "../src/new-site.ts";

const repo = join(import.meta.dir, "..");
let dir: string;
let ws: Workspace;
const notes = new Map<string, Note[]>();
let page: string;

beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), "rubric-ws-"));
  cpSync(join(repo, "sites/slice"), dir, { recursive: true, filter: (src) => !/\/(content|\.rubric)(\/|$)/.test(src) });
  writeFileSync(join(dir, "hugo.toml"), readFileSync(join(dir, "hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(repo, "catalogs"))}`));
  const site = await openSite(dir);
  ws = new Workspace(site, await Cache.load(site.cache), stubResolver(site.catalog, 5), (f, n) => notes.set(f, n), { idleMs: 5, waitMs: 1000, drawMs: 5 });
  page = join(dir, "pages/posts/test.md");
  writeFileSync(page, "on disk\n");
});

afterAll(() => rmSync(dir, { recursive: true, force: true }));

// content/ without the live preview's markers, which have tests of their own.
const content = () => readFileSync(join(dir, "content/posts/test.md"), "utf8").replace(/\{\{< rubric-line [^>]*>\}\}\n\n/g, "");
const codes = () => (notes.get(page) ?? []).map((n) => `${n.line}:${n.code}`);

const text = [
  "---",                                // 0
  "title: Test",                        // 1
  "---",                                // 2
  "::: callout kind=warning",           // 3
  "Plain form.",                        // 4
  ":::",                                // 5
  "::: a big quote please",             // 6
  "Words, resolved by the stub.",       // 7
  ":::",                                // 8
  "::: a spreadsheet of my taxes",      // 9
  "Nothing fits.",                      // 10
  ":::",                                // 11
  "::: offline line",                   // 12
  "The stub fails this one.",           // 13
  ":::",                                // 14
  "::: quote size=huge",                // 15
  "A bad value.",                       // 16
  ":::",                                // 17
  "```",                                // 18
  "::: in code",                        // 19
  "```",                                // 20
  "",                                   // 21
].join("\n");

describe("notes carry the version of the text they were made from", () => {
  test("an edit landing during a draw does not relabel the older notes", async () => {
    const sent: { version?: number; codes: string[] }[] = [];
    let w: Workspace;
    let edited = false;
    const mine = join(dir, "pages/posts/versioned.md");
    w = new Workspace(ws.site, await Cache.load(join(dir, "version-cache.json")), stubResolver(ws.site.catalog, 5), (_f, n, version) => {
      sent.push({ ...(version === undefined ? {} : { version }), codes: n.map((x) => x.code) });
    }, {
      idleMs: 1000,
      onWrote: () => {
        if (edited) return;
        edited = true;
        void w.change(mine, "---\ntitle: Test\n---\nFine.\n", 2);
      },
    });
    await w.open(mine, "---\ntitle: Test\n---\n::: quote size=huge\nA bad value.\n:::\n", 1);
    expect(sent[0]?.codes).toContain("value-not-allowed");
    expect(sent[0]?.version).toBe(1);
  });
});

describe("the document flow", () => {
  test("content follows the buffer before anything is resolved", async () => {
    await ws.open(page, text);
    expect(content().split("\n")[3]).toBe(`{{< callout kind="warning" >}}`);
    expect(content().split("\n")[6]).toBe("::: a big quote please");
    expect(codes()).toEqual(["15:value-not-allowed"]);
  });

  test("words lines on disk are asked at once, and the page is drawn again", async () => {
    await ws.settle();
    expect(content().split("\n")[6]).toBe(`{{< quote size="large" >}}`);
    expect(content().split("\n")[8]).toBe(`{{< /quote >}}`);
    expect(content().split("\n")[9]).toBe("::: a spreadsheet of my taxes");
    expect(codes().sort()).toEqual(["12:jev-error", "15:value-not-allowed", "9:nothing-fits"]);
    expect(existsSync(join(dir, ".rubric/cache.json"))).toBe(true);
    expect(existsSync(join(dir, ".rubric/sidecar/posts/test.md.json"))).toBe(true);
  });

  test("an edit is drawn at once, and a resolved line is never asked again", async () => {
    let asked = 0;
    const counting = new Workspace(ws.site, await Cache.load(ws.site.cache), async (d, p) => (asked++, stubResolver(ws.site.catalog, 1)(d, p)), () => {}, { idleMs: 1 });
    await counting.open(page, text.replace("Plain form.", "Edited."));
    await counting.settle();
    expect(content()).toContain("Edited.");
    expect(asked).toBe(1); // only the offline line, whose error is not cached
    // It isn't open anywhere, and the other server's tests need it so.
    counting.dispose();
  });

  test("closing a page draws it from disk again", async () => {
    await ws.close(page);
    expect(content()).toBe("on disk\n");
    await ws.open(page, text);
    await ws.settle();
  });

  // Each Neovim runs its own server. One with another page open draws every
  // page again on a theme switch, and drew this one from disk, over the
  // unsaved buffer open in the other: the cover in its front matter went.
  test("another editor's server leaves a page this one has open alone", async () => {
    await ws.open(page, "---\ntitle: Test\ncover: /images/unsaved.jpg\n---\n");
    await ws.settle();
    const site = await openSite(dir);
    const other = new Workspace(site, await Cache.load(join(dir, "other-cache.json")), stubResolver(site.catalog, 5), () => {}, { idleMs: 5, waitMs: 1000, drawMs: 5 });
    await other.reload(await openSite(dir));
    expect(content()).toContain("cover: /images/unsaved.jpg");
    // Once it's closed, it's anyone's to draw from disk.
    await ws.close(page);
    writeFileSync(join(dir, "content/posts/test.md"), "stale\n");
    await other.buildAll();
    expect(content()).toBe("on disk\n");
    other.dispose();
    await ws.open(page, text);
    await ws.settle();
  });
});

describe("ghost text", () => {
  test("a placed line offers its plain form at the end of the line, and accepting puts it in place of the words", async () => {
    expect(await ws.ghost(page, 6)).toEqual([{ text: " -> quote size=large", line: 6, character: "::: a big quote please".length, replace: "::: quote size=large" }]);
  });

  test("a line ending in a space gets no second space", async () => {
    await ws.change(page, text.replace("::: a big quote please", "::: a big quote please "));
    expect((await ws.ghost(page, 6))[0]!.text).toBe("-> quote size=large");
    await ws.change(page, text);
  });

  test("a new line is asked after a pause and waited for", async () => {
    await ws.change(page, text.replace("::: a spreadsheet of my taxes", "::: a slow callout"));
    expect((await ws.ghost(page, 9))[0]!.text).toBe(" -> callout");
    await ws.change(page, text);
  });

  test("nothing for lines that are not words, nothing for nothing-fits", async () => {
    expect(await ws.ghost(page, 3)).toEqual([]);
    expect(await ws.ghost(page, 9)).toEqual([]);
    expect(await ws.ghost(page, 19)).toEqual([]);
  });
});

describe("completion", () => {
  const at = async (line: string) => {
    await ws.change(page, text.replace("::: quote size=huge", line));
    return ws.complete(page, 15, line.length).map((c) => c.newText);
  };

  test("after ::: the parts", async () => {
    expect((await at("::: ")).sort()).toEqual(["callout", "quote", "section"]);
    expect(await at("::: q")).toEqual(["quote"]);
  });

  test("after a part its settings, then a setting's values", async () => {
    expect((await at("::: quote ")).sort()).toEqual(["align=", "cite=", "size="]);
    expect(await at("::: quote size=")).toEqual(["normal", "large"]);
    expect(await at("::: quote size=l")).toEqual(["large"]);
    expect((await at("::: quote size=large ")).sort()).toEqual(["align=", "cite="]);
  });

  test("words get nothing, and neither does code", async () => {
    expect(await at("::: a big ")).toEqual([]);
    expect(ws.complete(page, 19, 5)).toEqual([]);
    await ws.change(page, text);
  });
});

describe("hover", () => {
  test("a words line says what it became", () => {
    expect(ws.hover(page, 6)).toContain("**Placed** as `quote size=large`");
    expect(ws.hover(page, 9)).toContain("Nothing in the catalog fits");
    expect(ws.hover(page, 12)).toContain("Could not reach Jev");
  });

  test("a plain form explains its part and settings", () => {
    expect(ws.hover(page, 3)).toContain("**callout**");
    expect(ws.hover(page, 3)).toContain("`kind=warning`: something that could go wrong");
  });
});

describe("when Jev is asked", () => {
  const counting = async (idleMs: number) => {
    const asked: string[] = [];
    const resolver = stubResolver(ws.site.catalog, 1);
    const w = new Workspace(ws.site, await Cache.load(join(dir, "no-cache.json")), async (d, p) => (asked.push(d), resolver(d, p)), () => {}, { idleMs, waitMs: 1000 });
    return { w, asked };
  };
  const draft = (line: string) => ["intro", `::: ${line}`, "body", ":::", ""].join("\n");

  test("the line being typed waits for a pause, and only its last version is sent", async () => {
    const { w, asked } = await counting(50);
    await w.open(page, draft("a"));
    for (const words of ["a b", "a bi", "a big", "a big quote"]) await w.change(page, draft(words));
    expect(asked).toEqual(["a"]);
    await Bun.sleep(120);
    expect(asked).toEqual(["a", "a big quote"]);
    await w.close(page);
  });

  test("leaving the line sends it at once", async () => {
    const { w, asked } = await counting(10_000);
    await w.open(page, draft("a"));
    await w.change(page, draft("a big quote"));
    await w.change(page, draft("a big quote").replace("body", "body, edited"));
    expect(asked).toEqual(["a", "a big quote"]);
    await w.close(page);
  });

  test("the writer can say a line is done, and it is sent at once", async () => {
    const { w, asked } = await counting(10_000);
    await w.open(page, draft("a"));
    await w.change(page, draft("a big quote"));
    expect(asked).toEqual(["a"]);
    w.askNow(page);
    expect(asked).toEqual(["a", "a big quote"]);
    // The pause it cut short sends nothing more.
    await w.settle();
    expect(asked).toEqual(["a", "a big quote"]);
    await w.close(page);
  });

  test("an open ghost text request is answered as soon as the line is asked", async () => {
    const { w } = await counting(10_000);
    await w.open(page, draft("a"));
    await w.change(page, draft("a big quote"));
    const started = Date.now();
    const ghost = w.ghost(page, 1);
    w.askNow(page);
    expect((await ghost).map((g) => g.text)).toEqual([" -> quote size=large"]);
    expect(Date.now() - started).toBeLessThan(200);
    await w.close(page);
  });

  test("the pause is fitted to the writer's typing, and never shorter than the floor", async () => {
    const edits: number[] = [];
    const w = new Workspace(ws.site, await Cache.load(join(dir, "no-cache.json")), stubResolver(ws.site.catalog, 1), () => {}, {
      idleMs: 600, minIdleMs: 300, onEdit: (e) => edits.push(e.pause),
    });
    await w.open(page, draft("a"));
    expect(w.pause()).toBe(600);
    // A fast typist: about 100 ms between keys, 200 now and then.
    let words = "a";
    for (let i = 0; i < 30; i++) {
      words += i % 5 === 4 ? " " : "x";
      await w.change(page, draft(words));
      await Bun.sleep(i % 10 === 9 ? 200 : 100);
    }
    expect(w.pause()).toBeGreaterThanOrEqual(300);
    expect(w.pause()).toBeLessThan(600);
    expect(edits.at(-1)).toBe(w.pause());
    await w.close(page);
  });

  test("each draw says the page's count of lines and whether Hugo's file changed", async () => {
    const wrote: [string, number, boolean][] = [];
    const w = new Workspace(ws.site, await Cache.load(join(dir, "no-cache.json")), stubResolver(ws.site.catalog, 1), () => {}, {
      idleMs: 10_000, waitMs: 1000, drawMs: 5, onWrote: (rel, lines, changed) => wrote.push([rel, lines, changed]),
    });
    const two = "---\ntitle: T\n---\n\nOne.\n";
    await w.open(page, two);
    expect(wrote.at(-1)).toEqual(["posts/test.md", 6, true]);
    await w.change(page, two.replace("title: T\n", "title: T\ndraft: true\n"));
    await Bun.sleep(40);
    expect(wrote.at(-1)).toEqual(["posts/test.md", 7, true]);
    expect(w.lines(page)).toBe(7);
    await w.close(page);
  });

  test("ghost text gives up when the line changes while it waits", async () => {
    const { w } = await counting(10_000);
    await w.open(page, draft("a big quote"));
    await w.change(page, draft("a big quote please"));
    const ghost = w.ghost(page, 1);
    await w.change(page, draft("a big quote please now"));
    expect(await ghost).toEqual([]);
    await w.close(page);
  });

  test("a burst of keystrokes is drawn once, after it pauses", async () => {
    const asked: string[] = [];
    const w = new Workspace(ws.site, await Cache.load(join(dir, "no-cache.json")), async (d, p) => (asked.push(d), stubResolver(ws.site.catalog, 1)(d, p)), () => {}, { idleMs: 10_000, waitMs: 1000, drawMs: 60 });
    await w.open(page, draft("x"));
    const before = statSync(join(dir, "content/posts/test.md")).mtimeMs;
    for (const body of ["Hello", "Hello w", "Hello wo", "Hello world"]) {
      await w.change(page, draft("x").replace("body", body));
      await Bun.sleep(20);
    }
    expect(content()).not.toContain("Hello");
    expect(statSync(join(dir, "content/posts/test.md")).mtimeMs).toBe(before);
    await Bun.sleep(100);
    expect(content()).toContain("\nHello world\n");
    expect(statSync(join(dir, "content/posts/test.md")).mtimeMs).toBeGreaterThan(before);
    await w.close(page);
  });

  test("the page shows the pick the writer moved to, until the line changes", async () => {
    const two: Resolver = async () => ({
      model: "stub",
      resolution: {
        outcome: "placed", fits: 0.9, parts: { quote: 0.6, callout: 0.3 },
        candidates: [
          { part: "quote", probability: 0.6, plain: "quote", unsettled: [] },
          { part: "callout", probability: 0.3, plain: "callout kind=warning", unsettled: [] },
        ],
      },
    });
    const w = new Workspace(ws.site, await Cache.load(join(dir, "no-cache.json")), two, () => {}, { idleMs: 5, waitMs: 1000, drawMs: 5 });
    const words = (line: string) => `---\ntitle: Test\n---\n::: ${line}\nBody.\n:::\n`;
    const drawn = async (shortcode: string) => {
      await Bun.sleep(40);
      expect(content()).toContain(shortcode);
    };
    await w.open(page, words("two close picks"));
    await w.settle();
    await drawn(`{{< quote >}}`);

    w.choose(page, 3, 1);
    await drawn(`{{< callout kind="warning" >}}`);
    w.choose(page, 3, 0);
    await drawn(`{{< quote >}}`);
    w.choose(page, 3, 1);
    await drawn(`{{< callout kind="warning" >}}`);
    // Leaving insert mode: back to what the line resolved to.
    w.choose(page, 3);
    await drawn(`{{< quote >}}`);

    // A new answer for the line: Neovim is back on the first pick, so the page is.
    w.choose(page, 3, 1);
    await drawn(`{{< callout kind="warning" >}}`);
    expect((await w.ghost(page, 3)).length).toBe(2);
    await drawn(`{{< quote >}}`);

    // A pick that isn't there, and a line of no words, change nothing.
    w.choose(page, 3, 5);
    w.choose(page, 0, 1);
    await drawn(`{{< quote >}}`);

    // Changing the words drops the choice; the same words typed again start over.
    w.choose(page, 3, 1);
    await drawn(`{{< callout kind="warning" >}}`);
    await w.change(page, words("two close picks now"));
    await w.settle();
    await w.change(page, words("two close picks"));
    await w.settle();
    await drawn(`{{< quote >}}`);

    // Accepting the second pick puts it in place of the words, and nothing is held over.
    w.choose(page, 3, 1);
    await w.change(page, words("callout kind=warning"));
    await drawn(`{{< callout kind="warning" >}}`);
    await w.close(page);
  });

  test("overlapping renders leave the newest text in content/", async () => {
    const { w } = await counting(10_000);
    await w.open(page, draft("x"));
    await Promise.all(Array.from({ length: 20 }, (_, i) => w.change(page, draft("x").replace("body", `body ${i}`))));
    await w.settle();
    expect(content()).toContain("body 19");
    await w.close(page);
  });
});

describe("pictures", () => {
  let bdir: string;
  let bw: Workspace;
  let bpage: string;
  const bnotes = new Map<string, Note[]>();

  beforeAll(async () => {
    bdir = mkdtempSync(join(tmpdir(), "rubric-pics-"));
    cpSync(join(repo, "sites/blog"), bdir, { recursive: true, filter: (src) => !/\/(content|\.rubric)(\/|$)/.test(src) });
    writeFileSync(join(bdir, "hugo.toml"), readFileSync(join(bdir, "hugo.toml"), "utf8").replace(/^themesDir = .*$/m, `themesDir = ${JSON.stringify(join(repo, "catalogs"))}`));
    const site = await openSite(bdir);
    bw = new Workspace(site, await Cache.load(site.cache), stubResolver(site.catalog, 5), (f, n) => bnotes.set(f, n), { idleMs: 5, waitMs: 1000, drawMs: 5 });
    bpage = join(bdir, "pages/posts/pics.md");
  });

  afterAll(() => rmSync(bdir, { recursive: true, force: true }));

  const doc = (lines: string[]) => ["---", "title: Pics", "---", ...lines, ""].join("\n");
  const at = async (line: string) => {
    await bw.open(bpage, doc([line]));
    return bw.complete(bpage, 3, line.length);
  };

  test("an image setting's value offers the site's pictures, quoted, and nothing from the theme's fonts", async () => {
    const all = await at("::: hero image=");
    expect(all.map((c) => c.newText)).toContain('"/images/placeholder-field.jpg"');
    expect(all.every((c) => c.kind === "file" && !c.label.includes("fonts"))).toBe(true);
    const some = await at('::: hero image="/images/gal');
    expect(some.length).toBeGreaterThan(0);
    expect(some.every((c) => c.label.startsWith("/images/gallery/"))).toBe(true);
    expect(some[0]!.start).toBe('::: hero image='.length);
  });

  test("a Markdown picture's address offers them too, unquoted", async () => {
    const c = await at("Look: ![a field](/images/pl");
    expect(c.map((x) => x.newText)).toEqual(["/images/placeholder-field.jpg"]);
  });

  test("an address with no file behind it is a warning, in a setting, in Markdown and alone in a block", async () => {
    await bw.open(bpage, doc([
      '::: hero image="/image/sample.jpg"',         // 3: missing
      "# Title",                                     // 4
      ":::",                                         // 5
      "![ok](/images/placeholder-field.jpg)",        // 6: there
      "![gone](/images/nowhere.png) and ![far](https://example.com/x.png)", // 7: one missing, one not ours
      "```",                                         // 8
      "![in code](/nope.png)",                       // 9: code, ignored
      "```",                                         // 10
      "::: pdf",                                     // 11
      "/files/document.pdf",                         // 12: the starter, missing
      ":::",                                         // 13
      "::: audio",                                   // 14
      "/audio/",                                     // 15: still being typed, no file named yet
      ":::",                                         // 16
      "/files/outside.pdf",                          // 17: not in a block, so just text
    ]));
    await bw.settle();
    const missing = (bnotes.get(bpage) ?? []).filter((n) => n.code === "missing-file");
    expect(missing.map((n) => [n.line, n.start, n.message])).toEqual([
      [3, 16, "no file at /image/sample.jpg in static/"],
      [7, 8, "no file at /images/nowhere.png in static/"],
      [12, 0, "no file at /files/document.pdf in static/"],
    ]);
  });
});

describe("front matter", () => {
  test("a half-typed line is never handed to Hugo, and the page keeps its last good version", async () => {
    await ws.change(page, "---\ntitle: Good\n---\nBody.\n");
    await ws.settle();
    expect(content()).toContain("title: Good");
    await ws.change(page, "---\ntitle: Good\nhide: [comm\n---\nBody, edited.\n");
    await ws.settle();
    expect(content()).toContain("Body.");
    expect(notes.get(page)?.find((n) => n.code === "bad-front-matter")).toMatchObject({ line: 2 });
    await ws.change(page, "---\ntitle: Good\nhide: [comments]\n---\nBody, edited.\n");
    await ws.settle();
    expect(content()).toContain("hide: [comments]");
    expect(codes().some((c) => c.endsWith("bad-front-matter"))).toBe(false);
  });
});

describe("page deletion and rename", () => {
  test("closing a deleted open page removes its content file and allows recreating the same path", async () => {
    const temp = join(dir, "pages/posts/ephemeral.md");
    const out = join(dir, "content/posts/ephemeral.md");
    const body = "---\ntitle: Ephemeral\ndate: 2026-06-15\n---\n\nGone soon.\n";
    writeFileSync(temp, body);
    await ws.open(temp, body);
    await ws.settle();
    expect(existsSync(out)).toBe(true);

    // Deleting while open: fromDisk ignores open docs, then close removes content/<rel>.
    rmSync(temp);
    await ws.fromDisk(temp);
    expect(existsSync(out)).toBe(true);
    await ws.close(temp);
    expect(existsSync(out)).toBe(false);

    // Recreating with identical bytes writes content/ again (#written was cleared).
    writeFileSync(temp, body);
    await ws.fromDisk(temp);
    expect(existsSync(out)).toBe(true);

    // Deleting when closed removes content/ and clears #written.
    rmSync(temp);
    await ws.fromDisk(temp);
    expect(existsSync(out)).toBe(false);
  });
});

describe("first-run diagnostics", () => {
  test("a new: line reports no drafting tool and suppresses draft ghost text when no tool is installed", async () => {
    const published = new Map<string, Note[]>();
    const noToolWs = new Workspace(
      ws.site,
      new Cache(),
      async () => ({ resolution: { outcome: "nothing-fits", fits: 0.1, parts: {}, candidates: [] }, model: "test" }),
      (f, notes) => published.set(f, notes),
      { idleMs: 10, drawMs: 10, waitMs: 200, harness: async () => ({ error: "should not run" }), hasDrafter: () => false },
    );
    try {
      const file = join(dir, "pages/posts/no-tool.md");
      const text = "---\ntitle: Test\n---\n\n::: new: a weather strip\n:::\n\n::: unknown widget\n:::\n";
      await noToolWs.open(file, text);
      await noToolWs.settle();
      const notes = published.get(file) ?? [];
      const newNote = notes.find((n) => n.code === "new-part");
      expect(newNote).toBeDefined();
      expect(newNote!.message).toBe("no drafting tool");
      expect(newNote!.data?.noTool).toBe(true);
      expect(noToolWs.draft(file, 4)?.noTool).toBe(true);
      expect(await noToolWs.ghost(file, 7)).toEqual([]);
    } finally {
      noToolWs.dispose();
    }
  });

  test("jev-error distinguishes refused from unreachable and clearJevErrors re-asks open documents", async () => {
    const published = new Map<string, Note[]>();
    let calls = 0;
    const keyWs = new Workspace(
      ws.site,
      new Cache(),
      async () => {
        calls++;
        if (calls === 1) return { resolution: { outcome: "error", message: "Jev refused the key", kind: "refused" }, model: "test" };
        return { resolution: { outcome: "placed", fits: 0.9, parts: { quote: 0.9 }, candidates: [{ part: "quote", probability: 0.9, plain: "quote", unsettled: [] }] }, model: "test" };
      },
      (f, notes) => published.set(f, notes),
      { idleMs: 10, drawMs: 10, waitMs: 200 },
    );
    try {
      const file = join(dir, "pages/posts/key-err.md");
      await keyWs.open(file, "---\ntitle: Key\n---\n\n::: a big quote\n:::\n");
      await keyWs.settle();
      const errNote = (published.get(file) ?? []).find((n) => n.code === "jev-error");
      expect(errNote?.data?.kind).toBe("refused");
      expect(errNote?.message).toBe("Jev refused the key");

      keyWs.clearJevErrors();
      await keyWs.settle();
      expect((published.get(file) ?? []).some((n) => n.code === "jev-error")).toBe(false);
      expect(calls).toBe(2);
    } finally {
      keyWs.dispose();
    }
  });
});

describe("links", () => {
  let ldir: string;
  let lw: Workspace;
  const lnotes = new Map<string, Note[]>();
  let post: string;
  let rubric: string;

  beforeAll(async () => {
    ldir = join(mkdtempSync(join(tmpdir(), "rubric-links-")), "site");
    newSite(ldir);
    writeFileSync(join(ldir, "pages/about.md"), "---\ntitle: About\ndraft: true\n---\n\nWho.\n");
    const site = await openSite(ldir);
    lw = new Workspace(site, await Cache.load(site.cache), stubResolver(site.catalog, 5), (f, n) => lnotes.set(f, n), { idleMs: 5, waitMs: 1000, drawMs: 5 });
    post = join(ldir, "pages/posts/linky.md");
    rubric = join(ldir, "rubric.md");
  });

  afterAll(() => {
    lw.dispose();
    rmSync(join(ldir, ".."), { recursive: true, force: true });
  });

  const linkNotes = (file: string) => (lnotes.get(file) ?? []).filter((n) => ["broken-link", "draft-link", "bare-domain"].includes(n.code));
  const body = "[a](/aboot/) [b](/about/) [c](dumbbunny.io) [d](/posts/first/) [e](/new/)";

  test("a published post notes a missing page, a draft and a missing https://, with its fix", async () => {
    await lw.open(post, `---\ntitle: Linky\n---\n${body}\n`);
    await lw.settle();
    const found = linkNotes(post);
    expect(found.map((n) => n.code)).toEqual(["broken-link", "draft-link", "bare-domain", "broken-link"]);
    const bare = found.find((n) => n.code === "bare-domain")!;
    expect(bare.data?.fix?.newText).toBe("https://");
    const actions = lw.codeActions(post, { start: { line: bare.line, character: bare.start }, end: { line: bare.line, character: bare.end } });
    expect(actions.some((a) => a.edit.newText === "https://" && a.edit.startChar === bare.start)).toBe(true);
  });

  test("a draft post links to drafts freely, read from the front matter as it is typed", async () => {
    await lw.change(post, `---\ntitle: Linky\ndraft: true\n---\n${body}\n`);
    await lw.settle();
    expect(linkNotes(post).map((n) => n.code)).toEqual(["broken-link", "bare-domain", "broken-link"]);
  });

  test("a page made on disk is a target at once", async () => {
    const made = join(ldir, "pages/new.md");
    writeFileSync(made, "---\ntitle: New\n---\n");
    await lw.fromDisk(made);
    await lw.change(post, `---\ntitle: Linky\ndraft: true\n---\n${body} \n`);
    await lw.settle();
    expect(linkNotes(post).map((n) => n.code)).toEqual(["broken-link", "bare-domain"]);
  });

  test("rubric.md's header may link to a draft; its footer may not", async () => {
    await lw.open(rubric, "::: header\n- [About](/about/)\n:::\n\n::: footer\n- [About](/about/)\n:::\n");
    await lw.settle();
    expect(linkNotes(rubric).map((n) => [n.line, n.code])).toEqual([[5, "draft-link"]]);
  });
});

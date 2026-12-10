// One process per site: editors start it through `rubric lsp`, share it, and
// it stops by itself after the last one leaves. Hugo is a stand-in that only
// waits, so nothing is served and nothing is asked of Jev (--stub).

import { afterAll, beforeAll, expect, test } from "bun:test";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { createMessageConnection, StreamMessageReader, StreamMessageWriter, type MessageConnection } from "vscode-jsonrpc/node";
import { newSite } from "../src/new-site.ts";
import { openSiteServer } from "../src/server/main.ts";
import { alive, isHugoBuilt, parseClick, readServing, running, socketPath } from "../src/server/site-process.ts";

const repo = join(import.meta.dir, "..");
const tmp = mkdtempSync(join(tmpdir(), "rubric-process-"));
const runtime = join(tmp, "run");
const fakeHugo = join(tmp, "hugo");
const env = { ...process.env, XDG_RUNTIME_DIR: runtime, RUBRIC_HUGO: fakeHugo, RUBRIC_IDLE_MS: "400" };
const pids: number[] = [];

beforeAll(() => {
  // Waits like `hugo server` until it is stopped, noting how it was asked.
  writeFileSync(fakeHugo, `#!/bin/sh\necho "$@" >> ${JSON.stringify(join(tmp, "hugo-args"))}\nexec sleep 600\n`);
  chmodSync(fakeHugo, 0o755);
});

// Each process stops by itself once its editors leave; one that has not is
// stopped, and waited for, so its Hugo goes with it.
afterAll(async () => {
  for (const pid of pids) if (alive(pid)) process.kill(pid, "SIGTERM");
  for (const end = Date.now() + 5000; pids.some(alive) && Date.now() < end; ) await Bun.sleep(25);
  for (const pid of pids) if (alive(pid)) process.kill(pid, "SIGKILL");
  rmSync(tmp, { recursive: true, force: true });
});

interface Editor {
  conn: MessageConnection;
  proc: Bun.Subprocess<"pipe", "pipe", "pipe">;
  notes: Map<string, { code?: string | number }[]>;
}

async function editor(root: string, flags: string[] = ["--stub"], extra: Record<string, string> = {}): Promise<Editor> {
  const proc = Bun.spawn(["bun", join(repo, "src/cli.ts"), "lsp", ...flags], { cwd: repo, env: { ...env, ...extra }, stdin: "pipe", stdout: "pipe", stderr: "pipe" });
  const { Readable, Writable } = await import("node:stream");
  const conn = createMessageConnection(
    new StreamMessageReader(Readable.fromWeb(proc.stdout as never)),
    new StreamMessageWriter(new Writable({ write: (chunk, _, done) => { proc.stdin.write(chunk); done(); } })),
  );
  const notes = new Map<string, { code?: string | number }[]>();
  conn.onNotification("textDocument/publishDiagnostics", (p: { uri: string; diagnostics: { code?: string | number }[] }) => {
    notes.set(p.uri, p.diagnostics);
  });
  conn.onNotification(() => {});
  conn.onRequest(() => null);
  conn.listen();
  await conn.sendRequest("initialize", { processId: process.pid, rootUri: pathToFileURL(root).href, capabilities: {} });
  await conn.sendNotification("initialized", {});
  return { conn, proc, notes };
}

// The app switching sites: it says `rubric/leave`, then goes as any editor does.
async function leaveSite(e: Editor): Promise<void> {
  await e.conn.sendNotification("rubric/leave").catch(() => {});
  await leave(e);
}

async function leave(e: Editor): Promise<void> {
  await e.conn.sendRequest("shutdown").catch(() => {});
  await e.conn.sendNotification("exit").catch(() => {});
  e.conn.dispose();
  e.proc.stdin.end();
  await Promise.race([e.proc.exited, Bun.sleep(3000)]);
  e.proc.kill();
}

const until = async (f: () => boolean, ms = 5000) => {
  for (const end = Date.now() + ms; Date.now() < end; await Bun.sleep(25)) if (f()) return true;
  return false;
};

const open = (e: Editor, file: string, text: string) =>
  e.conn.sendNotification("textDocument/didOpen", { textDocument: { uri: pathToFileURL(file).href, languageId: "markdown", version: 1, text } });

test("two editors share one process; each gets the notes of the pages it has open; it stops after the last leaves", async () => {
  const root = join(tmp, "shared");
  newSite(root);
  const a = await editor(root);
  const serving = readServing(root)!;
  pids.push(serving.pid!);
  expect(alive(serving.pid)).toBe(true);
  expect(serving.stub).toBe(true);
  // The preview's pages stay in memory, never in public/, where a build is.
  expect(await until(() => existsSync(join(tmp, "hugo-args")))).toBe(true);
  expect(readFileSync(join(tmp, "hugo-args"), "utf8")).toContain("--renderToMemory");
  const b = await editor(root);
  expect(readServing(root)!.pid).toBe(serving.pid);

  const page = join(root, "pages/posts/first.md");
  const text = "---\ntitle: First\n---\n\n::: quote size=huge\nSaid.\n:::\n";
  await open(a, page, text);
  const uri = pathToFileURL(page).href;
  expect(await until(() => (a.notes.get(uri) ?? []).some((n) => n.code === "value-not-allowed"))).toBe(true);
  // Notes go only to an editor with the page open.
  expect(b.notes.has(uri)).toBe(false);
  await open(b, page, text);
  expect(await until(() => (b.notes.get(uri) ?? []).some((n) => n.code === "value-not-allowed"))).toBe(true);
  // A change from one reaches the other's notes.
  await a.conn.sendNotification("textDocument/didChange", { textDocument: { uri, version: 2 }, contentChanges: [{ text: text.replace("huge", "large") }] });
  expect(await until(() => !(b.notes.get(uri) ?? []).some((n) => n.code === "value-not-allowed"))).toBe(true);
  expect(readFileSync(join(root, "content/posts/first.md"), "utf8")).toContain('size="large"');

  await leave(a);
  await Bun.sleep(600);
  expect(alive(serving.pid)).toBe(true);
  await leave(b);
  expect(await until(() => !alive(serving.pid))).toBe(true);
  expect(existsSync(socketPath(root, env))).toBe(false);
  // The ports stay for the next start.
  expect(readServing(root)).toEqual({ root, port: serving.port, relay: serving.relay });
}, 20_000);

test("rubric/jevKey says where the server's key comes from and never the key", async () => {
  const root = join(tmp, "jev-source");
  newSite(root);
  const config = join(tmp, "jev-source-config");
  mkdirSync(join(config, "rubric"), { recursive: true });
  writeFileSync(join(config, "rubric", "jev.key"), "jev_file_5555\n", { mode: 0o600 });
  const e = await editor(root, ["--stub"], { XDG_CONFIG_HOME: config, TYPESAFE_API_KEY: "jev_env_6666" });
  pids.push(readServing(root)!.pid!);
  const answer = await e.conn.sendRequest("rubric/jevKey", {});
  expect(answer).toEqual({ source: "environment" });
  expect(JSON.stringify(answer)).not.toContain("jev_");
  await leave(e);
}, 20_000);

test("a live bridge refuses a site whose running process is the stub", async () => {
  const root = join(tmp, "mixed");
  newSite(root);
  const stub = await editor(root);
  pids.push(readServing(root)!.pid!);
  const live = Bun.spawn(["bun", join(repo, "src/cli.ts"), "lsp"], { cwd: repo, env, stdin: "pipe", stdout: "pipe", stderr: "pipe" });
  const init = JSON.stringify({ jsonrpc: "2.0", id: 1, method: "initialize", params: { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} } });
  live.stdin.write(`Content-Length: ${Buffer.byteLength(init)}\r\n\r\n${init}`);
  expect(await Promise.race([live.exited, Bun.sleep(5000).then(() => "hung")])).toBe(1);
  await leave(stub);
}, 20_000);

test("a page saved by an editor with no server is drawn from the file; one an editor holds open is not", async () => {
  const root = join(tmp, "saved");
  newSite(root);
  const e = await editor(root);
  pids.push(readServing(root)!.pid!);
  const first = join(root, "pages/posts/first.md");
  const content = join(root, "content/posts/first.md");
  writeFileSync(first, "---\ntitle: First\n---\n\n::: quote\nSaved.\n:::\n");
  expect(await until(() => existsSync(content) && readFileSync(content, "utf8").includes("{{< quote >}}"))).toBe(true);
  // Held open, the editor's text is the page, whatever the file says.
  await open(e, first, "---\ntitle: First\n---\n\nTyped, not saved.\n");
  expect(await until(() => readFileSync(content, "utf8").includes("Typed, not saved."))).toBe(true);
  writeFileSync(first, "---\ntitle: First\n---\n\nOn disk.\n");
  await Bun.sleep(300);
  expect(readFileSync(content, "utf8")).toContain("Typed, not saved.");
  await leave(e);
}, 20_000);

test("rubric stop leaves alone a process whose pid a crashed one left behind", () => {
  const root = join(tmp, "stale");
  newSite(root);
  mkdirSync(join(root, ".rubric"), { recursive: true });
  // This test's own pid, alive, with no socket answering for the site.
  writeFileSync(join(root, ".rubric/serve.json"), JSON.stringify({ root, port: 1499, relay: 1500, pid: process.pid, socket: join(runtime, "nothing.sock"), stub: true }));
  const r = Bun.spawnSync(["bun", join(repo, "src/cli.ts"), "stop", root], { cwd: repo, env });
  expect(r.stdout.toString().trim()).toBe("not running");
});

test("isHugoBuilt matches Hugo build completion lines only", () => {
  expect(isHugoBuilt("Built in 9 ms")).toBe(true);
  expect(isHugoBuilt("Total in 3 ms")).toBe(true);
  expect(isHugoBuilt("Total in 1.2 s")).toBe(true);
  expect(isHugoBuilt("Total in 450 µs")).toBe(true);
  expect(isHugoBuilt("Source changed /posts/long.md")).toBe(false);
  expect(isHugoBuilt("Web Server is available at //localhost:1415/")).toBe(false);
});

test("the SSE relay broadcasts monotonic built revisions and replays the latest on connect", async () => {
  const root = join(tmp, "relay-built");
  newSite(root);
  const chattyHugo = join(tmp, "chatty-hugo");
  writeFileSync(chattyHugo, `#!/bin/sh\necho "Built in 9 ms"\nsleep 0.2\necho "Total in 3 ms"\nexec sleep 600\n`);
  chmodSync(chattyHugo, 0o755);
  const proc = Bun.spawn(["bun", join(repo, "src/cli.ts"), "lsp", "--stub"], { cwd: repo, env: { ...env, RUBRIC_HUGO: chattyHugo }, stdin: "pipe", stdout: "pipe", stderr: "pipe" });
  const { Readable, Writable } = await import("node:stream");
  const conn = createMessageConnection(
    new StreamMessageReader(Readable.fromWeb(proc.stdout as never)),
    new StreamMessageWriter(new Writable({ write: (chunk, _, done) => { proc.stdin.write(chunk); done(); } })),
  );
  conn.onNotification(() => {});
  conn.onRequest(() => null);
  conn.listen();
  await conn.sendRequest("initialize", { processId: process.pid, rootUri: pathToFileURL(root).href, capabilities: {} });
  await conn.sendNotification("initialized", {});
  const serving = readServing(root)!;
  pids.push(serving.pid!);

  const readEvents = async (want: number): Promise<unknown[]> => {
    const ac = new AbortController();
    const res = await fetch(`http://127.0.0.1:${serving.relay}/events`, { signal: ac.signal });
    const reader = res.body!.getReader();
    const dec = new TextDecoder();
    const out: unknown[] = [];
    let buf = "";
    try {
      while (out.length < want) {
        const { value, done } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        for (const frame of buf.split("\n\n")) {
          const line = frame.split("\n").find((l) => l.startsWith("data: "));
          if (line) out.push(JSON.parse(line.slice(6)));
        }
        buf = buf.slice(buf.lastIndexOf("\n\n") + 2);
      }
    } finally {
      ac.abort();
      reader.releaseLock();
    }
    return out;
  };

  // Wait for both builds from chattyHugo, then verify a fresh SSE client gets built >= 2 immediately.
  const saw = await readEvents(2);
  expect(saw.some((e) => typeof (e as { built?: number }).built === "number")).toBe(true);
  await Bun.sleep(300);
  const fresh = await readEvents(1);
  expect((fresh[0] as { built?: number }).built).toBeGreaterThanOrEqual(2);

  await leave({ conn, proc, notes: new Map() });
}, 20_000);

test("rubric/page reports the open page's URL path and updates when front matter changes", async () => {
  const root = join(tmp, "page-path");
  newSite(root);
  const proc = Bun.spawn(["bun", join(repo, "src/cli.ts"), "lsp", "--stub"], { cwd: repo, env, stdin: "pipe", stdout: "pipe", stderr: "pipe" });
  const { Readable, Writable } = await import("node:stream");
  const conn = createMessageConnection(
    new StreamMessageReader(Readable.fromWeb(proc.stdout as never)),
    new StreamMessageWriter(new Writable({ write: (chunk, _, done) => { proc.stdin.write(chunk); done(); } })),
  );
  const pages: { uri: string; url: string }[] = [];
  conn.onNotification("rubric/page", (p: { uri: string; url: string }) => {
    pages.push(p);
  });
  conn.onNotification(() => {});
  conn.onRequest(() => null);
  conn.listen();
  await conn.sendRequest("initialize", { processId: process.pid, rootUri: pathToFileURL(root).href, capabilities: {} });
  await conn.sendNotification("initialized", {});
  pids.push(readServing(root)!.pid!);

  const post = join(root, "pages/posts/coast-path.md");
  const uri = pathToFileURL(post).href;
  const text = "---\ntitle: Coast path\n---\n\nWalk.\n";
  await conn.sendNotification("textDocument/didOpen", { textDocument: { uri, languageId: "markdown", version: 1, text } });
  await conn.sendNotification("rubric/cursor", { uri, line: 0 });
  expect(await until(() => pages.some((p) => p.uri === uri && p.url === "/posts/coast-path/"))).toBe(true);

  // Moving on the same page does not repeat the same URL; changing slug sends the new URL.
  const count = pages.length;
  await conn.sendNotification("rubric/cursor", { uri, line: 4 });
  await Bun.sleep(100);
  expect(pages.length).toBe(count);

  const renamed = "---\ntitle: Coast path\nslug: west-coast\n---\n\nWalk.\n";
  await conn.sendNotification("textDocument/didChange", { textDocument: { uri, version: 2 }, contentChanges: [{ text: renamed }] });
  expect(await until(() => pages.some((p) => p.uri === uri && p.url === "/posts/west-coast/"))).toBe(true);

  await leave({ conn, proc, notes: new Map() });
}, 20_000);

test("rubric/themes answers an editor's theme line as before, and the app with no document", async () => {
  const root = join(tmp, "themes");
  newSite(root);
  const e = await editor(root);
  pids.push(readServing(root)!.pid!);
  const rubric = join(root, "rubric.md");
  await open(e, rubric, "::: theme monospace text file\n");
  type List = { themes: { name: string }[]; ranked?: string; current?: object; post?: boolean; sample?: string };
  const line = await e.conn.sendRequest<List>("rubric/themes", { uri: pathToFileURL(rubric).href, line: 0 });
  expect(line).toMatchObject({ ranked: "monospace text file", current: {} });
  expect(line.themes[0]!.name).toBe("risotto");
  expect("post" in line).toBe(false);
  const site = await e.conn.sendRequest<List>("rubric/themes", { site: true, words: "monospace text file" });
  expect(site).toMatchObject({ ranked: "monospace text file", current: { name: "paper" }, post: true });
  expect(site.themes.length).toBe(line.themes.length);
  await leave(e);
}, 20_000);

test("a click posted to the relay reaches only the editors with that page open, as its document and line", async () => {
  const root = join(tmp, "click");
  newSite(root);
  const a = await editor(root);
  const b = await editor(root);
  pids.push(readServing(root)!.pid!);
  const clicks = (e: Editor) => {
    const got: { uri: string; line: number }[] = [];
    e.conn.onNotification("rubric/clicked", (p: { uri: string; line: number }) => void got.push(p));
    return got;
  };
  const toA = clicks(a), toB = clicks(b);
  const post = join(root, "pages/posts/coast.md");
  await open(a, post, "---\ntitle: Coast\n---\n\nOne.\n\nTwo.\n");
  await open(b, join(root, "pages/about.md"), "---\ntitle: About\n---\n\nMe.\n");
  await Bun.sleep(200);

  const relay = `http://127.0.0.1:${readServing(root)!.relay}/click`;
  const send = (body: string) => fetch(relay, { method: "POST", body }).then((r) => r.status);
  expect(await send(JSON.stringify({ source: "posts/coast.md", line: 6 }))).toBe(204);
  expect(await until(() => toA.length === 1)).toBe(true);
  expect(toA[0]).toEqual({ uri: pathToFileURL(post).href, line: 6 });

  // Past the text's end, a page no editor has open, and what is not a click: nothing is sent.
  expect(await send(JSON.stringify({ source: "posts/coast.md", line: 8 }))).toBe(204);
  expect(await send(JSON.stringify({ source: "posts/gone.md", line: 1 }))).toBe(204);
  expect(await send("{")).toBe(400);
  await Bun.sleep(200);
  expect(toA.length).toBe(1);
  expect(toB.length).toBe(0);

  await leave(a);
  await leave(b);
}, 20_000);

test("a click is dropped when the page was drawn from another count of lines than the editor's text", async () => {
  const root = join(tmp, "click-stale");
  newSite(root);
  const server = await openSiteServer(root, { stub: true });
  try {
    const post = join(root, "pages/posts/coast.md");
    await server.workspace.open(post, "---\ntitle: Coast\n---\n\nOne.\n\nTwo.\n");
    expect(server.click("posts/coast.md", 4)).toBe(true);
    expect(server.click("posts/coast.md", 4, 8)).toBe(true);
    expect(server.click("posts/coast.md", 4, 7)).toBe(false);
    expect(server.click("posts/coast.md", 8)).toBe(false);
    expect(server.click("rubric.md", 0)).toBe(false);
  } finally {
    server.dispose();
  }
});

test("an answer still being written when its editor leaves fails quietly", async () => {
  const root = join(tmp, "late-answer");
  newSite(root);
  const server = await openSiteServer(root, { stub: true });
  const { PassThrough } = await import("node:stream");
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const rejections: unknown[] = [];
  const caught = (err: unknown) => rejections.push(err);
  process.on("unhandledRejection", caught);
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  try {
    const left = server.attach(toServer, toEditor);
    conn.onNotification(() => {});
    conn.listen();
    await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
    await conn.sendNotification("initialized", {});
    const uri = pathToFileURL(join(root, "pages/posts/first.md")).href;
    await conn.sendNotification("textDocument/didOpen", { textDocument: { uri, languageId: "markdown", version: 1, text: "---\ntitle: First\n---\n\n::: a quote about the sea\n" } });
    // A words line not yet asked: its ghost text is answered after the leave.
    void conn.sendRequest("textDocument/inlineCompletion", { textDocument: { uri }, position: { line: 4, character: 25 }, context: { triggerKind: 1 } }).catch(() => {});
    await conn.sendNotification("rubric/leave");
    await conn.sendNotification("exit");
    expect(await left).toBe(true);
    // The site's process destroys the editor's socket once it has left.
    toEditor.destroy();
    toServer.destroy();
    await Bun.sleep(150);
    expect(rejections).toEqual([]);
  } finally {
    process.off("unhandledRejection", caught);
    conn.dispose();
    server.dispose();
  }
});

test("a click on a frame part reaches the editors with rubric.md open, as the part's line", async () => {
  const root = join(tmp, "click-frame");
  newSite(root);
  const rubric = join(root, "rubric.md");
  const text = "::: theme paper\n\n::: header\n- [About](/about/)\n:::\n\n::: footer\nSmall.\n:::\n";
  writeFileSync(rubric, text);
  const server = await openSiteServer(root, { stub: true });
  const { PassThrough } = await import("node:stream");
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  try {
    void server.attach(toServer, toEditor);
    const got: unknown[] = [];
    conn.onNotification("rubric/clicked", (p) => void got.push(p));
    conn.listen();
    await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
    await conn.sendNotification("initialized", {});
    expect(await server.clickFrame("footer")).toBe(true);
    await Bun.sleep(50);
    expect(got).toEqual([]);
    const uri = pathToFileURL(rubric).href;
    await conn.sendNotification("textDocument/didOpen", { textDocument: { uri, languageId: "markdown", version: 1, text } });
    await Bun.sleep(50);
    expect(await server.clickFrame("footer")).toBe(true);
    expect(await until(() => got.length > 0)).toBe(true);
    expect(got[0]).toEqual({ uri, line: 6, part: "footer" });
    // A part that is not on is no click.
    expect(await server.clickFrame("banner")).toBe(false);
  } finally {
    conn.dispose();
    server.dispose();
  }
});

test("a click on the sample page reaches every editor as its component, with no file open", async () => {
  const root = join(tmp, "click-sample");
  newSite(root);
  const server = await openSiteServer(root, { stub: true });
  const { PassThrough } = await import("node:stream");
  const toServer = new PassThrough();
  const toEditor = new PassThrough();
  const conn = createMessageConnection(new StreamMessageReader(toEditor), new StreamMessageWriter(toServer));
  try {
    void server.attach(toServer, toEditor);
    const got: unknown[] = [];
    conn.onNotification("rubric/clicked", (p) => void got.push(p));
    conn.listen();
    await conn.sendRequest("initialize", { processId: null, rootUri: pathToFileURL(root).href, capabilities: {} });
    await conn.sendNotification("initialized", {});
    expect(server.clickSample(["quote-cite", "quote"])).toBe("quote");
    expect(server.clickSample(["stats-value", "stats"])).toBe("stats");
    expect(server.clickSample(["fold-group"])).toBe("fold");
    expect(server.clickSample([])).toBe("prose");
    expect(server.clickSample(["not-a-part"])).toBe("prose");
    expect(await until(() => got.length === 5)).toBe(true);
    expect(got[0]).toEqual({ sample: true, part: "quote" });
  } finally {
    conn.dispose();
    server.dispose();
  }
});

test("parseClick takes a page and a whole line, or a frame part's name, nothing else", () => {
  expect(parseClick('{"sample":true,"parts":["quote-cite","quote"]}')).toEqual({ sample: true, parts: ["quote-cite", "quote"] });
  expect(parseClick('{"sample":true,"parts":[]}')).toEqual({ sample: true, parts: [] });
  for (const bad of ['{"sample":true}', '{"sample":true,"parts":["Quote!"]}', '{"sample":true,"parts":[1]}', `{"sample":true,"parts":${JSON.stringify(Array(17).fill("quote"))}}`]) {
    expect(parseClick(bad)).toBeUndefined();
  }
  expect(parseClick('{"source":"posts/a.md","line":3}')).toEqual({ source: "posts/a.md", line: 3 });
  expect(parseClick('{"frame":"footer"}')).toEqual({ frame: "footer" });
  expect(parseClick('{"frame":"Footer!"}')).toBeUndefined();
  for (const bad of ['{"source":"posts/a.md","line":-1}', '{"source":"posts/a.md","line":1.5}', '{"source":"","line":1}', '{"line":1}', "[]", "null", "x"]) {
    expect(parseClick(bad)).toBeUndefined();
  }
});

test("the site process passes --buildDrafts to Hugo so draft posts render in the live preview", async () => {
  const root = join(tmp, "drafts-preview");
  newSite(root);
  const argsFile = join(tmp, "hugo-args.txt");
  const spyHugo = join(tmp, "spy-hugo");
  writeFileSync(spyHugo, `#!/bin/sh\nprintf '%s\\n' "$@" > ${JSON.stringify(argsFile)}\nexec sleep 60\n`);
  chmodSync(spyHugo, 0o755);
  const proc = Bun.spawn(["bun", join(repo, "src/cli.ts"), "lsp", "--stub"], {
    cwd: repo,
    env: { ...env, RUBRIC_HUGO: spyHugo },
    stdin: "pipe",
    stdout: "pipe",
    stderr: "pipe",
  });
  const { Readable, Writable } = await import("node:stream");
  const conn = createMessageConnection(
    new StreamMessageReader(Readable.fromWeb(proc.stdout as never)),
    new StreamMessageWriter(new Writable({ write: (chunk, _, done) => { proc.stdin.write(chunk); done(); } })),
  );
  conn.onNotification(() => {});
  conn.onRequest(() => null);
  conn.listen();
  await conn.sendRequest("initialize", { processId: process.pid, rootUri: pathToFileURL(root).href, capabilities: {} });
  await conn.sendNotification("initialized", {});
  pids.push(readServing(root)!.pid!);

  expect(await until(() => existsSync(argsFile))).toBe(true);
  const args = readFileSync(argsFile, "utf8").trim().split("\n");
  expect(args).toContain("server");
  expect(args).toContain("--buildDrafts");
  expect(args).toContain("--renderToMemory");

  await leave({ conn, proc, notes: new Map() });
}, 20_000);

test("moving a site folder while its server runs starts a fresh server at the new path and stops the old one", async () => {
  const orig = join(tmp, "move-orig");
  const moved = join(tmp, "move-dest");
  newSite(orig);

  // Start a site process at `orig` and keep a client open so it stays alive across the move.
  const first = await editor(orig);
  const oldPid = readServing(orig)!.pid!;
  pids.push(oldPid);
  expect(alive(oldPid)).toBe(true);

  // Move the folder while the site process is still running at `orig`.
  renameSync(orig, moved);
  expect(await running(moved)).toBeUndefined();

  // Connecting to the moved folder must stop the old process, start a new one on `moved`'s
  // socket, and answer `rubric/pages` with paths inside `moved`.
  const second = await editor(moved);
  const newPid = readServing(moved)!.pid!;
  pids.push(newPid);
  expect(newPid).not.toBe(oldPid);
  expect(await until(() => !alive(oldPid), 4000)).toBe(true);
  const pages = (await second.conn.sendRequest("rubric/pages", {})) as { site: string; pages: { uri: string }[] };
  expect(pages.pages.length).toBeGreaterThan(0);
  expect(pages.pages.every((p) => p.uri.includes("move-dest"))).toBe(true);

  first.conn.dispose();
  first.proc.kill();
  await leave(second);
}, 20_000);

test("Hugo is started after static/ exists, so cover images added while it runs are watched", async () => {
  const root = join(tmp, "static-first");
  newSite(root);
  rmSync(join(root, "static"), { recursive: true, force: true });
  const seen = join(tmp, "static-seen");
  const lookingHugo = join(tmp, "looking-hugo");
  // Run in the site's folder, as Hugo is: notes whether static/ is there as it starts.
  writeFileSync(lookingHugo, `#!/bin/sh\nif [ -d static ]; then echo yes; else echo no; fi > ${JSON.stringify(seen)}\nexec sleep 600\n`);
  chmodSync(lookingHugo, 0o755);
  const e = await editor(root, ["--stub"], { RUBRIC_HUGO: lookingHugo });
  pids.push(readServing(root)!.pid!);
  expect(await until(() => existsSync(seen))).toBe(true);
  expect(readFileSync(seen, "utf8").trim()).toBe("yes");
  await leave(e);
}, 20_000);

test("Hugo is started after .rubric/hugo/ shortcodes are written, so site variants never miss its first scan", async () => {
  const root = join(tmp, "shortcodes-first");
  newSite(root);
  const part = join(root, "parts/figure--spotlight");
  mkdirSync(part, { recursive: true });
  writeFileSync(join(part, "part.yaml"), [
    "name: figure--spotlight",
    "description: A framed figure.",
    "children: true",
    "settings:",
    "  width:",
    "    type: choice",
    "    default: prose",
    "    values:",
    "      prose: prose",
    "      wide: wide",
    "      full: full",
    "",
  ].join("\n"));
  writeFileSync(join(part, "part.html"), '<figure class="part part-figure--spotlight part-figure">{{ .inner }}</figure>\n');
  writeFileSync(join(part, "part.css"), ".part-figure--spotlight {}\n");
  rmSync(join(root, ".rubric/hugo"), { recursive: true, force: true });
  const seen = join(tmp, "shortcode-seen");
  const lookingHugo = join(tmp, "looking-shortcode-hugo");
  writeFileSync(lookingHugo, `#!/bin/sh\nif [ -f .rubric/hugo/layouts/_shortcodes/figure--spotlight.html ]; then echo yes; else echo no; fi > ${JSON.stringify(seen)}\nexec sleep 600\n`);
  chmodSync(lookingHugo, 0o755);
  const e = await editor(root, ["--stub"], { RUBRIC_HUGO: lookingHugo });
  pids.push(readServing(root)!.pid!);
  expect(await until(() => existsSync(seen))).toBe(true);
  expect(readFileSync(seen, "utf8").trim()).toBe("yes");
  await leave(e);
}, 20_000);

// The stand-in Hugo noting its own pid, so a test can see it go.
function pidHugo(name: string): { path: string; pids: string } {
  const path = join(tmp, `${name}-hugo`);
  const pidsFile = join(tmp, `${name}-hugo-pids`);
  writeFileSync(path, `#!/bin/sh\necho $$ >> ${JSON.stringify(pidsFile)}\nexec sleep 600\n`);
  chmodSync(path, 0o755);
  return { path, pids: pidsFile };
}
const hugoPids = (file: string) => (existsSync(file) ? readFileSync(file, "utf8").trim().split("\n").filter(Boolean).map(Number) : []);

test("rubric/leave from the last editor stops the site's process and its Hugo at once", async () => {
  const root = join(tmp, "leave-last");
  newSite(root);
  const hugo = pidHugo("leave-last");
  // A long idle wait, so only the leave can stop it within the second.
  const e = await editor(root, ["--stub"], { RUBRIC_HUGO: hugo.path, RUBRIC_IDLE_MS: "60000" });
  const pid = readServing(root)!.pid!;
  pids.push(pid);
  expect(await until(() => hugoPids(hugo.pids).length === 1)).toBe(true);
  const [hugoPid] = hugoPids(hugo.pids);
  const t0 = Date.now();
  await leaveSite(e);
  expect(await until(() => !alive(pid) && !alive(hugoPid), 1000)).toBe(true);
  console.log(`rubric/leave: process and Hugo gone in ${Date.now() - t0} ms`);
  // The site's log ends with the stop: when, and with no editor attached.
  const lines = readFileSync(join(root, ".rubric/logs/site.log"), "utf8").trim().split("\n");
  const stopped = /^rubric: stopped at (.+), (\d+) editors$/.exec(lines.at(-1)!);
  expect(stopped).not.toBeNull();
  expect(Math.abs(Date.parse(stopped![1]!.replace(" ", "T").replace(/ ([+-]\d\d)(\d\d)$/, "$1:$2")) - t0)).toBeLessThan(5000);
  expect(Number(stopped![2])).toBe(0);
}, 20_000);

test("rubric/leave while another editor is connected leaves the site's process running", async () => {
  const root = join(tmp, "leave-shared");
  newSite(root);
  const hugo = pidHugo("leave-shared");
  const extra = { RUBRIC_HUGO: hugo.path, RUBRIC_IDLE_MS: "60000" };
  const nvim = await editor(root, ["--stub"], extra);
  const pid = readServing(root)!.pid!;
  pids.push(pid);
  const app = await editor(root, ["--stub"], extra);
  await leaveSite(app);
  await Bun.sleep(500);
  expect(alive(pid)).toBe(true);
  // The editor still there is still served.
  const pages = (await nvim.conn.sendRequest("rubric/pages", {})) as { pages: unknown[] };
  expect(pages.pages.length).toBeGreaterThan(0);
  // Its own leave, the last, stops it.
  await leaveSite(nvim);
  expect(await until(() => !alive(pid), 1000)).toBe(true);
}, 20_000);

test("a copy of a running site's folder starts its own process and leaves the original's running", async () => {
  const orig = join(tmp, "copy-orig");
  const copy = join(tmp, "copy-dest");
  newSite(orig);
  const first = await editor(orig);
  const origPid = readServing(orig)!.pid!;
  pids.push(origPid);
  // The copy carries the original's serve.json, naming the original's process.
  cpSync(orig, copy, { recursive: true });
  expect(readServing(copy)!.pid).toBe(origPid);

  const second = await editor(copy);
  const copyPid = readServing(copy)!.pid!;
  pids.push(copyPid);
  expect(copyPid).not.toBe(origPid);
  await Bun.sleep(300);
  expect(alive(origPid)).toBe(true);
  const pages = (await first.conn.sendRequest("rubric/pages", {})) as { pages: { uri: string }[] };
  expect(pages.pages.every((p) => p.uri.includes("copy-orig"))).toBe(true);
  await leave(first);
  await leave(second);
}, 20_000);

// An editor straight on the site's socket, as the bridge is, so a test can end its connection
// however it likes.
async function onSocket(root: string): Promise<{ conn: MessageConnection; sock: import("node:net").Socket }> {
  const { createConnection: connectTo } = await import("node:net");
  const sock = connectTo(socketPath(root, env));
  await new Promise<void>((ok, fail) => { sock.once("connect", () => ok()); sock.once("error", fail); });
  const conn = createMessageConnection(new StreamMessageReader(sock), new StreamMessageWriter(sock));
  conn.onNotification(() => {});
  conn.onRequest(() => null);
  conn.onError(() => {});
  conn.listen();
  await conn.sendRequest("initialize", { processId: process.pid, rootUri: pathToFileURL(root).href, capabilities: {} });
  await conn.sendNotification("initialized", {});
  return { conn, sock };
}

test("editors whose connections die uncleanly leave a process that stops by itself, Hugo with it", async () => {
  const root = join(tmp, "unclean");
  newSite(root);
  const hugo = pidHugo("unclean");
  const extra = { RUBRIC_HUGO: hugo.path, RUBRIC_IDLE_MS: "400" };
  // The first editor starts the process; it is killed outright, as an app that crashed.
  const first = await editor(root, ["--stub"], extra);
  const pid = readServing(root)!.pid!;
  pids.push(pid);
  expect(await until(() => hugoPids(hugo.pids).length === 1)).toBe(true);
  const [hugoPid] = hugoPids(hugo.pids);
  const page = join(root, "pages/posts/first.md");
  const text = "---\ntitle: First\n---\n\n::: quote size=huge\nSaid.\n:::\n";

  // One on the socket, destroyed mid-session with a page open.
  const a = await onSocket(root);
  await a.conn.sendNotification("textDocument/didOpen", { textDocument: { uri: pathToFileURL(page).href, languageId: "markdown", version: 1, text } });
  await Bun.sleep(200);
  a.sock.destroy();
  // One destroyed while the server is sending to it: every change is answered with notes.
  const b = await onSocket(root);
  const uri = pathToFileURL(page).href;
  await b.conn.sendNotification("textDocument/didOpen", { textDocument: { uri, languageId: "markdown", version: 1, text } });
  for (let v = 2; v < 40; v++) {
    await b.conn.sendNotification("textDocument/didChange", { textDocument: { uri, version: v }, contentChanges: [{ text: text.replace("huge", v % 2 ? "large" : "huge") }] });
  }
  void b.conn.sendRequest("rubric/pages", {}).catch(() => {});
  b.sock.destroy();
  first.proc.kill("SIGKILL");

  expect(await until(() => !alive(pid) && !alive(hugoPid), 5000)).toBe(true);
  expect(existsSync(socketPath(root, env))).toBe(false);
}, 20_000);

test("a notice to every editor still reaches the rest when one's connection has just closed", async () => {
  const root = join(tmp, "just-closed");
  newSite(root);
  const hugo = pidHugo("just-closed");
  const extra = { RUBRIC_HUGO: hugo.path, RUBRIC_IDLE_MS: "60000" };
  // First in the server's list of editors, so a send to it comes first.
  const gone = await editor(root, ["--stub"], extra);
  const pid = readServing(root)!.pid!;
  pids.push(pid);
  expect(await until(() => hugoPids(hugo.pids).length === 1)).toBe(true);
  const [hugoPid] = hugoPids(hugo.pids);
  const kept = await onSocket(root);
  const serving: { url?: string; problem?: string }[] = [];
  kept.conn.onNotification("rubric/serving", (p: { url?: string; problem?: string }) => void serving.push(p));
  // The first editor's connection closes; inside the server's wait before it counts it gone,
  // Hugo stops, which every editor is told.
  gone.proc.kill("SIGKILL");
  await Bun.sleep(30);
  process.kill(hugoPid!, "SIGKILL");
  expect(await until(() => serving.some((s) => s.problem !== undefined && s.url === undefined), 2000)).toBe(true);
  expect(alive(pid)).toBe(true);
  kept.sock.destroy();
  process.kill(pid, "SIGTERM");
  expect(await until(() => !alive(pid))).toBe(true);
}, 20_000);

test("rubric/checkKey answers ok, refused, and unreachable against the stub", async () => {
  const root = join(tmp, "check-key");
  newSite(root);
  const e = await editor(root, ["--stub"]);
  const pid = readServing(root)!.pid!;
  pids.push(pid);
  try {
    expect(await e.conn.sendRequest("rubric/checkKey", { key: "jev_valid_stub_key" })).toEqual({ status: "ok" });
    expect(await e.conn.sendRequest("rubric/checkKey", { key: "bad-key" })).toEqual({ status: "refused" });
    expect(await e.conn.sendRequest("rubric/checkKey", { key: "" })).toEqual({ status: "refused" });
    expect(await e.conn.sendRequest("rubric/checkKey", { key: "offline-key" })).toMatchObject({ status: "unreachable" });
  } finally {
    await leave(e);
    expect(await until(() => !alive(pid))).toBe(true);
  }
}, 20_000);

test("the relay's cursor says its run and how many times the editor moved to a page; the one sent on connect says it is a replay", async () => {
  const root = join(tmp, "relay-show");
  newSite(root);
  writeFileSync(join(root, "pages/about.md"), "---\ntitle: About\n---\n\nWho.\n");
  const e = await editor(root);
  const serving = readServing(root)!;
  pids.push(serving.pid!);
  type Cursor = { source?: string; line?: number; show?: number; run?: string; replay?: boolean };
  let events: Cursor[] = [];
  let ac = new AbortController();
  const listen = async () => {
    const mine = events;
    const res = await fetch(`http://127.0.0.1:${serving.relay}/events`, { signal: ac.signal });
    const reader = res.body!.getReader();
    const dec = new TextDecoder();
    let buf = "";
    try {
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        const frames = buf.split("\n\n");
        buf = frames.pop() ?? "";
        for (const f of frames) {
          const line = f.split("\n").find((l) => l.startsWith("data: "));
          const c = line ? (JSON.parse(line.slice(6)) as Cursor) : undefined;
          if (c && "source" in c) mine.push(c);
        }
      }
    } catch {
      // Aborted.
    }
  };
  const post = join(root, "pages/posts/first.md");
  const about = join(root, "pages/about.md");
  const cursor = (file: string, line: number) => e.conn.sendNotification("rubric/cursor", { uri: pathToFileURL(file).href, line });
  try {
    await open(e, post, readFileSync(post, "utf8"));
    void listen();
    await cursor(post, 0);
    expect(await until(() => events.length === 1)).toBe(true);
    expect(events[0]!.replay).toBeUndefined();
    // A page connecting now gets that cursor again, as a replay.
    ac.abort();
    ac = new AbortController();
    events = [];
    void listen();
    expect(await until(() => events.length === 1)).toBe(true);
    const replayed = events[0]!;
    expect(replayed.replay).toBe(true);
    expect(typeof replayed.run).toBe("string");

    await cursor(post, 3);
    expect(await until(() => events.length === 2)).toBe(true);
    expect(events[1]).toMatchObject({ line: 3, show: replayed.show, run: replayed.run });
    expect(events[1]!.replay).toBeUndefined();

    await open(e, about, readFileSync(about, "utf8"));
    await cursor(about, 0);
    expect(await until(() => events.length === 3)).toBe(true);
    expect(events[2]!.show!).toBeGreaterThan(replayed.show!);
  } finally {
    ac.abort();
    await leave(e);
  }
}, 20_000);

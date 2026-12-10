// One process per site: the language server every editor on the site
// attaches to, over a local socket, with Hugo serving the page and the relay
// that moves the page to the writer's cursor. Editors start it through
// `rubric lsp` (bridge.ts); `rubric` in a terminal starts it in front.
//
// .rubric/serve.json says where it is: the socket, the ports, the process,
// and whether it answers with the stub. The ports stay in it after the
// process stops, so the next start takes the same ones and an open browser
// tab carries on.

import { spawn, type ChildProcess } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, rmSync, statSync, watch } from "node:fs";
import { createConnection, createServer, type Server, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join, sep } from "node:path";
import { writeWhole } from "../core/write.ts";
import { hugoSiteArgs } from "../hugo-config.ts";
import { ensureHugo } from "../hugo.ts";
import type { Drafter, Mode } from "./harness.ts";
import { CursorHold } from "./hold.ts";
import { openSiteServer } from "./main.ts";

export const SERVE_FILE = ".rubric/serve.json";
// The first ports a site takes: Hugo on the even one, the relay above it.
export const FIRST_PORT = 1415;

export interface Serving {
  root: string;
  port: number;
  relay: number;
  pid?: number;
  socket?: string;
  stub?: boolean;
}

// The socket's folder, made private, and refused when another user made it.
function ownDir(dir: string): void {
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  const st = statSync(dir);
  if (process.getuid && st.uid !== process.getuid()) throw new Error(`${dir} belongs to another user`);
}

// Unix sockets take paths of about 100 bytes, so it is not in .rubric/.
export function socketPath(root: string, env: Record<string, string | undefined> = process.env): string {
  const dir = env.XDG_RUNTIME_DIR ? join(env.XDG_RUNTIME_DIR, "rubric") : join(tmpdir(), `rubric-${process.getuid?.() ?? "user"}`);
  return join(dir, `${createHash("sha256").update(root).digest("hex").slice(0, 16)}.sock`);
}

export function readServing(root: string): Serving | undefined {
  try {
    return JSON.parse(readFileSync(join(root, SERVE_FILE), "utf8")) as Serving;
  } catch {
    return undefined;
  }
}

export function alive(pid: number | undefined): boolean {
  if (!pid) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

// The site's process, when one is running for this folder: it answers on this folder's socket.
// Checking `s.socket === socketPath(root)` keeps a moved site folder's stale serve.json from
// matching the process still watching the old path.
export async function running(root: string): Promise<Serving | undefined> {
  const s = readServing(root);
  if (!s?.socket || s.socket !== socketPath(root) || !alive(s.pid)) return undefined;
  return (await reachable(s.socket)) ? s : undefined;
}

export function reachable(path: string): Promise<boolean> {
  return new Promise((done) => {
    const sock = createConnection(path);
    sock.once("connect", () => {
      sock.destroy();
      done(true);
    });
    sock.once("error", () => done(false));
  });
}

function portFree(port: number): Promise<boolean> {
  return new Promise((done) => {
    const probe = createServer();
    probe.once("error", () => done(false));
    probe.listen(port, "127.0.0.1", () => probe.close(() => done(true)));
  });
}

// The pair the site had before, when both are free; else the first free pair.
// The relay is bound as the pair is chosen, so a site starting at the same
// moment can't take it too; Hugo's port is only seen free.
async function ports(root: string): Promise<{ port: number; relay: Relay }> {
  const was = readServing(root);
  const tries = [...(was ? [was.port] : []), ...Array.from({ length: 100 }, (_, i) => FIRST_PORT + 2 * i)];
  for (const port of tries) {
    if (!(await portFree(port))) continue;
    try {
      return { port, relay: startRelay(port + 1) };
    } catch {
      // Taken: the next pair.
    }
  }
  throw new Error("no free ports from 1415 to 1615");
}

// A lock for the moment a process makes the site's socket, so two starting
// at once never both clear a stale one and listen. One left by a crash is
// taken over after a while.
async function lockStart(path: string): Promise<() => void> {
  for (const end = Date.now() + 10_000; ; await Bun.sleep(25)) {
    try {
      closeSync(openSync(path, "wx"));
      return () => rmSync(path, { force: true });
    } catch {
      try {
        if (Date.now() - statSync(path).mtimeMs > 10_000) rmSync(path, { force: true });
      } catch {
        // Gone already.
      }
      if (Date.now() > end) throw new Error(`could not take ${path}`);
    }
  }
}

export interface SiteOptions {
  stub: boolean;
  drafter?: Drafter;
  mode?: Mode;
  // Stops this long after the last editor leaves; never when not given.
  idleMs?: number;
  // Where Hugo's output and the process's own lines go.
  say?: (line: string) => void;
}

export interface RunningSite {
  url?: string;
  problem?: string;
  serving: Serving;
  stop(): Promise<void>;
  // Resolves once it has stopped, by itself or by stop().
  done: Promise<void>;
}

export async function runSite(root: string, opts: SiteOptions): Promise<RunningSite> {
  const say = opts.say ?? (() => {});
  const socket = socketPath(root);
  ownDir(join(socket, ".."));
  const unlock = await lockStart(`${socket}.lock`);
  const listener: Server = createServer();
  // An editor may connect before the site is open: it waits for it.
  const sockets = new Set<Socket>();
  const early: Socket[] = [];
  let accept: ((sock: Socket) => void) | undefined;
  listener.on("connection", (sock) => {
    sockets.add(sock);
    sock.once("close", () => sockets.delete(sock));
    if (accept) accept(sock);
    else early.push(sock);
  });
  try {
    // A second process for the site stops here.
    if (existsSync(socket)) {
      if (await reachable(socket)) throw new Error(`a rubric process is already running for ${root}`);
      rmSync(socket, { force: true });
    }
    await new Promise<void>((ok, fail) => {
      listener.once("error", fail);
      listener.listen(socket, () => ok());
    });
  } finally {
    unlock();
  }

  // If this folder was moved while its previous process was still running at the old path,
  // stop that old process first so it releases Hugo's port and does not linger.
  // A copied folder carries the original's serve.json: its process is the original's, which
  // goes on, so only one whose own folder is gone is stopped. Gone means no site there: a moved
  // folder's old process may already have written content/ back at the old path.
  const prev = readServing(root);
  const prevGone = prev?.root !== undefined && !existsSync(join(prev.root, "rubric.md"));
  if (prev?.socket && prev.socket !== socket && prev.pid && alive(prev.pid) && prevGone && (await reachable(prev.socket))) {
    try {
      process.kill(prev.pid, "SIGTERM");
      for (const end = Date.now() + 3000; alive(prev.pid) && Date.now() < end; ) await Bun.sleep(25);
    } catch {
      // Already exited.
    }
  }

  const { port, relay } = await ports(root);
  // The cursor reaches the page once the page has the text it is counted in.
  const hold = new CursorHold(relay.push);
  const relayPort = relay.port;

  let url: string | undefined;
  let problem: string | undefined;
  let hugo: ChildProcess | undefined;
  let hugoStarting = false;
  let stopped = false;
  let startHugo!: () => Promise<void>;
  const server = await openSiteServer(root, {
    stub: opts.stub,
    ...(opts.drafter ? { drafter: opts.drafter } : {}),
    ...(opts.mode ? { mode: opts.mode } : {}),
    cursor: (body, source, lines) => hold.cursor(source, body, lines),
    highlight: (part) => relay.light(part),
    wrote: (rel, lines, changed) => hold.wrote(rel, lines, changed),
    serving: () => ({ ...(url ? { url } : {}), ...(problem ? { problem } : {}) }),
    retryHugo: () => {
      if (!stopped && !url && !hugoStarting) void startHugo();
    },
  });

  // A click in the page moves the writing there, unless the page is behind the editor's text.
  relay.onClick = (click) => {
    if ("sample" in click) server.clickSample(click.parts);
    else if ("frame" in click) void server.clickFrame(click.frame);
    else server.click(click.source, click.line, hold.drawn(click.source));
  };

  // Saving from any editor updates the page: one with no server writes the
  // file, and the page is drawn from it. A page an editor holds open is the
  // editor's, never the file's.
  const soon = new Map<string, ReturnType<typeof setTimeout>>();
  const watcher = watch(root, { recursive: true }, (_, name) => {
    if (!name || !(name === "rubric.md" || (name.startsWith(`pages${sep}`) && name.endsWith(".md")))) return;
    const file = join(root, name);
    clearTimeout(soon.get(file));
    soon.set(file, setTimeout(() => {
      soon.delete(file);
      void server.workspace.fromDisk(file);
    }, 50));
  });

  const serving: Serving = { root, port, relay: relayPort, pid: process.pid, socket, stub: opts.stub };
  await writeWhole(join(root, SERVE_FILE), JSON.stringify(serving, null, 2) + "\n");

  let finish!: () => void;
  const done = new Promise<void>((r) => (finish = r));
  let idle: ReturnType<typeof setTimeout> | undefined;
  const armIdle = () => {
    clearTimeout(idle);
    if (opts.idleMs !== undefined && server.clients() === 0) idle = setTimeout(() => void stop(), opts.idleMs);
  };

  const stop = async () => {
    if (stopped) return done;
    stopped = true;
    clearTimeout(idle);
    // The path first: a process started from now on makes its own.
    rmSync(socket, { force: true });
    for (const s of sockets) s.destroy();
    await new Promise<void>((r) => listener.close(() => r()));
    if (hugo && hugo.exitCode === null) {
      const exited = new Promise((r) => hugo!.once("exit", r));
      hugo.kill("SIGTERM");
      await Promise.race([exited, new Promise((r) => setTimeout(r, 3000))]);
      if (hugo.exitCode === null) hugo.kill("SIGKILL");
    }
    watcher.close();
    for (const t of soon.values()) clearTimeout(t);
    hold.stop();
    relay.stop();
    server.dispose();
    // The ports stay for the next start; the process is gone. A process
    // started meanwhile has written its own, which stays.
    const { pid: _pid, socket: _socket, stub: _stub, ...kept } = serving;
    if (readServing(root)?.pid === process.pid) await writeWhole(join(root, SERVE_FILE), JSON.stringify(kept, null, 2) + "\n").catch(() => {});
    note("stopped");
    finish();
  };

  // One page's mistake must not end every editor's connection, or leave Hugo
  // holding its port.
  process.on("unhandledRejection", (err) => say(`rubric: ${(err as Error)?.stack ?? String(err)}`));

  // The site's log says when the process started and stopped, and each editor coming and going,
  // with how many are attached: enough to tell what kept a process running.
  const note = (what: string) => say(`rubric: ${what} at ${stamp()}, ${server.clients()} editors`);
  // Accept editors before Hugo is fetched: a slow download must never block LSP initialize.
  // Once Hugo starts (or fails to fetch), `server.announce()` tells every attached editor.
  accept = (sock) => {
    clearTimeout(idle);
    const left = server.attach(sock, sock);
    note("editor attached");
    void left.then((leaving) => {
      note(leaving ? "editor left (rubric/leave)" : "editor left");
      sock.destroy();
      // The last editor said it is done with the site (`rubric/leave`): a process an editor
      // started stops now instead of after the idle wait. One started in a terminal stays.
      if (leaving && opts.idleMs !== undefined && server.clients() === 0) void stop();
      else armIdle();
    });
  };
  note(`started (pid ${process.pid})`);
  for (const sock of early.splice(0)) accept(sock);
  armIdle();

  startHugo = async () => {
    if (stopped || hugoStarting) return;
    hugoStarting = true;
    problem = undefined;
    try {
      const found = await ensureHugo();
      if (stopped) return;
      if ("error" in found) {
        url = undefined;
        problem = found.error;
        say(problem);
        server.announce();
        return;
      }
      // Wait for initial .rubric/hugo/ and content/ writes before spawning Hugo so new
      // shortcodes never land in the gap between Hugo's initial scan and its file watcher.
      await server.ready;
      if (stopped) return;
      // Ensure `static/` exists before Hugo starts so Hugo watches it and immediately serves
      // cover images added to `static/images/` during the session.
      mkdirSync(join(root, "static"), { recursive: true });
      // In memory: on disk it would write public/, over what `rubric build`
      // made there, with pages that work only through this server.
      const child = spawn(found.path, ["server", ...(await hugoSiteArgs(root)), "--buildDrafts", "--renderToMemory", "--port", String(port), "--bind", "127.0.0.1"], {
        cwd: root,
        // The page reaches the relay at the address Hugo writes into it.
        env: { ...process.env, HUGO_PARAMS_RUBRIC_RELAY: `http://127.0.0.1:${relayPort}` },
        stdio: ["ignore", "pipe", "pipe"],
      });
      hugo = child;
      // With this process however it ends; Hugo is not stopped with its parent.
      process.once("exit", () => child.kill("SIGKILL"));
      // Each finished build bumps the relay's revision so a preview whose
      // LiveReload socket stalled still knows to redraw and catches up on reconnect.
      let outBuf = "";
      child.stdout?.on("data", (b: Buffer) => {
        const chunk = b.toString();
        say(chunk.trimEnd());
        outBuf += chunk;
        const lines = outBuf.split(/\r?\n/);
        outBuf = lines.pop() ?? "";
        for (const line of lines) {
          if (!isHugoBuilt(line)) continue;
          relay.built();
          hold.built();
        }
      });
      child.stderr?.on("data", (b: Buffer) => say(b.toString().trimEnd()));
      // Hugo gone by itself, its port taken or worse: the page is, so every
      // editor is told why.
      child.once("exit", (code) => {
        if (!stopped && hugo === child) {
          url = undefined;
          problem = `Hugo stopped (exit ${code})`;
          say(problem);
          server.announce();
        }
      });
      url = `http://127.0.0.1:${port}/`;
      problem = undefined;
      server.announce();
    } finally {
      hugoStarting = false;
    }
  };

  await startHugo();

  return { ...(url ? { url } : {}), ...(problem ? { problem } : {}), serving, stop, done };
}

// The local time with its offset, as Hugo writes it in the same log: 2026-11-29 10:38:24 -0500.
export function stamp(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  const off = -d.getTimezoneOffset();
  const sign = off < 0 ? "-" : "+";
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())} ${sign}${p(Math.floor(Math.abs(off) / 60))}${p(Math.abs(off) % 60)}`;
}

// A line Hugo prints when a build or rebuild finishes ("Built in 9 ms", "Total in 3 ms").
export function isHugoBuilt(line: string): boolean {
  return /^(?:Built|Total) in \d+(?:\.\d+)?\s*(?:ms|s|µs|us|ns)\b/.test(line.trim());
}

// The relay for the live preview: each open page listens for the writer's
// cursor and for finished Hugo builds (rubric-live.js). The last cursor and
// build revision go to a page as it connects, so a new page scrolls straight
// to the cursor and a reconnecting page catches up on missed builds.
interface Relay {
  port: number;
  push: (body: string) => void;
  built: () => void;
  // The frame part the editor is on, lit in every page; none when null.
  light: (part: string | null) => void;
  // A plain click in a page (`POST /click`, from rubric-live.js): its page and the line of the
  // block clicked, or the frame part clicked.
  onClick: (click: Click) => void;
  stop: () => void;
}

export type Click = { source: string; line: number } | { frame: string } | { sample: true; parts: string[] };

// What a page's click says, when it is one: `{ source, line }` with a page's path and a line,
// or `{ frame }` with the frame part's family.
export function parseClick(body: string): Click | undefined {
  let c: unknown;
  try {
    c = JSON.parse(body);
  } catch {
    return undefined;
  }
  if (!c || typeof c !== "object") return undefined;
  const { source, line, frame, sample, parts } = c as { source?: unknown; line?: unknown; frame?: unknown; sample?: unknown; parts?: unknown };
  // A click on the sample page: the part classes around it, innermost first.
  if (sample === true) {
    if (!Array.isArray(parts) || parts.length > 16 || !parts.every((p) => typeof p === "string" && p.length <= 40 && /^[a-z][a-z0-9-]*$/.test(p))) return undefined;
    return { sample: true, parts: parts as string[] };
  }
  if (typeof frame === "string") return /^[a-z][a-z0-9-]*$/.test(frame) ? { frame } : undefined;
  if (typeof source !== "string" || !source || typeof line !== "number" || !Number.isInteger(line) || line < 0) return undefined;
  return { source, line };
}

function startRelay(port: number): Relay {
  const listeners = new Set<ReadableStreamDefaultController<string>>();
  let last: string | undefined;
  let lit: string | undefined;
  let rev = 0;
  const cors = { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "Content-Type" };
  // This relay's run: a page keeps the cursor it browsed away from by run and
  // `show`, and one from an earlier run says nothing about this one's.
  const run = Math.random().toString(36).slice(2, 10);
  // A cursor as sent: with the run, and `replay` when it is the last one
  // again, sent to a page as it connects.
  const stamped = (body: string, replay: boolean) => {
    try {
      return JSON.stringify({ ...(JSON.parse(body) as object), run, ...(replay ? { replay: true } : {}) });
    } catch {
      return body;
    }
  };
  const broadcast = (body: string) => {
    for (const c of listeners) {
      try {
        c.enqueue(`data: ${body}\n\n`);
      } catch {
        listeners.delete(c);
      }
    }
  };
  const push = (body: string) => {
    last = body;
    broadcast(stamped(body, false));
  };
  const built = () => {
    rev++;
    broadcast(JSON.stringify({ built: rev }));
  };
  const light = (part: string | null) => {
    const body = JSON.stringify({ highlight: part });
    if (body === (lit ?? JSON.stringify({ highlight: null }))) return;
    lit = part === null ? undefined : body;
    broadcast(body);
  };
  const relay: Relay = { port, push, built, light, onClick: () => {}, stop: () => {} };
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    idleTimeout: 0,
    async fetch(req) {
      const url = new URL(req.url);
      if (req.method === "OPTIONS") return new Response(null, { headers: cors });
      if (url.pathname === "/click" && req.method === "POST") {
        const text = await req.text();
        const click = text.length <= 4096 ? parseClick(text) : undefined;
        if (!click) return new Response("bad click", { status: 400, headers: cors });
        relay.onClick(click);
        return new Response(null, { status: 204, headers: cors });
      }
      if (url.pathname === "/events") {
        let me: ReadableStreamDefaultController<string>;
        const stream = new ReadableStream<string>({
          start(c) {
            me = c;
            listeners.add(c);
            c.enqueue(": rubric\n\n");
            c.enqueue(`data: ${JSON.stringify({ built: rev })}\n\n`);
            if (last) c.enqueue(`data: ${stamped(last, true)}\n\n`);
            if (lit) c.enqueue(`data: ${lit}\n\n`);
          },
          cancel() {
            listeners.delete(me);
          },
        });
        return new Response(stream, { headers: { ...cors, "Content-Type": "text/event-stream", "Cache-Control": "no-store" } });
      }
      return new Response("not found", { status: 404, headers: cors });
    },
  });
  relay.stop = () => {
    for (const c of listeners) {
      try {
        c.close();
      } catch {
        // Gone already.
      }
    }
    void server.stop(true);
  };
  return relay;
}

// The language server for one site, which any number of editors attach to
// (src/server/site-process.ts runs it, src/server/bridge.ts connects an
// editor's stdio to it). The site, its cache, the drafter and every draft
// are the site's; each connection has its own open documents. All the work
// is in workspace.ts.

import { appendFileSync, existsSync, readFileSync, watch } from "node:fs";
import { appendFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Writable, type Readable } from "node:stream";
import { createConnection as connectionFor, type Connection } from "vscode-languageserver";
import {
  CodeActionKind, CompletionItemKind, createProtocolConnection, DiagnosticSeverity, type Logger, MarkupKind, ProposedFeatures, StreamMessageReader, StreamMessageWriter, TextDocuments, TextDocumentSyncKind,
} from "vscode-languageserver/node";
import { TextDocument } from "vscode-languageserver-textdocument";
import { atPlace, Cache, type Catalog, type PageKind, type ThemeChoice } from "../core/index.ts";
import { ask, checkKey, jevKeySource, rankThemes, refine, traits, warm } from "../jev.ts";
import { closeLocalDecider, isLocalDeciderEnabled, setDecider, type Decider } from "../local-decider.ts";
import { buildSite, hasUnpublishedChanges, lastPublished, publishOutline, recordVercelPublish } from "../build.ts";
import { PUBLISH_DIR, readConfig, siteAddress } from "../hugo-config.ts";
import { vercelDeployer, vercelProjectName, type VercelDeployer } from "../vercel.ts";
import { openSite, type Site } from "../site.ts";
import { brief as shortName, DEFAULT_DRAFTER, defaultDrafter, describe, efforts, fastDrafter, HARNESSES, installed, modelProblem, modeFor, models, MODES, note, steps, STUB_NAME, suggested, TOOL_NAMES, toolHarness, tools, type Drafter, type HarnessName, type Mode } from "./harness.ts";
import { samplePart, studioParts } from "./studio.ts";
import { stubCheckKey, stubFontFetch, stubVercel, stubHarness, stubRefiner, stubResolver, stubStudio, stubThemeRanker } from "./stub.ts";
import { machineTools } from "./references.ts";
import type { FrameEditRequest } from "./frame.ts";
import type { ThemeRanker } from "./themes.ts";
import { Workspace, type Refiner, type Resolver, type Severity } from "./workspace.ts";

// How long the Parts screen's preview waits for Hugo to serve a page just drawn.
const PREVIEW_WAIT_MS = 5000;

export interface SiteServerOptions {
  stub: boolean;
  drafter?: Drafter;
  mode?: Mode;
  // Where the writer's cursor goes, for the live preview, with its page and
  // the count of lines its line is counted in.
  cursor?: (body: string, source: string, lines: number) => void;
  // The frame part an editor is on, to light in the live preview; none when null.
  highlight?: (part: string | null) => void;
  // A page's text was drawn into content/ (Workspace's onWrote).
  wrote?: (rel: string, lines: number, changed: boolean) => void;
  // Said to each editor as it attaches: where the page is, or why there is none.
  serving?: () => { url?: string; problem?: string };
  // Retries fetching/starting Hugo after an earlier failure.
  retryHugo?: () => void;
  // Deploys to Vercel; the stand-in with --stub, the real one otherwise.
  vercel?: VercelDeployer;
}

export interface SiteServer {
  workspace: Workspace;
  // Resolves once the initial buildAll() has written .rubric/hugo/ and content/,
  // so Hugo starts seeing every site shortcode and part from its very first scan.
  ready: Promise<void>;
  // Serves one editor over a pair of streams; resolves when it leaves, with whether it said
  // `rubric/leave` first (it is done with the site, not just closing).
  attach(input: Readable, output: Writable): Promise<boolean>;
  clients(): number;
  // Says again to every editor where the page is, or why there is none.
  announce(): void;
  // A plain click in the page `source` on the block at `line`: the editors with its post open
  // are told (`rubric/clicked`). `drawn` is the count of lines the page was drawn from; a click
  // on a page drawn from another count than the editor's text, or past its end, is dropped.
  click(source: string, line: number, drawn?: number): boolean;
  // A plain click on a frame part in a page, by family: the editors with rubric.md open are
  // told its line (`rubric/clicked`).
  clickFrame(family: string): Promise<boolean>;
  // A plain click on the sample page, by the part classes around it: every
  // editor is told the component (`rubric/clicked` with `sample`), for the
  // Theme Studio to open. The sample is no editor's file. Gives the component.
  clickSample(parts: string[]): string;
  dispose(): void;
}

export async function openSiteServer(root: string, opts: SiteServerOptions): Promise<SiteServer> {
  const first = await openSite(root);
  const cache = await Cache.load(first.cache);
  let workspace!: Workspace;
  let ranker: ThemeRanker | undefined;
  // The build running, which a second Publish waits on instead of starting another.
  let publishing: Promise<object> | undefined;
  const vercel = opts.vercel ?? (opts.stub ? stubVercel : vercelDeployer);
  // Which tool drafts new parts, with which model and effort: from the
  // editor's setup, and changed for the session from the editor's lists.
  // A draft may be made by another, chosen for it alone. One for the site:
  // each editor says its own as it attaches, and the last one said stands.
  let drafter: Drafter | undefined = opts.drafter ?? (opts.stub ? DEFAULT_DRAFTER : defaultDrafter());
  let drafterChosen = opts.drafter !== undefined;
  let drafterAsked = 0;
  // How drafts are asked for: fast, one turn with the files in the reply,
  // unless the writer chose the tools, to compare the two.
  let mode: Mode = opts.mode ?? "fast";
  // A tool that can't be held to the rules with tools drafts fast whatever
  // is chosen.
  const modeOf = (d: Drafter) => modeFor(d, mode);
  // Said beside the drafter wherever a menu names it: tools make a draft slower.
  const withTools = (d: Drafter) => (modeOf(d) === "tools" ? ", tools" : "");
  // The drafter as a draft started now would run it.
  const running = (d: Drafter) => (modeOf(d) === "fast" ? fastDrafter(d) : d);
  // A drafter in parts for the app's note; with --stub the stand-in drafts whatever is set.
  const noteOf = (d: Drafter) => (opts.stub ? { standIn: true as const } : note(d));
  // `show` counts the times an editor opened a page or moved to another: a
  // page in the preview the writer browsed to stays until it goes up.
  const shared = { lastCursor: "", show: 0, lastSource: undefined as string | undefined };

  const severity: Record<Severity, DiagnosticSeverity> = {
    warning: DiagnosticSeverity.Warning,
    information: DiagnosticSeverity.Information,
    hint: DiagnosticSeverity.Hint,
  };
  const kinds = { part: CompletionItemKind.Class, setting: CompletionItemKind.Property, value: CompletionItemKind.EnumMember, file: CompletionItemKind.File };
  const file = (uri: string) => (uri.startsWith("file:") ? fileURLToPath(uri) : undefined);

  // The editors attached, each with the pages it has open. A page open in
  // two is the site's until both close it; the last change wins.
  // `closed`: its stream ended; it is still counted until it leaves, a moment later.
  interface Client { connection: Connection; open: Set<string>; leaving: boolean; closed: boolean }
  const clients = new Set<Client>();
  const opens = new Map<string, number>();
  // A send to a closed connection throws at once: that editor is skipped, and one that fails
  // anyway never keeps the editors after it from hearing.
  const sendTo = (c: Client, send: (c: Connection) => void) => {
    if (c.closed) return;
    try {
      send(c.connection);
    } catch {
      // Closed between the check and the send.
    }
  };
  const toAll = (send: (c: Connection) => void) => { for (const c of clients) sendTo(c, send); };
  const toOpen = (f: string, send: (c: Connection) => void) => { for (const c of clients) if (c.open.has(f)) sendTo(c, send); };
  const closeFile = (f: string) => {
    const left = (opens.get(f) ?? 1) - 1;
    if (left > 0) {
      opens.set(f, left);
      return;
    }
    opens.delete(f);
    void workspace.close(f);
  };

  // The site as it is now: reloaded when hugo.toml changes.
  const current = () => workspace?.site ?? first;
  // A line is asked only about the parts for its place: the frame in
  // rubric.md, the parts for the writing in a page.
  const forPage = (page: PageKind) => atPlace(current().catalog, page === "site" ? "site" : "writing");
  const resolver: Resolver = opts.stub
    ? (directive, page) => stubResolver(forPage(page))(directive, page)
    : async (directive, page) => {
        const asked = await ask(forPage(page), directive, page);
        // `rubric watch` creates .rubric/jev.jsonl and prints each call
        // from it. A log is appended a line at a time, not written whole;
        // nothing but that printer reads it.
        const log = join(root, ".rubric/jev.jsonl");
        if (existsSync(log)) {
          void appendFile(log, JSON.stringify({ t: Date.now(), ...asked }) + "\n").catch(() => {});
        }
        return { resolution: asked.resolution, model: asked.model ?? "unknown" };
      };
  const refiner: Refiner = opts.stub
    ? (words, part, page) => stubRefiner(current().catalog)(words, part, page)
    : async (words, part, page) => {
        const asked = await refine(current().catalog, part, words, page);
        const log = join(root, ".rubric/jev.jsonl");
        if (existsSync(log)) {
          void appendFile(log, JSON.stringify({ t: Date.now(), pass: "second", part, ...asked }) + "\n").catch(() => {});
        }
        return { ...(asked.refined ? { refined: asked.refined } : {}), ...(asked.error ? { error: asked.error } : {}), ...(asked.errorKind ? { errorKind: asked.errorKind } : {}), model: asked.model ?? "unknown" };
      };
  // The theme list's order for the words on the theme line. Kept for the
  // session: the same words, the same order, and no second call.
  const ranked = new Map<string, Record<string, number>>();
  ranker = opts.stub ? stubThemeRanker : async (words, themes) => {
    const key = `${themes.map((t) => t.name).join(",")}\n${words}`;
    const hit = ranked.get(key);
    if (hit) return hit;
    const asked = await rankThemes(themes, words);
    const log = join(root, ".rubric/jev.jsonl");
    if (existsSync(log)) void appendFile(log, JSON.stringify({ t: Date.now(), pass: "theme", ...asked }) + "\n").catch(() => {});
    ranked.set(key, asked.order);
    return asked.order;
  };
  workspace = new Workspace(first, cache, resolver, (f, notes, version) => toOpen(f, (connection) => {
    void connection.sendDiagnostics({
      uri: pathToFileURL(f).href,
      ...(version === undefined ? {} : { version }),
      diagnostics: notes.map((n) => ({
        range: { start: { line: n.line, character: n.start }, end: { line: n.line, character: n.end } },
        severity: severity[n.severity],
        code: n.code,
        source: "rubric",
        message: n.message,
        ...(n.data ? { data: n.data } : {}),
      })),
    });
  }), {
    refiner,
    // New parts are drafted by the active tool, or by the stub with --stub.
    harness: opts.stub ? (dir, prompt, signal, log, use, resume, how) => stubHarness(current().catalog)(dir, prompt, signal, log, use, resume, how) : toolHarness(() => drafter ?? DEFAULT_DRAFTER),
    hasDrafter: () => opts.stub || drafter !== undefined,
    mode: (use) => {
      const chosen = use ?? drafter;
      return chosen ? modeOf(chosen) : mode;
    },
    // The stub has no Jev to ask, so its drafts' records go without.
    ...(opts.stub ? {} : {
      traits: async (words: string) => {
        const asked = await traits(words);
        const log = join(root, ".rubric/jev.jsonl");
        if (existsSync(log)) void appendFile(log, JSON.stringify({ t: Date.now(), pass: "traits", ...asked }) + "\n").catch(() => {});
        return asked.traits;
      },
    }),
    // The stub says which drafter it stands in for, so a test can see a
    // drafter chosen for one draft reach it.
    drafter: (use) => {
      const chosen = use ?? drafter;
      if (!chosen) return undefined;
      return opts.stub
        ? { full: use ? `${STUB_NAME}, as ${describe(use)}` : STUB_NAME, short: `${STUB_NAME}${withTools(chosen)}`, note: noteOf(chosen), drafter: chosen }
        : { full: describe(running(chosen)), short: `${shortName(chosen)}${withTools(chosen)}`, tool: TOOL_NAMES[chosen.harness], note: noteOf(chosen), drafter: chosen };
    },
    onDraft: (state) => toAll((c) => void c.sendNotification("rubric/drafted", state)),
    // Alter image…: the same tools, or the stand-in's takes at no cost.
    alter: {
      stub: opts.stub,
      harness: toolHarness(() => drafter ?? DEFAULT_DRAFTER),
      drafter: () => drafter,
      mode: (d) => modeFor(d, mode),
      agy: () => Boolean(Bun.which("agy")),
    },
    onAlter: () => toAll((c) => void c.sendNotification("rubric/altered", {})),
    // The Theme Studio: the same drafter, or the stand-ins with no network.
    studio: {
      harness: opts.stub ? stubStudio() : toolHarness(() => drafter ?? DEFAULT_DRAFTER),
      refTools: opts.stub ? "stub" : machineTools(),
      ...(opts.stub ? { fontFetch: stubFontFetch(current().themeDir) } : {}),
      onChange: () => toAll((c) => void c.sendNotification("rubric/studioChanged", {})),
    },
    onWrote: (rel, lines, changed) => {
      opts.wrote?.(rel, lines, changed);
      schedulePublishStatus();
    },
    onStarters: (f, starters, own) => toOpen(f, (c) => void c.sendNotification("rubric/starters", { uri: pathToFileURL(f).href, starters, own })),
    onReload: (site) => {
      toAll((c) => void c.sendNotification("rubric/alone", { parts: alone(site.catalog) }));
      schedulePublishStatus();
    },
    onEdit: (edit) => {
      // A words line being typed will be asked soon: have the
      // connection open by then.
      if (!opts.stub) warm();
      // `rubric watch` creates .rubric/keys.jsonl: when each words line
      // was typed, for scripts/pause.ts to fit the pause to the writer.
      const keys = join(root, ".rubric/keys.jsonl");
      if (existsSync(keys)) void appendFile(keys, JSON.stringify(edit) + "\n").catch(() => {});
    },
  });

  // Whether each destination is behind the files on disk, told to the
  // editors when it changes. One at a time, in order, so a status worked out
  // before a publish never arrives after the one worked out once it is done.
  let publishStatusTimer: ReturnType<typeof setTimeout> | undefined;
  let publishStatusForced = false;
  let publishStatusChain: Promise<void> = Promise.resolve();
  let lastPublishStatus = "";
  const computePublishStatus = async () => {
    const site = await openSite(workspace.site.root, workspace.site.theme, false);
    const outline = await publishOutline(site, cache);
    const published = await lastPublished(site.root);
    return {
      at: published?.at ?? null,
      changed: hasUnpublishedChanges(published, outline),
      vercel: {
        at: published?.vercel?.at ?? null,
        changed: hasUnpublishedChanges(published?.vercel, outline),
      },
    };
  };
  // `to`: that editor only. `force`: sent even when it is what was last sent,
  // as the answer an editor waits for after it saves.
  const tellPublishStatus = (to?: Connection, force = false): Promise<void> => {
    publishStatusChain = publishStatusChain.then(async () => {
      try {
        const status = await computePublishStatus();
        const body = JSON.stringify(status);
        if (!to && !force && body === lastPublishStatus) return;
        lastPublishStatus = body;
        if (to) void to.sendNotification("rubric/publishStatus", status);
        else toAll((c) => void c.sendNotification("rubric/publishStatus", status));
      } catch {
        // Site gone or unreadable.
      }
    });
    return publishStatusChain;
  };
  const schedulePublishStatus = (force = false) => {
    publishStatusForced ||= force;
    clearTimeout(publishStatusTimer);
    publishStatusTimer = setTimeout(() => {
      publishStatusTimer = undefined;
      const forced = publishStatusForced;
      publishStatusForced = false;
      void tellPublishStatus(undefined, forced);
    }, 250);
  };
  // Any file that goes into a publish, from any program: saved pages,
  // rubric.md, hugo.toml, the site's own parts and static files, pages made
  // or deleted.
  const publishedFiles = watch(workspace.site.root, { recursive: true }, (_, name) => {
    if (!name) return;
    const rel = name.replaceAll("\\", "/");
    if (rel === "hugo.toml" || rel === "rubric.md" || /^(pages|parts|static)\//.test(rel)) schedulePublishStatus();
  });

  const ready = workspace.buildAll().catch(() => {});
  const config = watchConfig(workspace, (m) => toAll((c) => c.console.info(m)));

  function attach(input: Readable, output: Writable): Promise<boolean> {
    return new Promise<boolean>((done) => {
      let shutdown = false;
      let left = false;
      // An editor's exit, or its process gone, ends its connection only. An answer still being
      // written when it leaves fails, and telling a disposed connection so throws: once it has
      // left, what the connection would say to it is dropped.
      const quiet = (logger: Logger): Logger => ({
        error: (m) => { if (!left) logger.error(m); },
        warn: (m) => { if (!left) logger.warn(m); },
        info: (m) => { if (!left) logger.info(m); },
        log: (m) => { if (!left) logger.log(m); },
      });
      // What is written once it has left, or its stream is gone, is dropped.
      const toEditor = new Writable({
        write(chunk, encoding, done) {
          if (left || output.destroyed || output.writableEnded) return done();
          output.write(chunk, encoding, () => done());
        },
      });
      const connection = connectionFor((logger) => createProtocolConnection(new StreamMessageReader(input), new StreamMessageWriter(toEditor), quiet(logger)), {
        initialize: () => {},
        get shutdownReceived() { return shutdown; },
        set shutdownReceived(v: boolean) { shutdown = v; },
        exit: () => leave(),
      }, ProposedFeatures.all);
      const documents = new TextDocuments(TextDocument);
      const me: Client = { connection, open: new Set(), leaving: false, closed: false };
      clients.add(me);
      const leave = () => {
        if (left) return;
        left = true;
        clients.delete(me);
        for (const f of me.open) closeFile(f);
        me.open.clear();
        connection.dispose();
        done(me.leaving);
      };
      // The stream can end before the messages read from it are handled (an editor sends
      // `rubric/leave` and `exit` and closes at once): those go first, so the leave is seen.
      const ended = () => {
        me.closed = true;
        if (!left) setTimeout(leave, 100);
      };
      input.on("close", ended);
      input.on("end", ended);
      serveConnection(connection, documents, me);
      documents.listen(connection);
      connection.listen();
    });
  }

  function serveConnection(connection: Connection, documents: TextDocuments<TextDocument>, me: Client): void {
    connection.onInitialize(() => ({
      capabilities: {
        textDocumentSync: TextDocumentSyncKind.Incremental,
        completionProvider: { triggerCharacters: [" ", "=", "/", "(", '"'] },
        codeActionProvider: true,
        hoverProvider: true,
        inlineCompletionProvider: true,
        // The parts that take nothing inside, so have no closing ":::": the
        // editor takes away the one it put below such a line.
        experimental: { rubric: { alone: alone(workspace.site.catalog) } },
      },
      serverInfo: { name: "rubric" },
    }));

    connection.onInitialized(() => {
      connection.console.info(`rubric: site ${workspace.site.root}, catalog ${workspace.site.catalog.name}@${workspace.site.catalog.version}${opts.stub ? ", stub resolver" : ""}`);
      const serving = opts.serving?.();
      if (serving) void connection.sendNotification("rubric/serving", serving);
      void tellPublishStatus(connection);
    });

    const sentPage = new Map<string, string>();
    const tellPage = (uri: string, f: string) => {
      const at = workspace?.cursor(f, 0);
      if (!at || sentPage.get(uri) === at.url) return;
      sentPage.set(uri, at.url);
      void connection.sendNotification("rubric/page", { uri, url: at.url });
    };

    documents.onDidOpen(({ document }) => {
      const f = file(document.uri);
      if (!f) return;
      // Open in another editor already: its text changes, and what was
      // cancelled or chosen on the page stays.
      const elsewhere = (opens.get(f) ?? 0) > (me.open.has(f) ? 1 : 0);
      if (!me.open.has(f)) {
        me.open.add(f);
        opens.set(f, (opens.get(f) ?? 0) + 1);
      }
      void (elsewhere ? workspace.change(f, document.getText(), document.version) : workspace.open(f, document.getText(), document.version));
      if (workspace.cursor(f, 0)) shared.show++;
      tellPage(document.uri, f);
    });
    documents.onDidChangeContent(({ document }) => {
      const f = file(document.uri);
      if (f) {
        void workspace.change(f, document.getText(), document.version);
        tellPage(document.uri, f);
      }
      // RUBRIC_TRACE=<file> appends every text the server holds, to compare with the editor.
      if (process.env.RUBRIC_TRACE) appendFileSync(process.env.RUBRIC_TRACE, JSON.stringify({ t: Date.now(), v: document.version, text: document.getText() }) + "\n");
    });
    // The app waits for this answer after it saves.
    documents.onDidSave(() => {
      schedulePublishStatus(true);
    });
    documents.onDidClose(({ document }) => {
      sentPage.delete(document.uri);
      const f = file(document.uri);
      if (f && me.open.delete(f)) closeFile(f);
    });

    // Where the Jev key in use comes from (`environment`, `file` or `none`), never the key:
    // the app cannot see this process's environment. With `refresh`, clears cached Jev errors
    // so open pages re-ask with the new key.
    connection.onRequest("rubric/jevKey", (params?: { refresh?: boolean }) => {
      if (params?.refresh) workspace.clearJevErrors();
      return { source: jevKeySource() };
    });

    // Jev or the local model for picking parts, as the app's Settings choose:
    // what is in use, and `missing` when the local model is not there.
    connection.onRequest("rubric/decider", (params?: { decider?: Decider }) => {
      const want = params?.decider === "local" ? "local" : "jev";
      const was = isLocalDeciderEnabled();
      const set = setDecider(want);
      if ((set.decider === "local") !== was) {
        workspace.deciderChanged();
        // The model loads now, not on the first line asked of it.
        warm();
      }
      return set;
    });

    // Proves a Jev key before the app saves it: `ok`, `refused`, or `unreachable`.
    connection.onRequest("rubric/checkKey", async (params?: { key?: string }): Promise<object> => {
      const key = typeof params?.key === "string" ? params.key : "";
      return opts.stub ? stubCheckKey(key) : checkKey(key);
    });

    // Retries fetching and starting Hugo after a fetch failure or crash.
    connection.onRequest("rubric/retryHugo", () => {
      opts.retryHugo?.();
      return { ok: true };
    });

    // What Publish shows before it runs: the address, when it last ran, how
    // many posts and pages go and drafts stay, and the pages that would be
    // published with problems. `include`: a draft's uri, counted as going.
    // Never asks Jev.
    connection.onRequest("rubric/publishState", async (params?: { include?: string }): Promise<object> => {
      // As published: without the drafts the site's process shows.
      const site = await openSite(workspace.site.root, workspace.site.theme, false);
      const include = typeof params?.include === "string" ? file(params.include) : undefined;
      const outline = await publishOutline(site, cache, include ? resolve(include) : undefined);
      const { problems, posts, pages, drafts } = outline;
      const published = await lastPublished(site.root);
      const config = readConfig(site.root);
      return {
        address: siteAddress(config),
        at: published?.at ?? null,
        changed: hasUnpublishedChanges(published, outline),
        problems, posts, pages, drafts,
        vercel: {
          ready: vercel.ready(),
          project: published?.vercel?.project ?? vercelProjectName(site.root, config),
          url: published?.vercel?.url ?? null,
          at: published?.vercel?.at ?? null,
          changed: hasUnpublishedChanges(published?.vercel, outline),
        },
      };
    });

    // Builds the site into `out` (<site>/public unless named) from this
    // process's cache, never asking Jev. With `target: "vercel"`, builds it
    // under .rubric/publish/ instead and deploys that to the site's Vercel
    // project. One publish at a time: a request while one runs gets its answer.
    connection.onRequest("rubric/publish", (params?: { out?: string; target?: string }): Promise<object> => {
      publishing ??= (async () => {
        try {
          if (params?.target === "vercel") return await toVercel();
          const built = await buildSite(workspace.site, { cache, say: () => {}, ...(typeof params?.out === "string" && params.out ? { out: params.out } : {}) });
          if ("error" in built) return built;
          void tellPublishStatus();
          return { out: built.out, at: built.at, problems: built.problems };
        } catch (err) {
          return { error: (err as Error).message };
        } finally {
          publishing = undefined;
        }
      })();
      return publishing;
    });

    // The site built apart from its folder publish, and deployed: the
    // project it went to before, else one named for the site.
    const toVercel = async (): Promise<object> => {
      const root = workspace.site.root;
      if (!vercel.ready()) return { error: "VERCEL_TOKEN not set" };
      const built = await buildSite(workspace.site, { out: join(root, PUBLISH_DIR, "vercel"), cache, say: () => {}, record: false });
      if ("error" in built) return built;
      const project = (await lastPublished(root))?.vercel?.project ?? vercelProjectName(root, readConfig(root));
      const deployed = await vercel.deploy(built.out, project);
      if ("error" in deployed) return deployed;
      const at = new Date().toISOString();
      await recordVercelPublish(root, { at, url: deployed.url, project: deployed.project, hash: built.hash });
      void tellPublishStatus();
      return { at, url: deployed.url, project: deployed.project, problems: built.problems };
    };

    // The editor is done with this site (the app switching to another): when it is the last
    // to go, the site's process need not wait for another.
    connection.onNotification("rubric/leave", () => {
      me.leaving = true;
    });

    // The writer's cursor, from the Neovim plugin, to the live preview.
    connection.onNotification("rubric/cursor", (params: { uri: string; line: number }) => {
      const f = file(params.uri);
      const at = f && workspace?.cursor(f, params.line);
      if (!at || !workspace || !f) return;
      tellPage(params.uri, f);
      if (at.source !== shared.lastSource) {
        shared.lastSource = at.source;
        shared.show++;
      }
      const body = JSON.stringify({ ...at, show: shared.show });
      if (body === shared.lastCursor) return;
      shared.lastCursor = body;
      opts.cursor?.(body, at.source, workspace.lines(f) ?? 0);
    });

    // The frame part the writer is on in rubric.md (or none), lit in the live preview.
    connection.onNotification("rubric/highlight", (params: { part?: string | null }) => {
      opts.highlight?.(typeof params?.part === "string" && params.part ? params.part : null);
    });

    // The writer is done with the line: Esc, or the accept key before any
    // ghost text showed.
    connection.onNotification("rubric/ask", (params: { uri: string }) => {
      const f = file(params.uri);
      if (f && workspace) workspace.askNow(f);
    });

    // The writer moved to another pick, or left insert mode with one showing:
    // the preview follows the ghost text.
    connection.onNotification("rubric/choose", (params: { uri: string; line: number; index?: number }) => {
      const f = file(params.uri);
      if (f && workspace) workspace.choose(f, params.line, params.index);
    });

    // The editor's theme list: every theme and piece, in order for the words
    // on the theme line at `line`. With `site`, for an editor with no
    // rubric.md open (the app): the site's theme, in order for `words`.
    connection.onRequest("rubric/themes", async (params: { uri: string; line?: number } | { site: true; words?: string }) => {
      if ("site" in params && params.site) return workspace ? await workspace.siteThemes(params.words, ranker) : null;
      if (!("uri" in params)) return null;
      const f = file(params.uri);
      if (!f || !workspace) return null;
      return (await workspace.themes(f, params.line, ranker)) ?? null;
    });

    // The writer is looking at a theme in that list (or closed it: no theme):
    // every page is drawn in it.
    connection.onNotification("rubric/previewTheme", (params: { theme?: ThemeChoice }) => {
      void workspace?.previewTheme(params.theme);
    });

    // The writer is looking at a part near a `new:` line's words, in the list
    // of them (or closed it: no part): the preview draws it on the line.
    connection.onNotification("rubric/peek", (params: { uri: string; line: number; part?: string | null }) => {
      const f = file(params.uri);
      if (f) workspace?.peek(f, params.line, params.part ?? undefined);
    });

    // A `::: new:` line, or a line of the site's own part: what its drafts
    // are, and what the writer chose to do with them. Keep, cancel and use
    // answer a `new:` line with the line to put in its place; keep and cancel
    // a new variant's line, and plain, the line too. `variant` on build starts
    // a new variant of the line's part; `on` says whether everywhere turns its
    // variant on for every line of the part or off.
    // `drafter` drafts this one alone, in place of the writer's default; it is
    // checked before anything starts.
    type DraftParams = {
      uri: string; line: number; action?: "build" | "reroll" | "keep" | "cancel" | "stop" | "use" | "take" | "restore" | "remove" | "plain" | "everywhere";
      change?: string; global?: boolean; variant?: boolean; on?: boolean; step?: number; to?: number; part?: string; drafter?: { harness: HarnessName; model?: string | null; effort?: string | null };
    };
    connection.onRequest("rubric/draft", async (params: DraftParams): Promise<object | null> => {
      const f = file(params.uri);
      if (!f || !workspace) return null;
      let use: Drafter | undefined;
      if (params.drafter && (params.action === "build" || params.action === "reroll")) {
        const d = params.drafter;
        if (!HARNESSES.includes(d.harness)) return { error: `no harness "${d.harness}"` };
        use = { harness: d.harness, ...(d.model ? { model: d.model } : {}), ...(d.effort ? { effort: d.effort } : {}) };
        const problem = await modelProblem(use);
        if (problem) return { error: problem };
      }
      const who = use ? { drafter: use } : {};
      switch (params.action) {
        case "build": return (await workspace.build(f, params.line, { ...who, ...(params.variant === true ? { variant: true } : {}) })) ?? null;
        case "reroll": return (await workspace.build(f, params.line, { change: params.change ?? "", ...who })) ?? null;
        case "keep": return workspace.keep(f, params.line, params.global === true);
        case "cancel": return workspace.cancel(f, params.line);
        case "stop": return workspace.stop(f, params.line);
        case "take": return (await workspace.take(f, params.line, params.step === -1 ? -1 : 1, Number.isInteger(params.to) ? params.to : undefined)) ?? null;
        case "restore": return (await workspace.restore(f, params.line)) ?? null;
        case "use": return typeof params.part === "string" ? workspace.use(f, params.line, params.part) : { error: "no part named" };
        case "remove": return workspace.remove(f, params.line);
        case "plain": return workspace.plain(f, params.line);
        case "everywhere": return workspace.everywhere(f, params.line, params.on !== false);
        default: return (await workspace.look(f, params.line)) ?? null;
      }
    });

    // The Theme Studio: the draft theme's state, or an action on it (create,
    // reroll, take, name, stop, keep, discard, component, apply, edit,
    // remove). `rubric/studioChanged` says when to ask again.
    connection.onRequest("rubric/studio", async (params: Parameters<Workspace["studio"]>[0] & { drafter?: { harness: HarnessName; model?: string | null; effort?: string | null } } = {}): Promise<object | null> => {
      if (!workspace) return null;
      let use: Drafter | undefined;
      if (params.drafter && !opts.stub && ["create", "reroll", "component", "apply"].includes(params.action ?? "")) {
        const d = params.drafter;
        if (!HARNESSES.includes(d.harness)) return { error: `no harness "${d.harness}"` };
        use = { harness: d.harness, ...(d.model ? { model: d.model } : {}), ...(d.effort ? { effort: d.effort } : {}) };
        const problem = await modelProblem(use);
        if (problem) return { error: problem };
      }
      return workspace.studio({ ...params, ...(use ? { drafter: use } : { drafter: undefined }) });
    });

    // Alter image… on a figure line: its takes, or an action on them. Keep
    // answers with the line to put in its place, as a draft's keep does.
    connection.onRequest("rubric/alter", async (params: { uri: string; line: number; action?: "build" | "reroll" | "take" | "keep" | "cancel"; mode?: string; prompt?: string; to?: number; asNew?: boolean; drafter?: { harness: HarnessName; model?: string | null; effort?: string | null } }): Promise<object | null> => {
      const f = file(params.uri);
      if (!f || !workspace) return null;
      let use: Drafter | undefined;
      if (params.drafter && !opts.stub) {
        const d = params.drafter;
        if (!HARNESSES.includes(d.harness)) return { error: `no harness "${d.harness}"` };
        use = { harness: d.harness, ...(d.model ? { model: d.model } : {}), ...(d.effort ? { effort: d.effort } : {}) };
      }
      return (await workspace.alterLine(f, params.line, { ...params, ...(use ? { drafter: use } : { drafter: undefined }) })) ?? null;
    });

    // The part a line places, for the editor's menu on it: its settings with
    // their values. With `set`, the line with one setting given, as `replace`.
    connection.onRequest("rubric/part", async (params: { uri: string; line: number; set?: { name: string; value: string } }): Promise<object | null> => {
      const f = file(params.uri);
      if (!f || !workspace) return null;
      return (await workspace.part(f, params.line, params.set)) ?? null;
    });

    // The parts a writer can put on a line: the site's own, then the
    // catalog's in groups; with words, in Jev's order.
    connection.onRequest("rubric/parts", async (params: { uri: string; words?: string }): Promise<object | null> => {
      const f = file(params.uri);
      if (!f || !workspace) return null;
      return workspace.parts(f, params.words);
    });

    // The Parts screen: every part the site can use, with no Jev call; with
    // words, the parts for the writing in Jev's order. `uri` is the open
    // page, whose kind the words are asked for.
    connection.onRequest("rubric/library", async (params?: { uri?: string; words?: string }): Promise<object | null> => {
      if (!workspace) return null;
      const f = params?.uri ? file(params.uri) : undefined;
      return workspace.library(f, typeof params?.words === "string" ? params.words : undefined);
    });

    // Remove on a part of the site's own, by name, from the Parts screen.
    connection.onRequest("rubric/libraryRemove", async (params?: { name?: string }): Promise<object | null> => {
      if (!workspace || typeof params?.name !== "string") return { error: "no part named" };
      return workspace.libraryRemove(params.name);
    });

    // The Parts screen's preview page of one part, or none (the screen closed).
    connection.onRequest("rubric/libraryPreview", async (params?: { name?: string | null }): Promise<object | null> => {
      if (!workspace) return null;
      const answer = await workspace.libraryPreview(typeof params?.name === "string" && params.name ? params.name : undefined);
      // A page just drawn is answered once Hugo serves it: loaded before, Hugo's 404 page
      // follows the writer's cursor away from it.
      const base = opts.serving?.().url;
      if ("url" in answer && answer.url && base) {
        const at = `${base.replace(/\/$/, "")}${answer.url}`;
        for (let end = Date.now() + PREVIEW_WAIT_MS; Date.now() < end; await Bun.sleep(100)) {
          const ok = await fetch(at, { method: "HEAD" }).then((r) => r.ok, () => false);
          if (ok) break;
        }
      }
      return answer;
    });

    // The site's pages and tags: home first, pages by title, posts newest first.
    connection.onRequest("rubric/pages", async (): Promise<object | null> => {
      if (!workspace) return null;
      return workspace.pages();
    });

    // The site's frame parts in the two groups, from rubric.md (open or disk).
    connection.onRequest("rubric/frame", async (): Promise<object | null> => {
      if (!workspace) return null;
      return workspace.frame();
    });

    // Computes the whole new text of rubric.md for a frame edit without writing.
    connection.onRequest("rubric/frameEdit", async (params: FrameEditRequest): Promise<object | null> => {
      if (!workspace || typeof params?.part !== "string") return { error: "no part named" };
      return workspace.frameEdit(params);
    });

    // The tool and model that draft new parts, and what each tool offers, for
    // the editor's lists; and the writer's default from them, for the session.
    // With `harness`, that tool's models; with `model` too, the efforts that
    // model takes.
    connection.onRequest("rubric/drafter", async (params: { harness?: HarnessName; model?: string }): Promise<object> => {
      const harness = params.harness ?? drafter?.harness;
      if (!harness) {
        return {
          harness: null, model: null, effort: null, short: null, tool: null,
          harnesses: [...HARNESSES], models: [], steps: {}, note: null, suggested: null, efforts: [],
        };
      }
      // Reaching the tool: installed, and able to list its models.
      let offered: string[] = [];
      let error: string | undefined;
      try {
        offered = await models(harness);
      } catch (err) {
        error = (err as Error).message;
      }
      const pick = suggested(harness, offered);
      if (drafter && !drafterChosen && !drafter.model && harness === drafter.harness && pick) {
        const effs = efforts({ harness, model: pick });
        const effort = drafter.effort && effs.includes(drafter.effort) ? drafter.effort : effs[0];
        drafter = { harness, model: pick, ...(effort ? { effort } : {}) };
      }
      return {
        harness: drafter?.harness ?? null,
        model: drafter?.model ?? null,
        effort: drafter?.effort ?? null,
        short: drafter ? `${shortName(drafter)}${withTools(drafter)}` : null,
        tool: drafter ? TOOL_NAMES[drafter.harness] : null,
        harnesses: [...HARNESSES], models: offered,
        // Every listed model's efforts, least first, so a model's bars are
        // drawn the moment it is chosen; and the default drafter in parts.
        steps: steps(harness, offered), note: drafter ? noteOf(drafter) : null,
        // The model to offer first, when the bench has one for this tool.
        suggested: pick ?? null,
        // With a harness named, the model asked about is the request's, none
        // being the tool's default; with neither, the drafter's own.
        efforts: efforts(params.harness ? { harness, ...(params.model ? { model: params.model } : {}) } : (drafter ?? { harness })),
        ...(error ? { error } : {}),
      };
    });
    // Each tool, and whether it is installed, with its version.
    connection.onRequest("rubric/harnesses", async () => {
      return tools();
    });
    connection.onRequest("rubric/setDrafter", async (params: { harness: HarnessName; model?: string | null; effort?: string | null }): Promise<object> => {
      if (!HARNESSES.includes(params.harness)) return { error: `no harness "${params.harness}"` };
      const next: Drafter = { harness: params.harness, ...(params.model ? { model: params.model } : {}), ...(params.effort ? { effort: params.effort } : {}) };
      // Every editor says its drafter as it attaches; the site's own needs no check.
      if (drafter && next.harness === drafter.harness && next.model === drafter.model && next.effort === drafter.effort) {
        drafterChosen = true;
        return { drafter: describe(next), short: shortName(next), tool: TOOL_NAMES[next.harness], note: noteOf(next) };
      }
      // Checking a model can wait on the tool; a choice made meanwhile stands.
      const asked = ++drafterAsked;
      const problem = await modelProblem(next);
      if (problem) return { error: problem };
      if (asked === drafterAsked) {
        drafter = next;
        drafterChosen = true;
      }
      return { drafter: describe(next), short: shortName(next), tool: TOOL_NAMES[next.harness], note: noteOf(next) };
    });

    // Fast or with tools, for the drafts that start from now on.
    connection.onRequest("rubric/drafting", async (params: { mode?: string }): Promise<object> => {
      if (params.mode !== undefined) {
        if (!MODES.includes(params.mode as Mode)) return { error: `drafting is one of ${MODES.join(", ")}` };
        mode = params.mode as Mode;
      }
      return { mode, modes: [...MODES] };
    });

    connection.languages.inlineCompletion.on(async (params) => {
      const f = file(params.textDocument.uri);
      if (!f || !workspace) return [];
      const ghosts = await workspace.ghost(f, params.position.line);
      // Neovim shows how many picks there are only once the writer moves to
      // the next, so the plugin is told, and says so beside the first.
      // An editor that left while the picks were asked is told nothing.
      if (clients.has(me)) sendTo(me, (c) => void c.sendNotification("rubric/picks", { uri: params.textDocument.uri, line: params.position.line, count: ghosts.length }));
      // A refinement changes the pin mid-line, so the ghost text only shows
      // what changes and the editor's rubric.pin command writes the whole line.
      return ghosts.map((g) => ({
        insertText: g.text,
        range: { start: { line: g.line, character: g.character }, end: { line: g.line, character: g.character } },
        ...(g.replace === undefined ? {} : { command: { title: "Pin", command: "rubric.pin", arguments: [{ line: g.line, text: g.replace, ...(g.drop === undefined ? {} : { drop: g.drop }), ...(g.build ? { build: true } : {}), ...(g.change ? { change: true } : {}) }] } }),
      }));
    });

    connection.onCompletion((params) => {
      const f = file(params.textDocument.uri);
      if (!f || !workspace) return [];
      const { line, character } = params.position;
      return workspace.complete(f, line, character).map((c) => ({
        label: c.label,
        kind: kinds[c.kind],
        detail: c.detail,
        ...(c.filterText === undefined ? {} : { filterText: c.filterText }),
        textEdit: { range: { start: { line, character: c.start }, end: { line, character: c.end } }, newText: c.newText },
      }));
    });

    connection.onCodeAction((params) => {
      const f = file(params.textDocument.uri);
      if (!f || !workspace) return [];
      return workspace.codeActions(f, params.range).map((fix) => ({
        title: fix.title,
        kind: CodeActionKind.QuickFix,
        ...(fix.preferred ? { isPreferred: true } : {}),
        edit: {
          changes: {
            [params.textDocument.uri]: [{
              range: {
                start: { line: fix.edit.startLine, character: fix.edit.startChar },
                end: { line: fix.edit.endLine, character: fix.edit.endChar },
              },
              newText: fix.edit.newText,
            }],
          },
        },
      }));
    });

    connection.onHover((params) => {
      const f = file(params.textDocument.uri);
      const value = f && workspace?.hover(f, params.position.line);
      return value ? { contents: { kind: MarkupKind.Markdown, value } } : null;
    });

  }

  return {
    workspace,
    ready,
    attach,
    clients: () => clients.size,
    announce: () => {
      const serving = opts.serving?.();
      if (serving) toAll((c) => void c.sendNotification("rubric/serving", serving));
    },
    click: (source, line, drawn) => {
      const f = workspace.fileOf(source);
      const lines = f === undefined ? undefined : workspace.lines(f);
      if (f === undefined || lines === undefined || line >= lines || (drawn !== undefined && drawn !== lines)) return false;
      const uri = pathToFileURL(f).href;
      toOpen(f, (c) => void c.sendNotification("rubric/clicked", { uri, line }));
      return true;
    },
    clickFrame: async (family) => {
      const frame = await workspace.frame();
      // The page names a part's family: a stand-in is clicked as the part it stands for.
      const part = [...frame.page, ...frame.post].find((p) => p.on && (p.for ?? p.name) === family && p.line !== undefined);
      if (!part) return false;
      const f = fileURLToPath(frame.uri);
      toOpen(f, (c) => void c.sendNotification("rubric/clicked", { uri: frame.uri, line: part.line, part: family }));
      return true;
    },
    clickSample: (parts) => {
      const part = samplePart(parts, studioParts(workspace.site.themeDir));
      toAll((c) => void c.sendNotification("rubric/clicked", { sample: true, part }));
      return part;
    },
    dispose: () => {
      clearTimeout(publishStatusTimer);
      publishedFiles.close();
      config.close();
      workspace.dispose();
      void closeLocalDecider();
    },
  };
}

// Switching the theme in hugo.toml needs no restart: the site is opened again
// once the file settles and parses. Editors save by renaming, so the folder
// is watched, not the file. A half-typed hugo.toml is skipped, or a missing
// [params.rubric] would switch the site to Paper while the writer types.
function watchConfig(workspace: Workspace, say: (message: string) => void): { close(): void } {
  const root = workspace.site.root;
  const path = join(root, "hugo.toml");
  let was = existsSync(path) ? readFileSync(path, "utf8") : "";
  let timer: ReturnType<typeof setTimeout> | undefined;
  const watcher = watch(root, (_, name) => {
    if (name !== "hugo.toml") return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      let text: string;
      try {
        text = readFileSync(path, "utf8");
        Bun.TOML.parse(text);
      } catch {
        return;
      }
      if (text === was) return;
      was = text;
      try {
        const site = await openSite(root, workspace.lineTheme);
        await workspace.reload(site);
        say(`rubric: hugo.toml changed; theme ${String(site.params.theme ?? "paper")}${site.skin ? `, skin ${site.skin}` : ""}`);
      } catch (err) {
        say(`rubric: hugo.toml changed but the site could not be opened: ${(err as Error).message}`);
      }
    }, 150);
  });
  return { close: () => { clearTimeout(timer); watcher.close(); } };
}

// The parts that take nothing inside, for the editor.
function alone(catalog: Catalog): string[] {
  return Object.entries(catalog.parts).filter(([, p]) => p.empty && p.origin !== "draft").map(([name]) => name).sort();
}

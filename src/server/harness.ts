// The tool that drafts a new part, run headless with the model the writer
// chose. Each runs in a folder of its own outside the repository, so no
// project's instructions or settings reach it: it may read and write in that
// folder only, with no shell, no web and no MCP servers, and the Jev key is
// not in its environment. The brief and any earlier draft are copied in, and
// what it wrote is copied back. Minutes are fine, since a part is written
// once and kept; ten is the most.
//
// Everything one tool does differently is its entry in TOOLS; the rest of
// this file is the same for every tool.

import { existsSync, readFileSync } from "node:fs";
import { appendFile, chmod, copyFile, cp, mkdir, mkdtemp, readdir, rm, stat } from "node:fs/promises";
import { homedir, tmpdir } from "node:os";
import { basename, dirname, extname, join, sep } from "node:path";
import type { Harness } from "./draft.ts";

export const HARNESSES = ["claude", "opencode", "codex", "antigravity", "pi"] as const;
export type HarnessName = (typeof HARNESSES)[number];

// What the stand-in drafter (`--stub`) calls itself.
export const STUB_NAME = "Test";

// Which tool drafts, with which model and how hard it thinks; none is the
// tool's default. Effort is Claude Code's --effort, an OpenCode variant, or
// Codex's reasoning effort.
export interface Drafter {
  harness: HarnessName;
  model?: string;
  effort?: string;
}

// A tool's conversation, kept to go on with: a reroll by the same tool and
// model resumes it (a copy of it), so the model holds what it reasoned about
// the part. Each tool keeps its sessions by the folder it ran in, so `cwd` is
// that folder, made again for the reroll.
export interface Session {
  id: string;
  harness: HarnessName;
  model?: string;
  cwd: string;
}

// What a run cost, as the tool reports it, for the record.
export interface RunStats {
  turns?: number;
  cost?: number;
  // Tokens: everything read (cached or not), cached reads alone, written,
  // and of those written, thinking.
  input?: number;
  cached?: number;
  output?: number;
  thinking?: number;
  apiSeconds?: number;
}

// What drafts unless the writer chose otherwise: the best look for the
// wait, as measured. Any one draft can be made by another, chosen for it
// alone.
export const DEFAULT_DRAFTER: Drafter = { harness: "claude", model: "opus", effort: "low" };

// Order in which the default drafter picks the first installed tool when the
// writer has not chosen one.
export const DEFAULT_ORDER: readonly HarnessName[] = ["claude", "codex", "opencode", "antigravity", "pi"];

// Each tool's safe default before its live model list is read. Tools whose
// available models depend on the writer's signed-in provider (OpenCode,
// Antigravity, Pi) omit `model` until their list fills `suggested`.
const TOOL_DEFAULTS: Record<HarnessName, Drafter> = {
  claude: DEFAULT_DRAFTER,
  codex: { harness: "codex", model: "gpt-6.1-terra", effort: "low" },
  opencode: { harness: "opencode", effort: "low" },
  antigravity: { harness: "antigravity", effort: "low" },
  pi: { harness: "pi", effort: "low" },
};

// How many runs of each tool may go at once (the Theme Studio's component
// calls). Claude, Codex and Pi keep nothing between runs (no session, an
// ephemeral thread); OpenCode keeps sessions and sign-in in one data folder
// every run shares, and Antigravity its sign-in outside the run's own HOME,
// so each runs alone.
export const PARALLEL: Record<HarnessName, number> = { claude: 2, codex: 2, pi: 2, opencode: 1, antigravity: 1 };

// First installed drafting tool in DEFAULT_ORDER, or undefined when none is installed.
export function defaultDrafter(has: (h: HarnessName) => boolean = (h) => Boolean(Bun.which(TOOLS[h].bin ?? h))): Drafter | undefined {
  const found = DEFAULT_ORDER.find(has);
  return found ? { ...TOOL_DEFAULTS[found] } : undefined;
}

// How a draft is asked for. "tools": the tool reads the brief in its folder
// and writes the files there, a turn a step. "fast": one turn with no tools,
// the brief in the prompt and the files in the reply, which we write.
export const MODES = ["fast", "tools"] as const;
export type Mode = (typeof MODES)[number];

// What the model is told it is, in a fast draft, in place of the tool's own
// long instructions for working in a codebase.
export const FAST_SYSTEM = "You draft one part for a Rubric website: a few small files, returned in your reply exactly in the format the brief asks for. You have no tools and no folder to look in; the brief has everything. Reply with the files and nothing else.";
// Added when the writer chose no effort, or a low one: thinking before
// writing is where a draft's time goes.
export const FAST_QUICK = " The writer is waiting and can ask for another take, so do not plan or weigh alternatives first: take the first good design that comes to mind and write the files at once.";

type Event = Record<string, any>;
// `stdin`, when given, is written to the tool's input.
type Command = { args: string[]; env: Record<string, string>; stdin?: string };

// More a run may be asked for than a part's draft: pictures shown to the
// model with the prompt (names of files in the draft's folder), files
// copied back from a run with tools in place of a part's, and, for a Photo
// on Antigravity, its image-generator alone, with the picture it made
// copied back as media.<ext>.
export interface RunExtra {
  images?: string[];
  files?: string[];
  photo?: boolean;
}

// The one thing every tool says when it cannot be shown a picture the way
// the writer chose to draft.
export const NO_IMAGES = "This drafter cannot read images";

// One tool: everything about it that differs from the others.
interface Tool {
  // Its name as the writer reads it.
  label: string;
  // Its executable on the PATH, when different from its name here.
  bin?: string;
  // The ways it can be held to the rules above: "tools" when its own tools
  // can be kept to its folder, "fast" when every tool can be turned off.
  modes: readonly Mode[];
  // How hard a model can be asked to think; no model is the tool's default.
  efforts(model?: string): string[];
  // The ways a picture can be shown to it headless with no more access than
  // the way allows: on its command line or input in a fast draft, or read
  // with its own read tool, held to the folder, in a draft with tools.
  images: readonly Mode[];
  // The models to offer first, best first, from the bench.
  suggested: string[];
  // Its models, for the editor's list: asked once, while it answers.
  list(): Promise<string[]>;
  // Whether a check of a drafter waits for that list: it says which
  // efforts each model takes.
  listFirst: boolean;
  // Why it has no such model, given its list when it has one.
  noModel(model: string, listed: string[] | undefined): string | undefined;
  // A folder of the run's own (the tool's config), made for each run and
  // removed after it, named `rubric-<tool>-config-…`.
  ownFolder?: boolean;
  // What goes in that folder (or the run's folder) before the run starts.
  prepare?(own: string, work: string, mode: Mode, extra?: RunExtra): Promise<void>;
  // Variables naming more of the writer's own config, kept from a run.
  ownEnv?: string[];
  // Its command line and what is added to its environment; `own` is the
  // run's own folder, when the tool has one.
  // `images` are absolute paths of pictures in the run's folder.
  command(d: Drafter, prompt: string, resume: string | undefined, mode: Mode, own?: string, images?: string[]): Command;
  // Whether it still has a conversation; a tool that makes a new, empty one
  // for an id it doesn't have is asked before going on with one.
  has?(id: string): Promise<boolean>;
  // Why it can't draft at all just now (not signed in), asked before a run.
  ready?(d: Drafter): Promise<string | undefined>;
  // Its output, read: an event as a line of the draft's log, or nothing.
  readable(e: Event): string | undefined;
  // The error it reported, if any.
  failure(events: Event[]): string | undefined;
  // What the run cost, and its session.
  measure(events: Event[]): { stats: RunStats; session?: string };
  // The whole of what the model replied.
  reply(events: Event[]): string;
  // In a fast draft: takes an event that carries the reply (its text goes to
  // `files`) or says nothing, and leaves the rest to `readable`.
  writing(e: Event, files: (text: string) => void, log: (line: string) => void): boolean;
  // Whether it ran a tool; a fast draft that did has lost the rule that
  // turned them off.
  ranTool?(events: Event[]): boolean;
  // Whether a failed run's error says the account/plan cannot use the model,
  // so it is dropped from this session's model list.
  unusable?(events: Event[]): boolean;
}

const num = (x: unknown) => (typeof x === "number" && Number.isFinite(x) ? x : 0);
const content = (m: Event | undefined): Event[] => (Array.isArray(m?.content) ? m!.content.filter((c: unknown) => c && typeof c === "object") : []);

// What the model is told in a fast draft: ours, and to hurry unless the
// writer chose to have it think.
function fastSystem(d: Drafter): string {
  return FAST_SYSTEM + (!d.effort || ["off", "none", "minimal", "low"].includes(d.effort) ? FAST_QUICK : "");
}

// The environment a tool is started with: this one, as it is now, without
// the Jev key.
function toolEnv(): Record<string, string | undefined> {
  const { TYPESAFE_API_KEY: _, ...env } = process.env;
  return env;
}

// ─── Claude Code ────────────────────────────────────────────────────────────

// Claude Code's short names for its latest models; it also takes full names.
const CLAUDE_ALIASES = ["opus", "sonnet", "haiku", "fable"];

// Reads `claude auth status --json` output: returns an error only when it says signed out.
export function readClaudeAuth(out: string, code: number): string | undefined {
  try {
    const parsed = JSON.parse(out) as { loggedIn?: unknown };
    if (parsed && typeof parsed.loggedIn === "boolean") {
      return parsed.loggedIn ? undefined : "Claude Code is not signed in";
    }
  } catch {}
  return code === 0 ? undefined : "Claude Code is not signed in";
}

// Reads `opencode --standalone auth list --format json` output: returns an error when empty.
export function readOpenCodeAuth(out: string, code: number): string | undefined {
  if (code !== 0) return undefined;
  try {
    const parsed = JSON.parse(out) as unknown;
    if (Array.isArray(parsed)) return parsed.length === 0 ? "OpenCode is not signed in" : undefined;
  } catch {}
  return undefined;
}

// A Claude Code prompt with pictures, as one stream-json user message: the
// text and each picture as an image block, read from disk here.
export function claudeInput(prompt: string, images: string[]): string {
  const mime = (p: string) => (/\.png$/i.test(p) ? "image/png" : /\.webp$/i.test(p) ? "image/webp" : /\.gif$/i.test(p) ? "image/gif" : "image/jpeg");
  const blocks = images.map((p) => ({ type: "image", source: { type: "base64", media_type: mime(p), data: readFileSync(p).toString("base64") } }));
  return JSON.stringify({ type: "user", message: { role: "user", content: [...blocks, { type: "text", text: prompt }] } }) + "\n";
}

const claude: Tool = {
  label: "Claude Code",
  modes: ["fast", "tools"],
  // In a fast draft as image blocks on its input; with tools, its Read tool
  // reads a picture in the folder.
  images: ["fast", "tools"],
  // Its --effort levels, for any model.
  efforts: () => ["low", "medium", "high", "xhigh", "max"],
  suggested: [],
  list: () => Promise.resolve(CLAUDE_ALIASES),
  listFirst: false,
  noModel: (model) => (CLAUDE_ALIASES.includes(model) || /^claude-[\w.-]+$/.test(model) ? undefined : `Claude Code has no model "${model}"`),
  command(d, prompt, resume, mode, _own, images) {
    // No CLAUDE.md or AGENTS.md of the writer's, no memory of its own, and
    // none of the bundled skills and agents a draft has no use for.
    const env = {
      CLAUDE_CODE_DISABLE_CLAUDE_MDS: "1",
      CLAUDE_CODE_DISABLE_AUTO_MEMORY: "1",
      CLAUDE_CODE_DISABLE_BUNDLED_SKILLS: "1",
      CLAUDE_CODE_DISABLE_EXPLORE_PLAN_AGENTS: "1",
    };
    if (mode === "fast") {
      const pictures = images?.length ? images : undefined;
      return {
        ...(pictures ? { stdin: claudeInput(prompt, pictures) } : {}),
        args: [
          // With pictures, the prompt comes on its input with them.
          "claude", "-p", ...(pictures ? ["--input-format", "stream-json"] : [prompt]),
          // The reply as it is written, so the log can say which file it is on.
          "--output-format", "stream-json", "--verbose", "--include-partial-messages",
          // The same isolation as a draft with tools, and no tools at all: the
          // reply is the draft. A short system prompt of ours in place of the
          // tool's, and no conversation kept, since nothing goes on with it.
          "--setting-sources", "local",
          "--strict-mcp-config",
          "--restricted",
          "--disable-slash-commands",
          "--tools", "",
          "--system-prompt", fastSystem(d),
          "--no-session-persistence",
          ...(d.model ? ["--model", d.model] : []),
          ...(d.effort ? ["--effort", d.effort] : []),
        ],
        env,
      };
    }
    return {
      args: [
        "claude", "-p", prompt,
        // An event a line as it works, so the draft's log can follow it.
        "--output-format", "stream-json", "--verbose",
        "--permission-mode", "acceptEdits",
        // None of the writer's own setup: no settings, MCP servers, skills or
        // commands, and only the tools a draft needs, held to its folder.
        "--setting-sources", "local",
        "--strict-mcp-config",
        "--restricted",
        "--disable-slash-commands",
        "--tools", "Read,Write,Edit,Glob,Grep",
        "--allowedTools", "Read(./**)", "Write(./**)", "Edit(./**)", "Glob", "Grep",
        "--disallowedTools", "Bash", "WebFetch", "WebSearch", "Task", "Agent",
        ...(d.model ? ["--model", d.model] : []),
        ...(d.effort ? ["--effort", d.effort] : []),
        // A copy of the earlier conversation, which stays as it was.
        ...(resume ? ["--resume", resume, "--fork-session"] : []),
      ],
      env,
    };
  },
  async ready() {
    try {
      const proc = Bun.spawn(["claude", "auth", "status", "--json"], { cwd: tmpdir(), env: toolEnv(), stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(10_000) });
      const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
      return readClaudeAuth(out, code);
    } catch {
      return undefined;
    }
  },
  readable(e) {
    if (e.type === "system" && e.subtype === "init") return e.model ? `model ${e.model}` : undefined;
    if (e.type === "assistant") {
      const said = content(e.message).map((c: Event) =>
        c.type === "text" ? short(c.text) : c.type === "tool_use" ? tool(c.name, c.input) : undefined).filter(Boolean);
      return said.length ? said.join("\n") : undefined;
    }
    if (e.type === "user") {
      const bad = content(e.message).filter((c: Event) => c.type === "tool_result" && c.is_error);
      return bad.length ? bad.map((c: Event) => `  refused: ${short(typeof c.content === "string" ? c.content : JSON.stringify(c.content))}`).join("\n") : undefined;
    }
    if (e.type === "result") {
      const cost = typeof e.total_cost_usd === "number" ? `, $${e.total_cost_usd.toFixed(3)}` : "";
      return `${e.is_error ? "the tool failed" : "the tool is done"}${e.num_turns ? ` after ${e.num_turns} turns` : ""}${cost}${e.is_error && e.result ? `: ${short(e.result)}` : ""}`;
    }
    return undefined;
  },
  // The result is the last event.
  failure(events) {
    const r = events.findLast((e) => e.type === "result");
    if (!r?.is_error) return undefined;
    const said = typeof r.result === "string" ? r.result : "";
    return /not logged in|not authenticated|unauthenticated|invalid api key|please run \/login|\b401\b/i.test(said)
      ? "Claude Code is not signed in"
      : said || "Claude Code said it failed";
  },
  // Its result event.
  measure(events) {
    const r = events.findLast((e) => e.type === "result");
    if (!r) return { stats: {} };
    const u = r.usage ?? {};
    return {
      stats: {
        turns: num(r.num_turns), cost: num(r.total_cost_usd),
        input: num(u.input_tokens) + num(u.cache_creation_input_tokens) + num(u.cache_read_input_tokens),
        cached: num(u.cache_read_input_tokens), output: num(u.output_tokens), thinking: num(u.output_tokens_details?.thinking_tokens),
        apiSeconds: Math.round(num(r.duration_api_ms) / 100) / 10,
      },
      ...(typeof r.session_id === "string" ? { session: r.session_id } : {}),
    };
  },
  reply(events) {
    const r = events.findLast((e) => e.type === "result");
    if (typeof r?.result === "string" && r.result.trim()) return r.result;
    return events.filter((e) => e.type === "assistant").flatMap((e) => (Array.isArray(e.message?.content) ? e.message.content : []))
      .filter((c: Event) => c?.type === "text" && typeof c.text === "string").map((c: Event) => c.text).join("");
  },
  writing(e, files, log) {
    if (e.type === "stream_event") {
      const ev: Event = e.event ?? {};
      if (ev.type === "content_block_start" && ev.content_block?.type === "thinking") log("thinking");
      if (ev.type === "content_block_delta" && ev.delta?.type === "text_delta" && typeof ev.delta.text === "string") files(ev.delta.text);
      return true;
    }
    // The whole reply again, which the deltas have said.
    return e.type === "assistant" || e.type === "user";
  },
};

// ─── OpenCode ───────────────────────────────────────────────────────────────

// Each OpenCode model's efforts, its variants, by provider/model: read from
// the tool with its model list, since they differ from model to model
// (`minimal` is offered by a few and refused by the rest).
const openCodeEfforts = new Map<string, string[]>();

// OpenCode settings that name more of the writer's own config, kept from a draft.
const OPENCODE_OWN = ["OPENCODE_CONFIG", "OPENCODE_CONFIG_DIR"];

// OpenCode as drafts run it, for its model list too: an empty config
// folder, so a model the list offers is one a draft can use.
async function withOpenCodeAlone<T>(f: (env: Record<string, string | undefined>) => Promise<T>): Promise<T> {
  const dir = await mkdtemp(join(tmpdir(), "rubric-opencode-config-"));
  try {
    const env = toolEnv();
    for (const v of OPENCODE_OWN) delete env[v];
    return await f({ ...env, XDG_CONFIG_HOME: dir });
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

const opencode: Tool = {
  label: "OpenCode",
  modes: ["fast", "tools"],
  // Attached with --file, read by OpenCode itself, whatever the tools.
  images: ["fast", "tools"],
  // Its built-in variants, which differ by provider (opencode.ai/docs/models).
  // An unlisted provider offers none.
  efforts(model) {
    // What OpenCode itself says the model takes, once its list has been read.
    const told = model ? openCodeEfforts.get(model) : undefined;
    if (told) return told;
    // Before then, or when it couldn't be asked: what every model of the
    // provider takes, so nothing is offered that the tool would refuse.
    const provider = model?.split("/")[0];
    if (provider === "openai") return ["low", "medium", "high", "xhigh"];
    if (provider === "anthropic") return ["high", "max"];
    if (provider === "google") return ["low", "high"];
    return [];
  },
  // OpenCode has only the providers the writer signed in to, so there may be none.
  suggested: ["openai/gpt-6.1-terra-fast", "openai/gpt-6.1-terra", "openai/gpt-6.1-sol-fast", "openai/gpt-6.1-sol"],
  async list() {
    const [out, code] = await withOpenCodeAlone(async (env) => {
      const proc = Bun.spawn(["opencode", "models"], { env, stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(20_000) });
      return Promise.all([new Response(proc.stdout).text(), proc.exited]);
    });
    if (code !== 0) throw new Error("opencode models failed");
    // Its efforts too, from the tool's own server, private to this call.
    // A tool too old to answer leaves the provider's common ones.
    await withOpenCodeAlone(async (env) => {
      // In its own empty folder, so nothing it does lands in the site.
      const proc = Bun.spawn(["opencode", "api", "--standalone", "GET", "/api/model"], { env, cwd: env.XDG_CONFIG_HOME!, stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(20_000) });
      const [json] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
      for (const [model, list] of readEfforts(json)) openCodeEfforts.set(model, list);
    }).catch(() => {});
    return out.split("\n").map((l) => l.trim()).filter((l) => /^[\w.-]+\/\S+$/.test(l));
  },
  listFirst: true,
  // When signed out, `opencode models` returns no models; let `ready()` report that.
  noModel: (model, listed) => (!listed || listed.length === 0 || listed.includes(model) ? undefined : `opencode has no model "${model}"; opencode models lists them`),
  // OpenCode reads the writer's global config folder (~/.config/opencode:
  // its AGENTS.md, agents, skills and MCP servers) whatever else is set; an
  // empty one of the draft's own keeps them out. Sign-in and sessions are
  // in its data folder, which stays.
  ownFolder: true,
  ownEnv: OPENCODE_OWN,
  command(d, prompt, resume, mode, own, images) {
    // Every tool denied but reading and writing in its folder; a private
    // server, so this environment is the one it runs with.
    // A fast draft is denied those too, and is told what it is in the prompt,
    // OpenCode having no flag for a system prompt.
    const permission = mode === "fast" ? { "*": "deny" } : {
      "*": "deny", read: "allow", edit: "allow", glob: "allow", grep: "allow", list: "allow", external_directory: "deny",
    };
    return {
      // The variant goes on the model's name: provider/model#variant.
      args: [
        "opencode", "run", "--standalone", "--archived", "--format", "json",
        ...(d.model ? ["--model", d.effort ? `${d.model}#${d.effort}` : d.model] : []),
        ...(resume ? ["--session", resume, "--fork"] : []),
        ...(images ?? []).flatMap((p) => ["--file", p]),
        mode === "fast" ? `${fastSystem(d)}\n\n${prompt}` : prompt,
      ],
      env: {
        OPENCODE_CONFIG_CONTENT: JSON.stringify({ permission }),
        OPENCODE_DISABLE_CLAUDE_CODE: "1",
        OPENCODE_DISABLE_PROJECT_CONFIG: "1",
        OPENCODE_DISABLE_AUTOUPDATE: "1",
        ...(own ? { XDG_CONFIG_HOME: own } : {}),
      },
    };
  },
  // It makes a new, empty conversation for an id it doesn't have, so it's
  // looked for first, in its own store; no model is asked.
  async has(id) {
    try {
      const proc = Bun.spawn(["opencode", "session", "export", id], { cwd: tmpdir(), env: toolEnv(), stdout: "ignore", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(15_000) });
      return (await proc.exited) === 0;
    } catch {
      return false;
    }
  },
  async ready() {
    try {
      const [out, code] = await withOpenCodeAlone(async (env) => {
        const proc = Bun.spawn(["opencode", "--standalone", "auth", "list", "--format", "json"], { cwd: tmpdir(), env, stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(10_000) });
        return Promise.all([new Response(proc.stdout).text(), proc.exited]);
      });
      return readOpenCodeAuth(out, code);
    } catch {
      return undefined;
    }
  },
  readable(e) {
    const part: Event = e.part ?? {};
    if (e.type === "tool_use") {
      const state: Event = part.state ?? {};
      const failed = state.status === "error" ? `\n  refused: ${short(String(state.error ?? state.output ?? ""))}` : "";
      return tool(part.tool, state.input) + failed;
    }
    if (e.type === "text") return short(part.text);
    if (e.type === "step_finish" && part.tokens) {
      const t: Event = part.tokens;
      return `  a step done: ${t.input ?? 0} tokens in, ${t.output ?? 0} out${typeof part.cost === "number" && part.cost > 0 ? `, $${part.cost.toFixed(3)}` : ""}`;
    }
    if (e.type === "error") return `error: ${e.error?.data?.message ?? e.error?.message ?? "the tool reported an error"}`;
    return undefined;
  },
  // It writes one event a line.
  failure(events) {
    const e = events.find((e) => e.type === "error");
    if (!e) return undefined;
    const said = String(e.error?.data?.message ?? e.error?.message ?? "");
    return /not logged in|not authenticated|unauthenticated|no api key|\b401\b|unauthorized/i.test(said)
      ? "OpenCode is not signed in"
      : said || "opencode reported an error";
  },
  // The sum of its steps.
  measure(events) {
    const steps = events.filter((e) => e.type === "step_finish" && e.part?.tokens);
    const stats: RunStats = { turns: steps.length, cost: 0, input: 0, cached: 0, output: 0, thinking: 0 };
    for (const e of steps) {
      const t = e.part.tokens;
      stats.input! += num(t.input) + num(t.cache?.read) + num(t.cache?.write);
      stats.cached! += num(t.cache?.read);
      stats.output! += num(t.output);
      stats.thinking! += num(t.reasoning);
      stats.cost! += num(e.part.cost);
    }
    const session = events.findLast((e) => typeof e.sessionID === "string")?.sessionID as string | undefined;
    return { stats, ...(session ? { session } : {}) };
  },
  reply: (events) => events.filter((e) => e.type === "text" && typeof e.part?.text === "string").map((e) => e.part.text).join("\n"),
  writing(e, files) {
    if (e.type !== "text") return false;
    if (typeof e.part?.text === "string") files(`${e.part.text}\n`);
    return true;
  },
};

// ─── Codex ──────────────────────────────────────────────────────────────────

// Codex reads files only through its shell, so it can't be held to its
// folder with tools; it drafts fast only, with every tool off. Its features
// that give the model a tool, turned off; what is left is in its catalog.
const CODEX_OFF = ["shell_tool", "unified_exec", "apps", "plugins", "multi_agent", "view_image", "image_generation", "browser_use", "computer_use", "in_app_browser", "tool_suggest", "skill_search", "goals", "sleep_tool", "hooks"];
// Its web search, the question tool, and the instructions for tools it no
// longer has.
const CODEX_SET = ['web_search="disabled"', "tools.experimental_request_user_input.enabled=false", "skills.include_instructions=false", "include_permissions_instructions=false", "include_collaboration_mode_instructions=false", "include_apps_instructions=false"];
// Its efforts before its list has been read: what every model takes.
const CODEX_EFFORTS = ["low", "medium", "high", "xhigh", "max"];

// Its model catalog, as `codex debug models` gives it, and each model's
// efforts from it; read with the model list.
let codexCatalog: Event[] | undefined;
const codexEfforts = new Map<string, string[]>();

// The catalog a run gives Codex in place of its own: the same models, with
// the tools each brings (its patch tool, its code mode, its agents and its
// search) taken off, so the model has no tool at all.
export function toolless(catalog: Event[]): { models: Event[] } {
  return { models: catalog.map((m) => ({ ...m, apply_patch_tool_type: null, tool_mode: null, experimental_supported_tools: [], multi_agent_version: null, supports_search_tool: false })) };
}

const codex: Tool = {
  label: "Codex",
  modes: ["fast"],
  // Attached with --image to the first prompt; its view_image tool stays off.
  images: ["fast"],
  efforts: (model) => (model ? codexEfforts.get(model) : undefined) ?? CODEX_EFFORTS,
  // The bench's best through OpenCode, which Codex offers too.
  suggested: ["gpt-6.1-terra", "gpt-6.1-sol"],
  async list() {
    const proc = Bun.spawn(["codex", "debug", "models"], { cwd: tmpdir(), env: toolEnv(), stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(20_000) });
    const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
    if (code !== 0) throw new Error("codex debug models failed");
    const catalog = (JSON.parse(out) as { models?: unknown }).models;
    if (!Array.isArray(catalog)) throw new Error("codex debug models gave no models");
    const all = catalog.filter((m): m is Event => typeof m?.slug === "string");
    codexCatalog = all;
    for (const m of all) {
      const levels = Array.isArray(m.supported_reasoning_levels) ? m.supported_reasoning_levels.map((l: Event) => l?.effort).filter((e: unknown): e is string => typeof e === "string") : [];
      if (levels.length) codexEfforts.set(m.slug, ordered(levels));
    }
    // The ones it shows in its own list.
    return all.filter((m) => m.visibility === "list").map((m) => m.slug as string);
  },
  listFirst: true,
  noModel: (model, listed) => (!listed || listed.includes(model) ? undefined : `codex has no model "${model}"; codex debug models lists them`),
  ownFolder: true,
  async prepare(own) {
    if (!codexCatalog) await models("codex");
    if (!codexCatalog) throw new Error("its model list could not be read");
    await Bun.write(join(own, "models.json"), JSON.stringify(toolless(codexCatalog)));
  },
  command(d, prompt, _resume, _mode, own, images) {
    return {
      args: [
        "codex", "exec", "--json",
        ...(images ?? []).flatMap((p) => ["--image", p]),
        // Outside any repository, nothing kept, none of the writer's config
        // (MCP servers, profiles) or command rules; reading only, though no
        // tool is left to read with. Sign-in stays in CODEX_HOME.
        "--skip-git-repo-check", "--ephemeral", "--ignore-user-config", "--ignore-rules", "-s", "read-only",
        ...CODEX_OFF.flatMap((f) => ["--disable", f]),
        ...CODEX_SET.flatMap((c) => ["-c", c]),
        ...(own ? ["-c", `model_catalog_json=${JSON.stringify(join(own, "models.json"))}`] : []),
        // Ours in place of its long instructions for working in a codebase.
        "-c", `instructions=${JSON.stringify(fastSystem(d))}`,
        ...(d.model ? ["-m", d.model] : []),
        ...(d.effort ? ["-c", `model_reasoning_effort=${JSON.stringify(d.effort)}`] : []),
        "--", prompt,
      ],
      env: {},
    };
  },
  // Not signed in, it tries for half a minute before it fails. (Codex reads
  // $CODEX_HOME/AGENTS.md even with project_doc_max_bytes=0; with no tools in
  // fast mode, the writer's own instructions are allowed.)
  async ready() {
    try {
      const proc = Bun.spawn(["codex", "login", "status"], { cwd: tmpdir(), env: toolEnv(), stdout: "ignore", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(10_000) });
      return (await proc.exited) === 0 ? undefined : "Codex is not signed in";
    } catch {
      return undefined;
    }
  },
  readable(e) {
    if (e.type === "item.completed") {
      const item: Event = e.item ?? {};
      if (item.type === "agent_message") return short(item.text);
      if (item.type === "error") return short(item.message);
      if (item.type === "reasoning") return undefined;
      return tool(item.type, item);
    }
    if (e.type === "turn.completed") {
      const u: Event = e.usage ?? {};
      return `the tool is done: ${num(u.input_tokens)} tokens in, ${num(u.output_tokens)} out`;
    }
    if (e.type === "turn.failed") return `the tool failed: ${short(e.error?.message) ?? "no reason given"}`;
    if (e.type === "error") return `error: ${short(e.message) ?? "the tool reported an error"}`;
    return undefined;
  },
  // A turn that failed; an error event alone may be a retry that worked.
  failure(events) {
    const f = events.findLast((e) => e.type === "turn.failed");
    if (!f) return undefined;
    const said = typeof f.error?.message === "string" ? f.error.message : "";
    return /\b401\b|unauthorized|not logged in/i.test(said) ? "Codex is not signed in" : said || "Codex said it failed";
  },
  // The sum of its turns. It reports no cost.
  measure(events) {
    const turns = events.filter((e) => e.type === "turn.completed");
    const stats: RunStats = { turns: turns.length, input: 0, cached: 0, output: 0, thinking: 0 };
    for (const e of turns) {
      const u: Event = e.usage ?? {};
      stats.input! += num(u.input_tokens);
      stats.cached! += num(u.cached_input_tokens);
      stats.output! += num(u.output_tokens);
      stats.thinking! += num(u.reasoning_output_tokens);
    }
    const session = events.find((e) => e.type === "thread.started" && typeof e.thread_id === "string")?.thread_id as string | undefined;
    return { stats, ...(session ? { session } : {}) };
  },
  reply: (events) => events.filter((e) => e.type === "item.completed" && e.item?.type === "agent_message" && typeof e.item.text === "string").map((e) => e.item.text).join("\n"),
  // Its reply comes whole, at the end.
  writing(e, files) {
    if (e.type !== "item.completed" || e.item?.type !== "agent_message") return false;
    if (typeof e.item.text === "string") files(`${e.item.text}\n`);
    return true;
  },
};

// ─── Antigravity ────────────────────────────────────────────────────────────

// Defense-in-depth permission denies passed via --settings; the PreToolUse
// hook in the draft's .agents/hooks.json enforces the complete rule (all
// tools denied in fast mode; only read_file/write_file/edit_file inside cwd
// excluding .agents in tools mode).
const AGY_SETTINGS = JSON.stringify({ permissions: { deny: ["command(*)", "read_url(*)", "execute_url(*)", "mcp(*)"] } });
const AGY_EFFORTS = ["low", "medium", "high"];

// Each Antigravity model's efforts, grouped from `agy models` (whose ids carry
// a trailing -low/-medium/-high/-xhigh/-max effort suffix).
const agyEfforts = new Map<string, string[]>();

export function readAntigravityModels(out: string): { models: string[]; efforts: Map<string, string[]> } {
  const names: string[] = [];
  const map = new Map<string, Set<string>>();
  for (const raw of out.split("\n")) {
    const line = raw.split("\r").at(-1)?.trim() ?? "";
    const m = /^([a-z0-9][a-z0-9._-]+)\s+\S/.exec(line);
    if (!m) continue;
    const slug = m[1]!;
    const split = /^(.+)-(low|medium|high|xhigh|max)$/.exec(slug);
    const base = split ? split[1]! : slug;
    if (!map.has(base)) {
      names.push(base);
      map.set(base, new Set());
    }
    if (split) map.get(base)!.add(split[2]!);
  }
  const efforts = new Map<string, string[]>();
  for (const [base, set] of map) efforts.set(base, ordered([...set]));
  return { models: names, efforts };
}

// PreToolUse allowlist hook written outside the draft's work folder for
// Antigravity drafts with tools: allows only read_file, write_file and
// edit_file strictly inside cwd and outside .agents/.
const AGY_GATE = `import { existsSync, realpathSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
const ALLOWED = new Set(["read_file", "write_file", "edit_file"]);
function deny(reason: string) {
  console.log(JSON.stringify({ decision: "deny", reason }));
}
function inside(root: string, p: string): boolean {
  if (!root || !p) return false;
  const realRoot = realpathSync(root);
  const abs = resolve(realRoot, p);
  let cur = abs;
  const tail: string[] = [];
  while (!existsSync(cur)) {
    const parent = dirname(cur);
    if (parent === cur) break;
    tail.unshift(cur.slice(parent.length + (parent.endsWith(sep) ? 0 : 1)));
    cur = parent;
  }
  const resolved = join(existsSync(cur) ? realpathSync(cur) : cur, ...tail);
  const rel = relative(realRoot, resolved);
  if (!rel || rel.startsWith("..") || isAbsolute(rel)) return false;
  if (rel === ".agents" || rel.startsWith(".agents" + sep)) return false;
  return true;
}
try {
  const input = JSON.parse(await new Response(Bun.stdin.stream()).text());
  const name = typeof input?.toolCall?.name === "string" ? input.toolCall.name : "";
  const args = input?.toolCall?.args && typeof input.toolCall.args === "object" ? input.toolCall.args : {};
  const cwd = typeof input?.cwd === "string" ? input.cwd : "";
  const paths = Object.entries(args).filter(([k, v]) => /path|file|dir/i.test(k) && typeof v === "string").map(([, v]) => v as string);
  if (ALLOWED.has(name) && paths.length > 0 && paths.every((p) => inside(cwd, p))) console.log(JSON.stringify({ decision: "allow" }));
  else deny(\`Tool \${name || "unknown"} denied outside draft folder\`);
} catch {
  deny("Tool denied by draft hook");
}
`;

// The gate for a Photo: reading the picture in the folder, handing it to
// the image-generator subagent, and that subagent's generate_image with
// input pictures from the folder only. Nothing else runs: no shell, no
// writing, no web. Its picture lands in the conversation's artifacts, in
// the run's own HOME, and Rubric copies it back (pickPhoto).
export const AGY_PHOTO_GATE = AGY_GATE
  .replace(
    "const ALLOWED = new Set([\"read_file\", \"write_file\", \"edit_file\"]);",
    "const ALLOWED = new Set([\"read_file\", \"view_file\"]);\nconst SUBAGENT = \"image-generator\";",
  )
  .replace(
    "  if (ALLOWED.has(name) && paths.length > 0 && paths.every((p) => inside(cwd, p))) console.log(JSON.stringify({ decision: \"allow\" }));",
    [
      "  const typeName = Object.entries(args).find(([k]) => /^type_?name$/i.test(k))?.[1];",
      "  const pictures = Object.entries(args).filter(([k]) => /^image_?paths$/i.test(k)).flatMap(([, v]) => (Array.isArray(v) ? v : [v]));",
      "  const ok =",
      "    (ALLOWED.has(name) && paths.length > 0 && paths.every((p) => inside(cwd, p))) ||",
      "    (name === \"invoke_subagent\" && typeName === SUBAGENT) ||",
      "    (name === \"generate_image\" && pictures.every((p) => typeof p === \"string\" && inside(cwd, p)));",
      "  if (ok) console.log(JSON.stringify({ decision: \"allow\" }));",
    ].join("\n"),
  );

const antigravity: Tool = {
  label: "Antigravity",
  bin: "agy",
  modes: ["fast", "tools"],
  // No flag for a picture: only its read tool, inside the folder, with tools.
  images: ["tools"],
  efforts: (model) => (model ? agyEfforts.get(model) : undefined) ?? AGY_EFFORTS,
  suggested: [],
  async list() {
    const dir = await mkdtemp(join(tmpdir(), "rubric-antigravity-config-"));
    try {
      const proc = Bun.spawn(["agy", "models"], { cwd: dir, env: { ...toolEnv(), HOME: dir }, stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(20_000) });
      const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
      if (code !== 0) throw new Error("agy models failed");
      const parsed = readAntigravityModels(out);
      for (const [m, list] of parsed.efforts) agyEfforts.set(m, list);
      return parsed.models;
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  },
  listFirst: true,
  noModel: (model, listed) => (!listed || listed.includes(model) ? undefined : `antigravity has no model "${model}"; agy models lists them`),
  // An empty HOME of the draft's own keeps ~/.gemini/config (rules, skills,
  // hooks, MCP) and ~/.gemini/antigravity-cli/settings.json out while sign-in
  // still holds; in tools mode it also holds the gate script outside `work`.
  ownFolder: true,
  async prepare(own, work, mode, extra) {
    const agents = join(work, ".agents");
    await mkdir(agents, { recursive: true });
    const hooksPath = join(agents, "hooks.json");
    if (mode === "fast") {
      await Bun.write(hooksPath, JSON.stringify({
        "rubric-deny-all": {
          PreToolUse: [{
            matcher: "*",
            hooks: [{ type: "command", command: `printf '{"decision":"deny","reason":"all tools disabled"}\\n'`, timeout: 5 }],
          }],
        },
      }));
      return;
    }
    const gate = join(own, "gate.ts");
    await Bun.write(gate, extra?.photo ? AGY_PHOTO_GATE : AGY_GATE);
    await Bun.write(hooksPath, JSON.stringify({
      "rubric-allowlist": {
        PreToolUse: [{
          matcher: "*",
          hooks: [{ type: "command", command: `${JSON.stringify(process.execPath)} ${JSON.stringify(gate)}`, timeout: 5 }],
        }],
      },
    }));
    await chmod(hooksPath, 0o444);
  },
  command(d, prompt, _resume, mode, own) {
    return {
      args: [
        "agy",
        "--new-project",
        "--output-format", "stream-json",
        "--disable-slash-commands",
        "--settings", AGY_SETTINGS,
        ...(mode === "tools" ? ["--mode", "accept-edits"] : []),
        ...(d.model ? ["--model", d.model] : []),
        ...(d.effort ? ["--effort", d.effort] : []),
        "-p", mode === "fast" ? `${fastSystem(d)}\n\n${prompt}` : prompt,
      ],
      env: { ...(own ? { HOME: own } : {}) },
    };
  },
  readable(e) {
    if (e.event === "init") return e.init?.model ? `model ${e.init.model}` : undefined;
    if (e.event === "step_update") {
      const s: Event = e.step_update ?? {};
      if (s.step_type === "tool" && s.state === "DONE") return tool(s.tool_name, s.tool_info?.parameters);
      if (s.step_type === "tool" && s.state === "ERROR") {
        return `${tool(s.tool_name, s.tool_info?.parameters)}\n  refused: ${short(s.tool_info?.error?.message) ?? "refused"}`;
      }
      return undefined;
    }
    if (e.event === "result") {
      const r: Event = e.result ?? {};
      if (r.status === "ERROR" || (typeof r.error === "string" && r.error)) {
        return `the tool failed: ${short(r.error) ?? "no reason given"}`;
      }
      const u: Event = r.usage ?? {};
      return `the tool is done: ${num(u.input_tokens) + num(u.cache_read_tokens)} tokens in, ${num(u.output_tokens)} out`;
    }
    return undefined;
  },
  failure(events) {
    const r = events.findLast((e) => e.event === "result")?.result;
    if (!r) return undefined;
    if (r.status !== "ERROR" && !(typeof r.error === "string" && r.error)) return undefined;
    const said = typeof r.error === "string" ? r.error : "";
    return /not signed in|not authenticated|unauthenticated|\b401\b|login/i.test(said) ? "Antigravity is not signed in" : said || "Antigravity said it failed";
  },
  // Reports tokens and duration, no cost; ephemeral HOME keeps no session to fork.
  measure(events) {
    const r = events.findLast((e) => e.event === "result")?.result;
    if (!r) return { stats: {} };
    const u: Event = r.usage ?? {};
    const responses = events.filter((e) => e.event === "step_update" && e.step_update?.step_type === "agent_response" && e.step_update?.state === "DONE").length;
    return {
      stats: {
        turns: responses || num(r.num_turns),
        input: num(u.input_tokens) + num(u.cache_read_tokens),
        cached: num(u.cache_read_tokens),
        output: num(u.output_tokens),
        thinking: num(u.thinking_tokens),
        ...(typeof r.duration_seconds === "number" ? { apiSeconds: Math.round(r.duration_seconds * 10) / 10 } : {}),
      },
    };
  },
  reply(events) {
    const r = events.findLast((e) => e.event === "result")?.result;
    if (typeof r?.response === "string" && r.response.trim()) return r.response;
    return events
      .filter((e) => e.event === "step_update" && e.step_update?.step_type === "agent_response" && typeof e.step_update.text_delta === "string")
      .map((e) => e.step_update.text_delta as string)
      .join("");
  },
  writing(e, files) {
    if (e.event !== "step_update") return false;
    const s: Event = e.step_update ?? {};
    if (s.step_type === "user_input") return true;
    if (s.step_type === "agent_response") {
      if (typeof s.text_delta === "string") files(s.text_delta);
      return true;
    }
    return false;
  },
  ranTool(events) {
    return events.some((e) => e.event === "step_update" && e.step_update?.step_type === "tool" && e.step_update.state === "DONE");
  },
};

// ─── Pi ─────────────────────────────────────────────────────────────────────

// Pi's read/write/edit tools have no path limit, so it drafts fast only with
// --no-tools, our system prompt, and every user resource/context flag off
// (--no-mcp, --no-extensions, --no-skills, --no-prompt-templates, --no-themes,
// --no-context-files, --no-approve, --no-session, --offline, and
// --append-system-prompt "" to suppress APPEND_SYSTEM.md). Pi runs against its
// own agent folder directly so it refreshes and locks auth.json in place
// (single-use OAuth refresh tokens are never lost in a temp copy).
const PI_EFFORTS = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

// Which listed Pi models support --thinking, from `pi --list-models`.
const piThinking = new Map<string, boolean>();

export function readPiModels(out: string): { models: string[]; thinking: Map<string, boolean> } {
  const names: string[] = [];
  const thinking = new Map<string, boolean>();
  for (const raw of out.split("\n")) {
    const cols = raw.trim().split(/\s+/);
    if (cols.length < 6 || cols[0] === "provider") continue;
    if ((cols[4] !== "yes" && cols[4] !== "no") || (cols[5] !== "yes" && cols[5] !== "no")) continue;
    const id = `${cols[0]}/${cols[1]}`;
    names.push(id);
    thinking.set(id, cols[4] === "yes");
  }
  return { models: names, thinking };
}

// A provider's error as the writer should see it: the `message` of the JSON
// object it carries (from the first `{` to the last `}`), else the text unchanged.
export function providerMessage(text: string): string {
  const at = text.indexOf("{");
  const end = text.lastIndexOf("}");
  if (at < 0 || end <= at) return text;
  try {
    const body = JSON.parse(text.slice(at, end + 1));
    const said = typeof body?.message === "string" ? body.message : body?.error?.message;
    return typeof said === "string" && said ? said : text;
  } catch {
    return text;
  }
}

const pi: Tool = {
  label: "Pi",
  modes: ["fast"],
  // Named with @ on its command line, read by Pi itself before the model.
  images: ["fast"],
  efforts(model) {
    if (model && piThinking.has(model)) return piThinking.get(model) ? PI_EFFORTS : [];
    return PI_EFFORTS;
  },
  suggested: ["openai/gpt-6.1-terra", "openai/gpt-6.1-sol", "openai/gpt-6-luna"],
  async list() {
    const proc = Bun.spawn(["pi", "--offline", "--list-models"], { cwd: tmpdir(), env: toolEnv(), stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(20_000) });
    const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
    if (code !== 0) throw new Error("pi --list-models failed");
    const parsed = readPiModels(out);
    for (const [m, t] of parsed.thinking) piThinking.set(m, t);
    return parsed.models;
  },
  listFirst: true,
  // When signed out, `pi --list-models` returns no models; let `ready()` report that.
  noModel: (model, listed) => (!listed || listed.length === 0 || listed.includes(model) ? undefined : `pi has no model "${model}"; pi --list-models lists them`),
  command(d, prompt, _resume, _mode, _own, images) {
    return {
      args: [
        "pi", "-p", "--mode", "json",
        ...(images ?? []).map((p) => `@${p}`),
        "--no-session", "--no-tools", "--no-mcp", "--no-extensions",
        "--no-skills", "--no-prompt-templates", "--no-themes",
        "--no-context-files", "--no-approve", "--offline",
        "--system-prompt", fastSystem(d),
        "--append-system-prompt", "",
        ...(d.model ? ["--model", d.model] : []),
        ...(d.effort ? ["--thinking", d.effort] : []),
        "--", prompt,
      ],
      env: {},
    };
  },
  async ready(d) {
    try {
      const own = { cwd: tmpdir(), env: toolEnv(), stderr: "ignore", stdin: "ignore" } as const;
      if (d.model) {
        // Runs in the writer's own folder so any OAuth refresh is saved in place.
        const check = Bun.spawn(["pi", "auth", "check", "--model", d.model], { ...own, stdout: "ignore", signal: AbortSignal.timeout(10_000) });
        return (await check.exited) === 0 ? undefined : "Pi is not signed in";
      }
      // No model to check: --offline lists models with no network call.
      const proc = Bun.spawn(["pi", "--offline", "--list-models"], { ...own, stdout: "pipe", signal: AbortSignal.timeout(10_000) });
      const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
      return code === 0 && readPiModels(out).models.length > 0 ? undefined : "Pi is not signed in";
    } catch {
      return undefined;
    }
  },
  readable(e) {
    if (e.type === "tool_execution_start") return tool(e.toolName, e.args);
    if (e.type === "tool_execution_end" && e.isError) return `  refused: ${short(typeof e.result === "string" ? e.result : JSON.stringify(e.result))}`;
    if (e.type === "message_end" && e.message?.role === "assistant") {
      const m: Event = e.message;
      if (m.stopReason === "error") return `the tool failed: ${short(typeof m.errorMessage === "string" ? providerMessage(m.errorMessage) : undefined) ?? "no reason given"}`;
      if (m.stopReason === "stop") {
        const u: Event = m.usage ?? {};
        const cost = num(u.cost?.total);
        return `the tool is done: ${num(u.input) + num(u.cacheRead) + num(u.cacheWrite)} tokens in, ${num(u.output)} out${cost > 0 ? `, $${cost.toFixed(3)}` : ""}`;
      }
    }
    return undefined;
  },
  failure(events) {
    const m = events.findLast((e) => (e.type === "message_end" || e.type === "turn_end") && e.message?.role === "assistant" && e.message?.stopReason === "error")?.message;
    if (!m) return undefined;
    const said = typeof m.errorMessage === "string" ? m.errorMessage : "";
    return /no api key|not_ready|invalid_state|refresh_token|\b401\b|unauthorized|not logged in/i.test(said) ? "Pi is not signed in" : providerMessage(said) || "Pi said it failed";
  },
  unusable(events) {
    const m = events.findLast((e) => (e.type === "message_end" || e.type === "turn_end") && e.message?.role === "assistant" && e.message?.stopReason === "error")?.message;
    const said = typeof m?.errorMessage === "string" ? m.errorMessage : "";
    return /model_not_in_accessible_catalog|model_not_found|not supported when using/i.test(said);
  },
  measure(events) {
    const turns = events.filter((e) => e.type === "turn_end" && e.message?.role === "assistant");
    const stats: RunStats = { turns: turns.length, cost: 0, input: 0, cached: 0, output: 0, thinking: 0 };
    let ms = 0;
    for (const e of turns) {
      const m: Event = e.message;
      const u: Event = m.usage ?? {};
      stats.input! += num(u.input) + num(u.cacheRead) + num(u.cacheWrite);
      stats.cached! += num(u.cacheRead);
      stats.output! += num(u.output);
      stats.thinking! += num(u.reasoning);
      stats.cost! += num(u.cost?.total);
      ms += num(m.durationMs);
    }
    if (ms > 0) stats.apiSeconds = Math.round(ms / 100) / 10;
    const session = events.find((e) => e.type === "session" && typeof e.id === "string")?.id as string | undefined;
    return { stats, ...(session ? { session } : {}) };
  },
  reply(events) {
    const turns = events.filter((e) => e.type === "turn_end" && e.message?.role === "assistant");
    const from = turns.length ? turns : events.filter((e) => e.type === "message_end" && e.message?.role === "assistant");
    return from.flatMap((e) => content(e.message)).filter((c: Event) => c.type === "text" && typeof c.text === "string").map((c: Event) => c.text).join("\n");
  },
  writing(e, files, log) {
    if (e.type === "message_update") {
      const ev: Event = e.assistantMessageEvent ?? {};
      if (ev.type === "thinking_start") log("thinking");
      if (ev.type === "text_delta" && typeof ev.delta === "string") files(ev.delta);
      return true;
    }
    return e.type === "message_start" || e.type === "turn_end" || e.type === "agent_end";
  },
};

// ─── Every tool ─────────────────────────────────────────────────────────────

const TOOLS: Record<HarnessName, Tool> = { claude, opencode, codex, antigravity, pi };

// How a draft by this drafter is asked for: the way chosen, when its tool
// can be held to the rules that way, else the way it can.
export function modeFor(d: Pick<Drafter, "harness">, chosen: Mode): Mode {
  const can = TOOLS[d.harness].modes;
  return can.includes(chosen) ? chosen : can[0]!;
}

// Each tool's name as the writer reads it, for an editor to show as it is.
export const TOOL_NAMES = Object.fromEntries(HARNESSES.map((h) => [h, TOOLS[h].label])) as Record<HarnessName, string>;

// What `rubric/harnesses` answers: each tool, the name the writer reads, and
// its version, or null when it is not installed (`version` asks the tool).
export async function tools(version: (h: HarnessName) => Promise<string | undefined> = installed): Promise<{ name: HarnessName; label: string; version: string | null }[]> {
  return Promise.all(HARNESSES.map(async (name) => ({ name, label: TOOL_NAMES[name], version: (await version(name)) ?? null })));
}

// How hard a model can be asked to think, as its tool takes it.
export function efforts(d: Pick<Drafter, "harness" | "model">): string[] {
  return TOOLS[d.harness].efforts(d.model);
}

// Efforts from least to most, for the app's meter, which fills the chosen
// one and those under it. A name not known here keeps its place after them.
const EFFORT_ORDER = ["off", "none", "minimal", "low", "medium", "high", "xhigh", "max"];
export function ordered(list: string[]): string[] {
  const rank = (e: string) => {
    const i = EFFORT_ORDER.indexOf(e);
    return i < 0 ? EFFORT_ORDER.length : i;
  };
  return list.map((e, i) => ({ e, i })).sort((a, b) => rank(a.e) - rank(b.e) || a.i - b.i).map(({ e }) => e);
}

// Each model's efforts, by model, for a list of the tool's models: what the
// app draws for a model the moment it is chosen, with no question asked.
export function steps(harness: HarnessName, offered: string[]): Record<string, string[]> {
  return Object.fromEntries(offered.map((model) => [model, efforts({ harness, model })]));
}

// From `opencode api GET /api/model`: a list, or one under `data`, of models
// with `providerID`, `id` and `variants: [{ id }]`. Anything else is nothing.
export function readEfforts(json: string): Map<string, string[]> {
  const out = new Map<string, string[]>();
  try {
    const parsed = JSON.parse(json) as unknown;
    const list = Array.isArray(parsed) ? parsed : (parsed as { data?: unknown })?.data;
    if (!Array.isArray(list)) return out;
    for (const m of list as { providerID?: unknown; id?: unknown; variants?: unknown }[]) {
      if (typeof m?.providerID !== "string" || typeof m.id !== "string" || !Array.isArray(m.variants)) continue;
      out.set(`${m.providerID}/${m.id}`, ordered((m.variants as { id?: unknown }[]).map((v) => v?.id).filter((v): v is string => typeof v === "string")));
    }
  } catch {}
  return out;
}

// The model to offer first for a tool that has no settled default of its
// own, best first, from the bench (docs/plan.md, "Faster drafts"): the
// first of the tool's suggestions it lists.
export function suggested(harness: HarnessName, offered: string[]): string | undefined {
  return TOOLS[harness].suggested.find((m) => offered.includes(m));
}

// The drafter a fast draft runs with: the writer's, at low effort when they
// chose none and the model takes one.
export function fastDrafter(d: Drafter): Drafter {
  return d.effort || !efforts(d).includes("low") ? d : { ...d, effort: "low" };
}

// The files a draft is made of, copied back from the tool's folder.
const RESULT = ["part.yaml", "part.html", "part.css"];

// What the tool is started with: its command line and what is added to its
// environment.
export function command(d: Drafter, prompt: string, resume?: string, mode: Mode = "tools", own?: string, images?: string[]): Command {
  return TOOLS[d.harness].command(d, prompt, resume, mode, own, images);
}

// Whether a drafter's tool can be shown a picture when drafting this way.
export function seesImages(d: Pick<Drafter, "harness">, mode: Mode): boolean {
  return TOOLS[d.harness].images.includes(mode);
}

// The way a drafter is asked for a run with a picture: the way chosen when
// its tool can be shown one so, else another way it can; none when it can't.
export function imageMode(d: Pick<Drafter, "harness">, chosen: Mode): Mode | undefined {
  const t = TOOLS[d.harness];
  if (t.modes.includes(chosen) && t.images.includes(chosen)) return chosen;
  return t.modes.find((m) => t.images.includes(m));
}

// The models the tool offers, for the editor's list. Models rejected by the
// provider as unavailable for the current sign-in are dropped for this session
// only (never persisted to disk, so switching accounts or keys starts fresh).
const listed = new Map<HarnessName, Promise<string[]>>();
const unavailable = new Map<HarnessName, Set<string>>();
export async function models(harness: HarnessName): Promise<string[]> {
  let list = listed.get(harness);
  if (!list) {
    unavailable.delete(harness);
    list = TOOLS[harness].list();
    list.catch(() => listed.delete(harness));
    listed.set(harness, list);
  }
  const all = await list;
  const skip = unavailable.get(harness);
  return skip?.size ? all.filter((m) => !skip.has(m)) : all;
}

// Whether the tool is installed, and its version, for the editor's list.
export async function installed(harness: HarnessName): Promise<string | undefined> {
  const bin = TOOLS[harness].bin ?? harness;
  if (!Bun.which(bin)) return undefined;
  try {
    const proc = Bun.spawn([bin, "--version"], { env: toolEnv(), stdout: "pipe", stderr: "ignore", stdin: "ignore", signal: AbortSignal.timeout(5000) });
    const [out] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
    return out.trim().split("\n")[0] || "installed";
  } catch {
    return "installed";
  }
}

// Why the tool can't draft with this model, before a minute is spent on it.
export async function modelProblem(d: Drafter): Promise<string | undefined> {
  const t = TOOLS[d.harness];
  // The tool's list first, when it says which efforts each model takes.
  const known = t.listFirst ? await models(d.harness).catch(() => undefined) : undefined;
  if (d.effort && !efforts(d).includes(d.effort)) {
    const offered = efforts(d);
    return `${d.model ?? d.harness} has no effort "${d.effort}"${offered.length ? `; it takes ${offered.join(", ")}` : ""}`;
  }
  if (!d.model) return undefined;
  return t.noModel(d.model, known);
}

// The harness for whichever tool and model `drafter` says when a draft starts.
// Given a session (`resume`), it goes on with that conversation when the same
// tool and model draft again, in the folder it ran in; otherwise, or when the
// tool can't find it, it starts fresh. Either way the brief in the folder
// says all there is to do.
export function toolHarness(drafter: () => Drafter, limitMs = 10 * 60_000): Harness {
  // One draft keeps the drafter it started with, through its second try,
  // even if the writer chooses another meanwhile.
  const kept = new Map<string, Drafter>();
  return async (dir, prompt, signal, log = () => {}, use, resume, mode = "tools", extra) => {
    const chosen = kept.get(dir) ?? use ?? drafter();
    const d = mode === "fast" ? fastDrafter(chosen) : chosen;
    kept.set(dir, chosen);
    setTimeout(() => kept.delete(dir), limitMs * 2).unref?.();
    const t = TOOLS[d.harness];
    if (!t.modes.includes(mode)) return { error: `${t.label} drafts ${t.modes.join(" or ")} only` };
    if (extra?.images?.length && !t.images.includes(mode)) return { error: NO_IMAGES };
    if (extra?.photo && d.harness !== "antigravity") return { error: "Install Antigravity to edit photos" };
    const bin = t.bin ?? d.harness;
    if (!Bun.which(bin)) return { error: `${bin} is not installed, or not on the PATH` };
    const problem = await modelProblem(d);
    if (problem) return { error: problem };
    const notReady = await t.ready?.(d);
    if (notReady) return { error: notReady };
    await sweep(limitMs);
    const drafted = { drafter: d };
    // A fast draft is one call that stands alone: the brief has the last
    // take's files, and no conversation is kept or gone on with.
    if (mode === "fast") {
      const only = await run(d, dir, prompt, signal, log, limitMs, undefined, mode, extra);
      return { ...drafted, ...only.result, resumed: false };
    }
    // A picture's run stands alone too: each take starts from the picture.
    if (extra) {
      const only = await run(d, dir, prompt, signal, log, limitMs, undefined, mode, extra);
      return { ...drafted, ...only.result, resumed: false };
    }
    if (resume && (resume.harness !== d.harness || (resume.model ?? "") !== (d.model ?? ""))) {
      log(`the last take was drafted by ${resume.harness} with ${resume.model ?? "its default model"}, so this one starts fresh`);
      resume = undefined;
    }
    // Only a folder of ours, in the temporary folder, is made again.
    if (resume && !ownFolder(resume.cwd)) {
      log("the last take's conversation is in a folder that isn't a draft's, so this one starts fresh");
      resume = undefined;
    }
    if (resume && t.has && !(await t.has(resume.id))) {
      log(`${t.label} no longer has the last take's conversation, so this one starts fresh`);
      resume = undefined;
    }
    const first = await run(d, dir, prompt, signal, log, limitMs, resume);
    if (first.inUse) {
      log("the last take's folder is in use, so this one starts fresh");
      const fresh = await run(d, dir, prompt, signal, log, limitMs);
      return { ...drafted, ...fresh.result, resumed: false };
    }
    // The tool couldn't find the conversation: it stopped before any turn.
    // Once it has worked, a failure is the draft's, and isn't run again.
    if (first.error && resume && !first.started && !signal.aborted && !first.timedOut) {
      log(`could not go on with the last conversation (${first.error}); starting fresh`);
      const again = await run(d, dir, prompt, signal, log, limitMs);
      return { ...drafted, ...again.result, stats: sum(first.result.stats, again.result.stats), runs: 2, resumed: false };
    }
    return { ...drafted, ...first.result, resumed: resume !== undefined && !first.error };
  };
}

// A draft's own folder in the temporary folder, as the tool's runs make them.
function ownFolder(path: string): boolean {
  return dirname(path) === tmpdir() && basename(path).startsWith("rubric-draft-") && !path.split(sep).includes("..");
}

function sum(a: RunStats | undefined, b: RunStats | undefined): RunStats {
  const out: RunStats = { ...a };
  for (const [k, v] of Object.entries(b ?? {}) as [keyof RunStats, number | undefined][]) {
    if (typeof v === "number") out[k] = Math.round(((out[k] ?? 0) + v) * 1000) / 1000;
  }
  return out;
}

type Ran = { error?: string; timedOut?: boolean; started?: boolean; inUse?: boolean; result: { error?: string; stats?: RunStats; session?: Session; reply?: string } };

// One run of the tool, in a folder of its own: a new one, or the session's,
// claimed whole, so two runs never share one.
async function run(d: Drafter, dir: string, prompt: string, signal: AbortSignal, log: (line: string) => void, limitMs: number, resume?: Session, mode: Mode = "tools", extra?: RunExtra): Promise<Ran> {
  const t = TOOLS[d.harness];
  const fast = mode === "fast";
  let work: string;
  if (resume) {
    try {
      await mkdir(resume.cwd);
    } catch {
      return { inUse: true, result: {} };
    }
    work = resume.cwd;
  } else work = await mkdtemp(join(tmpdir(), "rubric-draft-"));
  let own: string | undefined;
  try {
    // A fast draft's folder stays empty: there is nothing for it to read.
    if (!fast) await cp(dir, work, { recursive: true, filter: (src) => !/(state\.json|harness\.log|draft\.log)$/.test(src) && !/(^|[\\/])\.agents([\\/]|$)/.test(src) });
    // Except the pictures it is shown, which its tool reads from there.
    else for (const f of extra?.images ?? []) await copyFile(join(dir, f), join(work, f));
    const images = (extra?.images ?? []).map((f) => join(work, f));
    if (t.ownFolder) {
      own = await mkdtemp(join(tmpdir(), `rubric-${d.harness}-config-`));
      try {
        await t.prepare?.(own, work, mode, extra);
      } catch (e) {
        // Its config couldn't be made ready: nothing ran.
        const error = `${t.label} could not start: ${(e as Error).message}`;
        return { error, result: { error } };
      }
    }
    const { args, env: added, stdin } = command(d, prompt, resume?.id, mode, own, images);
    const begun = Date.now();
    const env = toolEnv();
    // Nor a config file or folder named in the environment.
    for (const v of t.ownEnv ?? []) delete env[v];
    const stop = AbortSignal.any([signal, AbortSignal.timeout(limitMs)]);
    log(`started ${describe(d)}${resume ? ", going on with the last take's conversation" : ""}`);
    // PWD too: OpenCode takes its folder from it, not from where it starts.
    const proc = Bun.spawn(args, { cwd: work, env: { ...env, ...added, PWD: work }, stdout: "pipe", stderr: "pipe", stdin: stdin !== undefined ? new Blob([stdin]) : "ignore", signal: stop });
    const writing = fast ? progress(log) : undefined;
    const [out, err, code] = await Promise.all([
      lines(proc.stdout, (line) => {
        // The log never stops a draft: an event it can't read is left out.
        try {
          if (writing) writing(d.harness, line);
          else {
            const said = readable(d.harness, line);
            if (said) log(said);
          }
        } catch {}
      }),
      new Response(proc.stderr).text(),
      proc.exited,
    ]);
    // The command without the prompt, which is long and the same every
    // time. Each run of a draft is added, so a second try keeps the first's.
    // Nor a fast draft's reply a piece at a time: the whole of it follows.
    const shown = args.map((a) => (a.endsWith(prompt) ? "<prompt>" : a)).join(" ");
    const kept = fast ? out.split("\n").filter((l) => !l.startsWith('{"type":"stream_event"') && !l.startsWith('{"type":"message_update"') && !l.includes('"text_delta":')).join("\n") : out;
    await appendFile(join(dir, "harness.log"), `${shown}\n\n${kept}\n${err}\n`).catch(() => {});
    // Measured whatever happened: a run stopped or out of time cost too.
    const measured = measure(d.harness, out);
    const started = (measured.stats.turns ?? 0) > 0 || (measured.stats.output ?? 0) > 0;
    const fail = (error: string, timedOut = false): Ran => ({ error, timedOut, started, result: { error, stats: measured.stats } });
    if (signal.aborted) return fail("stopped");
    if (stop.aborted) return fail(`it took more than ${Math.round(limitMs / 60_000)} minutes`, true);
    const parsed = events(out);
    const said = t.failure(parsed);
    if (code !== 0 || said) {
      if (d.model && t.unusable?.(parsed)) {
        let skip = unavailable.get(d.harness);
        if (!skip) unavailable.set(d.harness, (skip = new Set()));
        skip.add(d.model);
      }
      const last = err.trim() ? err.trim().split("\n").at(-1) : out.trim().split("\n").reverse().map((l) => { try { return readable(d.harness, l); } catch { return undefined; } }).find(Boolean);
      return fail(said ?? `${d.harness} exited with ${code}${last ? `: ${last}` : ""}`);
    }
    if (fast && t.ranTool?.(parsed)) return fail(`${t.label} ran a tool`);
    if (fast) return { started, result: { stats: measured.stats, reply: replyText(d.harness, out) } };
    for (const f of extra?.files ?? RESULT) {
      if (existsSync(join(work, f))) await cp(join(work, f), join(dir, f));
      else await rm(join(dir, f), { force: true });
    }
    if (extra?.photo) {
      const made = await pickPhoto([own, work].filter((x): x is string => !!x), begun, out, extra.images ?? []);
      if (!made) return fail("Antigravity made no picture");
      await copyFile(made, join(dir, `media${extname(made).toLowerCase()}`));
    }
    const session: Session | undefined = measured.session ? { id: measured.session, harness: d.harness, ...(d.model ? { model: d.model } : {}), cwd: work } : undefined;
    return { started, result: { stats: measured.stats, ...(session ? { session } : {}) } };
  } finally {
    await rm(work, { recursive: true, force: true });
    if (own) await rm(own, { recursive: true, force: true });
  }
}

// The picture a Photo run made: the newest one written in its folders since
// it began (agy saves generate_image's to the conversation's artifacts, in
// the run's own HOME), or the one its output names, when that is there.
// Never one of the pictures it was shown.
export async function pickPhoto(folders: string[], since: number, out: string, shown: string[]): Promise<string | undefined> {
  const isPicture = (p: string) => /\.(png|jpe?g|webp)$/i.test(p);
  const named = [...out.matchAll(/saved at ([^\s"\\]+\.(?:png|jpe?g|webp))/gi)].map((m) => m[1]!);
  const within = (p: string) => folders.some((f) => p.startsWith(f + sep));
  for (const p of named.reverse()) if (within(p) && existsSync(p)) return p;
  let best: { path: string; at: number } | undefined;
  for (const f of folders) {
    const all = await readdir(f, { recursive: true, withFileTypes: true }).catch(() => []);
    for (const e of all) {
      if (!e.isFile() || !isPicture(e.name)) continue;
      const path = join(e.parentPath, e.name);
      if (path.split(sep).includes(".system_generated")) continue;
      if (shown.includes(e.name) && dirname(path) === f) continue;
      const s = await stat(path).catch(() => undefined);
      if (s && s.mtimeMs >= since - 1000 && (!best || s.mtimeMs > best.at)) best = { path, at: s.mtimeMs };
    }
  }
  return best?.path;
}

// Each line of a tool's output that is a JSON object.
function events(out: string): Event[] {
  return out.split("\n").flatMap((l) => {
    try {
      const e = JSON.parse(l) as Event;
      return e && typeof e === "object" ? [e] : [];
    } catch {
      return [];
    }
  });
}

// A line naming a file in a fast draft's reply, as the brief asks for them.
export const FILE_LINE = /^=== (part\.yaml|part\.html|part\.css)\s*$/;

// What the model replied, whole.
export function replyText(harness: HarnessName, out: string): string {
  return TOOLS[harness].reply(events(out));
}

// A fast draft's log: each file as the reply starts on it, then how the run
// ended. The reply itself is the draft, and isn't said again.
function progress(log: (line: string) => void): (harness: HarnessName, line: string) => void {
  let text = "";
  let said = 0;
  const files = (more: string) => {
    text += more;
    const lines = text.split("\n");
    // The last line may be half written.
    text = lines.pop() ?? "";
    for (const l of lines) {
      const file = FILE_LINE.exec(l)?.[1];
      if (file && said++ < 12) log(`writing ${file}`);
    }
  };
  return (harness, line) => {
    const e = JSON.parse(line) as Event;
    if (!e || typeof e !== "object") return;
    if (TOOLS[harness].writing(e, files, log)) return;
    const other = readable(harness, line);
    if (other) log(other);
  };
}

// What a run cost and its session, from the tool's own report.
export function measure(harness: HarnessName, out: string): { stats: RunStats; session?: string } {
  return TOOLS[harness].measure(events(out));
}

// Folders left by a server that stopped mid-draft (the editor quit): none
// lives longer than a draft may take, so older ones are no one's.
async function sweep(limitMs: number): Promise<void> {
  const names = await readdir(tmpdir()).catch(() => [] as string[]);
  const prefixes = ["rubric-draft-", ...HARNESSES.filter((h) => TOOLS[h].ownFolder).map((h) => `rubric-${h}-config-`)];
  await Promise.all(names.filter((n) => prefixes.some((p) => n.startsWith(p))).map(async (n) => {
    const path = join(tmpdir(), n);
    const s = await stat(path).catch(() => undefined);
    if (s && Date.now() - s.mtimeMs > limitMs + 60_000) await rm(path, { recursive: true, force: true }).catch(() => {});
  }));
}

// Reads a stream a line at a time as it comes; resolves with all of it.
async function lines(stream: ReadableStream<Uint8Array>, each: (line: string) => void): Promise<string> {
  const decoder = new TextDecoder();
  let all = "";
  let rest = "";
  for await (const chunk of stream) {
    const text = decoder.decode(chunk, { stream: true });
    all += text;
    const parts = (rest + text).split("\n");
    rest = parts.pop() ?? "";
    for (const line of parts) each(line);
  }
  if (rest) each(rest);
  return all;
}

// What a tool's event says, in a line for the draft's log, or nothing for
// the ones that say nothing to the writer. A line that isn't JSON is said
// as it is.
export function readable(harness: HarnessName, line: string): string | undefined {
  let e: Event;
  try {
    e = JSON.parse(line) as Event;
  } catch {
    return line.trim() || undefined;
  }
  if (!e || typeof e !== "object") return undefined;
  return TOOLS[harness].readable(e);
}

function short(text: unknown): string | undefined {
  if (typeof text !== "string") return undefined;
  const one = text.replace(/\s+/g, " ").trim();
  return one ? (one.length > 300 ? `${one.slice(0, 300)}…` : one) : undefined;
}

// A tool call, by what it was given: the file it read or wrote, or what it looked for.
function tool(name: unknown, input: Event | undefined): string {
  const i = input ?? {};
  // OpenCode's patch tool names its files inside the patch.
  if (typeof i.patchText === "string") {
    const files = [...i.patchText.matchAll(/^\*\*\* (Add|Update|Delete) File: (.+)$/gm)].map((m) => `${m[1]!.toLowerCase()} ${m[2]!.replace(/^.*\/rubric-draft-[^/]+\//, "")}`);
    if (files.length) return `patch: ${files.join(", ")}`;
  }
  const what = i.file_path ?? i.filePath ?? i.path ?? i.Path ?? i.pattern ?? i.query;
  const verb = String(name ?? "a tool").toLowerCase();
  return `${verb}${typeof what === "string" ? ` ${what.replace(/^.*\/rubric-draft-[^/]+\//, "")}` : ""}`;
}

export function describe(d: Drafter): string {
  return `${d.harness} with ${d.model ?? "its default model"}${d.effort ? ` at ${d.effort} effort` : ""}`;
}

// A drafter in a few words, for a menu: "sonnet, low".
export function brief(d: Drafter): string {
  return `${d.model ?? `${d.harness}'s default`}${d.effort ? `, ${d.effort}` : ""}`;
}

// A drafter in parts, for the app's note on a Draft row: the tool's mark,
// the model, and the effort as bars, as many as the model's efforts.
export interface DrafterNote { harness: HarnessName; model: string | null; effort: string | null; efforts: string[] }
export function note(d: Drafter): DrafterNote {
  return { harness: d.harness, model: d.model ?? null, effort: d.effort ?? null, efforts: efforts(d) };
}

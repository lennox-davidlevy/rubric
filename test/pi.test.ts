// Pi as a drafting tool (docs/app-tools.md, sitting 23): fast only, with
// --no-tools, our system prompt, --append-system-prompt "", and every user
// resource/context flag off, running in the writer's own agent dir so Pi
// refreshes and locks auth.json in place. A fake `pi` on the PATH records
// what it was given and prints captured output (test/fixtures/tools/), so
// nothing is spent.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseReply } from "../src/server/draft.ts";
import { efforts, FAST_SYSTEM, measure, modeFor, models, providerMessage, readable, readPiModels, replyText, steps, suggested, toolHarness, tools } from "../src/server/harness.ts";

const fixture = (name: string) => readFileSync(join(import.meta.dir, "fixtures/tools", name), "utf8");

const PART = "=== part.yaml\nname: lanterns\ndescription: Lanterns.\nchildren: true\n=== part.html\n<div class=\"part part-lanterns\">{{ .inner }}</div>\n=== part.css\n.part-lanterns { color: var(--ink); }";
const drafted = fixture("pi-reply.jsonl").trim().split("\n").map((l) => {
  const e = JSON.parse(l);
  if (e.type === "message_update" && e.assistantMessageEvent?.type === "text_delta") e.assistantMessageEvent.delta = `${PART}\n`;
  if (e.type === "message_update" && e.assistantMessageEvent?.type === "text_end") e.assistantMessageEvent.content = PART;
  if ((e.type === "message_end" || e.type === "turn_end") && e.message?.role === "assistant") e.message.content = [{ type: "text", text: PART }];
  return JSON.stringify(e);
}).join("\n");

const MODEL_TABLE = [
  "provider  model          context  max-out  thinking  images",
  "openai    gpt-4o         128K     16.4K    no        yes",
  "openai    gpt-4.1        1.0M     32.8K    no        yes",
  "openai    gpt-6-luna     272K     128K     yes       yes",
  "openai    gpt-6.1-terra  272K     128K     yes       yes",
].join("\n");

let tmp: string;
let path: string | undefined;
let prevAgentDir: string | undefined;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-pi-test-"));
  const bin = join(tmp, "bin");
  mkdirSync(bin);
  const userAgent = join(tmp, "user-pi-agent");
  mkdirSync(userAgent);
  writeFileSync(join(userAgent, "auth.json"), JSON.stringify({ openai: { type: "oauth" } }));
  writeFileSync(join(userAgent, "settings.json"), JSON.stringify({ theme: "personal" }));
  writeFileSync(join(bin, "pi"), `#!/bin/sh
if [ "$1" = "--version" ]; then echo "1.7.0"; exit 0; fi
for a in "$@"; do
  if [ "$a" = "--list-models" ]; then
    if [ -f "${tmp}/signed-out" ]; then
      echo "No models available."
      exit 0
    fi
    cat "${tmp}/models.txt"
    exit 0
  fi
  if [ "$a" = "auth" ]; then
    echo "$@" >> "${tmp}/pi.auth-calls"
    echo "own=$PI_CODING_AGENT_DIR" >> "${tmp}/pi.auth-calls"
    if [ -f "${tmp}/signed-out" ]; then
      echo "not_ready"
      exit "$(cat "${tmp}/signed-out-code" 2>/dev/null || echo 1)"
    fi
    echo "ready"
    exit 0
  fi
done
printf '%s\\n' "$@" > "${tmp}/pi.args"
env > "${tmp}/pi.env"
pwd > "${tmp}/pi.cwd"
ls -A > "${tmp}/pi.ls"
cat "${tmp}/out"
exit "$(cat "${tmp}/code" 2>/dev/null || echo 0)"
`);
  chmodSync(join(bin, "pi"), 0o755);
  writeFileSync(join(tmp, "models.txt"), MODEL_TABLE);
  path = process.env.PATH;
  prevAgentDir = process.env.PI_CODING_AGENT_DIR;
  process.env.PATH = `${bin}:${path}`;
  process.env.TYPESAFE_API_KEY = "secret-for-the-test";
  process.env.PI_CODING_AGENT_DIR = userAgent;
});

afterAll(() => {
  process.env.PATH = path;
  if (prevAgentDir === undefined) delete process.env.PI_CODING_AGENT_DIR;
  else process.env.PI_CODING_AGENT_DIR = prevAgentDir;
  delete process.env.TYPESAFE_API_KEY;
  rmSync(tmp, { recursive: true, force: true });
});

function prints(out: string, code = 0) {
  writeFileSync(join(tmp, "out"), out);
  writeFileSync(join(tmp, "code"), String(code));
  rmSync(join(tmp, "pi.args"), { force: true });
  rmSync(join(tmp, "pi.auth-calls"), { force: true });
}

function draftDir(name: string): string {
  const dir = join(tmp, "drafts", name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "brief.md"), "> lanterns\n");
  return dir;
}

const go = (model?: string, effort?: string) => toolHarness(() => ({ harness: "pi", ...(model ? { model } : {}), ...(effort ? { effort } : {}) }));

test("Pi's own output is read: the reply, tokens, cost, api time, session, and log lines", () => {
  const out = fixture("pi-reply.jsonl");
  expect(replyText("pi", out)).toBe("ok");
  const { stats, session } = measure("pi", out);
  expect(stats).toEqual({ turns: 1, cost: 0.000808, input: 379, cached: 0, output: 5, thinking: 0, apiSeconds: 1.8 });
  expect(session).toBe("01a22d75-34b2-715d-a308-9493be49c9bb");
  const said = out.trim().split("\n").map((l) => readable("pi", l)).filter(Boolean);
  expect(said.some((l) => l!.includes("379") && l!.includes("$0.001"))).toBe(true);
});

test("readPiModels parses the model table and ignores warnings", () => {
  const parsed = readPiModels(`Warning: something\n${MODEL_TABLE}\n`);
  expect(parsed.models).toEqual(["openai/gpt-4o", "openai/gpt-4.1", "openai/gpt-6-luna", "openai/gpt-6.1-terra"]);
  expect(parsed.thinking.get("openai/gpt-4.1")).toBe(false);
  expect(parsed.thinking.get("openai/gpt-6-luna")).toBe(true);
});

test("a Pi draft runs in the writer's own agent dir with every tool/resource/context flag off and --append-system-prompt empty", async () => {
  prints(drafted);
  const logged: string[] = [];
  const dir = draftDir("fast");
  const result = await go("openai/gpt-6-luna")(dir, "the whole brief", new AbortController().signal, (l) => logged.push(l), undefined, undefined, "fast");
  expect(result.error).toBeUndefined();
  expect(Object.keys(parseReply(result.reply ?? ""))).toEqual(["part.yaml", "part.html", "part.css"]);
  expect(result.stats).toMatchObject({ turns: 1, input: 379, output: 5, cost: 0.000808 });
  expect(result.session).toBeUndefined();
  expect(result.drafter).toMatchObject({ model: "openai/gpt-6-luna", effort: "low" });
  expect(logged.some((l) => l.includes("writing part.css"))).toBe(true);

  const args = readFileSync(join(tmp, "pi.args"), "utf8").trimEnd().split("\n");
  expect(args.slice(0, 3)).toEqual(["-p", "--mode", "json"]);
  for (const flag of ["--no-session", "--no-tools", "--no-mcp", "--no-extensions", "--no-skills", "--no-prompt-templates", "--no-themes", "--no-context-files", "--no-approve", "--offline"]) {
    expect(args).toContain(flag);
  }
  expect(args).not.toContain("--agent-dir");
  expect(args[args.indexOf("--system-prompt") + 1]).toContain(FAST_SYSTEM.slice(0, 40));
  expect(args[args.indexOf("--append-system-prompt") + 1]).toBe("");
  expect(args[args.indexOf("--model") + 1]).toBe("openai/gpt-6-luna");
  expect(args[args.indexOf("--thinking") + 1]).toBe("low");
  expect(args.slice(-2)).toEqual(["--", "the whole brief"]);

  // Auth check ran once in the writer's own folder; never calls print-bearer-token.
  const calls = readFileSync(join(tmp, "pi.auth-calls"), "utf8").trim().split("\n");
  expect(calls.filter((l) => l.startsWith("auth check")).length).toBe(1);
  expect(calls.some((l) => l.includes("print-bearer-token"))).toBe(false);
  expect(calls.some((l) => l.includes("--agent-dir"))).toBe(false);
  expect(calls.filter((l) => l.startsWith("own="))).toEqual([`own=${join(tmp, "user-pi-agent")}`]);

  // Empty folder outside repo, removed after; PI_CODING_AGENT_DIR kept, Jev key scrubbed.
  const cwd = readFileSync(join(tmp, "pi.cwd"), "utf8").trim();
  expect(cwd.startsWith(join(import.meta.dir, ".."))).toBe(false);
  expect(existsSync(cwd)).toBe(false);
  expect(readFileSync(join(tmp, "pi.ls"), "utf8").trim()).toBe("");
  const env = readFileSync(join(tmp, "pi.env"), "utf8");
  expect(env).not.toContain("secret-for-the-test");
  expect(env).toContain(`PI_CODING_AGENT_DIR=${join(tmp, "user-pi-agent")}`);
  expect(existsSync(join(dir, "harness.log"))).toBe(true);
});

test("a failing sign-in check (exit 1 or 2) gives an error and runs nothing", async () => {
  prints(drafted);
  writeFileSync(join(tmp, "signed-out"), "");
  writeFileSync(join(tmp, "signed-out-code"), "2");
  try {
    const out = await go("openai/gpt-6-luna")(draftDir("invalid"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
    expect(out.error).toBe("Pi is not signed in");
    expect(existsSync(join(tmp, "pi.args"))).toBe(false);
  } finally {
    rmSync(join(tmp, "signed-out"), { force: true });
    rmSync(join(tmp, "signed-out-code"), { force: true });
  }
});

test("drafting with tools is asked of Pi as a fast draft; asked with tools anyway, it runs nothing", async () => {
  expect(modeFor({ harness: "pi" }, "tools")).toBe("fast");
  expect(modeFor({ harness: "pi" }, "fast")).toBe("fast");
  prints(drafted);
  const result = await go("openai/gpt-6-luna")(draftDir("tools"), "x", new AbortController().signal);
  expect(result.error).toBeDefined();
  expect(existsSync(join(tmp, "pi.args"))).toBe(false);
});

test("an unlisted model, an effort on a non-thinking model, or Pi signed out fails before it runs", async () => {
  prints(drafted);
  const unknown = await go("openai/no-such-model")(draftDir("unknown"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(unknown.error).toContain("no-such-model");
  const noThink = await go("openai/gpt-4.1", "high")(draftDir("no-think"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(noThink.error).toContain("effort");
  writeFileSync(join(tmp, "signed-out"), "");
  try {
    const out = await go("openai/gpt-6-luna")(draftDir("signed-out"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
    expect(out.error).toBe("Pi is not signed in");
    expect(existsSync(join(tmp, "pi.args"))).toBe(false);
  } finally {
    rmSync(join(tmp, "signed-out"), { force: true });
  }
});

test("a model rejected by the provider shows one plain sentence and is dropped from this session's model list", async () => {
  expect(await models("pi")).toContain("openai/gpt-4o");
  prints(fixture("pi-no-model.jsonl").replaceAll("no-such-model-x", "gpt-4o"), 1);
  const refused = await go("openai/gpt-4o")(draftDir("error-turn"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(refused.error).toBe("The 'gpt-4o' model is not supported when using Codex with a ChatGPT account.");
  expect(refused.error).not.toContain("{");
  const line = fixture("pi-no-model.jsonl").trim().split("\n").map((l) => readable("pi", l)).find((l) => l?.startsWith("the tool failed"));
  expect(line).toContain("no-such-model-x");
  expect(line).not.toContain("{");
  // Dropped from this session's model list after failing with model_not_in_accessible_catalog.
  expect(await models("pi")).not.toContain("openai/gpt-4o");
  expect(await models("pi")).toContain("openai/gpt-6-luna");
});

test("an invalid_state or refresh_token error from Pi reads as signed out; providerMessage handles JSON with trailing text", async () => {
  const badAuth = JSON.stringify({ type: "message_end", message: { role: "assistant", stopReason: "error", errorMessage: "OAuth refresh failed: invalid_state" } });
  prints(badAuth, 1);
  const out = await go()(draftDir("invalid-state"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(out.error).toBe("Pi is not signed in");
  expect(providerMessage('API error (400): {"error":{"message":"bad model"}} (req_1)')).toBe("bad model");
  expect(providerMessage("connection reset by peer")).toBe("connection reset by peer");
  expect(providerMessage("odd {not json")).toBe("odd {not json");
});

test("rubric/harnesses and rubric/drafter offer Pi: version, models, per-model thinking efforts, and suggested model", async () => {
  const listed = await tools();
  expect(listed.find((t) => t.name === "pi")).toEqual({ name: "pi", label: "Pi", version: "1.7.0" });
  const offered = await models("pi");
  expect(offered).toEqual(["openai/gpt-4.1", "openai/gpt-6-luna", "openai/gpt-6.1-terra"]);
  expect(efforts({ harness: "pi", model: "openai/gpt-4.1" })).toEqual([]);
  expect(efforts({ harness: "pi", model: "openai/gpt-6-luna" })).toEqual(["off", "minimal", "low", "medium", "high", "xhigh", "max"]);
  expect(steps("pi", offered)["openai/gpt-4.1"]).toEqual([]);
  expect(suggested("pi", offered)).toBe("openai/gpt-6.1-terra");
});

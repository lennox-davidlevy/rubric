// Antigravity as a drafting tool (docs/app-tools.md, sitting 23): binary `agy`,
// fast mode (PreToolUse hook denying all tools) and tools mode (PreToolUse
// allowlist hook allowing only read_file, write_file and edit_file strictly
// inside cwd and outside .agents/), with an empty per-run HOME keeping
// ~/.gemini/config out. A fake `agy` on the PATH records what it was given and
// prints captured output (test/fixtures/tools/), so nothing is spent.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseReply } from "../src/server/draft.ts";
import { efforts, FAST_SYSTEM, measure, modeFor, models, readable, readAntigravityModels, replyText, steps, suggested, toolHarness, tools } from "../src/server/harness.ts";

const fixture = (name: string) => readFileSync(join(import.meta.dir, "fixtures/tools", name), "utf8");

const PART = "=== part.yaml\nname: lanterns\ndescription: Lanterns.\nchildren: true\n=== part.html\n<div class=\"part part-lanterns\">{{ .inner }}</div>\n=== part.css\n.part-lanterns { color: var(--ink); }";
const drafted = fixture("antigravity-reply.jsonl").trim().split("\n").map((l) => {
  const e = JSON.parse(l);
  if (e.event === "step_update" && e.step_update?.step_type === "agent_response" && e.step_update.state === "ACTIVE") e.step_update.text_delta = `${PART}\n`;
  if (e.event === "result" && e.result) e.result.response = `${PART}\n`;
  return JSON.stringify(e);
}).join("\n");

const MODEL_OUTPUT = [
  "\r⠋ Fetching available models...\rgemini-4-neon-high             Gemini 4 Neon (High)",
  "gemini-4-neon-xhigh            Gemini 4 Neon (XHigh)",
  "gemini-4-neon-low              Gemini 4 Neon (Low)",
  "gemini-3.8-flash-high          Gemini 3.8 Flash (High)",
  "gemini-3.8-flash-medium        Gemini 3.8 Flash (Medium)",
  "gemini-3.8-flash-low           Gemini 3.8 Flash (Low)",
  "gemini-pro-orchestrator        Orchestrator (Carbon)",
  "gpt-oss-120b-medium            GPT-OSS 120B (Medium)",
].join("\n");

let tmp: string;
let path: string | undefined;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-agy-test-"));
  const bin = join(tmp, "bin");
  mkdirSync(bin);
  writeFileSync(join(tmp, "models.txt"), MODEL_OUTPUT);
  writeFileSync(join(bin, "agy"), `#!/bin/sh
if [ "$1" = "--version" ]; then echo "1.5.20"; exit 0; fi
if [ "$1" = "models" ]; then cat "${tmp}/models.txt"; exit 0; fi
printf '%s\\n' "$@" > "${tmp}/agy.args"
env > "${tmp}/agy.env"
pwd > "${tmp}/agy.cwd"
ls -A > "${tmp}/agy.ls"
if [ -f ".agents/hooks.json" ]; then cp ".agents/hooks.json" "${tmp}/agy.hooks.json"; fi
if [ -f "${tmp}/write-files" ]; then
  printf 'name: lanterns\\ndescription: Lanterns.\\nchildren: true\\n' > part.yaml
  printf '<div class="part part-lanterns">{{ .inner }}</div>\\n' > part.html
  printf '.part-lanterns { color: var(--ink); }\\n' > part.css
  printf 'stray\\n' > notes.txt
fi
if [ -f "${tmp}/run-gate" ]; then
  cp "${tmp}/agy.hooks.json" "${tmp}/agy.gate-hooks.json"
  cat "${tmp}/gate-cases.jsonl" | while IFS= read -r line; do
    cmd=$(${JSON.stringify(process.execPath)} -e 'const h=JSON.parse(require("fs").readFileSync(".agents/hooks.json","utf8")); const first=Object.values(h)[0].PreToolUse[0].hooks[0].command; console.log(first);')
    printf '%s' "$line" | sed "s|__CWD__|$(pwd)|g" | sh -c "$cmd" >> "${tmp}/gate-results.jsonl"
  done
fi
cat "${tmp}/out"
exit "$(cat "${tmp}/code" 2>/dev/null || echo 0)"
`);
  chmodSync(join(bin, "agy"), 0o755);
  path = process.env.PATH;
  process.env.PATH = `${bin}:${path}`;
  process.env.TYPESAFE_API_KEY = "secret-for-the-test";
});

afterAll(() => {
  process.env.PATH = path;
  delete process.env.TYPESAFE_API_KEY;
  rmSync(tmp, { recursive: true, force: true });
});

function prints(out: string, code = 0) {
  writeFileSync(join(tmp, "out"), out);
  writeFileSync(join(tmp, "code"), String(code));
  rmSync(join(tmp, "agy.args"), { force: true });
}

function draftDir(name: string): string {
  const dir = join(tmp, "drafts", name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "brief.md"), "> lanterns\n");
  return dir;
}

const go = (model?: string, effort?: string) => toolHarness(() => ({ harness: "antigravity", ...(model ? { model } : {}), ...(effort ? { effort } : {}) }));

test("Antigravity's own output is read: reply, tokens, duration, no cost, no session, and tool log lines", () => {
  const reply = fixture("antigravity-reply.jsonl");
  expect(replyText("antigravity", reply)).toBe("ok.\n");
  const m1 = measure("antigravity", reply);
  expect(m1.stats).toEqual({ turns: 1, input: 10021, cached: 0, output: 2, thinking: 0, apiSeconds: 2.4 });
  expect(m1.stats.cost).toBeUndefined();
  expect(m1.session).toBeUndefined();

  const held = fixture("antigravity-held.jsonl");
  const m2 = measure("antigravity", held);
  expect(m2.stats).toEqual({ turns: 6, input: 69482, cached: 47255, output: 164, thinking: 0, apiSeconds: 30.6 });
  const said = held.trim().split("\n").map((l) => readable("antigravity", l)).filter(Boolean);
  expect(said.some((l) => l!.includes("read_file") && l!.includes("brief.txt"))).toBe(true);
  expect(said.some((l) => l!.includes("refused:"))).toBe(true);
  expect(said.some((l) => l!.includes("69482"))).toBe(true);
});

test("readAntigravityModels strips spinner prefixes and groups effort suffixes per base model", () => {
  const parsed = readAntigravityModels(MODEL_OUTPUT);
  expect(parsed.models).toEqual(["gemini-4-neon", "gemini-3.8-flash", "gemini-pro-orchestrator", "gpt-oss-120b"]);
  expect(parsed.efforts.get("gemini-4-neon")).toEqual(["low", "high", "xhigh"]);
  expect(parsed.efforts.get("gemini-3.8-flash")).toEqual(["low", "medium", "high"]);
  expect(parsed.efforts.get("gemini-pro-orchestrator")).toEqual([]);
  expect(parsed.efforts.get("gpt-oss-120b")).toEqual(["medium"]);
});

test("an Antigravity fast draft runs agy with a deny-all PreToolUse hook, isolated HOME, and our instructions", async () => {
  prints(drafted);
  const logged: string[] = [];
  const result = await go("gemini-3.8-flash")(draftDir("fast"), "the whole brief", new AbortController().signal, (l) => logged.push(l), undefined, undefined, "fast");
  expect(result.error).toBeUndefined();
  expect(Object.keys(parseReply(result.reply ?? ""))).toEqual(["part.yaml", "part.html", "part.css"]);
  expect(result.drafter).toMatchObject({ model: "gemini-3.8-flash", effort: "low" });
  expect(result.session).toBeUndefined();
  expect(logged.some((l) => l.includes("writing part.css"))).toBe(true);

  const args = readFileSync(join(tmp, "agy.args"), "utf8").trimEnd().split("\n");
  expect(args).toContain("--new-project");
  expect(args[args.indexOf("--output-format") + 1]).toBe("stream-json");
  expect(args).toContain("--disable-slash-commands");
  expect(args).not.toContain("--mode");
  expect(args[args.indexOf("--model") + 1]).toBe("gemini-3.8-flash");
  expect(args[args.indexOf("--effort") + 1]).toBe("low");
  const settings = JSON.parse(args[args.indexOf("--settings") + 1]!);
  expect(settings.permissions.deny).toEqual(expect.arrayContaining(["command(*)", "read_url(*)", "execute_url(*)", "mcp(*)"]));
  const promptArg = args.slice(args.indexOf("-p") + 1).join("\n");
  expect(promptArg).toContain(FAST_SYSTEM.slice(0, 40));
  expect(promptArg).toContain("the whole brief");

  // Hook denies every tool (*), and executing its command outputs decision: deny.
  const hooks = JSON.parse(readFileSync(join(tmp, "agy.hooks.json"), "utf8"));
  const hookEntry = hooks["rubric-deny-all"].PreToolUse[0];
  expect(hookEntry.matcher).toBe("*");
  const proc = Bun.spawnSync(["sh", "-c", hookEntry.hooks[0].command]);
  expect(JSON.parse(proc.stdout.toString())).toMatchObject({ decision: "deny" });

  // Isolated HOME and cwd outside repo, both removed after; no Jev key.
  const cwd = readFileSync(join(tmp, "agy.cwd"), "utf8").trim();
  expect(cwd.startsWith(join(import.meta.dir, ".."))).toBe(false);
  expect(existsSync(cwd)).toBe(false);
  const env = readFileSync(join(tmp, "agy.env"), "utf8");
  expect(env).not.toContain("secret-for-the-test");
  const home = /^HOME=(.*)$/m.exec(env)?.[1];
  expect(home).toBeDefined();
  expect(home!.startsWith(join(tmpdir(), "rubric-antigravity-config-"))).toBe(true);
  expect(existsSync(home!)).toBe(false);
});

test("an Antigravity fast draft that ran a tool fails, a refused call does not", async () => {
  prints(fixture("antigravity-held.jsonl"));
  const ran = await go("gemini-3.8-flash")(draftDir("fast-ran-tool"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(ran.error).toBeDefined();
  expect(ran.error).toMatch(/tool/);
  expect(ran.reply).toBeUndefined();

  const refused = fixture("antigravity-held.jsonl").trim().split("\n").filter((l) => !/"step_type":"tool"[^\n]*"state":"DONE"|"state":"DONE"[^\n]*"step_type":"tool"/.test(l)).join("\n");
  expect(tools_done(refused)).toBe(0);
  prints(refused);
  const held = await go("gemini-3.8-flash")(draftDir("fast-refused"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(held.error).toBeUndefined();
});

const tools_done = (jsonl: string) => jsonl.split("\n").map((l) => JSON.parse(l)).filter((e) => e.event === "step_update" && e.step_update?.step_type === "tool" && e.step_update.state === "DONE").length;

test("an Antigravity tools draft passes --mode accept-edits, copies part files back, and its allowlist gate holds every tool to cwd excluding .agents", async () => {
  expect(modeFor({ harness: "antigravity" }, "tools")).toBe("tools");
  expect(modeFor({ harness: "antigravity" }, "fast")).toBe("fast");
  const dir = draftDir("tools");
  // Add a symlink inside the draft dir pointing outside, to prove the gate blocks symlink escapes too.
  symlinkSync("/etc/hostname", join(dir, "escape-link"));
  writeFileSync(join(tmp, "write-files"), "");
  writeFileSync(join(tmp, "run-gate"), "");
  rmSync(join(tmp, "gate-results.jsonl"), { force: true });
  writeFileSync(join(tmp, "gate-cases.jsonl"), [
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "read_file", args: { Path: "__CWD__/brief.md" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "write_file", args: { Path: "__CWD__/part.css" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "edit_file", args: { Path: "__CWD__/part.html" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "search_web", args: { query: "rubric" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "run_command", args: { CommandLine: "echo hi" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "invoke_subagent", args: { TypeName: "research" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "run_workflow", args: { Script: "pass" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "schedule", args: { DurationSeconds: 60 } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "read_file", args: { Path: "/etc/hostname" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "write_file", args: { Path: "__CWD__/../escape.txt" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "write_file", args: { Path: "__CWD__/.agents/hooks.json" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "read_file", args: { Path: "__CWD__/escape-link" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "read_file", args: { Path: "__CWD__/brief.md", AbsolutePath: "/etc/hostname" } } }),
    JSON.stringify({ cwd: "__CWD__", toolCall: { name: "read_file", args: {} } }),
  ].join("\n") + "\n");
  prints(fixture("antigravity-held.jsonl"));
  try {
    const result = await go("gemini-3.8-flash", "low")(dir, "Read brief.md", new AbortController().signal, () => {}, undefined, undefined, "tools");
    expect(result.error).toBeUndefined();
    const args = readFileSync(join(tmp, "agy.args"), "utf8").trimEnd().split("\n");
    expect(args[args.indexOf("--mode") + 1]).toBe("accept-edits");
    expect(readFileSync(join(dir, "part.yaml"), "utf8")).toContain("name: lanterns");
    expect(existsSync(join(dir, "notes.txt"))).toBe(false);

    const decisions = readFileSync(join(tmp, "gate-results.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l).decision);
    expect(decisions).toEqual([
      "allow", "allow", "allow",
      "deny", "deny", "deny", "deny", "deny",
      "deny", "deny", "deny", "deny",
      "deny", "deny",
    ]);
  } finally {
    rmSync(join(tmp, "write-files"), { force: true });
    rmSync(join(tmp, "run-gate"), { force: true });
  }
});

test("an unlisted model, an unsupported effort, or an error result from Antigravity fails cleanly", async () => {
  prints(drafted);
  const unknown = await go("no-such-model")(draftDir("unknown"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(unknown.error).toContain("no-such-model");
  expect(existsSync(join(tmp, "agy.args"))).toBe(false);

  const badEffort = await go("gpt-oss-120b", "low")(draftDir("bad-effort"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(badEffort.error).toContain("effort");
  expect(existsSync(join(tmp, "agy.args"))).toBe(false);

  prints(fixture("antigravity-no-model.jsonl"), 1);
  const failed = await go()(draftDir("error-result"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(failed.error).toContain("no-such-model-x");
});

test("rubric/harnesses and rubric/drafter offer Antigravity under its label and agy binary", async () => {
  const listed = await tools();
  expect(listed.find((t) => t.name === "antigravity")).toEqual({ name: "antigravity", label: "Antigravity", version: "1.5.20" });
  const offered = await models("antigravity");
  expect(offered).toEqual(["gemini-4-neon", "gemini-3.8-flash", "gemini-pro-orchestrator", "gpt-oss-120b"]);
  expect(efforts({ harness: "antigravity", model: "gemini-4-neon" })).toEqual(["low", "high", "xhigh"]);
  expect(steps("antigravity", offered)["gpt-oss-120b"]).toEqual(["medium"]);
  expect(suggested("antigravity", offered)).toBeUndefined();
});

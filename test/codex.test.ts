// Codex as a drafting tool (docs/app-tools.md, sitting 22): fast only, with
// every tool off. A fake `codex` on the PATH records what it was given and
// prints a run captured from the real one (test/fixtures/tools/), so nothing
// is spent.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { parseReply } from "../src/server/draft.ts";
import { efforts, FAST_SYSTEM, measure, modeFor, models, readable, replyText, steps, suggested, toolHarness, tools } from "../src/server/harness.ts";

const fixture = (name: string) => readFileSync(join(import.meta.dir, "fixtures/tools", name), "utf8");

// The captured fast run, its reply made a whole part.
const PART = "=== part.yaml\nname: lanterns\ndescription: Lanterns.\nchildren: true\n=== part.html\n<div class=\"part part-lanterns\">{{ .inner }}</div>\n=== part.css\n.part-lanterns { color: var(--ink); }";
const drafted = fixture("codex-fast.jsonl").trim().split("\n").map((l) => {
  const e = JSON.parse(l);
  if (e.item?.type === "agent_message") e.item.text = PART;
  return JSON.stringify(e);
}).join("\n");

let tmp: string;
let path: string | undefined;

beforeAll(() => {
  tmp = mkdtempSync(join(tmpdir(), "rubric-codex-test-"));
  const bin = join(tmp, "bin");
  mkdirSync(bin);
  writeFileSync(join(tmp, "catalog.json"), JSON.stringify({ models: [
    { slug: "gpt-6-luna", visibility: "list", supported_reasoning_levels: [{ effort: "medium" }, { effort: "low" }, { effort: "max" }], apply_patch_tool_type: "freeform", tool_mode: "code_mode_only", experimental_supported_tools: ["clock"], multi_agent_version: "v2", supports_search_tool: true },
    { slug: "gpt-6.1-terra", visibility: "list", supported_reasoning_levels: [{ effort: "low" }, { effort: "high" }] },
    { slug: "gpt-reserve", visibility: "hide" },
  ] }));
  writeFileSync(join(bin, "codex"), `#!/bin/sh
case "$1" in
  --version) echo "codex-cli 0.172.0"; exit 0;;
  debug) cat "${tmp}/catalog.json"; exit 0;;
  login) if [ -f "${tmp}/signed-out" ]; then echo "Not logged in"; exit 1; fi; echo "Logged in"; exit 0;;
esac
printf '%s\\n' "$@" > "${tmp}/codex.args"
env > "${tmp}/codex.env"
pwd > "${tmp}/codex.cwd"
ls -A > "${tmp}/codex.ls"
for a in "$@"; do case "$a" in model_catalog_json=*) f="\${a#model_catalog_json=}"; f="\${f#\\"}"; f="\${f%\\"}"; cp "$f" "${tmp}/codex.catalog"; echo "$f" > "${tmp}/codex.catalog-path";; esac; done
cat "${tmp}/out"
exit "$(cat "${tmp}/code" 2>/dev/null || echo 0)"
`);
  chmodSync(join(bin, "codex"), 0o755);
  path = process.env.PATH;
  process.env.PATH = `${bin}:${path}`;
  process.env.TYPESAFE_API_KEY = "secret-for-the-test";
  // A Codex folder of the test's own, whatever is in the machine's.
  mkdirSync(join(tmp, "empty-home"));
  process.env.CODEX_HOME = join(tmp, "empty-home");
});

afterAll(() => {
  process.env.PATH = path;
  delete process.env.TYPESAFE_API_KEY;
  delete process.env.CODEX_HOME;
  rmSync(tmp, { recursive: true, force: true });
});

// What the fake prints next, and how it exits.
function prints(out: string, code = 0) {
  writeFileSync(join(tmp, "out"), out);
  writeFileSync(join(tmp, "code"), String(code));
  rmSync(join(tmp, "codex.args"), { force: true });
}

function draftDir(name: string): string {
  const dir = join(tmp, "drafts", name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "brief.md"), "> lanterns\n");
  return dir;
}

const go = (model?: string) => toolHarness(() => ({ harness: "codex", ...(model ? { model } : {}) }));

test("Codex's own output is read: the reply, a log line an event, its tokens, and no cost it doesn't report", () => {
  const out = fixture("codex-fast.jsonl");
  expect(parseReply(replyText("codex", out))["part.yaml"]).toContain("name: probe");
  const { stats, session } = measure("codex", out);
  expect(stats).toEqual({ turns: 1, input: 199, cached: 0, output: 13, thinking: 0 });
  expect(stats.cost).toBeUndefined();
  expect(session).toBe(JSON.parse(out.split("\n")[0]!).thread_id);
  const said = out.trim().split("\n").map((l) => readable("codex", l)).filter(Boolean);
  expect(said.some((l) => l!.includes("199"))).toBe(true);
});

test("a Codex draft is one call with every tool off, our instructions, and nothing in its empty folder; the files come back in the reply", async () => {
  prints(drafted);
  const logged: string[] = [];
  const result = await go("gpt-6-luna")(draftDir("fast"), "the whole brief", new AbortController().signal, (l) => logged.push(l), undefined, undefined, "fast");
  expect(result.error).toBeUndefined();
  expect(Object.keys(parseReply(result.reply ?? ""))).toEqual(["part.yaml", "part.html", "part.css"]);
  expect(result.stats).toMatchObject({ turns: 1, input: 199, output: 13 });
  expect(result.stats?.cost).toBeUndefined();
  expect(result.session).toBeUndefined();
  // Low effort, the writer having chosen none.
  expect(result.drafter).toMatchObject({ model: "gpt-6-luna", effort: "low" });
  expect(logged.some((l) => l.includes("part.css"))).toBe(true);

  const args = readFileSync(join(tmp, "codex.args"), "utf8").trimEnd().split("\n");
  expect(args.slice(0, 2)).toEqual(["exec", "--json"]);
  for (const flag of ["--ephemeral", "--ignore-user-config", "--ignore-rules", "--skip-git-repo-check"]) expect(args).toContain(flag);
  expect(args[args.indexOf("-s") + 1]).toBe("read-only");
  const disabled = args.flatMap((a, i) => (args[i - 1] === "--disable" ? [a] : []));
  for (const f of ["shell_tool", "unified_exec", "apps", "plugins", "multi_agent", "browser_use", "computer_use", "hooks"]) expect(disabled).toContain(f);
  const set = args.flatMap((a, i) => (args[i - 1] === "-c" ? [a] : []));
  expect(set).toContain('web_search="disabled"');
  expect(set).toContain('model_reasoning_effort="low"');
  expect(set.some((c) => c.startsWith("instructions=") && c.includes(FAST_SYSTEM.slice(0, 40)))).toBe(true);
  expect(args[args.indexOf("-m") + 1]).toBe("gpt-6-luna");
  expect(args.slice(-2)).toEqual(["--", "the whole brief"]);

  // The catalog it ran with gives no model a tool, and is gone with the run.
  const catalog = JSON.parse(readFileSync(join(tmp, "codex.catalog"), "utf8")) as { models: Record<string, unknown>[] };
  expect(catalog.models.map((m) => m.slug)).toEqual(["gpt-6-luna", "gpt-6.1-terra", "gpt-reserve"]);
  for (const m of catalog.models) expect([m.apply_patch_tool_type, m.tool_mode, m.multi_agent_version, m.supports_search_tool, m.experimental_supported_tools]).toEqual([null, null, null, false, []]);
  expect(existsSync(dirname(readFileSync(join(tmp, "codex.catalog-path"), "utf8").trim()))).toBe(false);

  // An empty folder of its own, outside the repository, gone after; no Jev key.
  const cwd = readFileSync(join(tmp, "codex.cwd"), "utf8").trim();
  expect(cwd.startsWith(join(import.meta.dir, ".."))).toBe(false);
  expect(existsSync(cwd)).toBe(false);
  expect(readFileSync(join(tmp, "codex.ls"), "utf8").trim()).toBe("");
  expect(readFileSync(join(tmp, "codex.env"), "utf8")).not.toContain("secret-for-the-test");
});

test("drafting with tools is asked of Codex as a fast draft; asked with tools anyway, it runs nothing", async () => {
  expect(modeFor({ harness: "codex" }, "tools")).toBe("fast");
  expect(modeFor({ harness: "codex" }, "fast")).toBe("fast");
  expect(modeFor({ harness: "claude" }, "tools")).toBe("tools");
  prints(drafted);
  const result = await go("gpt-6-luna")(draftDir("tools"), "x", new AbortController().signal);
  expect(result.error).toBeDefined();
  expect(existsSync(join(tmp, "codex.args"))).toBe(false);
});

test("a model Codex doesn't list or Codex signed out fails before it runs; a personal AGENTS.md is allowed", async () => {
  prints(drafted);
  const unknown = await go("gpt-nope")(draftDir("unknown"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(unknown.error).toContain("gpt-nope");
  writeFileSync(join(tmp, "signed-out"), "");
  try {
    const out = await go("gpt-6-luna")(draftDir("signed-out"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
    expect(out.error).toBeDefined();
    expect(existsSync(join(tmp, "codex.args"))).toBe(false);
  } finally {
    rmSync(join(tmp, "signed-out"), { force: true });
  }
  // A personal AGENTS.md in CODEX_HOME is allowed: Codex drafts fast only, with no tools.
  const home = join(tmp, "codex-home");
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, "AGENTS.md"), "the writer's own instructions\n");
  process.env.CODEX_HOME = home;
  try {
    const out = await go("gpt-6-luna")(draftDir("agents-md"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
    expect(out.error).toBeUndefined();
    expect(existsSync(join(tmp, "codex.args"))).toBe(true);
  } finally {
    process.env.CODEX_HOME = join(tmp, "empty-home");
  }
});

test("a turn Codex failed fails the draft, with its reason; one refused for its sign-in reads as signed out", async () => {
  prints(fixture("codex-no-model.jsonl"), 1);
  const refused = await go()(draftDir("turn-failed"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  expect(refused.error).toContain("no-such-model-x");
  prints(fixture("codex-signed-out.jsonl"), 1);
  const turn = await go()(draftDir("turn-401"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
  writeFileSync(join(tmp, "signed-out"), "");
  try {
    const before = await go()(draftDir("login-status"), "x", new AbortController().signal, () => {}, undefined, undefined, "fast");
    expect(turn.error).toBe(before.error!);
  } finally {
    rmSync(join(tmp, "signed-out"), { force: true });
  }
});

test("rubric/harnesses and rubric/drafter offer Codex: its version, its listed models, each model's efforts least first, and the measured model first", async () => {
  const listed = await tools();
  expect(listed.find((t) => t.name === "codex")).toEqual({ name: "codex", label: "Codex", version: "codex-cli 0.172.0" });
  const offered = await models("codex");
  expect(offered).toEqual(["gpt-6-luna", "gpt-6.1-terra"]);
  expect(efforts({ harness: "codex", model: "gpt-6-luna" })).toEqual(["low", "medium", "max"]);
  expect(steps("codex", offered)["gpt-6.1-terra"]).toEqual(["low", "high"]);
  expect(suggested("codex", offered)).toBe("gpt-6.1-terra");
});

# More drafting tools: Codex, Antigravity, Pi

Roadmap step 3 ([roadmap.md](roadmap.md)). Planned 2026-11-30. A writer with any one of five tools can draft a part: Claude Code and OpenCode, which work today, and Codex, Antigravity and Pi. Server work first, so each sitting gets a full review; built in David's Opus session.

## What is known, checked 2026-11-30

- Everything a tool is lives in `src/server/harness.ts` (706 lines), as branches on the tool's name in about a dozen functions: `HARNESSES`, `TOOL_NAMES`, `efforts`, `steps`, `suggested`, `command` (its command line and environment, for a draft with tools and for a fast draft with none), `models`, `installed`, `modelProblem`, `run`, `replyText`, `measure` (time, tokens, cost, the session's id), `readable` (a line of its output as a line of the draft's log), `failure`.
- What a tool must be held to (the file's first lines): its own folder outside any repository, no project's instructions or settings, reading and writing in that folder only, no shell, no web, no MCP servers, no Jev key in its environment. A reroll resumes a copy of the earlier conversation.
- The app takes the list from `rubric/harnesses` (name, label, version or null) and a tool's models and efforts from `rubric/drafter`. It knows two tools by name (`Tool::known`, `app/src/draft.rs:423`) and draws a mark for each (Simple Icons).
- On this machine: `codex` 0.172.0, `agy` 1.5.20 (Antigravity), `pi` 1.7.0, all through mise. Pi has no provider signed in.
- From each tool's `--help`, not yet run:

| | Codex | Antigravity | Pi |
|---|---|---|---|
| Headless | `codex exec [PROMPT]` | `agy -p` | `pi -p` |
| Model | `-m` | `--model`; `agy models` lists | `--model provider/id`; `--list-models` |
| Effort | a config value (`-c`), to find | `--effort low…max` | `--thinking off…max` |
| Output as events | to find (`--json`) | `--output-format stream-json` | `--mode json` |
| Held to its folder | `-s` sandbox modes | `--sandbox`, `--mode`, `--settings` | `--tools` allowlist, `--no-mcp`, `--no-extensions`, `--no-skills`, `--no-context-files` |
| No tools at all (fast) | to find | to find | `--no-tools` |
| Resume a copy | `exec fork <id>` | `--conversation <id>` (a copy: to find) | `--fork <id>`, `--session-dir` |
| Own config kept out | `-c`, `--profile`, `CODEX_HOME` | `--settings`, `--new-project` | `--agent-dir` (auth lives there: to find) |
| Cost reported | to find | to find | to find |

## Decisions, made here (David may overrule any)

| What | Decision | Why |
|---|---|---|
| The order | Codex, then Antigravity, then Pi | Most likely installed first; Pi needs a sign-in before it can be tried |
| The shape | Before a third tool goes in, each tool becomes one record (name, label, command, models, efforts, how its output is read) and the branches on a name go | Five tools as branches in twelve functions cannot be reviewed |
| A tool that cannot be held to its folder with no shell and no web | Not added; reported with what it lacks | The rule is why a draft is safe to run unattended |
| A tool with no fast mode (no way to turn every tool off) | Added with tools only; Settings' fast choice does not show for it | A slower draft is still a draft |
| A tool that reports no cost | The draft shows time and no cost, as OpenCode on a plan does today | Nothing is invented |
| The default drafter | Unchanged: Claude Code, opus, low | Measured in the bench; another default needs its own bench run |
| Marks | Simple Icons where one exists (OpenAI for Codex, Google or Antigravity's own); else the tool's first letter in the mark's box | The chooser's rule from sitting 12 |
| Money (David, 2026-11-30: fine, with efficient models) | For each tool the builder may make at most three real runs on its cheapest model and lowest effort: two small prompts to learn its output, one draft through the server. Counted and reported. Nothing with `scripts/bench.ts` | A tool's output cannot be read from its help |

## Sitting 22: one record a tool, and Codex

Find out first, each reported before it is built on:
1. For Codex, Antigravity and Pi: every "to find" in the table, by running the tool with a small prompt in an empty temp folder outside the repository. For each: the exact command line that holds it to that folder with no shell, web or MCP; what its event output looks like (keep two captured runs as fixtures under `test/fixtures/`, with nothing private in them); whether a conversation can be resumed as a copy; whether it reports tokens and cost; how it fails when not signed in, and with an unknown model.
2. Whether anything in the app or the Neovim plugin names the two tools outside the server's answers (`Tool::known`, the marks, `editors/nvim/`).

Build:
3. The record: `harness.ts` reshaped so each tool is one entry, with no change in what Claude Code and OpenCode do. Every existing test passes unchanged; that is the proof.
4. Codex as the third entry: installed and version, models, efforts, the command for a draft with tools and for a fast draft if it can have one, its output read into the log, the reply, the stats and the session, its failures said in the app's words.
5. The app: Codex in the list with its mark, shown as not installed when it is missing; nothing else in the chooser changes.
6. Tests from the fixtures: the log lines, the reply's files, the stats, a failure; the command line for each mode; `rubric/harnesses` and `rubric/drafter` for the new tool.

Checks: `bun run typecheck`, `bun test`, `bun run test:slow`, `cargo test` in `app/`. The one draft through the server is the last step. Stop when it runs; write no rows or records; do not commit.

## Sitting 23: Antigravity and Pi

The same steps 4 to 6 for each, from sitting 22's find-outs. Pi waits on David signing a provider in (`pi auth`); if he has not, it is built from the fixtures a failed run gives and marked not seen.

## Rules for these sittings

Those of `docs/app-shell.md`, "Rules for every sitting", and: never read `.env`; a tool is run only in a temp folder outside the repository, never in it; the app is started with `--stub` except for the one draft a tool; nothing is installed or signed in by a session; a tool's own config and sign-in on this machine are read by the tool, never printed.

## Sitting 22, as built (2026-11-30)

- **The record.** `src/server/harness.ts` holds one record a tool (`TOOLS`); no function branches on a name. Every test that existed passed before Codex went in. `modeFor(drafter, chosen)` gives the way a tool can draft when it cannot draft the way chosen.
- **Codex** drafts fast only: `codex exec --json`, every tool feature off, the writer's config ignored, its own instructions replaced by ours, a copy of its model catalog with each model's tools removed, in an empty folder of its own. Models and efforts come from `codex debug models`. It reports tokens and no cost. It suggests `gpt-6.1-terra`. Before a run it says `Codex is not signed in`, or names a model it does not list, or refuses when `$CODEX_HOME/AGENTS.md` exists, which Codex reads whatever it is told.
- **A real draft through the server:** `gpt-6-luna`, low, 8,644 tokens in and 648 out, ready in 15.8 s.
- **What the find-outs settled:**

| | Codex | Antigravity | Pi |
|---|---|---|---|
| Held to its folder with tools | No: with the shell off it has no tool that reads; with it on it reads the disk | No: the shell, URLs and MCP can be denied, a read outside was denied, but `search_web` ran and no rule covers it | No: `--tools read,write,edit` has no path limit |
| No tools at all | Yes | Not found | Yes (`--no-tools`) |
| Our system prompt | Yes | Not found | Yes |
| Cost | Tokens only | Tokens only | Tokens and cost |
| Sign-in | Its own | Its own | Through the ChatGPT account Codex uses; only those models answer |

- **Real runs:** seven (Codex three, Antigravity two, Pi two); two were meant as free failure checks and reached a model. Pi reported $0.0012 in all; the others report none. Fixtures of each tool's output are in `test/fixtures/tools/`.
- **Left:** the Neovim plugin accepted two tools by name (fixed apart); if the default drafter changes while a draft starts, a Codex draft can fail with its fast-only message; nobody has seen Codex in the app's chooser.

### Sitting 23, revised (2026-11-30, after a second review of sitting 22's find-outs)

The second review found two gaps in what sitting 22 looked for, both checked against the fixture and right: Antigravity started with 60 tools (`test/fixtures/tools/antigravity-held.jsonl`, line 1: `browser_*`, `open_browser_url`, `browser_subagent`, `invoke_subagent`, `run_workflow`, `generate_image`, `schedule`, `search_marketplace`, `delete_knowledge` among them) and only five things were tried, so "web search is the one exception" was never shown; and two ways to hold the tools were not tried. No exception to the rule is granted. The planner's earlier recommendation to grant one is withdrawn.

Find out first, each reported before it is built on:
1. **Antigravity, a hook that denies.** A `.agents/hooks.json` in the draft's folder with a `PreToolUse` hook matching `*` that answers `{"decision": "deny", ...}`: whether `agy -p` loads it, and whether it stops every tool, `search_web` included. If it does, that is Antigravity's fast draft (the model answers with the files), and the rule stands with no exception. Then whether an allowlist (read and write in the folder, everything else denied) holds for a draft with tools: try at least `search_web`, one `browser_*`, `invoke_subagent`, `run_workflow`, `schedule`, `run_command`, and a read and a write outside the folder.
2. **Antigravity, the writer's own setup.** Whether rules, skills, hooks or MCP servers under `~/.gemini/config/` reach a run, and what keeps them out (`--settings`, an environment variable, a home of its own that still has the sign-in). Put a marker rule in a temp copy of that config, never in David's own, and never print his.
3. **Codex, `-c project_doc_max_bytes=0`:** whether it stops `$CODEX_HOME/AGENTS.md` from being read, shown with a marker file in a temp `CODEX_HOME` copy that still signs in, or by Codex's own prompt preview if it has one. Never write into David's `~/.codex`.

Build, from what those find:
4. **Pi:** fast only, as Codex is. One real draft.
5. **Antigravity:** fast, and with tools if step 1's allowlist held, only if every tool it starts with is shown denied or held. If the hook does not load in `-p`, or any tool gets through, Antigravity is not added and the report says exactly which tool got through; whether to grant an exception is then David's, with that list in front of him.
6. **Codex and `AGENTS.md`:** if step 3 stops the file being read, pass the setting and drop the refusal. If it does not, drop the refusal anyway (both reviews recommend it; David may overrule): the file is the writer's own instructions and the run has no tools.
7. The fault left from sitting 22: the default drafter changing while a draft starts must not fail a Codex draft.

Money: each of Antigravity and Pi has one real draft left; the find-outs in steps 1 to 3 may take up to six more small runs on the cheapest models, counted. A run meant to reach no model that reaches one is reported as such.

### Sitting 23, as built (2026-11-30)

- **Antigravity** (`agy`) drafts fast or with tools, in an empty home folder of the draft's own, so the writer's rules, skills, hooks and MCP servers stay out; its sign-in still holds there on Linux. Fast: a `PreToolUse` hook in the draft's `.agents/hooks.json` denies every tool. With tools: a gate script outside the draft's folder allows `read_file`, `write_file` and `edit_file` inside it, never `.agents/`, and only when every path argument is inside. A fast draft in which a tool ran fails (`Antigravity ran a tool`), so a version that stops loading the hook is seen. It reports tokens and no cost, and keeps no conversation.
- **Pi** drafts fast only, in the writer's own agent folder with every flag that keeps their setup out (`--no-tools`, `--no-mcp`, `--no-extensions`, `--no-skills`, `--no-prompt-templates`, `--no-themes`, `--no-context-files`, `--no-session`, `--append-system-prompt ""`). It is never given a copy of `auth.json`: a token renewed inside a copy was lost with it and left the writer signed out, which happened once here.
- **Codex** drafts with a personal `AGENTS.md` present; `-c project_doc_max_bytes=0` did not stop it being read, and the run has no tools.
- **A drafter is kept with its mode** from the moment a draft starts (`Workspace.build`).
- **Errors.** Pi shows a provider's one sentence (`providerMessage`); a spent sign-in reads `Pi is not signed in`. A model the provider says the sign-in cannot use leaves `rubric/drafter`'s list until the server restarts; Pi cannot say which those are beforehand. Codex and Antigravity list only what the account serves.
- **What the planner's own runs showed** (three, Antigravity's cheapest model): the deny hook loads in the empty home and refused every call made; of the 60 tools `init` lists the model has about 16; a hook whose command cannot start refuses every call.
- **Real runs:** the builder's seven (five find-outs, a Pi draft at $0.002, an Antigravity draft), the planner's three, none for the Pi rework.
- **Left.** Nobody has seen Antigravity draft with tools through the server. The gate is run by Bun's own binary, which a compiled server (roadmap step 8) must replace. Where Antigravity keeps its sign-in on a Mac is not known (step 8). After a model is dropped, a draft with it still saved says Pi has no such model (wording, step 4).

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

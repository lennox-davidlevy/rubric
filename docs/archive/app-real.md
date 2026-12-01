# The app: real by default

Roadmap step 2 ([roadmap.md](roadmap.md)). Planned 2026-11-30. One small sitting, started by the planner; full review, since it changes how the server is started.

## What is known, checked 2026-11-30

- The app starts its server with `--stub` unless the app itself is started with `--live` (`app/src/main.rs:161`, `spawn_site_server`, `Client::start` in `app/src/lsp.rs:88`). The stand-in never calls Jev and drafts nothing real; the chooser shows a flask and `Test` for it.
- `app/scripts/run-nested.sh` passes `--live` when asked; `measure-window.sh` and the docs' rules name the flags.
- The server takes the Jev key from the environment (Bun loads the repo's `.env`) or from the app's key file (`settings.rs`, `jev_key_path`), and `rubric/jevKey` says which. With none, a diagnostic says so and the status line shows it.
- Jev costs a fraction of a cent a call. A draft costs 10 to 50 cents and only starts when the writer asks for one.

## Decisions, made here (David may overrule any)

| What | Decision | Why |
|---|---|---|
| The default | The app starts the real server | A writer never passes a flag |
| The stand-in | `--stub` on the app's command line, or `RUBRIC_STUB=1` in its environment; either wins | A flag for a person, a variable for scripts and sessions that start the app many ways |
| `--live` | Accepted and ignored for now, so old habits and scripts do not fail | It is removed when nothing names it |
| Every script, test and measure in the repo that starts the app or its server | Says the stand-in outright | Nothing a session runs may spend money by default |
| No key | The app works as an editor; the status line says the key is missing, as it does today. Nothing new is designed | The introduction is the first-run step |
| Money (David, 2026-11-30: fine, with efficient models for testing) | A session may run one live check a sitting on a private display: Jev's picks only, twenty calls at most, and it says how many it made. Real drafts stay David's, on the cheapest model and effort | Bounded and counted |

## The sitting

Find out first, and report:
1. Every place that starts the app or the server and which way it goes today: `app/scripts/`, `app/tests/`, `app/src/bin/`, `scripts/`, `test/`, the docs' commands.
2. What the app shows with no key, and with a key the service refuses, against the real server. Report only, unless it is broken (a crash, a hang, writing lost).

Build:
3. The default and the two ways to the stand-in, in `main.rs`, with a pure function that decides (`args`, the environment) and its unit test.
4. Each place from step 1 names the stand-in. `run-nested.sh` runs the stand-in unless told `--real`.
5. `CLAUDE.md`'s "Costs money" line and `docs/app-shell.md`'s rule ("Never pass `--live`") say the new thing: a session always starts the app with `--stub` or `RUBRIC_STUB=1`, but for the one live check above.
6. The live check: on a private Xvfb, on a temp copy of `sites/app-slice`, the app started with no flag; type one `:::` line of words; the pick comes from Jev (the chooser shows no flask, `rubric watch` or the server's log shows the call). Count the calls. Never read or print `.env`.

Checks: `cargo test`, `cargo test -- --ignored`, `bun test` if anything under `src/`, `scripts/` or `test/` changed. Stop when it runs; write no rows or records; do not commit.

## As built (2026-11-30)

Built as planned, on `main` (the picker's branch was merged first). `stand_in(args, env)` in `app/src/main.rs` decides: `--stub`, or `RUBRIC_STUB` set to anything but empty or `0`. `run-nested.sh` passes `--stub` unless given `--real` (`LIVE=1` still works); `measure-window.sh` passes `--stub`. Nothing else that a session runs started the real server.

- **The live check:** one call. `::: three days of the walk, one after another` drew `-> timeline` from `jev-1.14.0` in 111 ms (timeline 0.46, steps 0.35, so unsettled); Tab placed it. No draft ran.
- **No key:** the status line reads `No Jev key`, a second sentence and `Settings`; nothing is sent. **A refused key:** `Could not reach Jev` with the service's own sentence and no way to Settings, which is wrong on both counts (it was reached; the fix is the key).
- **Seen in each run:** a `:::` line typed as the window's last line sits under the status line; the writing does not scroll it up.
- **Left for the first-run step:** the refused key's message and its fix; the second sentence under `No Jev key`; `scripts/live-repro.ts` calls Jev through David's own Neovim and is not on the "costs money" list.
- **Rows:** section AB of `testing/TESTING.md`, David's live session.

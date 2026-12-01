# How Rubric sittings are worked

Standing rules for every planning, building, and reviewing session. Keep this file short; historical records live in `docs/archive/` and are opened only on demand.

## Roles and flow

- **Planner / reviewer:** writes a standalone plan in `docs/`, reviews builder diffs and David's notes, and does not build slice-sized work itself. Make trivial doc/link fixes and small fixes David asks for directly in-session without extra round-trips.
- **Builder:** builds one cohesive sitting from the plan on the current roadmap step's branch (one branch per roadmap step, e.g. `site`, with one commit per sitting and one merge to `main` when the step finishes) and never commits.
- **No duplicate internal review:** builder sessions do not spawn an internal `reviewer` subagent when a separate planning/review session reviews the diff.
- **Try it first:** a builder stops when the feature runs and tests pass, says how to start it, and writes no `testing/TESTING.md` rows, findings, or records yet. David tests it; the reviewer records what he keeps once.
- **Feel goes to the interface pass:** notes about how something feels go on the list in `docs/roadmap.md`. Only broken behavior blocks the next sitting.
- **Batch cohesive work:** size each roadmap step to 1–2 cohesive sittings (not 5–6 micro-sittings) and batch coupled UI/server changes into one builder run.
- **No silent extrapolations:** never record or enforce an unapproved scope expansion or "my reading" rule; ask David directly when a rule or product choice is open.

## Rules for every sitting

- **Money and `.env`:** start the app with `--stub` or `RUBRIC_STUB=1` (`run-nested.sh` without `--real`). At most one bounded live check per sitting on a private display (Jev picks only, <= 20 calls, exact count reported). Run no real drafts, `scripts/probe.ts`, or `scripts/bench.ts` unless explicitly authorized. Never read, print, or commit `.env`.
- **Display and config isolation:** never open a window on David's display. Use `--snap` or a private `Xvfb` with software Vulkan (`lavapipe`) against a temporary copy of the site and a temporary `XDG_CONFIG_HOME` so nothing touches `~/.config/rubric/` or David's running `hugo server` processes. Stop every process you start and verify it is gone.
- **Scope and Rune pin:** touch only the files the sitting needs; do not change the Rune pin in `app/Cargo.toml` unless required and reported. Never commit David's local writing or drafted parts under `testing/` or `sites/app-slice/`.
- **UI and copy:** American English everywhere; shortest factual text that never addresses the writer; Lucide SVGs only (vendored); icons before words; regular weight; no ALL CAPS or pill badges; no colored borders or glowing rings; instant hover/press/focus/tips with no fades; no shortcut key caps in rows or tooltips.
- **Visual checks:** for UI changes, visually inspect headless `--snap` or private Xvfb screenshots in both Paper and Ink. For motion changes, check consecutive frames (~15 ms apart) in Ink.
- **Tests:** tests assert behavior and state, never exact user-facing sentences. Run `cargo test` in `app/` (and `cargo test -- --ignored` when server/app wiring changes), `bun run typecheck`, and `bun test` (plus `bun run test:slow` when `editors/nvim/` or LSP answers change). Each everyday suite stays under 30 seconds.
- **Review by risk:** full review (diff + all suites + typing measure `cargo run --release --features bench --bin typing -- --server`) when a sitting touches the server, saving, or anything that can lose writing. Otherwise: read the diff, run `cargo test`, and inspect screenshots. Check `git log` before writing any new prompt.

## Standing doc hygiene

Keep `CLAUDE.md`, `docs/workflow.md`, `docs/roadmap.md`, `docs/findings.md`, `testing/TESTING.md`, and `MEMORY.md` short. Archive finished step plans and old test rows into `docs/archive/` once merged.

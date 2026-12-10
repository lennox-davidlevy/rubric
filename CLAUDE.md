# Rubric

Writers put `::: words` directives in Markdown; Jev (TypeSafe's model) picks a part from a human-designed catalog; Hugo renders it. Read `docs/roadmap.md` for what is active and `docs/workflow.md` for how sittings, builders, and reviews work. Detailed architecture lives in `docs/plan.md` and `docs/lsp.md` (open on demand).

## State

- **On `main`.** Steps 0–8: language server, Neovim plugin (`editors/nvim/`), universal catalog v17 (`catalogs/universal/`: 66 parts — 45 writing + 21 site; 29 themes + 49 aliases), opt-in CPU local decision model v6 (`src/local-decider.ts`, `ml/`), drafted parts (`::: new:`), variants (`Change…`), `rubric` CLI. Desktop app (`app/`, Rust on Rune): shell (PR #19), roadmap steps 1–7 (theme picker, real by default, Codex/Antigravity/Pi drafters, first run, the site, publish, parts), and the interface pass (shared chrome, Rubric document + page-kind scope, inline problem tips/completion/draft status, Vim keys + `vimrc`). Step 7a: the page is offscreen Chromium (CEF) drawn by Rune, `--features chromium`, window native on Wayland.
- **Now.** Roadmap step 8 (**Package for Linux**), to plan; what CEF needs is in `docs/archive/app-chromium.md`, "For step 8". Active findings go in `docs/findings.md`; finished step plans and old logs live in `docs/archive/`.
- **Testing.** `testing/TESTING.md` holds active manual test rows and David's notes. David runs the app on his own display; sessions never open a window there.
- **Costs money, ask first:** real drafts, `scripts/probe.ts`, `scripts/bench.ts`, `run-nested.sh --real`. The app runs the real server by default: sessions always start it with `--stub` or `RUBRIC_STUB=1`, except for at most one bounded live check per sitting on a private display (Jev picks only, <= 20 calls, counted in the report).
- **Principles, in order:** fast, efficient, beautiful, simple (`docs/plan.md`, Principles).

Do not append history here; change a line only when it stops being true.

## Commands

- `bun test` — everyday suite (under 30 s). `bun run test:slow` runs headless Neovim (`test/nvim.slow.ts`, ~28 s, stub resolver); `bun run test:all` runs both. Run `test:slow` when `editors/nvim/` or LSP responses change. `UPDATE=1 bun test test/fixtures.test.ts` updates fixture expectations.
- `bun run typecheck` — TypeScript check.
- `cargo test` in `app/` — Rust unit + headless tests (< 1 s); `cargo test -- --ignored` runs stub-server integration tests. The app with its page: `CEF_PATH=~/.cache/rubric/cef-158.0.7 cargo build --release -p rubric-app -p rubric-page-helper --features rubric-app/chromium`.
- `rubric` (on PATH via `bun link`): serves a site at `http://127.0.0.1:1415` (cursor relay on 1416), `rubric stop`, `rubric watch`, `rubric new <folder>`, `rubric build`. Tests isolate site processes with `RUBRIC_HUGO`, `RUBRIC_IDLE_MS`, and a temp `XDG_RUNTIME_DIR`.
- `bun scripts/theme.ts build|check|look|new` — builds/checks/screenshots catalog themes (`RUBRIC_CATALOG`, default `universal`). Never edit generated `assets/css/palettes|pairings|scales/`; parts and `base.css` read slots only.
- Paid / diagnostic scripts (ask before paid runs): `bun scripts/probe.ts`, `bun scripts/bench.ts run|draw`, `bun scripts/pause.ts`, `bun scripts/live-repro.ts`.

## Rules

- **American English everywhere:** code, catalog values/descriptions, CSS, docs, tests, sample writing, commit messages (`center`, `color`, `gray`, `behavior`, `-ize`). Changing a catalog value or description bumps the catalog version.
- **Never read, print, or commit `.env`.** It holds `TYPESAFE_API_KEY`; the server loads it when run from the repo root.
- **Jev & server boundaries:** Jev is pinned to `jev-1.14.0` in `src/core/questions.ts` (single source of question wording/thresholds); calls go through `fetch` in `src/jev.ts` (SDK is types-only under Bun), with opt-in CPU-only local inference (`RUBRIC_DECIDER=local`) routed through `src/local-decider.ts`. The server works from editor text, never the saved file, and writes only `content/` and `.rubric/` (plus `parts/<name>/` or the catalog on explicit keep via `src/parts.ts`), always whole through `src/core/write.ts`.
- **Catalog & assets:** vendor third-party JS/assets pinned inside the catalog with license/hash (never load from a CDN). Never add per-part regex rules to fill text settings from natural-language words.
- **ML training & descriptions:** only Neon touches local-model training (`ml/` data generation, training, calibration, export) and catalog/theme descriptions (`catalog.yaml` / `themes.yaml` wording that shapes Jev and local-model decisions); other sessions leave those alone unless explicitly asked.
- **Writer-facing text & UI:** state the action or fact in as few words as carry it (`Reroll`, `Similar parts (4)`, `no log yet`); never talk to the writer (`Just…`, `Yes,…`, `your`, `please`, questions, advice). See `docs/workflow.md` for desktop UI rules (Lucide icons, instant feedback, no colored borders, no shortcut key caps).
- **Diagnostics:** every code must be in the `Code` union in `src/core/diagnostic.ts`.
- **Neovim plugin:** `editors/nvim/` is loaded by David's dotfiles; do not edit the dotfiles repo unasked.
- **Test fixtures & local writing:** keep `testing/TESTING.md` short and current for hand-testable changes. Reproduce Neovim reports through the real config before theorizing (`scripts/live-repro.ts`). Tracked files in `testing/` and `sites/app-slice/` are test fixtures; never commit David's local edits (`testing/pages/posts/walk.md` and `testing/rubric.md` use `--skip-worktree`) or ad-hoc drafted parts under `testing/parts/` or `sites/app-slice/parts/`.
- **Workflow & review:** follow `docs/workflow.md`. Builder sessions must not spawn an internal `reviewer` subagent when a separate planning/review session reviews the diff.

# Fable → Opus / Neon Playbook

How to run a roadmap step from architecture through merge without session bloat, micro-sittings, or duplicate reviews. This is a human reference — agents do not need to read it; they follow `docs/workflow.md`.

## When to use which model

- **Fable** (1–2 touches per roadmap step):
  - Planning a new roadmap step's architecture and reviewing a Claude Design round.
  - High-risk diff reviews (LSP server, autosave/disk conflicts, `rubric.md` edits, packaging, Rune upgrades).
  - Stuck cross-layer root-cause bugs (WebKitGTK / X11 / Rune / LSP).
- **Opus** (default for everything else):
  - Cohesive feature sittings and batched bugfixes.
  - Routine UI diff reviews, doc/plan updates, and small direct fixes.
- **Neon** (adversarial builder via `GEMINI.md`):
  - Sittings with tricky cross-layer unknowns or where you want the builder to challenge plan assumptions against real code/CLIs before implementing.

## Four-step loop per roadmap step

### 1. Kick off the step with a fresh Fable session
Start a **new** Fable session for each roadmap step (never carry one across multiple steps — long sessions compact and misremember files). Paste:

> Read `CLAUDE.md`, `docs/workflow.md`, and `docs/roadmap.md`. We are planning Roadmap Step `<N>` (`<name>`). Inspect the relevant code directly first — no edits yet. Give me: (1) open decisions I need to make, (2) a Claude Design brief if new UI is needed, and once agreed, (3) one standalone plan in `docs/app-<step>.md` sized into **1–2 cohesive sittings** on one step branch `<step>`, plus the Sitting 1 builder prompt.

Once decisions and any design round are locked, Fable writes `docs/app-<step>.md` and stops.

### 2. Build on one step branch (Opus or Neon)
Create one branch for the entire roadmap step (e.g. `git checkout -b publish`) and launch the builder with a short prompt:

> Read `CLAUDE.md`, `docs/workflow.md`, and `docs/app-<step>.md`. Build Sitting `<N>` on the current step branch. Follow `docs/workflow.md` (no internal reviewer subagent, `--stub` / `RUBRIC_STUB=1`, temp `XDG_CONFIG_HOME`, private Xvfb or `--snap` in Paper and Ink, no commit, no `TESTING.md` rows yet). Report what was built, visual checks, test counts, and a one-sentence commit message.

The builder builds the whole sitting in one run, runs tests and visual checks, and stops without committing.

### 3. Review by risk
- **Low-risk UI sitting:** try the app yourself for a few minutes, check test counts/screenshots (or run a short Opus diff check if desired), commit on the step branch, and go straight to Sitting 2. Put feel/polish nits on the list in `docs/roadmap.md` instead of spinning up fix-sittings.
- **High-risk sitting** (server, saving, `rubric.md` writes, packaging, or final step sign-off): paste the builder's report into your Fable session prefixed with `review:` to check the actual diff against the plan and edge cases. Fix broken behavior, then commit on the step branch.

### 4. Close the step once, then reset Fable
When all 1–2 sittings pass on the step branch:
1. Merge the step branch into `main` (one PR/merge for the whole step).
2. Move `docs/app-<step>.md` into `docs/archive/`, update one line in `docs/roadmap.md` and `memory/rubric-state.md`.
3. Close that Fable session so the next roadmap step starts fresh.

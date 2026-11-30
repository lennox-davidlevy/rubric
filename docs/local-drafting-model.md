# Specialist drafting model: owning `::: new:` and `Change…`

Written 2026-11-30. Companion to [local-decision-model.md](local-decision-model.md). Together, the two models remove every external prerequisite from Rubric: a tiny CPU-only local decision model replaces Jev for everyday `::: words` writing at $0 server cost, and a hyper-specialized Rubric drafting model replaces the need to install Claude Code or OpenCode for `::: new:` parts and `Change…` variants.

This plan builds, verifies, trains, and wires a bespoke Apache-2.0 **Rubric Drafting Model** (4B–8B dense or 30B-A3B MoE) that:
- speaks Rubric's exact 3-file contract (`part.yaml`, `part.html`, `part.css`) natively in a single fast pass through a built-in ~60-line harness,
- shrinks the drafting prompt from ~6,000 tokens (`brief()` in `src/server/draft.ts`) down to ~450 tokens by baking Rubric's slot system, Hugo idioms, `--u` scaling, and `look-surface` rules into the weights,
- trains directly against **real rendered screenshots** across light and dark themes (compiler + Playwright geometry/contrast + VLM aesthetic reward) so it competes head-to-head with frontier models on Rubric's exact visual craft, and
- deploys in two forms from the same weights: **hosted as Rubric's ultra-cheap built-in drafter** (~3–6 s, under $0.005/draft) and **downloadable locally** for Apple Silicon / consumer GPU laptops.

## Who builds it

Built one sitting at a time on a branch `drafting-model` off `main`, reviewed by David after each sitting before the next starts. Every sitting records its measured numbers, sample screenshots, and decisions in `docs/local-drafting-findings.md`. Never commit. Never spend Colab Pro compute units before passing the 5090 smoke-test gate in Sitting 3.

## What is known, checked 2026-11-30

- **The drafting contract is already self-contained and fast-mode ready** (`src/server/draft.ts`, `src/parts.ts`):
  - A draft is three files: `part.yaml` (name, description, `children`/`empty`, `settings`, `body` starter), `part.html` (Hugo partial with `.s`, `.inner`, `.raw`, `.page`, `rubric/sections.html`, outer `class="part part-<name>"`, `look-surface`), and `part.css` (scoped `.part-<name>`, theme slots only, `--u` scaling, `prefers-reduced-motion`, zero JS/external URLs).
  - `mode: "fast"` in `src/server/draft.ts` already implements a **zero-tool, single-turn embedded harness**: `parseReply()` parses `=== part.yaml`, `=== part.html`, `=== part.css`, `checkDraft()` validates every rule + builds the part with Hugo across every value of every setting (`hugoCheck()`), and `fixPrompt()` runs a single repair turn if anything fails.
  - Three drafting kinds share the same pipeline: `first` (new part), `another` (fresh take of an existing part), and `change` / `variant` (targeted edit preserving existing settings).
- **The visual bench already exists** (`scripts/bench.ts`, `bench/requests.txt`):
  - `scripts/bench.ts` runs `runDraft(..., { mode: "fast" })`, builds each drafted part into an isolated Hugo site, serves it locally, checks mobile `overflow` at 360px in Playwright Chromium, pauses CSS animations at 60% duration, captures a clean PNG screenshot at 800px, and generates a side-by-side HTML comparison page in `bench/runs/`.
  - `catalogs/universal/examples/` holds reference crafted parts (`clipped-note`, `rain-window`, `tide-chart`, `moon-ring`, `boulder-list`) showing the target craft bar—about 1,000–2,500 output tokens total per part.
- **Why tiny (<2B) CPU-only drafting is NOT the target:**
  - Below ~3B–4B, models easily learn Rubric's syntax and slots, but hit a hard ceiling on spatial SVG/CSS geometry and poetic metaphor translation (*"a heading that feels like the first warm day of spring"*), regressing to decorated boxes. Furthermore, generating ~2,000 output tokens on an everyday laptop CPU still takes 60–120+ seconds even at 1.5B.
  - By contrast, **4B–8B dense** or **30B-A3B MoE** (only ~3B active parameters per token!) sits right in the sweet spot: enough visual/code world knowledge to generate genuine CSS/SVG craft, fast enough for **3–6 s hosted** (fractions of a cent per draft) and **10–25 s local** on Apple Silicon / consumer GPUs.
- **Available training hardware & budget:**
  - **Local workstation:** RTX 5090 (32 GB VRAM, Blackwell `sm_120`) + Ryzen 9 9950X (16c/32t, 62 GB RAM). Ideal for data verification, Playwright rendering, VLM scoring, 4B SFT + DPO iteration, and quantization at $0 incremental cost.
  - **Google AI Pro / Colab:** ~200 compute units (~13–20 hours of A100-80GB). Strictly reserved for runs that actually need 80 GB VRAM (8B–14B full FT / 30B-A3B LoRA at 8k context, or online visual GRPO rollouts) *after* the pipeline is proven on the 5090.

## Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| Base model candidates (Apache-2.0 only) | **Tier 1 (local + fast hosted):** `Qwen/Qwen3-4B` and `google/gemma-4-E4B` (~2.5–3 GB Q4). **Tier 2 (flagship hosted + enthusiast local):** `Qwen/Qwen3-8B` (~5 GB Q4) and `Qwen/Qwen3-Coder-30B-A3B-Instruct` (3B active MoE) | Apache-2.0 allows unrestricted commercial hosting and local bundling. Testing 4B on the 5090 first validates the recipe before spending Colab units on 8B or 30B-A3B |
| Short design `<plan>` before code | Test **short capped `<plan>` (60–150 tokens)** vs. direct output empirically in Sitting 3 | `src/server/draft.ts` already observed that models drawing without planning regress to plain boxes. A tiny visual sketch (metaphor, CSS/SVG layers, slot choices, settings) adds ~1 s hosted while lifting craft dramatically; `parseReply()` already drops text before `=== part.yaml` |
| Compact specialist prompt | Train a dedicated `mode: "specialist"` prompt (~450 tokens: theme palette/scale summary, taken names, request, block contents, optional previous files) instead of repeating the 6,000-token `brief()` | Cuts prefill latency and serving cost by ~5–10× and teaches the model to hold Rubric's rules, slots, and idioms in its weights |
| 3-layer closed-loop reward | Combine (1) deterministic `checkDraft()` + `hugoCheck()`, (2) deterministic Playwright light+dark geometry/contrast/setting-diff checks, and (3) VLM aesthetic judge on rendered PNGs | Frontier models draft blind without seeing how their CSS renders in Rubric's 72 themes. Training directly on rendered light/dark pixels is the core moat |
| Clean training provenance | Synthesize candidate takes using strong **open-weights Apache-2.0 teacher models** + programmatic mutations of `catalogs/universal/` parts + online self-play filtered by our 3-layer verifier. Never train on paid Claude/OpenAI/Jev API outputs for shipped weights | Clean commercial licensing and reproducible weights; Claude Opus (`opus:low`) stays strictly a blind benchmark opponent in `bench/runs/` |
| Locked eval vault | Lock `bench/requests.txt` (6 prompts) + a new 24-prompt suite `bench/local-eval.yaml` covering all 5 drafting categories. Never train on them or generate paraphrases from them | Prevents memorization and lets David run honest blind side-by-side taste tests against `opus:low` |
| Embedded harness design | Add a built-in `"rubric"` harness in `src/server/harness.ts` (~60 lines of OpenAI-compatible `fetch`, streaming into `draft.log`), supporting both a hosted Rubric endpoint and a local `llama-server` / MLX server. Keep Claude Code and OpenCode intact | Zero external CLI tools for writers; same wire protocol works seamlessly for both local offline drafting and Rubric Cloud |
| Colab unit discipline | **0 Colab units** in Sittings 1 and 3. Smoke-test every Colab training script for 20 steps on the 5090 first; save checkpoints every 100 steps to Drive/GCS | Prevents burning the 200-unit budget on OOMs, dataloader bugs, or bad hyperparameters |

## The acceptance bar (hard ship gates)

A specialist model only graduates to Sitting 5 integration—and only justifies hosting or bundling—if it clears **every** gate below on the locked eval set (`bench/requests.txt` + `bench/local-eval.yaml`, 30 prompts total):

| Metric | Gate | Notes |
|---|---|---|
| **First-pass `checkDraft()` pass rate** | **>= 92%** | Valid `part.yaml`, slots-only CSS, outer class, clean Hugo build across every setting value |
| **Pass rate after 1 `fixPrompt()` repair** | **>= 98%** | Mirrors `runDraft()`'s real 2-attempt loop in `src/server/draft.ts` |
| **Zero horizontal overflow at 360px & 800px** | **100%** of passing drafts | Measured in Playwright Chromium |
| **Light + dark theme readability & render sanity** | **>= 95%** | Rendered in both a light theme and a dark theme: non-collapsed box, text contrast >= WCAG AA on computed background |
| **Active settings rate** | **>= 90%** | Toggling each generated setting produces a measurable pixel change in Playwright (no dead/cosmetic settings) |
| **Edit & variant fidelity (`Change…` / `variant`)** | **>= 90%** | Preserves all existing settings, applies the requested change without rewriting unrelated geometry |
| **Blind human taste test vs. `opus:low` (`fast` mode)** | **>= 50% win-or-tie overall** (and **>= 60%** on objects + structured parts) | David votes blind on anonymized `bench/runs/` light+dark screenshot grids (no model names shown) |
| **Latency & unit economics** | **Hosted:** median **<= 6 s**, **<= $0.005/draft**. **Local 4B Q4 (GPU / Apple Silicon):** median **<= 20 s** | Measured end-to-end including `checkDraft()` |

---

## Sitting 1: Fast batch verifier, locked eval vault, and base-model baselines (5090 only, 0 Colab units)

**Goal:** Turn Rubric's existing `checkDraft()` + `scripts/bench.ts` Playwright renderer into a fast, reusable automated reward engine, lock the 24-prompt evaluation suite, and establish honest zero-shot baselines before generating training data.

**Files:** `ml/draft/verify.ts`, `ml/draft/vlm_judge.py`, `ml/draft/blind_grid.ts`, `bench/local-eval.yaml`, `docs/local-drafting-findings.md`.

1. **Find out first** (record in `docs/local-drafting-findings.md`):
   - Measure single-worker and 8-worker parallel throughput of `checkDraft()` + Playwright light/dark rendering on the 9950X (target: >= 4–6 verified drafts/sec so filtering 10,000 candidates takes ~30 minutes, not days).
   - Pick the exact open VLM judge that runs smoothly on the 5090 (e.g., `Qwen/Qwen2.5-VL-7B-Instruct` or `google/gemma-4-E4B` multimodal) and verify its agreement with David's own rankings on 10 existing drafts in `bench/runs/` (or `catalogs/universal/examples/` vs. deliberately degraded "plain box" versions).
2. **Build the 3-layer batch verifier (`ml/draft/verify.ts`)**:
   - Accepts a folder (or JSONL stream) of `{ request, kind, files: { "part.yaml", "part.html", "part.css" }, base_part? }` candidates.
   - Layer 1 — **Mechanical:** Runs Rubric's real `checkDraft()` (`parseOwnPart`, `drawingProblems`, `lint`, `hugoCheck`) verbatim. Zero logic drift.
   - Layer 2 — **Playwright light + dark geometry & contrast:** Renders each passing part in **two themes** (one light, e.g. `editorial-paper`, and one dark, e.g. `gruvbox-dark`) at `360px` and `800px` with animations paused at 60%. Computes:
     - `overflow_360`, `overflow_800`,
     - bounding box sanity (`w >= 120`, `24 <= h <= 1400`, non-blank image variance),
     - computed text-vs-ground contrast check across visible text nodes,
     - **setting responsiveness:** renders one alternate value per setting and computes normalized pixel diff (`active_settings_ratio`),
     - saves compact PNGs (`light.png`, `dark.png`) for Layer 3.
   - Layer 3 — **Visual craft judge (`ml/draft/vlm_judge.py`):** Sends `(request, light.png, dark.png)` to the local VLM on the 5090 and scores 4 axes on a 1–5 rubric:
     1. *Request & metaphor fidelity* (does it actually show the thing or evoke the mood?),
     2. *Visual craft* (explicitly penalizing "plain box with a border" or lazy generic layouts),
     3. *Light + dark theme harmony* (feels native to both themes, legible, no harsh/broken contrast),
     4. *Composition & typography* (clean spacing, balanced proportions, no clipped SVG/overlapping text).
3. **Author the locked 24-prompt eval suite (`bench/local-eval.yaml`)**:
   - **6 physical objects** (e.g., wax-sealed note, torn diner receipt, vintage train ticket, corkboard pin-up, cassette tape label, stitched fabric patch),
   - **6 poetic / atmospheric moods** (e.g., *"a header that gives me the feeling I cooked steak this afternoon and didn't get to eat it"*, *"a section that feels like a quiet library five minutes before closing"*, *"a pull quote like salt air on weathered driftwood"*),
   - **4 CSS motion / scenes** (e.g., swaying porch lantern, drifting snow behind a title, gentle ocean swell divider, blinking midnight radio dial),
   - **4 structured / `###` data-carrying parts** (e.g., recipe timing bar, reading-progress bookshelf, pros/cons balance beam, two-column timeline ledger),
   - **4 edits & variants** (`variant` of `quote`, `Change…` on `clipped-note`, `Change…` on `rain-window`, `another` take of a custom part).
4. **Build the anonymized blind voter (`ml/draft/blind_grid.ts`)**:
   - Renders side-by-side `light.png` + `dark.png` grids per prompt with shuffled labels (`Take A`, `Take B`, `Take C`), records David's clicks to a local JSON ballot, and reveals the scoreboard only after all rows are voted.
5. **Zero-shot baseline measurement**:
   - Run zero-shot `Qwen3-4B`, `Gemma-4-E4B`, and `Qwen3-8B` locally on the 5090 against `bench/local-eval.yaml` (using existing `brief(..., "fast")`) and record exact pass rates, overflow rates, and visual scores in `docs/local-drafting-findings.md`.

**Stop condition for Sitting 1:** Working `verify.ts` + `vlm_judge.py` throughput numbers, VLM-vs-human sanity check, locked `bench/local-eval.yaml`, and zero-shot baseline table in `docs/local-drafting-findings.md`.

---

## Sitting 2: High-taste dataset synthesis & preference pairs (5090 + optional Colab synthesis)

**Goal:** Construct a clean, leak-free, visually verified dataset of high-craft Rubric parts and `(chosen, rejected)` aesthetic preference pairs across all drafting modes.

**Files:** `ml/draft/prompt_format.py`, `ml/draft/synthesize.py`, `ml/draft/curate.py`, `docs/local-drafting-findings.md`.

1. **Define the compact specialist prompt (`ml/draft/prompt_format.py`)**:
   - ~400–550 input tokens: task kind (`new` / `another` / `change` / `variant`), concise active theme metadata (theme name + mood description + palette/scale traits, without dumping full YAML), taken part names, writer's `words`, optional `inside` markdown, and (for edits/variants) the current 3 files.
   - Output format: optional `<plan>...</plan>` (capped <= 150 tokens) followed immediately by `=== part.yaml`, `=== part.html`, `=== part.css`.
   - Also define the 1-turn repair format (`checkDraft()` errors → corrected files only) so the model excels at `fixPrompt()` recovery too.
2. **Generate a diverse prompt pool (~2,000–3,000 unique drafting requests)**:
   - Stratified across: physical objects (25%), poetic/atmospheric moods (20%), CSS motion/scenes (15%), structured `###` / multi-item parts (20%), and `Change…` / `variant` / `another` edits over existing catalog & drafted parts (20%).
   - Include varied `inside` markdown blocks (headings, paragraphs, lists, `###` items, images, nested parts like `::: quote`) so the model never assumes empty blocks.
   - **Strict leakage scrub:** Drop any prompt matching or near-matching (`4-gram Jaccard > 0.4` or cosine similarity `> 0.80`) anything in `bench/requests.txt` or `bench/local-eval.yaml`.
3. **Multi-sample synthesis + Best-of-N rejection sampling (`ml/draft/synthesize.py`, `ml/draft/curate.py`)**:
   - For each training prompt, sample **4–8 diverse candidate drafts** using strong open-weights teacher models (e.g., `Qwen3-Coder-30B-A3B-Instruct`, `Qwen3-32B` Q4, or `Gemma-4` running via vLLM / llama.cpp on the 5090—or burst overnight on Colab A100 if we want 15k+ raw candidates fast).
   - Seed the teacher's few-shot context with rotating subsets of Rubric's 59 catalog parts and `catalogs/universal/examples/` (`rain-window`, `clipped-note`, `tide-chart`, `moon-ring`, `boulder-list`) plus explicit anti-box craft instructions.
   - Run **every single candidate** through `ml/draft/verify.ts` + `ml/draft/vlm_judge.py`:
     - **SFT set (`chosen`):** Only candidates that pass 100% of Layer 1 (`checkDraft`) + Layer 2 (zero overflow, good light+dark contrast, active settings) AND score top-tier on Layer 3 VLM craft (`>= 4.0 / 5.0` average, with craft `>= 4`). Target **1,500–2,500 high-craft parts** + **~400 repair trajectories** (`broken draft + checkDraft errors → fixed draft`).
     - **DPO preference pairs `(chosen, rejected)`:** Pair each high-craft winner (`>= 4.0`) against a runner-up for the **same prompt** that either: (a) passed `checkDraft()` but looks like a boring plain box (`craft <= 2.5`), (b) broke dark-mode contrast or 360px overflow, or (c) failed a subtle Rubric rule (hardcoded color, `margin-inline: auto` on outer element, dead setting). Target **2,000–3,500 sharp preference pairs**.
4. **Human visual spot-check (mandatory before training)**:
   - Render a gallery of 50 random `chosen` examples and 25 `(chosen, rejected)` pairs into `ml/artifacts/draft/audit.html` for David to skim in 2 minutes. If the `chosen` gallery doesn't look genuinely Rubric-worthy, tighten the craft filter before spending a single GPU hour training!

**Stop condition for Sitting 2:** Dataset counts, pass-rate funnel, zero-leakage confirmation, and David's sign-off on the 50-sample `audit.html` gallery in `docs/local-drafting-findings.md`.

---

## Sitting 3: Local 4B proof-of-concept spike (5090 only, 0 Colab units)

**Goal:** Prove—fast and free on the RTX 5090—that SFT + visual DPO turns a small model into a genuinely crafted Rubric drafter, and settle the `<plan>` vs. direct-output design choice before touching Colab units.

**Files:** `ml/draft/train_sft.py`, `ml/draft/train_dpo.py`, `ml/draft/eval_draft.py`, `docs/local-drafting-findings.md`.

1. **Stage 1 — SFT on the 5090 (`Qwen3-4B`, optionally `Gemma-4-E4B`)**:
   - Train LoRA (`r=32/64`, BF16, 4k–6k context) on the curated SFT + repair dataset (~20–40 minutes on the 5090).
   - Run an A/B ablation on a small dev split: **short `<plan>`** vs. **no plan** (measuring craft score + latency).
2. **Stage 2 — Visual Aesthetic DPO on the 5090**:
   - Run DPO (`beta=0.1`, low LR) on the 2,000–3,500 `(chosen, rejected)` pairs from Sitting 2 to push the model sharply away from "plain box with a border" and subtle CSS/dark-mode regressions.
3. **Evaluate on locked `bench/local-eval.yaml` + `bench/requests.txt`**:
   - Measure all automated gates (`checkDraft()` first-pass, repair pass, 360px overflow, light+dark contrast, active settings, VLM craft score) and local Q4 GGUF speed on the 5090 and Apple Silicon / CPU.
   - Generate a blind comparison grid (`ml/draft/blind_grid.ts`) comparing: zero-shot 4B, SFT-only 4B, SFT+DPO 4B, and any existing saved `opus:low` run from `bench/runs/`.
4. **Go / No-Go Gate before spending Colab units**:
   - **Proceed to Sitting 4 (Colab A100)** only if SFT+DPO 4B hits `>= 85%` first-pass `checkDraft()`, visibly beats zero-shot 4B on craft, and shows clear visual lift from DPO.
   - If 4B already clears *all* ship gates on its own, we can either ship 4B directly as the local model or still scale to 8B/30B-A3B for an even stronger hosted flagship!

**Stop condition for Sitting 3:** 4B ablation metrics, blind screenshot grid reviewed by David, and explicit Go/No-Go verdict on scaling up in Colab recorded in `docs/local-drafting-findings.md`.

---

## Sitting 4: Flagship specialist training & online Visual RL (Colab A100-80GB, ~80–140 units)

**Goal:** Use the 200 Colab Pro units with surgical precision to train Rubric's flagship specialist (`Qwen3-8B` dense and/or `Qwen3-Coder-30B-A3B` MoE) with online visual + compiler RL so it genuinely rivals or beats frontier models on Rubric's exact craft.

**Files:** `ml/draft/colab_sft_dpo.ipynb` (or reproducible CLI script invoked from Colab), `ml/draft/train_grpo.py`, `ml/draft/export_draft.py`, `docs/local-drafting-findings.md`.

1. **Preflight on the 5090 (0 Colab units):**
   - Dry-run the exact training script for 20 steps with the exact dataset shard, tokenizer, chat template, and checkpoint resume logic.
2. **Flagship SFT + DPO on Colab A100-80GB (~40–60 units):**
   - Train the flagship model (`Qwen3-8B` full/high-rank LoRA or `Qwen3-Coder-30B-A3B-Instruct` LoRA) on the curated SFT + DPO datasets.
   - Save checkpoints to persistent storage every 100 steps.
3. **Stage 3 — Online Visual + Compiler RL (Iterative Best-of-N DPO or GRPO, ~40–80 units):**
   - This is the step that pushes past teacher distillation:
     - Sample 4–6 rollouts per prompt from the Stage 2 flagship across 500–1,000 hard/poetic/scene prompts.
     - Score rollouts locally on the 9950X+5090 (or inside Colab with headless Hugo+Chromium) using the **3-layer reward**:
       - `R_total = 0.35 * R_checkDraft + 0.20 * R_geometry_contrast_settings + 0.45 * R_vlm_craft` (with `R_total = 0` if `checkDraft()` fails).
     - Run 1–2 rounds of online GRPO / iterative RPO-DPO on the hardest winners vs. losers so the model discovers CSS/SVG craft patterns that *actually render well* in Rubric's themes.
4. **Quantization & final blind bake-off:**
   - Export winning weights (BF16 / FP8 for hosted vLLM/SGLang serving; Q4_K_M / Q5_K_M GGUF + MLX 4-bit for local Mac/GPU).
   - Run the **blind human bake-off** (`ml/draft/blind_grid.ts`) on `bench/requests.txt` + `bench/local-eval.yaml` against `opus:low` (fast mode). David votes blind without knowing which column is the specialist vs. Opus.

**Stop condition for Sitting 4:** Full scorecard against every ship gate, Colab unit burn report, blind human win/tie/loss rate vs. `opus:low`, and exported weights ready for Sitting 5 in `docs/local-drafting-findings.md`.

---

## Sitting 5: Embedded drafter harness & Rubric integration

**Goal:** Wire the specialist drafter directly into Rubric with zero external CLI dependencies, supporting both a hosted endpoint and a local runner, while keeping Claude Code and OpenCode intact.

**Files:** `src/server/harness.ts`, `src/server/draft.ts`, `scripts/bench.ts`, `test/draft-specialist.test.ts`, `testing/TESTING.md`, `CLAUDE.md`, `docs/local-drafting-findings.md`.

1. **Add compact specialist prompt (`mode: "specialist"`) in `src/server/draft.ts`:**
   - Generates the exact ~450-token prompt format from `ml/draft/prompt_format.py` (matching bit-for-bit across `first`, `another`, `change`, `variant`, and `fixPrompt()`).
   - `parseReply()` already discards any `<plan>...</plan>` preamble before `=== part.yaml`—add a unit test asserting `<plan>` blocks are cleanly logged to `draft.log` (optional) and stripped before writing files.
2. **Add the built-in `"rubric"` harness in `src/server/harness.ts` (~60 lines):**
   - Implements the exact `Harness` interface (`src/server/draft.ts`) using plain `fetch` to an OpenAI-compatible `/v1/chat/completions` endpoint with SSE streaming:
     - **Hosted mode:** `RUBRIC_DRAFTER_URL` (Rubric Cloud) + auth token / free-tier key.
     - **Local mode:** `RUBRIC_LOCAL_DRAFTER_URL` (e.g., local `llama-server` / MLX server on Mac or GPU workstation).
   - Streams progress cleanly to `draft.log`, reports token counts + `apiSeconds` in `RunStats`, respects `AbortSignal` cleanly, and needs zero subprocess spawning or CLI tools.
3. **Bench & tests:**
   - Extend `scripts/bench.ts` so `--drafters rubric-local,rubric-cloud,opus:low` runs side-by-side in the same HTML grid.
   - Add `test/draft-specialist.test.ts` (mock OpenAI-compatible SSE server) covering: new part, `<plan>` stripping, 1-turn `fixPrompt()` repair, `Change…` partial file reply, `variant`, abort cancellation, and error handling.
   - Run `bun test` and `bun run typecheck` — everything passes.
   - Add live-test rows to `testing/TESTING.md` so David can test `::: new:` and `Change…` in real writing with the embedded drafter.

**Stop condition for Sitting 5:** Passing `bun test` and `bun run typecheck`, end-to-end latency/cost measurements, updated `testing/TESTING.md` and `CLAUDE.md`, and live-test checklist ready for David.

---

## After Sitting 5: Turning it into a product

Once both models ([local-decision-model.md](local-decision-model.md) + this drafting specialist) pass David's live writing tests:
- **Zero-setup writer experience:**
  - Bundled/auto-downloaded 0.6B–0.8B local CPU decision model → instant, offline, $0 server cost for everyday writing.
  - Built-in Rubric Cloud drafter (serverless GPU scale-to-zero via Modal / Fireworks / Baseten / RunPod, ~<$0.004/draft) → every new user gets e.g. 20 free custom drafts with zero API keys and zero CLI setup, then optional paid credits/subscription—plus one-click local weight download for Apple Silicon / GPU users who want 100% offline.
- **The product moat (v2 flywheel):**
  - With opt-in telemetry on hosted drafts, every **Keep** vs. **Reroll (`Change…`)** becomes a real writer-taste preference pair in Rubric's exact slot system—feeding v2 DPO/RL updates that general frontier labs cannot replicate.

## Rules for the session

- **Protect the 200 Colab units.** Never launch a Colab GPU run until the script has passed a 20-step dry run on the RTX 5090 and Sitting 3's Go/No-Go gate is approved by David.
- **No paid API calls without asking.** Never read `.env`, never run live `scripts/bench.ts` against paid models or live Jev without David's explicit approval.
- **Zero eval leakage.** Never train on, paraphrase, or mine errors from `bench/requests.txt` or `bench/local-eval.yaml`.
- **Clean weights hygiene.** Keep all datasets, checkpoints, rendered audit PNGs, and quantized weights under gitignored `ml/artifacts/`. Never commit binary weights or datasets.
- **American English everywhere** (`color`, `gray`, `center`, `behavior`, `-ize`).
- **No window on David's display.** Do not touch `testing/` except `testing/TESTING.md`. Do not commit. Stop every background server/process before ending a sitting.

## Decisions the build made

One line each: what was chosen, and why the plan did not settle it.

# Local decision model: replacing Jev on the CPU

Written 2026-11-28. Rubric uses Jev (`jev-1.14.0`) to turn a writer's `::: words` into a catalog part and its settings, refine a pinned part after `:`, and order themes. That requires an API key, a network round trip (140–180 ms median, plus cold-connection cost), and an external service.

This plan builds, evaluates, and integrates a tiny, Apache-2.0, **CPU-only local decision model** that speaks Rubric's exact Jev contract (`noul`, `choice`, `score`), runs fast enough on an everyday laptop CPU to feel instantaneous (under 80 ms median), and hits Rubric's hardest UX requirement: **zero wrong placements**—including rejecting poetic, surreal, or bespoke aesthetic directives that contain a catalog noun (for example, *"a header that gives me the feeling I cooked steak this afternoon and didn't get to eat it"* must route to `nothing-fits` → `::: new:`, while *"something to grab the attention of the readers"* must pick a fitting catalog part).

## Who builds it

**Neon (Gemini)** builds from this file, one sitting at a time, on a new branch `local-decision` off `main`. Every sitting is reviewed by David (or a review session) before the next starts. The builder reads `CLAUDE.md`, this file, `src/jev.ts`, `src/core/questions.ts`, `src/core/resolve.ts`, and `docs/lsp.md` ("What the probe found" through "Tuning"), and nothing from an earlier conversation.

A sitting stops at its end, appends its measured numbers and answers to `docs/local-decision-findings.md`, and reports: what it built, every metric against the gates below, what it could not check, any failure or surprise, and a one-sentence commit message. Never commit. Where this plan says "find out first", record the answer in `docs/local-decision-findings.md` before writing code that depends on it. Where a decision is missing, take the smaller, more reversible choice and record it under "Decisions the build made" at the bottom of this file.

## What is known, checked 2026-11-28

- **The catalog** (`catalogs/universal/catalog.yaml`, version 13): 59 parts total—40 `place: writing` and 19 `place: site`—plus 4 `look` settings (`shadow`, `border`, `corners`, `text`). Sites also merge in active skin additions (`withSkin` in `src/core/catalog.ts`), user-kept custom parts (`parts/<name>/part.yaml`), and variants (`parts/<part>--<name>/`, which add a `variant` choice setting and may add new settings). **Because the catalog is open at runtime, a fixed-class head over the 59 parts is ruled out**: the model must read part and setting descriptions dynamically.
- **The exact Jev surface** (`src/jev.ts`, 210 lines; called only from `src/server/main.ts` lines 98–168):
  - `ask(catalog, directive, page, key, steps)`: supports both 1-step (all questions at once) and **2-step** (`partQuestion` first, then `detailQuestions` for the top 2 parts + `lookQuestions`). Both feed the exact same `resolve(answers, catalog)` in `src/core/resolve.ts`.
  - `refine(catalog, part, words, page)`: asks `setting`, `told`, and `beyond` for one pinned part + `look`, feeding `resolveRefine`.
  - `rankThemes(themes, words)`: one `choice` over ~72 theme descriptions, used only to order a visual picker.
  - `traits(words)` is logging-only for studying drafts (`TRAITS` in `src/core/questions.ts`); `shown(png, thing)` is bench-only (`scripts/bench.ts`). Neither blocks shipping.
- **The truth table and calibration dependency** (`src/core/questions.ts` `THRESHOLDS`, `src/core/resolve.ts`):
  - `fits`: `< 0.3` → `nothing-fits`; `> 0.7` (with `part` top `>= 0.5`) → `placed`; `>= 0.4` when `part` top `>= 0.9` and catalog size `>= 15` → `placed`; otherwise `unsettled`.
  - Settings: `said`/`told` use `< 0.3` (not mentioned), `> 0.7` (mentioned), in between (unsettled); `choice`/`score` values require top probability `>= 0.6`; `flag` uses `< 0.3` / `> 0.7`; runner-up offered when `>= 0.3`; `near` (Similar parts) uses `>= 0.05` up to 4 parts.
  - **Consequence for ML:** Argmax accuracy alone is insufficient. Probabilities must be **well-calibrated** across `part`, `fits`, `said`/`told`, `setting`, and `beyond`. Standard SFT overconfidence (`0.99` / `0.01`) breaks `THRESHOLDS` and causes false placements.
- **Existing probe sets and saved Jev baselines** (`probe/` and `probe/runs/`):
  - `probe/universal.yaml` (120 lines; Jev tuning baseline: 110/120 wanted, 0 wrong placements).
  - `probe/universal-holdout.yaml` (68 lines; Jev baseline: 65/68 wanted, 0 wrong placements).
  - `probe/universal-fresh.yaml` (28 lines; Jev honest baseline: 21/28 wanted, 0 wrong placements).
  - `probe/universal-step5.yaml` (35 lines), `probe/a4.yaml` (14 lines), `probe/glossary-progress.yaml` (22 lines), `probe/lines.yaml` (19 lines, slice catalog), `probe/holdout.yaml` (12 lines, slice catalog).
  - Saved Jev 1.14.0 JSON payloads live in `probe/runs/` (ignored by git) and can be replayed completely offline at $0 cost.
- **Local training & benchmark hardware** (checked on this machine):
  - GPU: **NVIDIA GeForce RTX 5090 (32,607 MiB VRAM, CUDA 13.4 driver 615.78.08)** — used strictly for training, data synthesis, and offline eval sweeps.
  - CPU: **AMD Ryzen 9 9950X (16 cores / 32 threads)**, **62 GiB RAM**.
  - Because a 9950X is much faster than an average writer's laptop, **all user-facing CPU latency benchmarks must also be measured pinned to 4 threads and 8 threads** (e.g. `taskset` / `OMP_NUM_THREADS` / `llama.cpp -t 4` and `-t 8`) with GPU disabled.

## Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| API contract | Keep the exact Jev `noul` / `choice` / `score` answer contract and 2-step `ask` shape | `src/core/resolve.ts`, `src/core/questions.ts`, caching, hover, custom parts, variants, and `scripts/probe.ts` stay 100% compatible with zero resolver rewrite |
| Pragmatic `fits` semantics | Train `fits:<part>` to be high **only** when that part + its available settings satisfy the *whole* directive without dropping bespoke mood, poetic imagery, custom art direction, or missing interactive behavior | Fixes noun-traps like *"a header that gives me the feeling I cooked steak this afternoon and didn't get to eat it"*: `part` still ranks `hero` #1 (so Similar parts works), while `fits:hero < 0.3` routes cleanly to `nothing-fits` → `::: new:` |
| Base model bake-off (Apache-2.0 only) | Test 3 candidates head-to-head: **`Qwen/Qwen3-0.6B`** (front-runner, 0.44B non-emb, ~380–400 MB Q4 GGUF), **`Qwen/Qwen3.5-0.8B`** (~480–550 MB Q4 GGUF, hybrid architecture), and **`answerdotai/ModernBERT-base`** (149M, ~150 MB INT8 ONNX) | Apache 2.0 allows unrestricted shipping. Comparing 0.6B/0.8B causal LMs against a 149M encoder empirically settles whether 149M can handle poetic traps and negation or whether 0.6B–0.8B is required |
| Inference speed mechanism | **Zero autoregressive generation.** For causal LMs: single-step logit readout (`Yes`/`No` for `noul`, option token softmax for `choice`/`score`) + **pinned catalog KV-cache prefix** so each directive prefills only ~20–40 new tokens in 2-step mode. For encoders: cached catalog embeddings + batched cross-encoder over top-2 parts | Prefilling 5,000 tokens per line on CPU is too slow; prefix pinning + 1-step logit readout targets 30–80 ms on laptop CPUs |
| Zero Jev distillation | **Never** train or distill shipped weights from Jev API responses or `probe/runs/` outputs. Synthesize training data from catalog schemas + open-weights Apache-2.0 teacher models (e.g. `google/gemma-4-E4B` or `Qwen3` 8B–14B running locally on the 5090) | Clean licensing and ToS hygiene for commercial or open-source distribution; `probe/runs/` stays strictly an evaluation benchmark |
| Locked eval vault | Lock `probe/universal-holdout.yaml`, `probe/universal-fresh.yaml`, `probe/a4.yaml`, `probe/glossary-progress.yaml`, plus 4 new suites in `probe/local/` (`poetic-traps.yaml`, `loose-functional.yaml`, `refine-eval.yaml`, `unseen-parts.yaml`). Never train on them, never mine errors from them, and run them only at defined checkpoints | Prevents the silent leakage and overfitting that ruin small-model benchmarks |
| Shipped runtime | Python + PyTorch strictly for training/eval under `ml/`. Shipped inference is **zero-Python, CPU-only** (native `llama.cpp` GGUF or ONNX `ort` runtime exposing the exact `/v1/systemone` JSON protocol locally, with `src/jev.ts` routed by an opt-in setting first) | Accessible to every writer on Mac and Linux with no Python environment, no GPU, and easy side-by-side A/B testing against Jev |
| Repo hygiene | Track small scripts/configs under `ml/` (including David's editable phrasing bank `ml/seeds/human-phrases.yaml`) and eval YAMLs under `probe/local/`. Put all datasets, checkpoints, base models, and quantized weights in `ml/artifacts/` (added to `.gitignore`) | Keeps git small, reproducible, and lets human phrasing seeds grow cleanly over time |

## The acceptance bar (hard ship gates)

A candidate model only wins—and only moves to Sitting 4 integration—if it clears **every** gate below on **CPU-only quantized weights** over the locked eval vault:

| Metric | Gate | Notes |
|---|---|---|
| **Wrong placements** (all locked `ask` suites combined) | **0** | Rubric's golden rule: better `unsettled` or `nothing-fits` than placing the wrong part |
| `probe/universal-holdout.yaml` (68) wanted | **>= 64 / 68** (Jev: 65/68) | Safe misses (`unsettled` with right part first, or setting left at default) only |
| `probe/universal-fresh.yaml` (28) wanted | **>= 21 / 28** (Jev: 21/28) | Honest generalization benchmark |
| `probe/local/poetic-traps.yaml` (40) | **>= 95%** `nothing-fits` or `unsettled` (**0 placed**); **>= 80%** `nothing-fits` | Noun-trap bespoke/mood/surreal directives must route to custom drafting, never silently place a plain part |
| `probe/local/loose-functional.yaml` (30) | **>= 85%** wanted (or `unsettled` with right part #1), **0 wrong** | Functional directives with zero catalog nouns (*"something to grab the attention of the readers"*) |
| `probe/local/refine-eval.yaml` (40) | **>= 90%** exact settings + `beyond` detection (**0 silent drops** of `beyond`) | Includes reverts to default (*"back to normal width"*) and negations |
| `probe/local/unseen-parts.yaml` (30) | **>= 85%** wanted, **0 wrong** | Zero-shot over 8 invented custom parts + 4 variants never seen in training |
| **CPU latency (`ask`, 2-step, pinned prefix, 4 threads)** | **median <= 80 ms**, **p95 <= 120 ms** | Measured with GPU disabled (`CUDA_VISIBLE_DEVICES=""`, `-t 4`); also report `-t 8` and full CPU |
| **CPU latency (`refine` and `rankThemes`, 4 threads)** | **median <= 50 ms** | Single small request |
| **Shipped weight size & RSS** | **<= 550 MB** on disk (target <= 400 MB), **<= 1.0 GB** peak RSS | 100% deterministic across repeated runs (temperature 0 / logit readout) |

---

## Sitting 1: Eval vault, Jev baseline replay, and CPU latency physics

**Goal:** Build the honest, leak-proof scorecard and prove the raw CPU latency physics of the 3 candidate base models *before* generating data or training a single weight.

**Files:** `.gitignore` (add `ml/artifacts/`), `ml/pyproject.toml`, `ml/eval.py`, `ml/bench_physics.py`, `probe/local/poetic-traps.yaml`, `probe/local/loose-functional.yaml`, `probe/local/refine-eval.yaml`, `probe/local/unseen-parts.yaml`, `docs/local-decision-findings.md`.

1. **Find out first** (record in `docs/local-decision-findings.md` before writing training code):
   - Confirm Python + `uv` (or venv) + PyTorch CUDA support for the **RTX 5090 (Blackwell `sm_120`, CUDA 13.4)** with a 5-second matmul smoke test on GPU.
   - Check whether `llama.cpp` (CPU build with prefix caching / `llama-server` or `llama-cpp-python`) and `onnxruntime` build/install cleanly on this machine, and verify whether `Qwen3-0.6B` and `Qwen3.5-0.8B` both support **KV-cache / recurrent-state prefix pinning** on CPU in `llama.cpp`. (Critical: `Qwen3.5-0.8B` uses Gated DeltaNet hybrid layers; verify how `llama.cpp` handles state save/restore for prefix reuse and what it costs in ms!)
   - Replay the latest saved `probe/runs/` files for `universal.yaml`, `universal-holdout.yaml`, `universal-fresh.yaml`, `a4.yaml`, and `glossary-progress.yaml` offline through `src/core/resolve.ts` (zero API calls) to establish exact reference numbers for Jev 1.14.0 on catalog v13.
2. **Author the 4 locked eval suites under `probe/local/`** (human-quality, American English, reviewed for zero ambiguity before any model sees them):
   - `probe/local/poetic-traps.yaml` (40 lines): bespoke, atmospheric, metaphorical, or custom-craft directives that **deliberately contain catalog nouns** (`header`, `quote`, `card`, `box`, `callout`, `list`, `gallery`, `timeline`, `hero`, `button`, `divider`, `footer`, `sidebar`), e.g. *"a header that gives me the feeling I cooked steak this afternoon and didn't get to eat it"*, *"a quote styled like a crumpled diner receipt with a coffee ring"*, *"a card that feels like a rain-streaked train window at dusk"*. Each entry specifies `want: nothing` and `nearest: <part>` (to verify `Similar parts` still surfaces the closest noun when helpful).
   - `probe/local/loose-functional.yaml` (30 lines): natural writer phrases containing **zero catalog part names** whose intent maps cleanly to a catalog part (e.g. *"something to grab the attention of the readers"*, *"break up this long stretch of text"*, *"let people jump straight to each section"*, *"show the three steps I took in order"*, *"put these two ideas side by side"*).
   - `probe/local/refine-eval.yaml` (40 lines): second-pass directives on pinned parts (`{ part, current, words, want_settings, want_beyond }`) covering: setting changes, explicit reverts to default (*"back to normal width"*, *"drop the shadow"*), negations (*"not centered"*, *"no border"*), look tweaks, and `beyond` triggers (*"make the corners look hand-torn"*, *"add a subtle snowfall behind it"*).
   - `probe/local/unseen-parts.yaml` (30 lines + embedded mini-catalog of 8 invented writing parts and 4 variants not in `catalogs/universal/catalog.yaml`, e.g. `recipe-card`, `book-shelf`, `changelog`, `footnote-box`, `quote--polaroid`, plus 6 OOD lines against that mini-catalog).
3. **Build the unified evaluator (`ml/eval.py`)**:
   - Evaluates any provider implementing the exact Jev `Answers` format (`noul`, `choice`, `score`) by invoking Rubric's real `src/core/resolve.ts` / `resolveRefine` (via a tiny Bun subprocess bridge so there is **zero logic drift** between Python eval and TypeScript production!).
   - Prints a single scorecard table: wanted rate, safe-unsettled rate, **wrong placements count** (with every wrong placement printed explicitly), Brier score / ECE calibration error on `fits`/`said`/`told`/`beyond`, and CPU timing (`median`, `p90`, `p95`, `max`) + peak RSS.
4. **CPU latency physics & zero-shot smoke test (`ml/bench_physics.py`)**:
   - Download official Apache-2.0 weights for `Qwen/Qwen3-0.6B`, `Qwen/Qwen3.5-0.8B`, and `answerdotai/ModernBERT-base` into `ml/artifacts/base/` (gitignored).
   - Measure **CPU-only** (`CUDA_VISIBLE_DEVICES=""`) end-to-end 2-step `ask` latency at **4 threads, 8 threads, and 16 threads** for:
     - `Qwen3-0.6B` (Q4_K_M GGUF) with pinned catalog prefix + 1-step logit readout,
     - `Qwen3.5-0.8B` (Q4_K_M GGUF) with prefix reuse + 1-step logit readout,
     - `ModernBERT-base` (INT8 ONNX) bi-encoder + batched cross-encoder over top-2 parts.
   - Measure zero-shot baseline accuracy on `probe/universal.yaml` (dev set only—**do not run the locked vault yet** except to verify the evaluator script parses them cleanly!).
   - **Physics gate:** Any candidate whose quantized CPU latency at 4 threads exceeds **150 ms median** even with prefix pinning is flagged or eliminated here before wasting training time.

**Stop condition for Sitting 1:** Report the RTX 5090 check, Jev offline replay baselines, all 3 candidates' CPU latency tables (4/8/16 threads) + disk/RAM footprints, and zero-shot scores on `probe/universal.yaml` in `docs/local-decision-findings.md`.

---

## Sitting 2: Synthetic dataset, pragmatic boundary construction, and leakage audit

**Goal:** Build a clean, diverse, leak-free synthetic dataset covering all 3 Jev tasks (`ask`, `refine`, `rankThemes`) and explicitly teaching the pragmatic `fits` boundary and zero-shot description reading.

**Files:** `ml/seeds/human-phrases.yaml` (David's editable phrasing bank), `ml/generate_data.py`, `ml/audit_data.py`, `ml/prompts.py` (exact deterministic prompt serialization for causal LMs and encoder pairs), `docs/local-decision-findings.md`.

1. **Design the exact prompt / input format (`ml/prompts.py`)**:
   - Must map cleanly 1:1 to `src/core/questions.ts` (`partQuestion`, `detailQuestions`, `lookQuestions`, `refineQuestions`, `themeQuestion`) so **any** catalog, skin, custom part, or variant works at inference time.
   - **For causal LMs (2-step with prefix pinning):**
     - **Static prefix** (pinned once per catalog version / `own` fingerprint): compact, deterministic catalog listing (`A: section — ...`, `B: hero — ...`, etc. — single-token option keys so `choice` probabilities are read directly from 1 logit vector over those exact option tokens!).
     - **Dynamic suffix** (~20–40 tokens): the writer's `directive` + `page`, ending at the single decision token.
     - **Step 2** (top-2 parts only): short shared prefix containing `(directive, page, candidate_part + its settings + look)`, followed by compact `noul` (`Yes`/`No` logit pair), `choice` (option token logits), and `score` (level token logits) queries—batched or prefix-shared over the directive!
     - **Critical detail:** Shuffle option letters/order randomly during training so the model **never** memorizes *"letter C = quote"* and truly attends to the descriptions!
   - **For ModernBERT (if still alive after Sitting 1):**
     - Bi-encoder contrastive pairs `(directive, part_description)` for `part` and `theme` ranking + cross-encoder pairs `(directive, structured question + option descriptions)` for `fits`, `said`, `told`, `beyond`, `setting`, `flag`.
2. **Synthesize the training, validation, and calibration sets (`ml/generate_data.py`)**:
   - Load `ml/seeds/human-phrases.yaml` first: include David's hand-written examples directly in the training split (upweighted, never leaked into `probe/local/`), and pass random subsets of them as style/voice seeds to the local teacher model so synthetic directives inherit real human phrasing (shorthand, casual tone, vague reader-goals, quirky poetic traps) rather than stiff textbook phrasing.
   - Run a strong Apache-2.0 local model on the RTX 5090 (e.g., `google/gemma-4-E4B` or `Qwen3-8B`/`14B`—verify what fits comfortably in 32 GB VRAM) combined with programmatic schema sampling from `catalogs/universal/catalog.yaml`, `catalogs/blog/catalog.yaml`, and `catalogs/universal/themes.yaml`.
   - Target **~35,000–50,000 total training examples** (plus **2,000 validation** and **2,000 calibration**, stratified with zero directive overlap across splits) across 7 explicit strata:
     1. **In-catalog `ask` (~35%):** All 40 writing parts + 19 site parts, single and multi-setting combos, `look` settings, `already` interactions (e.g. `"a big quote"` sets `size=large` without redundantly setting `look.text=bigger`), terse shorthand (`"tldr"`, `"heads up"`, `"two cols"`), casual prose, typos.
     2. **Loose functional intent (~10%):** Zero catalog part names, writer describes the *reader effect* (*"make people stop here"*, *"show what changed between v1 and v2"*, *"let them click to expand the details"*).
     3. **Poetic / bespoke noun-traps (~15%):** Directives containing real catalog nouns (`header`, `quote`, `card`, `box`, `callout`, `list`, `gallery`, `hero`, `button`, `divider`, `footer`, `sidebar`, `table`, `timeline`) combined with bespoke mood, surreal metaphors, physical craft, custom illustration, animation, or vibe that catalog settings cannot achieve → `part` target = closest noun's part (soft), **`fits` target = 0.0**!
     4. **Functional OOD hard negatives (~12%):** Plausible interactive/app widgets absent from the catalog (calculators, quizzes, polls, countdowns, live tickers, auth/paywalls, booking forms, file uploaders, collaborative editors, comment bots, shopping carts) → **`fits` target = 0.0**!
     5. **Genuine ambiguous / split directives (~5%):** Phrases legitimately straddling two parts (e.g., quote vs. testimonial, cards vs. gallery, callout vs. section) with soft target labels (`0.5 / 0.5`) so the model learns calibrated uncertainty (`unsettled`).
     6. **Second-pass `refine` (~13%):** Explicit setting changes, reverts to default (*"normal size"*, *"remove the shadow"*), negations (*"not centered"*), multi-setting tweaks, and `beyond=1` requests (both bespoke craft and unsupported structural changes).
     7. **Procedurally invented unseen parts, skins, and variants (~10%):** Generate 60+ realistic fictional parts and variants (with full descriptions, choice/level/flag settings, and directives) plus random catalog subsets (from 3 parts up to 60 parts) so the model learns description-grounded reasoning and generalizes zero-shot to custom user parts and variants!
   - Also include ~3,000 `rankThemes` pairs over `themes.yaml` + synthetic theme descriptions.
3. **Automated quality & zero-leakage audit (`ml/audit_data.py`)**:
   - Verify schema validity: every generated target must parse and pass `src/core/catalog.ts` validation.
   - **Strict leakage scrub:** Compare every generated `directive`/`words` against **every line in `probe/*.yaml` and `probe/local/*.yaml`** using exact match, lowercased/stemmed match, 4-gram Jaccard (> 0.5), and dense embedding cosine similarity (> 0.85). Automatically drop any near-duplicate and log the exact drop count.
   - Print class balance, length distribution, `fits=1` vs `fits=0` balance, `said=1` vs `said=0` balance, and manually inspect 50 random samples (including 15 poetic noun-traps and 15 unseen-part examples) to confirm high linguistic quality before training.

**Stop condition for Sitting 2:** Report dataset counts per stratum, leakage scrub counts (confirming 0 leaks into any eval file), and sample quality findings in `docs/local-decision-findings.md`.

---

## Sitting 3: Head-to-head training, calibration, and boundary sharpening

**Goal:** Train the surviving base models on the RTX 5090 using direct decision-logit losses + probability calibration, quantize them, and run one clean final bake-off on the locked eval vault to pick the winner.

**Files:** `ml/train_causal.py`, `ml/train_encoder.py` (if ModernBERT passed Sitting 1), `ml/calibrate.py`, `ml/export.py`, `docs/local-decision-findings.md`.

1. **Direct decision-logit training (not generic text SFT!)**:
   - **For `Qwen3-0.6B` / `Qwen3.5-0.8B` (`ml/train_causal.py`):**
     - Train directly on the **exact decision token logits** at the decision position (not full-sequence language modeling loss over the prompt!):
       - `choice` / `score`: cross-entropy / KL divergence masked strictly to the valid option tokens for that question (handles both hard labels and soft split targets).
       - `noul` (`fits`, `said`, `told`, `beyond`, flags): binary cross-entropy on `sigmoid(logit(Yes) - logit(No))`!
     - **Asymmetric safety weighting:** Apply higher loss weight (e.g. `2.0x–3.0x`, tuned on `val`) to false positives on `fits=0` (especially poetic noun-traps and functional OOD) and false negatives on `beyond=1`, directly optimizing for **0 wrong placements**.
     - Compare full fine-tune vs. LoRA (`r=32/64`) on `val` — on a 32 GB RTX 5090, full BF16 fine-tuning of a 0.6B–0.8B model takes minutes and often yields sharper calibration than low-rank adapters; verify empirically on `val`.
     - **Stage 2 boundary sharpening (hard-negative pass):** Evaluate the Stage 1 checkpoint on the **validation** set (never the locked holdout!), collect every false placement, overconfident `fits` error, and missed `said`/`beyond` case, upweight/mix with fresh hard negatives, and run a short low-LR refinement pass.
   - **For `ModernBERT-base` (`ml/train_encoder.py`, if it passed Sitting 1):**
     - Train bi-encoder (InfoNCE / MultipleNegativesRankingLoss) for fast retrieval/ranking + cross-encoder with the same calibrated BCE/KL + asymmetric false-positive weighting on `fits=0` and `beyond=1`.
2. **Post-hoc probability calibration (`ml/calibrate.py`)**:
   - Fit per-head scalar temperatures `T_part`, `T_fits`, `T_said`, `T_setting`, `T_told`, `T_beyond`, `T_theme` (and optional tiny bias offsets for `fits`/`beyond`) strictly on the **2,000-example calibration split** by minimizing NLL + ECE while verifying **0 wrong placements** on `val` under Rubric's unmodified `THRESHOLDS` in `src/core/questions.ts`.
   - Save the tiny calibration JSON alongside the exported model weights (about 10 floats).
3. **Quantization & export (`ml/export.py`)**:
   - Export causal winners to GGUF (`Q8_0`, `Q5_K_M`, `Q4_K_M`) and encoder winners to ONNX (`FP32`, `INT8`).
   - Measure quantization drop on `val` (`FP16` vs `Q8_0` vs `Q4_K_M` / `INT8`) to pick the smallest quantization with zero safety regression.
4. **One clean pass over the locked eval vault**:
   - Run `ml/eval.py` **once** on every quantized candidate against **all** locked suites (`universal-holdout`, `universal-fresh`, `a4`, `glossary-progress`, `poetic-traps`, `loose-functional`, `refine-eval`, `unseen-parts`) on **CPU-only** (4 threads, 8 threads, 16 threads).
   - Record the full side-by-side comparison table (including Jev 1.14.0 reference numbers) in `docs/local-decision-findings.md`.
   - **Decision rule:**
     - If one candidate clears **every** gate in "The acceptance bar", declare it the winner and proceed to Sitting 4.
     - If multiple clear every gate, pick the **faster and smaller** one on 4-thread CPU.
     - If **no** candidate clears the bar (especially 0 wrong placements or poetic-traps >= 95%), **stop here**, diagnose the exact failure clusters on `val` (do not overfit the locked vault), and report to David before starting a second data/training round.

**Stop condition for Sitting 3:** Complete side-by-side bake-off table (all metrics, all suites, 4/8/16-thread CPU latencies, quantization comparison, disk size, peak RSS) and explicit pass/fail verdict in `docs/local-decision-findings.md`.

---

## Sitting 4: Zero-Python CPU runtime and Rubric integration

**Goal:** Run the winning model locally with **zero Python** on CPU, wire it cleanly behind Rubric's existing Jev interface (`src/jev.ts`) with Jev kept intact for A/B testing, and verify end-to-end speed, determinism, and tests.

**Files:** `src/jev.ts`, `src/local-decider.ts` (or native runner under `runtime/` / `app/`), `scripts/probe.ts`, `test/local-decider.test.ts`, `testing/TESTING.md`, `CLAUDE.md`, `docs/local-decision-findings.md`.

1. **Zero-Python CPU runner**:
   - **If a GGUF causal model won (`Qwen3-0.6B` / `Qwen3.5-0.8B`):** Build a minimal native runner (either a tiny Rust binary wrapping `llama.cpp` / `llama-cpp-2` or a thin local HTTP/Unix-socket wrapper over `llama-server` with prompt-caching enabled) that implements the exact `/v1/systemone` request/response schema (`model`, `state`, `questions` → `answers` with `noul`/`choice`/`score` probabilities, using the saved calibration temperatures and pinned catalog prefix cache).
   - **If an ONNX encoder won (`ModernBERT-base`):** Build a minimal Rust binary using `ort` (ONNX Runtime CPU) + `tokenizers` that caches catalog embeddings per `(catalog.name, catalog.version, catalog.skin, catalog.own)` and serves the exact `/v1/systemone` response schema.
   - **Prefix/cache invalidation:** Key the pinned catalog prefix/embeddings by `(catalog.name, catalog.version, catalog.skin, catalog.own, place)` so keeping a new custom part, switching skins, or adding a variant refreshes automatically in < 200 ms.
   - **Determinism:** Single-pass logit readout with no sampling—assert 100% byte-identical `Answers` across two full runs over 200 lines.
2. **Wire into Rubric cleanly (`src/jev.ts` and `scripts/probe.ts`)**:
   - Keep `src/core/questions.ts` and `src/core/resolve.ts` **unchanged**.
   - Add an opt-in provider switch in `src/jev.ts` (e.g. `RUBRIC_DECIDER=local` and/or `RUBRIC_LOCAL_URL` + `RUBRIC_LOCAL_MODEL`) that routes `ask` (in 2-step mode), `refine`, `rankThemes`, and `traits` to the local runner while leaving remote Jev as the unchanged path when unset.
   - Cache key hygiene: return a versioned local model id (e.g. `rubric-local-qwen3-0.6b-v1`) in `Asked.model` so `.rubric/cache.json` cleanly separates local and Jev answers.
   - Extend `scripts/probe.ts` with `--local` so any probe YAML runs offline against the built-in model in seconds and saves results to `probe/runs/` in the exact same format.
3. **Tests and live-test rows**:
   - Run `bun test` and `bun run typecheck` — everything passes.
   - Add unit/integration tests (`test/local-decider.test.ts`, skipped cleanly when local weights aren't present on CI) verifying: `ask`, `refine`, `rankThemes`, custom unseen part, poetic noun-trap rejection, determinism, and clean shutdown (zero orphan processes).
   - Measure end-to-end TypeScript → local runner → `resolve()` latency on CPU (4 threads and 8 threads) and record in `docs/local-decision-findings.md`.
   - Add a live-test section to `testing/TESTING.md` (table format, one action a row) so David can run Rubric with `RUBRIC_DECIDER=local` against real writing—including poetic traps, loose functional directives, `refine`, `::: theme`, and keeping a custom part—and compare feel side-by-side against Jev.

**Stop condition for Sitting 4:** Passing `bun test` and `bun run typecheck`, end-to-end CPU timings and RSS in `docs/local-decision-findings.md`, updated `testing/TESTING.md` and `CLAUDE.md`, and clean zero-orphan process verification.

---

## After Sitting 4 (waits for David's live test)

Once David tests the local model in real writing sessions and confirms it feels indistinguishable from—or better than—Jev:
- **Sitting 5 (Packaging into `rubric-app`):** First-run model download with SHA-256 verification into `$XDG_DATA_HOME/rubric/models/` (or bundled option), make `local` the zero-config default (so Rubric works out of the box with no Jev key and offline), keep Jev as an optional setting in Settings (`Ctrl+,`), and benchmark on Mac (Apple Silicon + Intel) and Linux laptops.
- **Future investigation (Draft brief routing, example library, and structural spec — works with both local model and Jev):**
  - **Richer craft example library + dynamic routing:** Expand the catalog's `examples/` beyond the current static 4 (`EXAMPLES` in `src/server/draft.ts`) to cover more craft patterns (interactive widgets, media/figures, data/charts, atmospheric headers, margin notes, frame stand-ins). Route only the 2–3 best-matching examples into `brief.md` using the shared decision contract (extending `TRAITS` in `src/core/questions.ts`), so both remote Jev and the local model improve draft quality and trim brief tokens—especially in fast mode.
  - **Structured drafting spec from straightforward and poetic prose:** Investigate classifying a `::: new:` request against a small attribute catalog—base archetype / closest catalog ancestor, placement or frame slot (replacing naive word-splitting in `frameOf()`), content shape (`empty` vs. prose vs. `###` items via `rubric/sections.html` vs. media), and capabilities (CSS motion + `prefers-reduced-motion`, `look-surface`, inline SVG, interactive JS)—and passing that structured spec to the drafter **alongside the writer's verbatim prompt**.
  - **Guardrail & verification:** Keep the spec focused on structural/engineering invariants rather than prescribing visual taste on poetic prompts (so frontier drafters keep full creative freedom). Validate net lift via A/B comparisons in `scripts/bench.ts` (across both fast and strong drafters) before turning it on by default.

## Rules for the session

- **No calls to live Jev, no real drafts, no paid APIs.** Never read `.env`, never pass `--live` or set `LIVE`.
- **Zero Jev distillation.** Never train on or distill from Jev API responses or `probe/runs/` answers; use saved runs strictly for offline metric comparison.
- **Zero holdout leakage.** Never train on, generate paraphrases from, or mine errors from `probe/universal-holdout.yaml`, `probe/universal-fresh.yaml`, `probe/a4.yaml`, `probe/glossary-progress.yaml`, or `probe/local/*.yaml`.
- **Honest CPU benchmarking.** Always report CPU-only latency (`CUDA_VISIBLE_DEVICES=""` / `n_gpu_layers=0`) at **4 threads** and **8 threads** in addition to full CPU; never pass RTX 5090 GPU latency off as user latency.
- **Keep git clean.** Put all generated datasets, checkpoints, base models, and quantized weights inside gitignored `ml/artifacts/`. Never commit binary weights or datasets.
- **No window on David's display.** Do not touch `testing/` except `testing/TESTING.md`. Do not commit. Stop every background server/process started by the session and verify it is gone.

## Decisions the build made

One line each: what was chosen, and why the plan did not settle it.

- **Python environment (`ml/pyproject.toml`):** Pinned Python 3.12 via `uv` (`torch==2.11.0+cu128` from `pytorch-cu128`) because host Python is 3.14/3.15 without CUDA/ORT wheel coverage.
- **Native `llama.cpp` logit worker (`ml/llama_worker.cpp`):** Built CPU-only upstream `llama.cpp` (`1.1.0-dev`) and a thin C++ NDJSON worker over `libllama.so` instead of `llama-cpp-python` or `llama-server` so both `Qwen3` and `Qwen3.5` (Gated DeltaNet) get bit-exact copy-on-write `llama_memory_seq_cp` prefix pinning and direct single-pass logit readout with zero HTTP/generation overhead.
- **Historical Jev replay alignment (`ml/resolve_bridge.ts`):** Added opt-in `remap_aliases` (`post-list -> posts`) and `prune_unasked` (for `callout.icon` / `gallery.motion` absent in `@3` snapshots) strictly for replaying historical `probe/runs/` files against catalog v14 without fabricating answers; live/local model eval leaves both flags off.
- **Loose-functional `"something to grab the attention of the readers"` (`probe/local/loose-functional.yaml`):** Kept the plan's verbatim phrase with `want: callout` and `also_ok: [hero, call-to-action]` so an inherently broad reader-goal phrase doesn't cause false wrong-placement penalties when another valid attention-grabbing part is chosen; all other 29 lines are single-part unambiguous.
- **Single-pass Step-2 physics measurement (`ml/bench_physics.py`):** Measured both zero-shot branched Step 2 and trained single-pass multi-readout Step 2 for causal LMs because branched Step 2 exceeded 500 ms at 4 threads while single-pass Step 2 cleared the 150 ms gate (~96 ms).
- **Local teacher (`ml/generate_data.py`):** Used Apache-2.0 `Qwen/Qwen3-8B` BF16 (`batch_size=64`, `use_kernels=False`, no-think ChatML) on the RTX 5090 — fits 16 GB VRAM with fast batched generation (~7.2 min for 43.6k raw examples) and zero remote kernel fetches.
- **Dense leakage embedder (`ml/audit_data.py`):** Used Apache-2.0 `sentence-transformers/all-MiniLM-L6-v2` instead of raw `ModernBERT-base` for the `> 0.85` cosine scrub because un-fine-tuned MLM embeddings are anisotropic (`0.88–0.96` on unrelated sentences).
- **Alignment filler scrub (`ml/audit_data.py`):** Added automated filtering of raw `key=value` lines, `<part> : ` refine prefixes, and low-alignment generic filler lines (`cosine < 0.18` / `0.14` to target part description) caught during manual 50-sample inspection.
- **Readout-only `lm_head` projection & LoRA `r=32` (`ml/train_causal.py`):** Projected `lm_head` strictly at `?` readout positions (cutting GPU training time ~3x) and empirically compared Full BF16 vs. merged LoRA `r=32` on `Qwen3-0.6B`, selecting LoRA `r=32` (higher `val` score `2.769` vs `2.755`, 3x faster, and `0` vs `2` silent `beyond` drops after quantization).
- **Post-quantization INT8 recalibration (`ml/calibrate.py`):** Added `--kind onnx-encoder` to fit `calibration-int8.json` directly on quantized ONNX logits on `cal.jsonl`, compensating for dynamic `QInt8`'s `+1.1..+1.5` logit shift (`said` ECE `0.0316 -> 0.0039`).
- **Pre-tokenized multi-readout & slot reuse (`ml/llama_worker.cpp`, `ml/export.py`):** Extended `score_single_pass_multi` to accept exact pre-tokenized segment arrays (preventing BPE merge drift vs. training) and reused `slot 0` for the active `(catalog, place)` prefix and `slot 1` for `look` with `n_ctx=2048, n_seq_max=3`.
- **Round 2 automated setting verifier & sibling enrichment (`ml/generate_data.py`, `ml/audit_data.py`):** Added single-forward-pass `Qwen3-8B` Yes/No verification (`score_yes_no_batch`) to strip unmentioned setting labels and drop contradictory `refine` rows, plus top-3 nearest sibling/tempting-part enrichment via `all-MiniLM-L6-v2`.
- **Compacted prompts & Fake-INT8 QAT (`ml/prompts.py`, `ml/train_encoder.py`, `ml/export.py`):** Compacted causal readout tags (`|{name}?` + `=?`) and trimmed verbose descriptions (cutting 4t `Qwen3-0.6B` latency from `127 -> 85 ms` ask, `101 -> 62 ms` refine, `82 -> 50 ms` themes), and implemented per-channel symmetric INT8 weight + per-token UINT8 activation `FakeQuantLinear` QAT matching ORT `per_channel=True` `QInt8`.
- **Direct native stdio worker over `libllama.so` (`src/local-decider.ts`):** Connected Bun directly to our compiled CPU-only `llama_worker` over NDJSON stdio (instead of a separate HTTP daemon) for zero-Python, zero-port-binding, sub-millisecond IPC while still honoring `RUBRIC_LOCAL_URL` for external `/v1/systemone` servers; fixed `include_look=True` on hard-sibling negatives in `ml/train_causal.py` for Round 3.
- **Round 3 `n_ctx=3072, n_seq_max=4` & quantized `gguf-causal` calibration (`src/local-decider.ts`, `ml/calibrate.py`):** Adopted `n_ctx=3072, n_seq_max=4` (giving `theme` its own `slot 3` so opening the Theme picker never evicts writing `slot 0`) after verifying `Q5_K_M` peak RSS stayed at `858–865 MiB <= 900 MiB`, and added `--kind gguf-causal` calibration directly on quantized `llama_worker` logits over `cal.jsonl` + `val.jsonl`.
- **Round 4 adaptive Step-1 budget, native 10-trait `traits()` readout, and NLL-anchored calibration (`ml/prompts.py`, `src/local-decider.ts`, `ml/train_causal.py`, `ml/calibrate.py`):** Used `72`-char Step-1 descriptions for catalogs `> 20` parts (`728t` writing prefix) and `128` chars for `<= 20` parts; sent all 10 `TRAITS` untruncated (`128` chars, trailing `?` stripped) in one standalone pass with a dedicated calibrated `"traits"` head (`T_traits`, `b_traits`); rebalanced `fits` training weights (`1.5 / 2.0 / 1.5`) and anchored `gguf-causal` calibration near `cal.jsonl`'s NLL fit (`T_part <= 1.25`); added a Node 26 fallback in `ml/eval.py`'s `find_bun()`.
- **Round 6 concurrent `llama-server` teacher backend & dual-split trap-zero calibration (`ml/generate_data.py`, `ml/calibrate.py`):** Added `--teacher-url` (`LlamaServerTeacher`) using threaded `/v1/chat/completions` (`enable_thinking: false`) + `/completion` (`n_predict: 1, n_probs: 16`, probed via `/apply-template`) with Rubric-rule-aware verification prompts, and tightened `gguf-causal` safety calibration to enforce `trap_placed=0` on both `val` and `cal` across a wider `b_fits` Pareto frontier.

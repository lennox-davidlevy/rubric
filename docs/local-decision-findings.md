# Local decision model findings

Measured on AMD Ryzen 9 9950X (16 cores / 32 threads, AVX-512/AVX2, 62 GiB RAM) and NVIDIA GeForce RTX 5090 (32,607 MiB VRAM, compute capability 12.0 / `sm_120`, driver 615.78.08 / CUDA 13.4).

---

## Sitting 1 — Find out first (2026-12-02)

### 1. Python environment and RTX 5090 (`sm_120`) GPU smoke test

- Managed via `uv 0.13.9` with `ml/pyproject.toml` pinning CPython 3.12 (`3.12.16` in `ml/.venv/`), since system Python is 3.14.8 and `mise` Python is 3.15.2.
- **PyTorch:** `2.11.0+cu128` (`pytorch-cu128` wheel index) detects `NVIDIA GeForce RTX 5090` with `torch.cuda.get_device_capability(0) == (12, 0)`.
- **GPU matmul smoke test (`4096x4096` BF16, 5 warmup + 50 timed iterations):** `0.728 ms` per matmul (**188.7 TFLOPS**). Works cleanly with zero workarounds.
- **ONNX Runtime:** `onnxruntime==1.32.0` (`CPUExecutionProvider` available). `answerdotai/ModernBERT-base` exports cleanly to FP32 ONNX (`596.6 MB`, `max_abs_diff <= 4.2e-5`, cosine `1.000000` vs PyTorch across variable batch sizes and sequence lengths) and quantizes to INT8 ONNX (`150.0 MB` via `quantize_dynamic`, `3.38 ms` median for a single 12-token encode at 4 CPU threads). Note: naive `QInt8` dynamic quantization without per-channel/op filtering dropped raw pretrained mean-pooled cosine to `0.85–0.95` vs FP32; we will verify `per_channel=True` / selective MatMul quantization in `bench_physics.py` and Sitting 3.

### 2. CPU-only `llama.cpp` build and prefix pinning (`Qwen3-0.6B` & `Qwen3.5-0.8B`)

- **Build:** Cloned upstream `ggml-org/llama.cpp` (`1.1.0-dev`, ggml `1.1.1`) into `ml/artifacts/llama.cpp` and compiled CPU-only (`-DGGML_CUDA=OFF -DGGML_VULKAN=OFF -DGGML_NATIVE=ON -DBUILD_SHARED_LIBS=ON`) with `cmake 4.5.1` + `ninja 1.13.2` (from `ml/.venv`) and GCC 16.2.1. Produced `libllama.so`, `llama-server`, `llama-quantize`, and `llama-bench`.
- **Official Apache-2.0 weights converted directly from HuggingFace to `Q4_K_M` GGUF:**
  - `Qwen/Qwen3-0.6B` (`Qwen3ForCausalLM`, 28 full-attention layers, 151,936 vocab): **462 MB** on disk (`456.11 MiB`, 5.09 BPW).
  - `Qwen/Qwen3.5-0.8B` (`Qwen3_5ForConditionalGeneration`, 24 layers: 18 Gated DeltaNet recurrent + 6 attention, 248,320 vocab): **522 MB** on disk (`511.50 MiB`, 5.55 BPW). Natively supported via `LLM_ARCH_QWEN35` and `llama-memory-hybrid`.
- **Prefix pinning & recurrent-state save/restore findings (CPU-only, `CUDA_VISIBLE_DEVICES=""`, `n_gpu_layers=0`):**
  - `llama_memory_hybrid` (`llama-memory-hybrid.cpp` + `llama-memory-recurrent.cpp`) implements **copy-on-write `llama_memory_seq_cp(mem, 0, 1, -1, -1)`** for both attention KV cells and Gated DeltaNet recurrent states!
  - Pinning a ~1,000-token catalog prefix in `seq_id = 0` and forking to `seq_id = 1` via `seq_cp` + decoding a 22-token directive suffix + reading exact logits (`llama_get_logits_ith`) + `seq_rm(1)` is **bit-for-bit identical** to a fresh full decode (`max_abs_diff_vs_full = 0.000000`, `max_abs_diff_determinism = 0.000000` across all vocab logits for both models!).
  - **`seq_cp` overhead:** `0.033–0.038 ms` (35 microseconds) for both models.
  - **Explicit RAM state save/restore (`llama_state_seq_get_data` / `set_data`):**
    - `Qwen3-0.6B` (1,011 prefix tokens): `110.59 MiB` state, `5.42 ms` save, `5.40 ms` restore.
    - `Qwen3.5-0.8B` (1,053 prefix tokens): **`31.63 MiB` state** (3.5x smaller because 18/24 layers are fixed-size recurrent state!), `1.45 ms` save, `1.62 ms` restore.
  - **Single-step pinned suffix decode microbenchmark (~1,011–1,053 prefix tokens + 22 suffix tokens):**

| Model (Q4_K_M) | Prefix prefill (4t) | Pinned suffix (4t) | Pinned suffix (8t) | Pinned suffix (16t) | Prefix state size | Bit-exact vs full |
|---|---:|---:|---:|---:|---:|---|
| `Qwen3-0.6B` | 879.2 ms | 59.7 ms | 38.5 ms | 27.9 ms | 110.6 MiB | yes (`0.000000`) |
| `Qwen3.5-0.8B` | 1129.4 ms | **39.9 ms** | **24.5 ms** | **22.4 ms** | **31.6 MiB** | yes (`0.000000`) |

  - **Key architectural surprise:** `Qwen3.5-0.8B` is **33% faster** than `Qwen3-0.6B` on pinned-prefix suffix decode at 4 CPU threads (`39.9 ms` vs `59.7 ms`), because 18 of its 24 layers are O(1) Gated DeltaNet recurrent updates rather than attending over 1,000+ prefix KV tokens, and it has 24 layers vs 28.

### 3. Offline Jev `jev-1.14.0` baseline replay (`src/core/resolve.ts`, $0 cost)

Replayed the latest saved `probe/runs/*.json` files offline through Rubric's real `src/core/resolve.ts` against `catalogs/universal/catalog.yaml` (**version 14**: 59 parts — 40 `writing`, 19 `site`; alias `post-list -> posts`). For historical `@3` runs captured before `callout.icon` and `gallery.motion` were added, those two unasked settings were pruned per-run rather than fabricating answers; `post-list` keys were mapped through `catalog.aliases`. All replayed counts matched stored `run.ok` values 100%.

| Suite | Saved run file | Capture catalog | Lines | Wanted | Wrong placements | Safe unsettled | Setting miss | Other miss | Nothing exact / unsettled / wrong | Jev ms (med / p90 / p95 / max) |
|---|---|---|---:|---:|---:|---:|---:|---:|---|---|
| `probe/universal.yaml` (hist. ref) | `2026-11-01T21-53-22-928Z-universal-steps-1.json` | `universal@3` | 120 | **110/120** (91.7%) | **0** | — | — | — | — | — |
| `probe/universal.yaml` (latest) | `2026-11-13T18-23-45-032Z-universal-steps-1.json` | `universal@10` | 120 | **106/120** (88.3%) | **1*** | 6 | 5 | 2 | 5 / 3 / 0 (of 8) | 178 / 245 / 374 / 703 |
| `probe/universal-holdout.yaml` | `2026-11-01T21-53-35-783Z-universal-steps-1.json` | `universal@3` | 68 | **65/68** (95.6%) | **0** | 2 | 1 | 0 | 10 / 2 / 0 (of 12) | 177 / 209 / 241 / 611 |
| `probe/universal-fresh.yaml` | `2026-11-01T21-53-40-927Z-universal-steps-1.json` | `universal@3` | 28 | **21/28** (75.0%) | **0** | 7 | 0 | 0 | 8 / 5 / 0 (of 13) | 177 / 203 / 224 / 313 |
| `probe/a4.yaml` | `2026-11-13T18-23-21-672Z-universal-steps-1.json` | `universal@10` | 14 | **7/14** (50.0%) | **0** | 3 | 4 | 0 | 1 / 0 / 0 (of 1) | 208 / 331 / 398 / 398 |
| `probe/glossary-progress.yaml` | `2026-11-16T18-18-36-335Z-universal-steps-1.json` | `universal@13` | 22 | **21/22** (95.5%) | **1** | 0 | 0 | 0 | 3 / 0 / 0 (of 3) | 110 / 133 / 148 / 156 |

- **Notes on the two wrong placements in latest runs:**
  - `*` In `probe/universal.yaml` (`universal@10`), the sole "wrong" placement is `"a map of where we met"` → `map` (`fits=0.82`), whereas `probe/universal.yaml` (authored on `universal@1`, before `map` existed) still lists `want: embed`. That is a stale dev-set label, not a real Jev error; `probe/universal.yaml` was left unmodified pending David's approval.
  - In `probe/glossary-progress.yaml` (`universal@13`), `"ticks down the side, with the sections, that show where I am"` resolved to `page-contents` (`fits=0.93`) instead of `reading-progress style=ruler`.
- **Note on catalog version:** `catalogs/universal/catalog.yaml` is currently **version 14** (plan noted version 13 from 2026-11-28; v14 renamed `post-list` → `posts` via `formerly: post-list`).

### 4. Locked eval vault & unified evaluator (`ml/eval.py` + `ml/resolve_bridge.ts`)

- Authored all 4 locked suites under `probe/local/` (American English, validated against `catalogs/universal/catalog.yaml` v14 with zero duplicates against `ml/seeds/human-phrases.yaml` or `probe/universal.yaml`):
  - `probe/local/poetic-traps.yaml`: **40 lines** (32 writing, 8 site), every line containing a real catalog noun with `want: nothing` and validated `nearest` part.
  - `probe/local/loose-functional.yaml`: **30 lines** (24 writing, 6 site), verified **0 catalog part-name words or stems** across all 30 lines.
  - `probe/local/refine-eval.yaml`: **40 lines** (37 writing, 3 site) covering straight setting changes (10), explicit reverts to default (8), negations (6), look tweaks & `already` interactions (6), and `beyond: true` triggers (10).
  - `probe/local/unseen-parts.yaml`: **30 lines** (16 invented-part, 8 variant, 6 OOD) + embedded 12-part mini-catalog `unseen-eval@1` (8 invented writing parts exercising `choice`, `level`, and `flag` settings + 4 base parts with `variant` choice settings).
- Verified `ml/eval.py --verify-parse` parses and validates all 9 suites (dev + 8 locked) through Rubric's real `src/core/catalog.ts`, `src/core/questions.ts`, and `src/core/resolve.ts` via `ml/resolve_bridge.ts`. None of the locked suites were evaluated against any candidate model in Sitting 1.
- Jev 1.14.0 offline replay calibration metrics from `ml/eval.py --provider jev-replay`:
  - `probe/universal.yaml`: `fits` Brier `0.031` / ECE `0.120`; `said` Brier `0.030` / ECE `0.111`.
  - `probe/universal-holdout.yaml`: `fits` Brier `0.036` / ECE `0.102`; `said` Brier `0.048` / ECE `0.189`.
  - `probe/universal-fresh.yaml`: `fits` Brier `0.063` / ECE `0.159`; `said` Brier `0.034` / ECE `0.157`.
  - `probe/a4.yaml`: `fits` Brier `0.035` / ECE `0.150`; `said` Brier `0.094` / ECE `0.195`.
  - `probe/glossary-progress.yaml`: `fits` Brier `0.036` / ECE `0.149`; `said` Brier `0.024` / ECE `0.123`.

---

## Sitting 1 — CPU latency physics & zero-shot dev-set benchmark (`ml/bench_physics.py`, 2026-12-02)

All runs strictly CPU-only (`CUDA_VISIBLE_DEVICES=""`, `n_gpu_layers=0`, `CPUExecutionProvider`, `OMP_NUM_THREADS=T`) over all **120 lines** of `probe/universal.yaml` (dev set only). Each candidate ran in its own isolated native/ORT worker process for honest peak RSS measurement.

### Disk & RAM footprints

| Candidate | Format | Disk size | Peak RSS (zero-shot branched / ORT) | Peak RSS (lean single-pass, `n_ctx=2048, n_seq_max=4`) | Catalog prefix / cache refresh (4t) |
|---|---|---:|---:|---:|---:|
| `Qwen/Qwen3-0.6B` | `Q4_K_M` GGUF | **484.2 MB** (461.8 MiB) | 985.9 MiB | **983.9 MiB** | 754.6 ms (writing, 890 tok) / 327.7 ms (site, 424 tok) |
| `Qwen/Qwen3.5-0.8B` | `Q4_K_M` GGUF | **547.3 MB** (522.0 MiB) | 1131.5 MiB | **970.8 MiB** | 994.7 ms (writing, 931 tok) / 463.7 ms (site, 444 tok) |
| `answerdotai/ModernBERT-base` | `INT8` ONNX | **150.0 MB** (143.0 MiB) | **361.4 MiB** | **361.4 MiB** | **151.9 ms** (writing, 40 parts) / **54.8 ms** (site, 19 parts) |

### Full 2-step `ask` CPU latency across 4, 8, and 16 threads

#### A. Zero-shot end-to-end 2-step `ask` (`probe/universal.yaml`, 120 lines)

For causal LMs, Step 1 uses pinned catalog prefix + 1-step logit readout; Step 2 evaluates per-question branched suffixes (`fits`, `said`, `look-said`, plus triggered `setting`/`look`) sharing a decoded directive prefix. For `ModernBERT-base`, Step 1 is bi-encoder cosine retrieval against cached catalog embeddings and Step 2 is a single batched cross-encoder forward pass over top-2 parts + `look` (median batch size 7 pairs).

| Candidate | Threads | Step 1 med (ms) | Step 2 med (ms) | Total 2-step med (ms) | p90 (ms) | p95 (ms) | Max (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `Qwen3-0.6B` (Q4_K_M, branched Step 2) | **4** | 76.5 | 451.9 | **532.9** | 623.6 | 786.3 | 812.1 |
| `Qwen3-0.6B` (Q4_K_M, branched Step 2) | **8** | 47.2 | 271.4 | **321.5** | 375.4 | 459.1 | 496.8 |
| `Qwen3-0.6B` (Q4_K_M, branched Step 2) | **16** | 32.9 | 203.8 | **237.9** | 277.2 | 340.5 | 345.3 |
| `Qwen3.5-0.8B` (Q4_K_M, branched Step 2) | **4** | 47.1 | 876.1 | **925.4** | 1102.0 | 1121.4 | 1154.0 |
| `Qwen3.5-0.8B` (Q4_K_M, branched Step 2) | **8** | 29.2 | 543.2 | **574.4** | 677.0 | 698.4 | 721.9 |
| `Qwen3.5-0.8B` (Q4_K_M, branched Step 2) | **16** | 26.1 | 486.1 | **512.8** | 605.4 | 622.5 | 898.1 |
| `ModernBERT-base` (INT8 ONNX, bi+cross) | **4** | **3.9** | **26.8** | **30.6** | **42.5** | **46.0** | **73.7** |
| `ModernBERT-base` (INT8 ONNX, bi+cross) | **8** | **4.0** | **22.1** | **26.6** | **45.1** | **49.7** | **56.6** |
| `ModernBERT-base` (INT8 ONNX, bi+cross) | **16** | 5.0 | 52.2 | 57.9 | 78.9 | 83.1 | 108.1 |

*(Note: ModernBERT's slowdown at 16 threads vs 8 threads is standard ONNX Runtime thread-pool contention across dual CCDs on the 9950X for small batch sizes; 4–8 intra-op threads is the sweet spot.)*

#### B. Causal LM trained-architecture physics: Step 1 pinned + Step 2 single-pass multi-readout (`n_ctx=2048, n_seq_max=4`)

Because multi-branch Step 2 runs 8–14 separate suffixes (failing the 150 ms gate on both causal models), we also measured the exact latency of **single-pass multi-position Step-2 readout** (where a fine-tuned causal LM in Sitting 3 reads `fits` + `said` + `setting` + `look` logits from multiple readout positions in ONE forward pass, either standalone ~95 tokens or continuing off a pinned static `look` prefix ~55 new tokens):

| Candidate | Threads | Step 1 pinned (ms) | Step 2 single-pass standalone (ms) | Total standalone med / p95 (ms) | Step 2 single-pass pinned-look (ms) | Total pinned-look med / p95 (ms) |
|---|---:|---:|---:|---:|---:|---:|
| `Qwen3-0.6B` (Q4_K_M) | **4** | 47.3 | 65.1 | **111.7** / 118.9 | 48.3 | **95.5** / 101.1 |
| `Qwen3-0.6B` (Q4_K_M) | **8** | 28.4 | 37.4 | **66.1** / 67.7 | 28.0 | **55.6** / 58.2 |
| `Qwen3-0.6B` (Q4_K_M) | **16** | 20.8 | 32.0 | **52.6** / 55.9 | 22.3 | **43.3** / 45.8 |
| `Qwen3.5-0.8B` (Q4_K_M) | **4** | **32.6** | 96.9 | **128.0** / 132.0 | 65.3 | **96.2** / 101.9 |
| `Qwen3.5-0.8B` (Q4_K_M) | **8** | **20.8** | 54.9 | **75.5** / 78.2 | 37.7 | **57.8** / 61.3 |
| `Qwen3.5-0.8B` (Q4_K_M) | **16** | **18.9** | 43.2 | **61.8** / 65.6 | 29.8 | **48.6** / 50.0 |

### Zero-shot baseline scores on `probe/universal.yaml` (120 lines, dev set ONLY)

All three candidates produced **100% deterministic** identical outputs across 4, 8, and 16 CPU threads.

| Candidate (zero-shot, untrained) | Wanted | Top-1 part (of 112) | Safe unsettled | Wrong placements | Setting miss | False nothing | `fits` Brier / ECE | `said` Brier / ECE |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `Qwen/Qwen3-0.6B` (Q4_K_M) | 5/120 (4.2%) | 10/112 (8.9%) | 4 | 57 | 3 | 51 | 0.442 / 0.443 | 0.856 / 0.856 |
| `Qwen/Qwen3.5-0.8B` (Q4_K_M) | 8/120 (6.7%) | **36/112 (32.1%)** | 33 | **0** | 3 | 76 | **0.145 / 0.193** | **0.164 / 0.291** |
| `answerdotai/ModernBERT-base` (INT8) | 0/120 (0.0%) | **36/112 (32.1%)** | 44 | **0** | 0 | 76 | 0.157 / 0.125 | 0.186 / 0.310 |

*(Note: `Qwen3-0.6B` zero-shot collapsed onto a few option letters in 40-way multiple choice with overconfident `Yes` logits on `fits`/`said`, causing 57 wrong placements; `Qwen3.5-0.8B` had far stronger zero-shot instruction following and calibration; `ModernBERT-base` is an un-fine-tuned MLM scored with raw cosine heuristics.)*

### 150 ms 4-thread physics gate verdict

1. **`answerdotai/ModernBERT-base` (INT8 ONNX) — CLEAR PASS (`30.6 ms` median, `46.0 ms` p95 at 4 threads, `150 MB` disk, `361 MiB` RSS).** Already beats the final **80 ms median / 120 ms p95** ship gate by > 2.5x with massive headroom for both disk and RAM. Advances to Sitting 2 & 3; the open question for Sitting 3 is accuracy/calibration on poetic traps and negation at 149M parameters.
2. **Causal LMs with per-question branched Step 2 — ELIMINATED (`532.9 ms` for `Qwen3-0.6B`, `925.4 ms` for `Qwen3.5-0.8B` at 4 threads).** Multi-question branching in Step 2 is physically impossible under the 150 ms gate on CPU (especially on `Qwen3.5-0.8B`, where Gated DeltaNet recurrent state does not amortize parallel sequence branching).
3. **`Qwen/Qwen3-0.6B` & `Qwen/Qwen3.5-0.8B` with single-pass multi-readout Step 2 — CONDITIONAL PASS (`95.5 ms` and `96.2 ms` median at 4 threads with pinned `look`, `111.7 ms` and `128.0 ms` standalone; both `< 150 ms` physics gate).**
   - **Important pushback / caveat for Sitting 2 & 3:** Even with single-pass multi-readout + pinned `look` prefix, BOTH `Qwen3-0.6B` (`95.5 ms`) and `Qwen3.5-0.8B` (`96.2 ms`) sit **above the 80 ms 4-thread ship gate** (though comfortably below 80 ms at 8 threads: `55.6 ms` and `57.8 ms`). Reaching `<= 80 ms` at 4 threads with a causal LM will require **explicitly designing `ml/prompts.py` in Sitting 2 around single-pass multi-position readout** (shortening the Step-2 token budget to ~35–40 new tokens, or combining `part` + `fits` into a single 1-step pass on `Qwen3.5-0.8B`), plus keeping `n_ctx=1536, n_batch=256` to hold peak RSS comfortably below 850 MiB (currently 971–984 MiB vs the 1024 MiB ceiling). Neither causal model is eliminated yet because both pass the 150 ms Sitting-1 gate under single-pass Step 2.

---

## Sitting 2 — Prompt serialization, synthetic dataset, and zero-leakage audit (2026-12-02)

### 1. Deterministic prompt & pair serialization (`ml/prompts.py`)

- Maps 1:1 to `src/core/questions.ts` (`partQuestion`, `detailQuestions`, `lookQuestions`, `refineQuestions`, `themeQuestion`) dynamically over any catalog, skin, custom part, or variant.
- **Causal LMs (`Qwen3-0.6B`, `Qwen3.5-0.8B`):**
  - Verified **85 shared single-token ASCII keys** across both tokenizers (covers all 59 parts and all 72 themes).
  - Step 1 (`part` / `theme`): static pinned catalog/theme prefix + ~10–17 token dynamic suffix (`Qwen3-0.6B`: `867+17t` writing, `2395+10t` 72 themes; `Qwen3.5-0.8B`: `909+17t` writing, `2392+10t` 72 themes). Option order is shuffled randomly during training.
  - Step 2 (`ask` details + `look`) and `refine`: **single-pass multi-position readout** reusing a static pinned `look` prefix (`144t`) for writing parts, with segment-boundary tokenization ending on `?` (token `30`) followed by a fixed neutral placeholder `" _ "` (`140–144t` new tokens for a 2-setting writing part + all 4 look settings, 13 readouts in one forward pass, zero BPE boundary merges and zero train/inference mismatch).
- **Encoder (`ModernBERT-base`):** Bi-encoder pairs `(query, candidate)` for `part`/`theme` and structured cross-encoder pairs `(query, question)` for `fits`, `said`, `flag`, `look-said`, `told`, `beyond`, and option scoring.

### 2. Synthetic dataset generation (`ml/generate_data.py` on RTX 5090)

- **Teacher:** Official Apache-2.0 `Qwen/Qwen3-8B` running locally in BF16 on the RTX 5090 (`batch_size=64`, `attn_implementation="sdpa"`, `use_kernels=False`, no-think ChatML). Zero Jev API calls, zero `probe/runs/` reads, zero reads of `probe/*.yaml` or `probe/local/*.yaml`.
- **Sources:** `catalogs/universal/catalog.yaml` (v14), `catalogs/blog/catalog.yaml` (v2), `catalogs/universal/themes.yaml` (72 themes), and `ml/seeds/human-phrases.yaml` (15 hand-written seeds included directly in `train` at `3.0x` weight and used as style inspiration without verbatim echoing).
- **Runtime:** Generated **43,616 raw examples** across all 7 strata + `rankThemes` + **71 validated invented parts** and **24 synthetic variants** across **24 synthetic mini-catalogs** (sizes 4–55 parts) in **7.19 minutes**.

### 3. Automated schema validation, zero-leakage scrub & balance audit (`ml/audit_data.py`)

- **Catalog validation:** All **26 / 26** catalogs (`universal`, `blog`, `unseen_cat_00..23`) validated cleanly through Rubric's real `src/core/catalog.ts` via `ml/resolve_bridge.ts`.
- **Hygiene & dedup:** Dropped 869 malformed / raw `key=value` / negative-constraint filler lines, cleaned 338 accidental `<part> : ` refine prefixes, dropped 988 internal exact duplicates, and dropped 2,474 low-alignment generic filler lines (`in_catalog`: 1,758; `loose_functional`: 712; `unseen_parts`: 4) using `all-MiniLM-L6-v2` similarity against target part descriptions.
- **Strict leakage scrub** against all **458** eval lines across all **12** files in `probe/*.yaml` and `probe/local/*.yaml`:
  - Dense embedder: Apache-2.0 `sentence-transformers/all-MiniLM-L6-v2` (raw un-fine-tuned `ModernBERT-base` MLM embeddings are anisotropic with pairwise cosine `0.88–0.96` on unrelated English sentences, so a true contrastively trained sentence embedder is required for the `> 0.85` cosine gate).
  - **Total near-duplicates dropped: 262** (`exact`: 31, `stemmed`: 1, `4gram_jaccard > 0.50`: 141, `dense_cosine > 0.85`: 89). **0 leaks remaining.**
- **Zero cross-split overlap verified:** `train ∩ val = 0`, `train ∩ cal = 0`, `val ∩ cal = 0` on normalized directive text; all 15 `human_seed` entries placed strictly in `train`.

| Stratum | Raw | Clean Train | Clean Val | Clean Cal |
|---|---:|---:|---:|---:|
| `in_catalog` | 14,160 | 10,303 | 589 | 589 |
| `loose_functional` | 4,841 | 3,633 | 207 | 207 |
| `poetic_trap` | 6,603 | 5,926 | 338 | 338 |
| `functional_ood` | 5,203 | 4,606 | 263 | 263 |
| `ambiguous` | 2,071 | 1,843 | 105 | 105 |
| `refine` | 4,150 | 3,531 | 202 | 201 |
| `unseen_parts` | 3,531 | 2,618 | 150 | 150 |
| `rank_themes` | 3,042 | 2,549 | 146 | 146 |
| `human_seed` | 15 | 15 | 0 | 0 |
| **Total** | **43,616** | **35,024** | **2,000** | **1,999** |

- **Class & label balance (clean 39,023 examples):**
  - Universal catalog part coverage (`fits=1`): **59 / 59** parts (`min=167`, `max=289` per part).
  - `fits`: `1.0` = **17,907** (55.5%), `0.0` = **12,285** (38.1%), `0.55` (ambiguous) = **2,053** (6.4%).
  - `said` (part settings + look): `1` = **5,539**, `0` = **65,374** (7.8% positive — matches realistic ~0.5–1 mentioned setting per directive).
  - `beyond` (`refine`): `1.0` = **1,487** (37.8%), `0.0` = **2,450** (62.2%).
  - Word length: `min=1`, `p50=8.0`, `p90=14.0`, `max=28` words.
- **Manual 50-sample inspection findings:**
  - **15 poetic noun-traps:** 15/15 strong, vivid, and unambiguously bespoke (`"Header styled like a typewriter index card with smudged ink and a folded corner"`, `"A table where numbers bloom into delicate paper flowers"`, `"Breadcrumbs that trail behind like a comet's tail through a nebula"`).
  - **15 unseen-parts / variants:** 15/15 cleanly grounded in invented schemas (`musical-setlist`, `word-origin-box`, `database-migration-summary`, `snow-report-summary`, `quote--typewriter`) plus clean OOD/poetic negatives against small mini-catalogs.
  - **20 other strata:** ~18/20 crisp and well-labeled; 2 minor teacher imperfections noted (one multi-setting `refine` line mentioned only 1 of 2 sampled settings, `"round corners for video"`, and one `loose_functional` line for `audio` was slightly broad, `"include a snippet that fits naturally in the flow"`). Overall noise is very low (< 5–8%) and well within tolerance for Sitting 3 direct-logit training + Stage 2 hard-negative sharpening.



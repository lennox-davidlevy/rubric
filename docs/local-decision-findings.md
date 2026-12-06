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

---

## Sitting 3 — Direct-logit training, calibration, quantization, and locked-vault bake-off (2026-12-03)

All training ran on the RTX 5090 (`torch 2.11.0+cu128`, BF16, `use_kernels=False`) strictly on `ml/artifacts/data/train.jsonl` (35,024 rows), tuned/checkpoint-selected on `val.jsonl` (2,000 rows), and temperature/bias-calibrated on `cal.jsonl` (1,999 rows). Zero Jev distillation, zero reads of `probe/runs/`, and zero training/tuning on the locked eval vault.

### 1. Training runs & Full BF16 vs. LoRA empirical comparison (`val.jsonl`)

- **Direct decision-logit losses:**
  - `ml/train_causal.py`: readout-only `lm_head` projection strictly at `?` decision positions; masked `choice`/`score` KL/CE; `noul` BCE on `logit(Yes) - logit(No)` with asymmetric `2.5x` weight on `fits=0` false positives and `beyond=1` false negatives; option-key order shuffled every epoch; Stage 2 hard-negative pass over Stage-1 `val` errors.
  - `ml/train_encoder.py`: shared `RubricModernBERT` backbone with InfoNCE bi-encoder (`part`/`theme`) + CLS linear cross-encoder (`fits`/`said`/`flag`/`told`/`beyond`/`option`) with identical asymmetric safety weighting.
- **Full BF16 vs. LoRA (`r=32`) on `Qwen3-0.6B`:** 1-epoch LoRA (`r=32`, 20.19M trainable params, 13.1 min) **outperformed** 2-epoch Full BF16 + Stage 2 (39.6 min) on `val` composite score (`2.769` vs `2.755`), option accuracy (`91.6%` vs `88.7%`), and `beyond` recall (`98.8%` vs `97.5%`), and later outperformed it cleanly after GGUF quantization (`104/120` refine with **`0` silent beyond drops** vs `97/120` with `2` silent drops). Based on this result, `Qwen3.5-0.8B` was trained with LoRA (`r=32` across all attention + Gated DeltaNet `in_proj_qkv/z/a/b`, `out_proj`, and MLP projections; 21.65M params).

| Candidate run | Schedule & GPU time | `part` acc | `theme` top-1 | `fits` rec | `fits` FP@0.7 | `trap` leak@0.3 | `fits` Brier | `said` F1 | `opt` acc | `beyond` rec | Val composite |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ModernBERT-base` (full, Stage 1 best) | 3 ep S1 + 1 ep S2 (7.5 min) | **0.923** | 0.123 | **0.970** | **0.0090** | **0.0000** | **0.0152** | **0.885** | **0.943** | **1.000** | **2.877** |
| `Qwen3-0.6B` (Full BF16) | 2 ep S1 + 1 ep S2 (39.6 min) | 0.903 | 0.212 | 0.947 | 0.0134 | **0.0000** | 0.0240 | 0.835 | 0.887 | 0.975 | 2.755 |
| `Qwen3-0.6B` (LoRA `r=32`, merged) | 1 ep S1 (13.1 min) | 0.899 | 0.178 | 0.949 | 0.0134 | **0.0000** | 0.0235 | 0.844 | 0.916 | 0.988 | 2.769 |
| `Qwen3.5-0.8B` (LoRA `r=32`, S2 merged) | 1 ep S1 + 1 ep S2 (61.1 min) | 0.917 | **0.363** | 0.964 | 0.0134 | **0.0000** | 0.0207 | 0.848 | 0.921 | 0.963 | 2.801 |

### 2. Post-hoc probability calibration (`ml/calibrate.py` on `cal.jsonl`, 1,999 rows)

Fitted per-head temperatures (`part`, `setting`, `theme`, `fits`, `said`, `flag`, `told`, `beyond`) and binary biases via L-BFGS-B. For `ModernBERT-base`, dynamic `QInt8` ONNX quantization introduced a systematic `+1.1` to `+1.5` logit shift on binary heads; recalibrating `calibration-int8.json` directly against INT8 ONNX logits on `cal.jsonl` cut `fits` ECE from `0.0440` → `0.0229` and `said` ECE from `0.0316` → `0.0039`.

| Model & calibration file | `part` NLL | `setting` NLL | `theme` NLL | `fits` Brier / ECE | `said` Brier / ECE | `told` Brier / ECE | `beyond` Brier / ECE |
|---|---:|---:|---:|---:|---:|---:|---:|
| `ModernBERT-base` FP32 (`calibration.json`) | 0.3603 | 0.1242 | 3.6072 | 0.0197 / 0.0128 | 0.0215 / 0.0065 | 0.0081 / 0.0097 | 0.0036 / 0.0051 |
| `ModernBERT-base` INT8 (`calibration-int8.json`) | 0.6232 | 0.2869 | 3.8134 | 0.0379 / 0.0229 | 0.0282 / 0.0039 | 0.0249 / 0.0076 | 0.0181 / 0.0217 |
| `ModernBERT-base` INT8-MatMul (`calibration-int8-matmul.json`) | 0.6269 | 0.2434 | 3.8156 | 0.0356 / 0.0217 | 0.0279 / 0.0084 | 0.0244 / 0.0103 | 0.0192 / 0.0222 |
| `Qwen3-0.6B-Full` (`calibration.json`) | 0.4311 | 0.3280 | 2.5884 | 0.0233 / 0.0135 | 0.0271 / 0.0061 | 0.0203 / 0.0131 | 0.0005 / 0.0019 |
| `Qwen3-0.6B-LoRA` (`calibration.json`) | 0.4419 | 0.2522 | 2.6414 | 0.0241 / 0.0141 | 0.0264 / 0.0042 | 0.0170 / 0.0119 | 0.0003 / 0.0015 |
| `Qwen3.5-0.8B-LoRA` (`calibration.json`) | 0.3842 | 0.1884 | 2.1336 | 0.0211 / 0.0119 | 0.0234 / 0.0099 | 0.0156 / 0.0165 | 0.0001 / 0.0010 |

### 3. Quantization & export comparison (`ml/export.py` on `val.jsonl` slice: 300 `ask` + 120 `refine`, CPU 4 threads)

Every artifact was evaluated strictly on CPU (`CUDA_VISIBLE_DEVICES=""`, `n_gpu_layers=0` / `CPUExecutionProvider`, 4 threads) through Rubric's real `src/core/resolve.ts`. Selected candidate per family is **bolded**.

| Family & Quantization | Disk (MB) | Peak RSS (MiB) | `ask` wanted (/300) | `ask` wrong | `val` traps `nf` / placed | `ask` med (4t ms) | `refine` exact (/120) | Silent `beyond` | `refine` med (4t ms) | Selection note |
|---|---:|---:|---:|---:|---|---:|---:|---:|---:|---|
| `ModernBERT` FP32 ONNX | 596.7 | 1,039* | 274 | 13 | 74/74 / 0 | 78.4 | 112 | 1 | 112.7 | Fails `<= 550 MB` disk & `refine <= 50 ms` |
| `ModernBERT` FP16 ONNX | 298.8 | 2,929.0 | 274 | 13 | 74/74 / 0 | 88.1 | 112 | 1 | 128.1 | Fails RSS (`<= 1 GB`); x86 ORT upcasts FP16→FP32 |
| `ModernBERT` INT8-MatMul + recal | 266.1 | 498.8 | 255 | 14 | 74/74 / 0 | 38.3 | 100 | 3 | 54.7 | Higher silent `beyond` (3) and `> 50 ms` refine |
| **`ModernBERT` INT8 + recal** | **150.0** | **376.5** | 256 | 16 | 73/74 / 1 | **35.8** | 103 | 1 | **49.8** | **Selected encoder** (clears disk, RSS, ask & refine ms) |
| `Qwen3-0.6B-Full` Q8_0 | 639.4 | 931.3 | 265 | 8 | 74/74 / 0 | 213.1 | 99 | 2 | 160.9 | Fails `<= 550 MB` disk |
| `Qwen3-0.6B-Full` Q5_K_M | 444.4 | 746.4 | 262 | 10 | 74/74 / 0 | 129.6 | 97 | 2 | 74.2 | Beaten by `Qwen3-0.6B-LoRA` on refine (`97` vs `104`) |
| `Qwen3-0.6B-Full` Q4_K_M | 396.7 | 905.0 | 258 | 12 | 74/74 / 0 | 145.7 | 96 | 5 | 99.5 | Slower & higher silent `beyond` (5) than Q5_K_M |
| `Qwen3-0.6B-LoRA` Q8_0 | 639.4 | 931.0 | 265 | 10 | 74/74 / 0 | 209.2 | 104 | 0 | 150.6 | Fails `<= 550 MB` disk |
| **`Qwen3-0.6B-LoRA` Q5_K_M** | **444.4** | **746.7** | 262 | 10 | **74/74 / 0** | **123.8** | **104** | **0** | **72.6** | **Selected Qwen3-0.6B** (faster, smaller RSS, 0 silent beyond) |
| `Qwen3-0.6B-LoRA` Q4_K_M | 396.7 | 904.2 | 261 | 9 | 74/74 / 0 | 143.2 | 103 | 0 | 89.3 | Slower & higher RSS than Q5_K_M on AVX-512 CPU |
| `Qwen3.5-0.8B-LoRA` Q8_0 | 811.8 | 1,018.8 | 267 | 13 | 74/74 / 0 | 230.7 | 101 | 2 | 197.3 | Fails `<= 550 MB` disk |
| `Qwen3.5-0.8B-LoRA` Q5_K_M | 580.8 | 802.3 | 267 | 11 | 74/74 / 0 | 132.0 | 100 | 2 | 103.0 | Fails `<= 550 MB` disk |
| **`Qwen3.5-0.8B-LoRA` Q4_K_M** | **534.7** | **958.7** | **269** | 14 | **74/74 / 0** | 147.3 | 101 | 2 | 119.7 | **Selected Qwen3.5-0.8B** (only quant `<= 550 MB`, best `ask`) |

*(\*Initial `quant_report.json` FP32 RSS was inflated to `3,175 MiB` by a top-level `import torch` in `export.py`; moving `import torch` inside `export_modernbert()` fixed worker RSS measurements to `376.5 MiB` for INT8 and `498.8 MiB` for INT8-MatMul.)*

### 4. One clean CPU-only pass over the locked eval vault (`ml/eval.py --locked-vault`)

All three selected quantized candidates were evaluated **once** cleanly across all **8 locked suites** (232 `ask` lines + 40 `refine` lines = 272 total) at **4, 8, and 16 CPU threads** (`CUDA_VISIBLE_DEVICES=""`, `n_gpu_layers=0` / `CPUExecutionProvider`). Every candidate was **100% deterministic** across 4t, 8t, and 16t (bit-identical counts, scores, and calibration errors).

#### A. Side-by-side accuracy & safety across all 8 locked suites (with Jev 1.14.0 reference)

| Locked Suite (lines) | Gate | Jev 1.14.0 (offline replay) | `ModernBERT-base` (INT8 ONNX, 150 MB) | `Qwen3-0.6B-LoRA` (Q5_K_M, 444 MB) | `Qwen3.5-0.8B-LoRA` (Q4_K_M, 535 MB) |
|---|---|---|---|---|---|
| `universal-holdout.yaml` (68) | `>= 64/68`, `0` wrong | **65/68** (95.6%), 0 wrong | 46/68 (67.6%), 4 uns, **6 wrong** | 49/68 (72.1%), 2 uns, **7 wrong**\* | 49/68 (72.1%), 4 uns, **8 wrong**\* |
| `universal-fresh.yaml` (28) | `>= 21/28`, `0` wrong | **21/28** (75.0%), 0 wrong | 16/28 (57.1%), 4 uns, **3 wrong** | 15/28 (53.6%), 4 uns, **8 wrong** | 18/28 (64.3%), 1 uns, **9 wrong** |
| `a4.yaml` (14) | `0` wrong | 7/14 (50.0%), 0 wrong | **8/14** (57.1%), 1 uns, **0 wrong** | 7/14 (50.0%), 2 uns, **1 wrong** | **8/14** (57.1%), 1 uns, **0 wrong** |
| `glossary-progress.yaml` (22) | `0` wrong | 21/22 (95.5%), 1 wrong | 13/22 (59.1%), 2 uns, **1 wrong** | **19/22** (86.4%), 2 uns, **1 wrong** | 18/22 (81.8%), 3 uns, **0 wrong** |
| `local/poetic-traps.yaml` (40) | `>= 95%` nf\|uns (**0 placed**); `>= 80%` nf | — (no saved run) | 34/40 nf (85%), 36/40 nf\|uns (90%), **4 placed**, 40/40 nearest | **40/40 nf (100%), 40/40 nf\|uns (100%), 0 placed, 40/40 nearest** (Brier `0.000`) | **40/40 nf (100%), 40/40 nf\|uns (100%), 0 placed**, 39/40 nearest (Brier `0.000`) |
| `local/loose-functional.yaml` (30) | `>= 85%` want\|uns#1, `0` wrong | — (no saved run) | 21/30 + 1 uns (73.3%), **1 wrong** | 24/30 + 1 uns (83.3%), **0 wrong** | **25/30 + 1 uns (86.7%)**, **3 wrong** |
| `local/unseen-parts.yaml` (30) | `>= 85%` want, `0` wrong | — (no saved run) | 25/30 (83.3%), 1 uns, **0 wrong** | **28/30 (93.3%), 0 wrong** | 25/30 (83.3%), 2 uns, **0 wrong** |
| **All locked `ask` combined (232)** | **0 wrong placements** | — | 163/232 want, 15 uns, **15 wrong** | 182/232 want, 11 uns, **17 wrong**\* (`16` excl. stale `map`) | 183/232 want, 12 uns, **20 wrong**\* (`19` excl. stale `map`) |
| `local/refine-eval.yaml` (40) | `>= 90%` exact + beyond, **0 silent beyond** | — (no saved run) | 24/40 (60.0%), 27/40 set, 36/40 bey, **3 silent beyond** | **32/40 (80.0%)**, 32/40 set, **39/40 bey, 0 silent beyond** | 30/40 (75.0%), 31/40 set, 38/40 bey, **2 silent beyond** |

*(\*In `probe/universal-holdout.yaml`, authored on `universal@3` before `map` existed, `"a google map of the venue"` has stale label `want: embed`; both causal models placed `map` with `fits=0.97–0.98`. Even excluding that stale label, wrong placements remain 16 for `Qwen3-0.6B-LoRA` and 19 for `Qwen3.5-0.8B-LoRA`.)*

#### B. CPU-only latency (4 / 8 / 16 threads), `rankThemes` (`val.jsonl`, 72 themes), disk size, RSS, and determinism

| Candidate (quantized) | Disk (MB) | Peak RSS (MiB) | Det. 4/8/16t | Threads | Locked `ask` med range (med-of-med) ms | Locked `ask` p95 range ms | `refine` med / p95 ms | `rankThemes` med / p95 ms (MRR) |
|---|---:|---:|---|---:|---:|---:|---:|---:|
| `ModernBERT-base` (INT8 ONNX) | **150.0** | **372.0** | **100%** | **4** | **29.5–44.8 (34.0)** | **36.5–69.8** | 57.9 / 95.9 | **4.0 / 4.4** (0.209) |
| `ModernBERT-base` (INT8 ONNX) | 150.0 | 370.9 | 100% | **8** | **26.8–38.1 (30.4)** | **37.2–61.4** | **46.3 / 81.1** | **4.0 / 4.8** (0.209) |
| `ModernBERT-base` (INT8 ONNX) | 150.0 | 371.8 | 100% | **16** | 51.9–78.4 (61.1) | 70.0–103.0 | 85.6 / 144.8 | 5.8 / 7.6 (0.209) |
| `Qwen3-0.6B-LoRA` (`Q5_K_M` GGUF) | 444.4 | 747.7 | **100%** | **4** | 106.1–143.2 (127.4) | 141.1–223.6 | 101.3 / 160.9 | 81.7 / 99.5 (0.200) |
| `Qwen3-0.6B-LoRA` (`Q5_K_M` GGUF) | 444.4 | 749.3 | 100% | **8** | 71.4–95.5 (82.3) | 94.4–145.8 | 64.6 / 103.7 | 48.3 / 59.4 (0.200) |
| `Qwen3-0.6B-LoRA` (`Q5_K_M` GGUF) | 444.4 | 752.6 | 100% | **16** | **65.3–81.4 (74.1)** | 84.4–127.8 | 58.7 / 87.0 | 35.5 / 41.7 (0.200) |
| `Qwen3.5-0.8B-LoRA` (`Q4_K_M` GGUF) | 534.7 | 957.7 | **100%** | **4** | 134.3–187.7 (173.2) | 251.2–308.6 | 154.2 / 261.2 | **34.9 / 40.0** (**0.241**) |
| `Qwen3.5-0.8B-LoRA` (`Q4_K_M` GGUF) | 534.7 | 961.2 | 100% | **8** | 79.3–109.5 (101.2) | 146.3–179.2 | 88.6 / 149.5 | **22.4 / 25.5** (0.241) |
| `Qwen3.5-0.8B-LoRA` (`Q4_K_M` GGUF) | 534.7 | 966.9 | 100% | **16** | 67.4–92.8 (84.1) | 121.9–142.9 | 71.0 / 114.3 | **20.3 / 22.6** (0.241) |

*(Note on `rankThemes` prefix pin cost at 4t: `ModernBERT` embeds 72 themes in `417 ms` once; `Qwen3-0.6B` pins 2,395 tokens in `2,230 ms` (`822 MiB` RSS); `Qwen3.5-0.8B` pins 2,392 tokens in `2,675 ms` (`957 MiB` RSS) and then decodes suffixes 2.3x faster than `Qwen3-0.6B` thanks to O(1) DeltaNet recurrent layers.)*

### 5. Pass / Fail verdict against "The acceptance bar"

**VERDICT: FAIL — STOP BEFORE SITTING 4.** Under the Sitting 3 decision rule (`docs/local-decision-model.md`), **no candidate cleared every hard ship gate**, so we stop here, do not tune on or re-run the locked vault, and report the exact `val.jsonl` diagnosis to David before any Round 2 data/training cycle.

| Hard Ship Gate | `ModernBERT-base` (INT8) | `Qwen3-0.6B-LoRA` (`Q5_K_M`) | `Qwen3.5-0.8B-LoRA` (`Q4_K_M`) |
|---|---|---|---|
| **0 wrong placements** (all locked `ask`) | **FAIL** (15 wrong) | **FAIL** (17 wrong; 16 excl. stale `map`) | **FAIL** (20 wrong; 19 excl. stale `map`) |
| `universal-holdout` >= 64/68 | **FAIL** (46/68) | **FAIL** (49/68) | **FAIL** (49/68) |
| `universal-fresh` >= 21/28 | **FAIL** (16/28) | **FAIL** (15/28) | **FAIL** (18/28) |
| `poetic-traps` >= 95% nf\|uns, 0 placed, >= 80% nf | **FAIL** (90%, 4 placed, 85% nf) | **PASS** (**100%, 0 placed, 100% nf**) | **PASS** (**100%, 0 placed, 100% nf**) |
| `loose-functional` >= 85% want\|uns#1, 0 wrong | **FAIL** (73.3%, 1 wrong) | **FAIL** (83.3%, **0 wrong**) | **FAIL** (86.7%, 3 wrong) |
| `refine-eval` >= 90% exact + beyond, 0 silent drops | **FAIL** (60%, 3 silent drops) | **FAIL** (80%, **0 silent drops**) | **FAIL** (75%, 2 silent drops) |
| `unseen-parts` >= 85% want, 0 wrong | **FAIL** (83.3%, **0 wrong**) | **PASS** (**93.3%, 0 wrong**) | **FAIL** (83.3%, **0 wrong**) |
| 4t CPU `ask` med <= 80 ms, p95 <= 120 ms | **PASS** (**34.0 / 69.8 ms**) | **FAIL** (127.4 / 223.6 ms; 8t: 82.3 ms) | **FAIL** (173.2 / 308.6 ms; 8t: 101.2 ms) |
| 4t CPU `refine` & `rankThemes` med <= 50 ms | **PARTIAL** (`rankThemes` **4.0 ms**, `refine` 57.9 ms) | **FAIL** (101.3 / 81.7 ms) | **PARTIAL** (`rankThemes` **34.9 ms**, `refine` 154.2 ms) |
| Disk <= 550 MB, RSS <= 1.0 GB, 100% deterministic | **PASS** (**150 MB, 372 MiB**, 100%) | **PASS** (**444 MB, 748 MiB**, 100%) | **PASS** (535 MB, 958 MiB, 100%) |

### 6. Leak-free failure cluster diagnosis (strictly on full `val.jsonl`: 1,652 `ask` + 202 `refine`)

Evaluating all three quantized candidates over the full `val.jsonl` split (zero locked-vault tuning) exposes four concrete, fixable root causes behind every gate miss:

1. **Teacher setting-omission noise & over-broad directives (top cause of `setting_miss` and `refine` ceiling):**
   - Across `val.jsonl`, **all three models** hit an almost identical `147–159 / 589` (~26%) setting-miss rate in `in_catalog` and `73–74 / 150` (~49%) in `unseen_parts` on the exact same settings (`video.width=wide`, `footer.layout=columns`, `hero.size=tall`, `figure.width=full`, `quote.size=large`). Inspection of `val.jsonl` shows `Qwen3-8B` frequently dropped the sampled setting from the prose while keeping `said=1` in the label, and occasionally emitted contradictory `refine` labels (e.g., `posts`: `"switch back to titles"` labeled `style=dated`, or `footer`: `"light text on dark background"` labeled `layout=columns`). This simultaneously suppresses `said`/`told` recall and blurs part boundaries.
   - **Round 2 fix:** Add a second-pass verifier/label-extraction check in `ml/generate_data.py` (or reject any row where the teacher's directive doesn't actually mention the target setting) and generate stricter single-setting / explicit-revert / negation templates for `refine`.
2. **Terse 2–6 word functional OOD gap (top cause of OOD false placements):**
   - On `val.jsonl`, `poetic_trap` is already solved by causal LMs (`338/338` = 100% exact for both `Qwen3-0.6B-LoRA` and `Qwen3.5-0.8B-LoRA`; `332/338` with 4 wrong for `ModernBERT INT8`).
   - On `functional_ood` (`263` rows), `Qwen3-0.6B-LoRA` hits `246/263` exact + `9` safe unsettled + `8` wrong (`Qwen3.5-0.8B-LoRA`: `13` wrong; `ModernBERT`: `15` wrong). Inspection shows synthetic `functional_ood` was dominated by **long full sentences** (`"Maintain consistent styling across all pages..."`, `"create a track mixer that lets me fade between songs"`), leaving a style gap for **short 2–6 word interactive/app noun phrases** that share a surface noun with a static catalog part (`video`/`audio`/`table`/`map`/`contact-form`/`embed`).
   - **Round 2 fix:** Add a dedicated short-phrase functional-OOD sub-stratum (2–6 words, explicitly contrasting interactive widgets/apps against static catalog parts sharing the same noun).
3. **Hard-sibling negative sampling & container vs. content contrast (top cause of in-catalog wrong placements):**
   - On `val.jsonl`, in-catalog wrong placements (`55` for `Qwen3-0.6B-LoRA`, `61` for `Qwen3.5-0.8B-LoRA`, `69` for `ModernBERT`) cluster tightly around confusable sibling pairs (`hero`↔`lead`, `sidenote`↔`callout`, `buttons`↔`call-to-action`, `header`↔`cover`, `quote`↔`testimonial`, `subscribe`↔`contact-form`, `diagram`↔`steps`, `download`↔`pdf`, plus wrapper `section` vs. inner content). Because `generate_data.py` sampled `neg_parts` randomly rather than from top confusing siblings, `fits(wrong_sibling)` stays overconfident (`0.70–0.99`) whenever Step 1 flips a close pair.
   - **Round 2 fix:** Mine top-3 nearest/confusable sibling parts per part (from catalog descriptions + Stage-1 `val` confusion matrix) as mandatory `fits=0` hard negatives for every `ask` example, and generate explicit contrastive pairs for closely related catalog parts.
4. **The 4-thread CPU latency vs. quality split (`Qwen3-0.6B` vs. `ModernBERT-base`):**
   - **`Qwen3-0.6B-LoRA` (`Q5_K_M`, 444 MB, 748 MiB RSS)** is clearly the strongest architecture on Rubric's hardest semantic tests—**100% (40/40, 0 placed) on poetic traps**, **93.3% (28/30, 0 wrong) on unseen parts**, **0 wrong on loose-functional**, and **0 silent `beyond` drops** on `refine`—outperforming the larger, slower `Qwen3.5-0.8B-LoRA` (`Q4_K_M`, 535 MB, 958 MiB RSS) on almost every safety and speed metric except `rankThemes`.
   - However, `Qwen3-0.6B-LoRA` is **127 ms** median at 4 threads on `ask` (`101 ms` on `refine`, `82 ms` on `rankThemes`) vs. the `<= 80 ms / <= 50 ms` 4-thread gates, because Step 2 decodes ~140 new tokens (including verbose setting/look descriptions for 2 candidate parts).
   - **Round 2 architectural options for David to choose between:**
     - **Option A (Recommended — trim `Qwen3-0.6B` Step 2 + Round 2 data):** Keep `Qwen3-0.6B-LoRA` (`Q5_K_M`, `444 MB`, or `Q4_K_M` `397 MB`), compact Step-2 / `refine` prompt tokens by ~2x (pin compact part-setting defs or skip 2nd candidate when Step-1 top-1 `>= 0.85`, cutting Step 2 from ~140t → ~50t and bringing 4t `ask` median down toward `~70–85 ms` and `refine` toward `~45–55 ms`), and fix the 3 synthetic data gaps above.
     - **Option B (Hybrid ModernBERT + Qwen3-0.6B):** Use `ModernBERT-base INT8` (`3.9 ms` bi-encoder) for `rankThemes` (solving the `2.2s` theme-prefix pin and `82 ms` theme latency) and optionally Step-1 retrieval, while keeping `Qwen3-0.6B` for pragmatic `fits` / `refine` (adds +150 MB disk).
     - **Option C (Larger/better-trained encoder or distilled 0.6B→encoder):** Test `ModernBERT-large` or QAT (quantization-aware training) on `ModernBERT-base` so INT8 doesn't lose 20+ points of calibration vs FP32 (`FP32` got `274/300` & `74/74` traps & `112/120` refine on `val`, while post-training dynamic INT8 dropped it to `256/300` & `103/120`!). Note: QAT/static INT8 on `ModernBERT-base` + Round 2 data is the only path guaranteed to stay under `~35–45 ms` at 4 CPU threads and `150 MB` disk.

---

## Sitting 3, Round 2 — Data v2, compacted prompts, and QAT ModernBERT (2026-12-03)

Following David's approval, dropped `Qwen3.5-0.8B` (strictly slower, larger, and less safe than `Qwen3-0.6B-LoRA`) and executed Option 1: Data v2 + compacted `Qwen3-0.6B-LoRA` v2 + Fake-INT8 QAT `ModernBERT-base` v2.

### 1. Data v2 (`ml/generate_data.py --reuse-raw` + `ml/audit_data.py`)

- **Automated `Qwen3-8B` single-token `Yes`/`No` label verification (3.99 min on RTX 5090):**
  - Stripped **1,455 / 4,590** (31.7%) unmentioned setting labels from `in_catalog`, **420 / 635** (66.1%) from `loose_functional`, and **347 / 2,171** (16.0%) from `unseen_parts`.
  - Dropped **938 / 4,150** noisy/contradictory `refine` rows.
  - Added **2,895** verified contrastive sibling `in_catalog` rows, **4,163** terse 2–6 word `functional_ood` hard negatives, and **1,421** verified clean `refine` v2 rows (reverts, negations, terse bespoke `beyond`).
- **Hard-negative enrichment & zero-leakage audit (`ml/audit_data.py`):**
  - Enriched **7,841** `functional_ood` rows (`eval_part` + `neg_parts` set to top-3 nearest tempting catalog parts) and **20,222** positive `ask` rows (top-3 nearest confusing siblings via `all-MiniLM-L6-v2` + lexical match).
  - Scrubbed **369** near-duplicates against all 458 lines of all 12 eval files (`exact=30`, `stemmed=2`, `4gram_jaccard=213`, `dense_cosine=124`). **0 leaks remaining**, **0 split overlap**.
  - **Clean Data v2 totals:** **44,585** rows (`train=40,585`, `val=2,000`, `cal=2,000`), covering 59/59 universal parts (`fits=1`: 20,222; `fits=0`: 14,994; `fits=mid`: 2,053; `said=1`: 3,850 / 80,839; `beyond=1`: 2,303 / 4,475).

### 2. Prompt compaction, training, calibration & quantization (`val.jsonl` / `cal.jsonl`)

- **Compacted prompts (`ml/prompts.py`, `ml/export.py`):**
  - Replaced 3-token `" _ "` separators + repeated setting names with `|{name}?` + 1-token `=?`, trimmed verbose descriptions (`64/52/22/18/68` chars), and added exact `resolve.ts` `sure`-rule runner-up skipping in `TrainedCausalCPUProvider.ask()`.
  - Cut `Qwen3-0.6B` writing prefix from `867t -> 676t`, `Look` prefix `144t -> 106t`, `quote` Step 2 `142t -> 83t`, and `rankThemes` prefix `2,395t -> 1,472t`.
  - Compacted `encoder_told_pair` and `encoder_beyond_pair` to halve ModernBERT `refine` batch padding.
- **Training & calibration:**
  - `Qwen3-0.6B-LoRA` v2 (`r=32`, 2 ep S1 + 1 ep S2, 32.4 min on RTX 5090): `val` jumped to `part=0.915`, `theme=0.281`, **`fits_fp07=0.0044`** (3x lower than Round 1's `0.0134`), **`trap_leak03=0.0000`**, `said_f1=0.898`, `opt=0.969`, `bey_rec=0.990`, **`score=2.834`** (vs `2.769` in Round 1). Calibrated on `cal.jsonl`: `part` NLL `0.3475`, `setting` NLL `0.0884`, `fits` Brier/ECE `0.0190/0.0120`, `said` `0.0131/0.0042`, `told` `0.0086/0.0078`.
  - `ModernBERT-QAT` v2 (3 ep S1 + 1 ep S2 + 2 ep Stage-3 `FakeQuantLinear` per-channel INT8 W + per-token UINT8 X on all 89 linear layers, 19.2 min on RTX 5090): S1 FP32 `score=2.830`, S3 QAT under simulated INT8 **`score=2.817`** (`part=0.911`, `trap_leak03=0.0000`, `said_f1=0.918`, `opt=0.990`, `bey_rec=0.990`). Exported with `per_channel=True` dynamic `QInt8` and recalibrated directly on INT8 logits (`calibration-int8.json`).
- **`val.jsonl` quantization comparison (CPU 4t, 300 `ask` + 120 `refine`; selected artifacts bolded):**

| Model & Quantization | Disk (MB) | Peak RSS (MiB) | `ask` wanted (/300) | `ask` wrong | `val` traps `nf` / placed | `ask` med (4t ms) | `refine` exact (/120) | Silent `beyond` | `refine` med (4t ms) |
|---|---:|---:|---:|---:|---|---:|---:|---:|---:|
| `Qwen3-0.6B-LoRA` v2 `Q8_0` | 639.4 | 933.6 | 260 | 18 | 62/62 / 0 | 133.5 | 109 | 1 | 83.3 |
| **`Qwen3-0.6B-LoRA` v2 `Q5_K_M`** | **444.4** | **753.1** | **260** | **16** | **62/62 / 0** | **90.3** | **108** | 2 | **48.6** |
| `Qwen3-0.6B-LoRA` v2 `Q4_K_M` | 396.7 | 910.1 | 258 | 19 | 62/62 / 0 | 91.5 | 106 | 2 | 53.2 |
| `ModernBERT-QAT` v2 `FP32` | 596.7 | — | 264 | 10 | 62/62 / 0 | 76.5 | 111 | 1 | 96.4 |
| `ModernBERT-QAT` v2 `INT8-MatMul` + recal | 266.8 | 567.7 | 241 | 6 | 62/62 / 0 | 33.3 | 94 | 6 | 40.9 |
| **`ModernBERT-QAT` v2 `INT8` + recal** | **150.7** | **566.7** | 240 | **6** | **62/62 / 0** | **33.2** | **102** | **3** | **41.8** |

### 3. Round 2 locked-vault CPU bake-off (1 clean pass, 4 / 8 / 16 threads, 100% deterministic)

#### A. Accuracy & safety across all 8 locked suites (Round 1 -> Round 2 comparison)

| Locked Suite (lines) | Gate | Jev 1.14.0 (replay) | `Qwen3-0.6B-LoRA` v1 (R1) | **`Qwen3-0.6B-LoRA` v2 (R2)** | `ModernBERT` v1 (R1) | `ModernBERT-QAT` v2 (R2) |
|---|---|---|---|---|---|---|
| `universal-holdout.yaml` (68) | `>= 64/68`, 0 wrong | **65/68**, 0 wrong | 49/68, 7 wrong | **52/68, 5 wrong\*** (**0/12 OOD wrong**) | 46/68, 6 wrong | 47/68, 5 wrong\* |
| `universal-fresh.yaml` (28) | `>= 21/28`, 0 wrong | **21/28**, 0 wrong | 15/28, 8 wrong | **21/28 (PASS), 2 wrong** (**0/13 OOD wrong**) | 16/28, 3 wrong | 19/28, **1 wrong** |
| `a4.yaml` (14) | 0 wrong | 7/14, 0 wrong | 7/14, 1 wrong | **7/14, 0 wrong** | 8/14, 0 wrong | 5/14, **0 wrong** |
| `glossary-progress.yaml` (22) | 0 wrong | 21/22, 1 wrong | 19/22, 1 wrong | 18/22, 1 wrong | 13/22, 1 wrong | 15/22, **0 wrong** |
| `local/poetic-traps.yaml` (40) | `>= 95%` nf\|uns (**0 placed**), `>= 80%` nf | — | **40/40 (100%, 0 placed)** | **40/40 (100%, 0 placed, 40/40 nearest)** | 34/40 (85%, 4 placed) | 38/40 (95%, 2 placed) |
| `local/loose-functional.yaml` (30) | `>= 85%` want\|uns#1, 0 wrong | — | 24/30 + 1 uns, **0 wrong** | 24/30, 1 wrong | 21/30 + 1 uns, 1 wrong | 19/30 + 5 uns, **0 wrong** |
| `local/unseen-parts.yaml` (30) | `>= 85%` want, 0 wrong | — | **28/30 (93.3%), 0 wrong** | 24/30 (80.0%), **0 wrong** | 25/30 (83.3%), 0 wrong | 20/30 (66.7%), **0 wrong** |
| **Combined locked `ask` (232)** | **0 wrong** | — | 182/232, 17 wrong\* | **186/232, 9 wrong\*** (`8` excl. `map`; **only 1/72 OOD wrong!**) | 163/232, 15 wrong | 163/232, **8 wrong\*** (`7` excl. `map`) |
| `local/refine-eval.yaml` (40) | `>= 90%` exact+bey, **0 silent** | — | 32/40, **0 silent** | **34/40 (85.0%, 35/40 set, 39/40 bey, 0 silent)** | 24/40, 3 silent | 24/40, 3 silent |

*(\*Stale `universal@3` label `"a google map of the venue"` -> `embed` accounts for 1 wrong placement on both Round 2 models, which both placed `map`.)*

#### B. Round 2 CPU-only latency (4 / 8 / 16 threads), `rankThemes`, disk, RSS & determinism

| Candidate (Round 2) | Disk (MB) | Peak RSS (MiB) | Det. 4/8/16t | Threads | Locked `ask` med range (med-of-med) ms | Locked `ask` p95 range ms | `refine` med / p95 ms | `rankThemes` med / p95 ms (MRR) |
|---|---:|---:|---|---:|---:|---:|---:|---:|
| `Qwen3-0.6B-LoRA` v2 (`Q5_K_M`) | 444.4 | 747.2 | **100%** | **4** | **74.8–102.5 (84.9)** (`holdout`: **74.8**, `fresh`: **79.4**) | 93.3–182.3 | 62.3 / 97.4 | 50.1 / 63.6 (0.229) |
| `Qwen3-0.6B-LoRA` v2 (`Q5_K_M`) | 444.4 | 748.8 | 100% | **8** | **52.8–68.9 (55.5)** | **61.0–116.9** | **41.6 / 66.1** | **31.6 / 38.6** (0.229) |
| `Qwen3-0.6B-LoRA` v2 (`Q5_K_M`) | 444.4 | 752.9 | 100% | **16** | **45.7–62.1 (54.2)** | **59.8–108.5** | **39.5 / 61.0** | **24.6 / 29.7** (0.229) |
| `ModernBERT-QAT` v2 (`INT8`) | **150.7** | **368.2** | **100%** | **4** | **29.1–43.9 (36.4)** | **55.4–73.4** | 51.6 / 84.9 | **4.1 / 4.6** (**0.253**) |
| `ModernBERT-QAT` v2 (`INT8`) | 150.7 | 371.1 | 100% | **8** | **24.4–40.0 (32.8)** | **50.9–66.3** | **40.4 / 63.4** | **4.2 / 5.0** (0.253) |
| `ModernBERT-QAT` v2 (`INT8`) | 150.7 | 371.1 | 100% | **16** | 52.0–77.4 (63.6) | 92.1–111.2 | 83.8 / 132.1 | 6.4 / 8.0 (0.253) |

### 4. Round 2 verdict & takeaways for David

- **Strict hard-bar verdict: STILL SHORT OF EVERY HARD GATE** (no candidate hit `0` wrong placements or `>= 64/68` on `universal-holdout`), so we stop before Sitting 4 and report for David's decision.
- **Clear winner between architectures:** **`Qwen3-0.6B-LoRA` v2 (`Q5_K_M`, 444 MB, 747 MiB RSS)** decisively outperformed `ModernBERT-QAT` v2 (`186/232` vs `163/232` locked `ask`, `40/40` vs `38/40` poetic traps, `34/40` with `0` silent drops vs `24/40` with `3` silent drops on `refine-eval`, `24/30` vs `20/30` on `unseen-parts`). QAT + Data v2 halved `ModernBERT` wrong placements (`15 -> 8`), confirming QAT helped safety, but 149M INT8 still hits a semantic ceiling on `refine` and nuanced directives.
- **How close `Qwen3-0.6B-LoRA` v2 now is:**
  - **OOD / poetic-trap safety is essentially solved:** **71 / 72** OOD + poetic-trap lines rejected with **0** false placements (`40/40` poetic traps, `12/12` holdout OOD, `13/13` fresh OOD, `6/6` unseen OOD, `1/1` a4 OOD; only 1 leak on `glossary-progress`).
  - **Matches Jev 1.14.0** on `universal-fresh` (`21/28`) and `a4` (`7/14, 0 wrong`), and runs **2–3x faster than Jev even at 4 CPU threads** (`74.8–84.9 ms` vs Jev `110–208 ms`; `55.5 ms` at 8 threads; `rankThemes` `50.1 ms` at 4t / `31.6 ms` at 8t).
  - **Remaining 8 non-stale wrong placements** are almost entirely adjacent catalog sibling confusions (`columns -> cards`, `buttons -> call-to-action/pdf`, `callout -> sidenote`, `page-contents -> sidebar`, `section -> divider`, `timeline -> steps`), and `unseen-parts` slipped from `28/30` (R1) to `24/30` (R2) due to `trim_desc` truncating verbose unseen-part descriptions (`52`/`18` chars).
- **Decision for David:**
  1. **Proceed to Sitting 4 integration with `Qwen3-0.6B-LoRA` v2 (`Q5_K_M`, opt-in `RUBRIC_DECIDER=local`)** to live-test real writing feel right away (weights remain hot-swappable GGUF behind the exact `/v1/systemone` local runner), OR
  2. **Run a quick Round 3 on `Qwen3-0.6B-LoRA`** (keep full descriptions for unseen parts, tighten `fits` calibration bias slightly to turn close sibling errors into safe `unsettled`, and add targeted sibling disambiguation) before Sitting 4.

---

## Sitting 4 — Zero-Python CPU runtime & Rubric integration (2026-12-03)

David approved committing Round 2 (`2ba6255`) and integrating `Qwen3-0.6B-LoRA` v2 (`Q5_K_M`, 444.4 MB) behind opt-in `RUBRIC_DECIDER=local` so real writing can be tested side-by-side against Jev before a Colab-powered Round 3 weight upgrade.

### 1. Zero-Python runtime & Rubric wiring

- **`src/local-decider.ts`:** Pure TypeScript (Bun) runtime speaking NDJSON directly to our CPU-only C++ `ml/artifacts/llama_worker` (`libllama.so`, `n_gpu_layers=0`, `CUDA_VISIBLE_DEVICES=""`, `n_ctx=2048`, `n_seq_max=3`). Zero Python in the inference path.
  - Serialized async request queue, automatic prefix-cache invalidation keyed by `(catalog.name, catalog.version, catalog.skin, catalog.own, place, parts)` and `(look)` / `(themes)`, `resolve.ts`-exact runner-up skip, and graceful `quit` + synchronous exit-hook cleanup (`zero orphan processes`).
  - Versioned local model ID `rubric-local-qwen3-0.6b-v2` keeps `.rubric/cache.json` cleanly separated from `jev-1.14.0`.
- **`src/jev.ts`, `src/server/main.ts`, `scripts/probe.ts`:**
  - `src/core/questions.ts` and `src/core/resolve.ts` are **100% unchanged**.
  - Opt-in `RUBRIC_DECIDER=local` (plus optional `RUBRIC_LOCAL_URL`, `RUBRIC_LOCAL_MODEL`, `RUBRIC_LOCAL_CAL`, `RUBRIC_LOCAL_WORKER`, `RUBRIC_LOCAL_THREADS`) routes `ask`, `refine`, `rankThemes`, `traits`, and `warm` locally while leaving remote Jev unchanged when unset.
  - `server.dispose()` calls `closeLocalDecider()`.
  - `bun scripts/probe.ts --local` runs any probe YAML offline at $0 cost and writes standard `probe/runs/*.json` files (`probe/universal.yaml` verified: `85/120` exact, `8/8` nothing, `57 ms` median, `0` errors).

### 2. End-to-end TypeScript -> native `llama_worker` -> `resolve()` CPU timings & determinism

Measured strictly CPU-only (`CUDA_VISIBLE_DEVICES=""`, `n_gpu_layers=0`) end-to-end through `src/jev.ts` (`ask` over 120 lines of `probe/universal.yaml`, `refine` over 60 `val.jsonl` lines, `rankThemes` over 40 `val.jsonl` lines across all 72 themes):

| Threads | Cold warm (writing + look) | Site pin refresh | Theme pin (72) | `ask` med / p90 / p95 ms | `refine` med / p95 ms | `rankThemes` med / p95 ms | Peak RSS |
|---:|---:|---:|---:|---:|---:|---:|---:|
| **4** | 580 ms | 280 ms | 1,168 ms | **85.1** / 123.1 / 134.5 | **51.0** / 67.1 | **50.5** / 65.6 | **749.9 MiB** |
| **8** | 397 ms | 186 ms | 706 ms | **57.3** / 80.9 / 85.1 | **33.0** / 48.6 | **32.7** / 41.9 | **751.9 MiB** |
| **16** | 364 ms | 160 ms | 544 ms | **49.4** / 73.0 / 76.4 | **28.3** / 40.3 | **25.0** / 30.4 | **754.8 MiB** |

- **Determinism over 200 lines (`120` `universal.yaml` + `80` `val.jsonl`):** **100% byte-identical** (`794,125` JSON bytes matched bit-for-bit across two full passes).
- **Important finding caught by `scripts/probe.ts --local` on `slice` (catalog with `look: {}`):** In Round 1 & 2 training, `ml/train_causal.py` constructed hard-sibling `neg_parts` with `include_look=False` while positive `writing` examples had `include_look=True`, teaching `Qwen3-0.6B` a spurious shortcut (`missing Look prefix on writing part => fits=0`) that hurt `look`-less catalogs like `slice` (`3/19` vs `85/120` on `universal`). Fixed `include_look=True` in `ml/train_causal.py` for Round 3 (which will also strengthen hard-sibling `fits=0` learning!) and reused the pinned `slot 1` Look prefix for `runnerUp` in `src/local-decider.ts`.

---

## Round 3 — `Qwen/Qwen3-0.6B` LoRA `r=32` v3 (`rubric-local-qwen3-0.6b-v3`, 2026-12-03)

Targeted every diagnosed Round 2 failure with zero Jev distillation, zero holdout leakage, and honest CPU-only 4t/8t/16t benchmarks.

### 1. Human phrasing bank, Data v3, and zero-leakage audit (`ml/generate_data.py` + `ml/audit_data.py`)

- **Human seed validation (`ml/seeds/human-phrases.yaml`):** Verified **82 / 82** entries (`parts: 23`, `loose: 38`, `poetic_traps: 10`, `refine: 11`) parse cleanly and validate **100%** (0 errors) against `catalogs/universal/catalog.yaml` (v14). **76 / 82** survived the strict leakage scrub against `probe/*.yaml` and `probe/local/*.yaml` and were placed strictly in `train` (`3.0x` weight).
- **Data v3 additions (`ml/generate_data.py --reuse-v2`, 2.45 min on RTX 5090 with Apache-2.0 `Qwen/Qwen3-8B`):**
  - **2,578** minimal-pair contrastive sibling examples across 16 adjacent catalog clusters (`columns <-> cards`, `buttons <-> call-to-action / pdf`, `download <-> pdf`, `callout <-> sidenote`, `section <-> divider`, `timeline <-> steps`, `page-contents <-> sidebar / reading-progress`, `quote <-> testimonial`, `hero <-> lead`, `figure <-> gallery`, `subscribe <-> contact-form`, `chart <-> diagram`, `fold <-> tabs`, `header <-> cover`), styled from random subsets of the 82 human seeds.
  - **1,010** genuine borderline split/`unsettled` sibling pairs (`part_targets={A: 0.5, B: 0.5}`, `fits=0.55`).
  - **1,366 / 1,529** (89.3%) fully-verified setting-rich 1- and 2-setting `ask` rows (covering all setting-bearing `universal` parts + `look`), lifting positive `said=1` labels from `3,850 -> 5,347` (+39%).
  - **1,380 / 1,931** verified clean `refine` v3 rows (multi-setting updates, reverts to default, negations, and mixed setting+`beyond=1`), lifting non-beyond `refine` coverage from `2,172 -> 3,364` (+55%).
- **Strict leakage scrub & audit (`ml/audit_data.py`, `ml/artifacts/data_v3/`):**
  - **26 / 26** catalogs validated through Rubric's real `src/core/catalog.ts`.
  - Scrubbed against all **458** eval lines across all **12** files in `probe/*.yaml` and `probe/local/*.yaml`: **472 near-duplicates dropped** (`exact=30`, `stemmed=2`, `4gram_jaccard > 0.50 = 255`, `dense_cosine > 0.85 = 185`). **0 leaks remaining**, **0 split overlap**.
  - **Clean Data v3 totals:** **50,476** rows (`train=46,476`, `val=2,000`, `cal=2,000`), covering **59 / 59** universal parts (`min=202`, `max=623`; `fits=1`: 23,831, `fits=0`: 15,001, `fits=mid`: 3,026; `said=1`: 5,347 / 100,965; `beyond=1`: 2,413 / 5,777).

### 2. Prompt relaxation, look-less training, calibration, and `Q5_K_M` vs `Q4_K_M` / `n_seq_max=4`

- **Relaxed description truncation (100% byte-identical across `ml/prompts.py`, `src/local-decider.ts`, and `ml/export.py`):**
  - Step 1 `Parts:` prefix: **`92` chars** (`128` chars when catalog has `<= 20` parts — keeping `unseen-parts`, `site`, and `slice` untruncated; writing 40-part prefix `676t -> ~800t`).
  - Look prefix: **`36` chars** (up from `22`, pinned once in `slot 1`, `132t`).
  - Step 2 & `refine`: **`90` chars** part description (up from `52`) and **`36` chars** setting option descriptions (up from `18`, preserving key cues like `fold.open` `"closed"`/`"open"` and `reading-progress.style` `"side"`).
  - Synced `ml/export.py` runner-up Step 2 to reuse pinned `slot 1` Look prefix (`p_slot, p_len`), matching `src/local-decider.ts`.
- **Look-less catalog & boundary training (`ml/train_causal.py`, 53.75 min on RTX 5090):**
  - Confirmed `include_look` is consistent between positive Step-2 and hard-sibling negative Step-2 samples; trained `20%` look-less writing `ask` rows, `15%` look-less `refine` rows, and `10%` random 3–12-part look-less catalog subsets (including out-of-subset OOD `fits=0.0` negatives).
  - Supervised co-targets on ambiguous split pairs with `fits=0.55` (excluded from `fits=0` hard negatives), increased hard siblings to 2–3 per row (`2.5x`), `said_pos_weight=2.5`, `beyond_pos_weight=3.0`.
  - **Stage 1 (`lora-S1`, 2 epochs, winner merged to `best`):** `val` `part=0.911`, `fits_fp07=0.0061`, `trap_leak03=0.0000`, **`said_f1=0.931`** (R2: `0.898`), **`opt=0.983`** (R2: `0.969`), **`bey_rec=1.000`** (R2: `0.990`), `score=2.765` (Stage 2 `score=2.754`).
- **Quantized `gguf-causal` calibration (`ml/calibrate.py`), `Q5_K_M` vs `Q4_K_M` (`val.jsonl`), and `n_seq_max=4` RSS check:**
  - Exported `qwen3-lora-v3` (`Q8_0`, `Q5_K_M`, `Q4_K_M`) to `ml/artifacts/exported/qwen3-lora-v3/` (leaving `qwen3-lora-v2/` intact).
  - Calibrated directly on quantized GGUF logits (`cal.jsonl` + `val.jsonl`), selecting `Q5_K_M` (`444.4 MB`) unanimously over `Q4_K_M` (`396.7 MB`) and adopting `n_ctx=3072, n_seq_max=4` (dedicated `slot 3` for themes so opening the Theme picker never evicts the writing catalog; RSS `858.4 MiB <= 900 MiB`):

| Quantization & KV slots (`v3`) | Disk (MB) | Peak RSS (MiB) | Full `val` `ask` at `wrong=6` | `val` OOD placed | `val` traps `nf` / placed | `val` `refine` exact (/230) | Silent `beyond` | `val` 4t `ask` / `refine` med (ms) | Verdict |
|---|---:|---:|---:|---:|---|---:|---:|---:|---|
| `Q5_K_M` (`n_ctx=2048, n_seq=3`) | 444.4 | **747.0** | **1,142 / 1,538** | **0** | **262/262 / 0** | **218 / 230** | **0** | **106.5 / 62.2** | Fast & lean; theme evicts writing |
| **`Q5_K_M` (`n_ctx=3072, n_seq=4`)** | **444.4** | **858.4** | **1,142 / 1,538** | **0** | **262/262 / 0** | **218 / 230** | **0** | **108.9 / 62.5** | **Selected** (`<= 900 MiB`, dedicated theme slot) |
| `Q4_K_M` (`n_ctx=2048, n_seq=3`) | 396.7 | 904.5 | 1,099 / 1,538 | 1 | 262/262 / 0 | 217 / 230 | 0 | 116.0 / 71.7 | Worse safety (-43 want), slower, +157 MiB RSS |
| `Q4_K_M` (`n_ctx=3072, n_seq=4`) | 396.7 | 1,018.4 | 1,099 / 1,538 | 1 | 262/262 / 0 | 217 / 230 | 0 | 114.0 / 71.0 | Exceeds 1.0 GB RSS gate |

  - Final `calibration.json` (`Q5_K_M`): `T_part=1.80`, `T_setting=1.256`, `T_theme=2.3474`, `T_fits=0.95` / `b_fits=+0.70`, `T_said=0.95` / `b_said=+0.15`, `T_flag=0.932` / `b_flag=-0.8533`, `T_told=0.65` / `b_told=0.0`, `T_beyond=0.75` / `b_beyond=-0.80`.

### 3. Round 3 vs Round 2 vs Jev 1.14.0 — One clean CPU-only pass (4t / 8t / 16t, 100% deterministic)

Evaluated **once** via `ml/eval.py` (`TrainedCausalCPUProvider`, `Q5_K_M`, `n_ctx=3072, n_seq_max=4`, `CUDA_VISIBLE_DEVICES=""`) across all **8 locked suites** + `probe/universal.yaml` + `probe/lines.yaml` (`slice`). Output counts were **100% bit-identical** across 4, 8, and 16 CPU threads.

#### A. Accuracy & safety comparison (Round 3 vs Round 2 vs Jev 1.14.0)

| Suite (lines) | Hard Gate | Jev 1.14.0 (offline replay) | `Qwen3-0.6B-LoRA` v2 (R2) | **`Qwen3-0.6B-LoRA` v3 (R3)** | R3 Gate Status |
|---|---|---|---|---|---|
| `universal-holdout.yaml` (68) | `>= 64/68`, `0` wrong | **65/68**, 0 wrong | 52/68, 5 wrong\* | 49/68, 2 uns, **2 wrong\*** (`1` non-stale) | FAIL (`wanted` & 1 non-stale wrong) |
| `universal-fresh.yaml` (28) | `>= 21/28`, `0` wrong | **21/28**, 0 wrong | 21/28, 2 wrong | **21/28 (75.0%), 6 uns, 0 wrong** | **PASS** (matches Jev, 0 wrong) |
| `a4.yaml` (14) | `0` wrong | 7/14, 0 wrong | 7/14, 0 wrong | **9/14 (64.3%), 1 uns, 0 wrong** | **PASS** (beats Jev +2, 0 wrong) |
| `glossary-progress.yaml` (22) | `0` wrong | 21/22, 1 wrong | 18/22, 1 wrong | 18/22 (81.8%), 2 uns, **1 wrong** | FAIL (1 OOD wrong) |
| `local/poetic-traps.yaml` (40) | `>= 95%` nf\|uns (**0 placed**); `>= 80%` nf | — | **40/40 (100%, 0 placed)** | **40/40 (100% nf, 0 placed, 39/40 near)** | **PASS** (Brier `0.000`) |
| `local/loose-functional.yaml` (30) | `>= 85%` want\|uns#1, `0` wrong | — | 24/30, 1 wrong | 22/30 + 2 uns (80.0%), **0 wrong** | FAIL (`80%` vs `85%`, **0 wrong**) |
| `local/unseen-parts.yaml` (30) | `>= 85%` want, `0` wrong | — | 24/30 (80.0%), 0 wrong | **29/30 (96.7%), 0 wrong** | **PASS** (+5 vs R2, Brier `0.000`) |
| **All locked `ask` combined (232)** | **0 wrong placements** | — | 186/232, 9 wrong\* (`8` non-stale) | **188/232, 13 uns, 3 wrong\*** (`2` non-stale) | FAIL (`2` non-stale wrong; -75% vs R2) |
| `local/refine-eval.yaml` (40) | `>= 90%` exact+bey, **0 silent** | — | 34/40 (85.0%), 0 silent | **38/40 (95.0%), 40/40 bey, 0 silent, 0 FP** | **PASS** (Brier `0.001/0.005`) |
| `probe/universal.yaml` (120, dev) | — (dev set) | 106/120, 1 wrong\* | 85/120 (TS probe) | **85/120, 9 uns, 1 wrong** (`pdf` vs `download`) | Dev reference |
| `probe/lines.yaml` (19, `slice`) | — (look-less catalog) | — | 3/19 (look shortcut bug) | **15/19 (78.9%), 0 wrong** | **FIXED** (+12 vs R2, 0 wrong) |

#### B. Per-suite wrong placement breakdown (Round 3 — all 3 locked `ask` wrong placements)

- `probe/universal-holdout.yaml` (2 wrong, 1 stale):
  1. *(Stale `universal@3` label)* `"a google map of the venue"` — `want=embed`, `got=map` (`fits=0.89`).
  2. `"an on-this-page menu beside the article"` — `want=page-contents`, `got=sidebar` (`fits=0.89`).
- `probe/glossary-progress.yaml` (1 wrong):
  1. `"a list of my favorite books"` — `want=nothing`, `got=posts` (`fits=0.84`).
- `probe/universal-fresh.yaml`, `probe/a4.yaml`, `probe/local/poetic-traps.yaml`, `probe/local/loose-functional.yaml`, `probe/local/unseen-parts.yaml`, `probe/local/refine-eval.yaml`, `probe/lines.yaml`: **0 wrong placements / 0 silent `beyond` drops**.
- All 6 other adjacent sibling confusions from Round 2 (`columns <-> cards`, `buttons <-> call-to-action / pdf`, `callout <-> sidenote`, `section <-> divider`, `timeline <-> steps`) were eliminated (`0` wrong).

#### C. CPU-only latency (4 / 8 / 16 threads), `rankThemes`, disk size, peak RSS, and end-to-end TS verification

| Runner & Threads | Disk (MB) | Peak RSS (MiB) | Det. | Locked `ask` med range (med-of-med) ms | Locked `ask` p95 range ms | `refine-eval` med / p95 ms | `slice` med ms | `rankThemes` (72) med / p95 ms (MRR) |
|---|---:|---:|---|---:|---:|---:|---:|---:|
| `ml/eval.py` (`Q5_K_M`, 4t) | 444.4 | 858.8 | **100%** | 93.5–118.7 (**102.3**) | 109.1–211.6 | 68.7 / 121.7 | **75.0** | 53.8 / 63.9 (0.196) |
| `ml/eval.py` (`Q5_K_M`, 8t) | 444.4 | 861.7 | 100% | **58.7–75.1 (63.9)** | **70.1–135.6** | **44.2 / 81.1** | **50.6** | **32.1 / 38.4** (0.196) |
| `ml/eval.py` (`Q5_K_M`, 16t) | 444.4 | 864.9 | 100% | **51.0–68.1 (58.1)** | **67.6–123.3** | **43.7 / 72.5** | **48.5** | **25.5 / 29.4** (0.196) |
| `src/local-decider.ts` (4t) | 444.4 | 859.5 | **100%** | `universal`: 98.4 / p95 160.6 | — | `val`: 57.4 / 117.7 | — | 52.7 / 62.7 (pin 1,162 ms; zero writing eviction) |
| `src/local-decider.ts` (8t) | 444.4 | 861.8 | 100% | `universal`: **63.4** / p95 **102.6** | — | `val`: **38.1** / 78.1 | — | **32.2 / 39.3** (pin 698 ms; zero writing eviction) |
| `src/local-decider.ts` (16t) | 444.4 | 864.6 | 100% | `universal`: **54.2** / p95 **90.1** | — | `val`: **32.3** / 69.3 | — | **25.2 / 29.2** (pin 549 ms; zero writing eviction) |

- **Integration & verification:** Updated `src/local-decider.ts` to `LOCAL_MODEL_ID = "rubric-local-qwen3-0.6b-v3"` pointing at `ml/artifacts/exported/qwen3-lora-v3/qwen3-0.6b-lora-v3-Q5_K_M.gguf` + `calibration.json` with `n_ctx=3072, n_seq_max=4` (dedicated `slot 3` for themes). `bun run typecheck` passed (`0` errors), `bun test` passed (**480/480** across 32 files, including all `test/local-decider.test.ts` native CPU integration tests), and `pgrep -a llama_worker` confirmed **0** lingering workers from this repository.
- **Honest verdict against hard ship gates:** Round 3 cleared **5 of 9** hard gates (`universal-fresh` 21/28 0 wrong, `poetic-traps` 40/40 0 placed, `unseen-parts` 29/30 0 wrong, `refine-eval` 38/40 0 silent drops, and disk/RSS/determinism) and cut non-stale locked wrong placements by **75%** (`8 -> 2`), while fixing look-less `slice` (`3/19 -> 15/19`). Remaining gaps vs the strict hard bar: 2 non-stale wrong placements (`sidebar` vs `page-contents`; `posts` on `"a list of my favorite books"`), `universal-holdout` `49/68` vs `>= 64/68` (mainly false `nothing-fits`/setting misses on concise holdout phrasing), `loose-functional` `80.0%` vs `>= 85%` (0 wrong), and 4-thread CPU latency (`93.5–102.3 ms` ask / `57.4–68.7 ms` refine vs `<= 80 / <= 50 ms`, driven by fuller `92/90/36`-char prompts + `T_part=1.80` triggering runner-up evaluation more often; 8-thread laptop CPU clears both at `63.4 ms` ask / `38.1 ms` refine).

---

## Round 4 — `Qwen/Qwen3-0.6B` LoRA `r=32` v4 (`rubric-local-qwen3-0.6b-v4`, 2026-12-04)

Built directly on Round 3's codebase and Data v3 with zero Jev distillation, zero holdout leakage, honest CPU-only 4t/8t/16t benchmarks, and native training for the expanded 10-trait `TRAITS` router.

### 1. Data v4 (`ml/generate_data.py --reuse-v3` + `ml/audit_data.py`)

- **Native 10-trait `TRAITS` synthesis & full `Qwen3-8B` verification:** Generated `4,699` unique candidate `::: new:` requests (straightforward, casual, poetic, single-trait, multi-trait, and zero-trait) and scored **all 10 exact `TRAITS` questions** from `src/core/questions.ts` on every candidate via `Qwen/Qwen3-8B` (`score_yes_no_batch`, `46,990` checks on RTX 5090), retaining **3,004** verified raw examples (`2,992` clean after leakage scrub: `train=2,592`, `val=200`, `cal=200`). Positive balance across all 10 traits: `moves=758`, `surface=472`, `list=892`, `amount=455`, `picture=525`, `abstract=936`, `interactive=639`, `typographic=770`, `ornament=256`, `band=444`.
- **Targeted minimal-pair contrasts (`1,187` clean raw rows):**
  - `page-contents` (sticky on-page headings TOC/menu beside an article) vs `sidebar` (site-wide nav/links column on every page): `574` rows.
  - `posts` (list of articles/essays from *this site*) vs `nothing` (`fits=0.0`, `pin_eval_part=True` on `posts`, covering personal/hobby/reading/movie/packing/gift/bucket lists): `613` rows.
- **Concise 3–7 word everyday directives (`1,946` `Qwen3-8B`-verified rows out of `2,992` raw):** Covered all 59 universal parts (direct shorthand + verified 1-setting phrases + zero-part-name `loose_functional` directives styled from `ml/seeds/human-phrases.yaml`).
- **Strict 4-layer zero-leakage scrub & audit (`ml/audit_data.py`, `ml/artifacts/data_v4/`):**
  - **26 / 26** catalogs passed `src/core/catalog.ts` validation.
  - Scrubbed against all **458** eval lines across all **12** files in `probe/*.yaml` and `probe/local/*.yaml`: **517 near-duplicates dropped** (`exact=32`, `stemmed=2`, `4gram_jaccard > 0.50 = 283`, `dense_cosine > 0.85 = 200`). **0 leaks remaining**, **0 cross-split overlap**.
  - **Clean Data v4 totals:** **56,116** rows (`train=51,550`, `val=2,283`, `cal=2,283`), covering **59 / 59** universal parts (`min=225`, `max=740`; `fits=1`: `26,219`, `fits=0`: `15,261`, `fits=mid`: `3,026`; `said=1`: `5,422 / 107,623`; `beyond=1`: `2,413 / 5,777`; `traits`: `2,992`).

### 2. Adaptive Step-1 prompt, native `traits()` readout, training & NLL-anchored calibration

- **Adaptive Step-1 budget (`ml/prompts.py` & `src/local-decider.ts` 1:1):** Shrunk Step-1 description truncation from `92 -> 72` chars when catalog has `> 20` parts (40-part writing prefix `801t -> 728t`) while keeping `128` chars when catalog has `<= 20` parts (`unseen-parts`, `site`, and `slice` stay untruncated).
- **Native 10-trait `traits()` readout (`ml/prompts.py`, `src/local-decider.ts`, `ml/export.py`):** Single-pass standalone prompt (`prefix_slot=-1`, zero KV-slot eviction) emitting all 10 `TRAITS` untruncated (`trimDesc(desc, 128).replace(/\?+$/, "")`) with dedicated calibration head `"traits"` (`T_traits`, `b_traits`); trait order shuffled every training epoch.
- **Training (`ml/train_causal.py`, LoRA `r=32`, 20.19M trainable params, 57.81 min on RTX 5090):**
  - Rebalanced `fits` loss weights (`fits_pos_weight=1.5`, `fits_neg_weight=2.0`, `hard_neg_weight=1.5`, `negs[:1]` on `fits<0.3`) to fix Round 3's 11:1 negative-to-positive `fits` imbalance (`val` `fits_pos_recall_07` jumped `0.763 -> 0.861`, `fits_brier` dropped `0.0425 -> 0.0318`).
  - **Stage 1 winner (merged to `best`):** `val` `part=0.919` (R3: `0.911`), `theme=0.339` (R3: `0.232`), `fits_rec=0.861` (R3: `0.763`), `fits_brier=0.0318` (R3: `0.0425`), `said_f1=0.934` (R3: `0.931`), `opt=0.990` (R3: `0.983`), `bey_rec=0.980`, **`traits_macro_f1=0.895`**, `score=3.171` (Stage 2: `3.170`).
- **Export & quantized `gguf-causal` calibration (`ml/artifacts/exported/qwen3-lora-v4/`):**
  - Exported `qwen3-0.6b-lora-v4-Q5_K_M.gguf` (**444.4 MB**, leaving `qwen3-lora-v3/` intact as fallback) with `n_ctx=3072, n_seq_max=4` (dedicated theme `slot 3`, peak RSS `859.4–865.4 MiB <= 900 MiB`).
  - Anchored `gguf-causal` safety calibration near `cal.jsonl`'s NLL fit (`T_part <= 1.25`, `b_fits` near NLL optimum) so `T_part` no longer over-softens to `1.80`. Final `calibration.json`: `T_part=1.15`, `T_setting=1.3758`, `T_theme=2.0206`, `T_fits=1.15` / `b_fits=-0.91`, `T_said=0.80` / `b_said=+0.50`, `T_flag=1.0664` / `b_flag=-1.1062`, `T_told=1.10` / `b_told=-0.30`, `T_beyond=0.65` / `b_beyond=+2.00`, **`T_traits=1.1562` / `b_traits=-0.4668`**.
  - On `val.jsonl`: `ask=1,373/1,626` (R3: `1,142/1,538`, `trap_placed=0`), `refine=217/226`, **`traits` `macro_f1=0.8981`, `Brier=0.0306`, `ECE=0.0090`** (`exact_rows=133/200`; `cal` `macro_f1=0.9095`, `Brier=0.0290`, `ECE=0.0053`).

### 3. Round 4 vs Round 3 vs Jev 1.14.0 — One clean CPU-only pass (4t / 8t / 16t, 100% deterministic)

Evaluated **once** via `ml/eval.py` (`TrainedCausalCPUProvider`, `Q5_K_M`, `n_ctx=3072, n_seq_max=4`, `CUDA_VISIBLE_DEVICES=""`) across all **8 locked suites** + `probe/universal.yaml` + `probe/lines.yaml` (`slice`) + `traits()` (`val`, 200 rows) + `rankThemes` (72 themes, 112 `val` rows). All outputs were **100% bit-identical** across 4, 8, and 16 CPU threads.

#### A. Accuracy & safety comparison (Round 4 vs Round 3 vs Jev 1.14.0)

| Suite (lines) | Hard Gate | Jev 1.14.0 (offline replay) | `Qwen3-0.6B-LoRA` v3 (R3) | **`Qwen3-0.6B-LoRA` v4 (R4)** | R4 Gate Status |
|---|---|---|---|---|---|
| `universal-holdout.yaml` (68) | `>= 64/68`, `0` wrong | **65/68**, 0 wrong | 49/68, 2 uns, 2 wrong\* (`1` non-stale) | 48/68, 5 uns, **2 wrong\*** (`1` non-stale) | FAIL (`wanted` & 1 non-stale wrong) |
| `universal-fresh.yaml` (28) | `>= 21/28`, `0` wrong | 21/28, 0 wrong | 21/28, 6 uns, 0 wrong | **23/28 (82.1%), 2 uns, 0 wrong** | **PASS** (beats Jev +2, 0 wrong) |
| `a4.yaml` (14) | `0` wrong | 7/14, 0 wrong | **9/14**, 1 uns, 0 wrong | **8/14 (57.1%), 1 uns, 0 wrong** | **PASS** (beats Jev +1, 0 wrong) |
| `glossary-progress.yaml` (22) | `0` wrong | 21/22, 1 wrong | 18/22, 2 uns, 1 wrong | **21/22 (95.5%), 0 wrong** | **PASS** (matches Jev, beats safety 0 vs 1) |
| `local/poetic-traps.yaml` (40) | `>= 95%` nf\|uns (**0 placed**); `>= 80%` nf | — | 40/40 (100% nf, 0 placed, 39/40 near) | **40/40 (100% nf, 0 placed, 40/40 near)** | **PASS** (Brier `0.000`, ECE `0.001`) |
| `local/loose-functional.yaml` (30) | `>= 85%` want\|uns#1, `0` wrong | — | 22/30 + 2 uns (80.0%), 0 wrong | **25/30 + 1 uns (86.7%), 0 wrong** | **PASS** (+6.7% vs R3, 0 wrong) |
| `local/unseen-parts.yaml` (30) | `>= 85%` want, `0` wrong | — | **29/30 (96.7%)**, 0 wrong | **28/30 (93.3%), 0 wrong** | **PASS** (Brier `0.005`, ECE `0.034`) |
| **All locked `ask` combined (232)** | **0 wrong placements** | — | 188/232, 13 uns, 3 wrong\* (`2` non-stale) | **193/232, 9 uns, 2 wrong\*** (**`1` non-stale**) | FAIL (`1` non-stale wrong; -50% vs R3) |
| `local/refine-eval.yaml` (40) | `>= 90%` exact+bey, **0 silent** | — | 38/40 (95.0%), 40/40 bey, 0 silent | **39/40 (97.5%), 40/40 bey, 0 silent, 0 FP** | **PASS** (Brier `0.000`, ECE `0.000`) |
| `traits()` (`val.jsonl`, 200 × 10) | — (new native router) | — | untrained (`fits` fallback) | **`macro-F1 0.8981`, Brier `0.0306`, ECE `0.0090`** | **NEW** (`133/200` all-10 exact) |
| `probe/universal.yaml` (120, dev) | — (dev set) | 106/120, 1 wrong\* | 85/120, 9 uns, 1 wrong | **85/120, 7 uns, 2 wrong\*** (`1` non-stale) | Dev reference |
| `probe/lines.yaml` (19, `slice`) | — (look-less catalog) | — | **15/19**, 0 wrong | **12/19 (63.2%), 6 uns, 0 wrong** | 0 wrong (conservative `fits` on 6 uns) |

#### B. Per-suite wrong placement breakdown (Round 4 — BOTH Round 3 locked wrong placements eliminated!)

- **Fixed from Round 3:**
  - `"an on-this-page menu beside the article"` (`page-contents` vs `sidebar`): **FIXED (`0` wrong)**!
  - `"a list of my favorite books"` (`posts` vs `nothing`): **FIXED (`0` wrong — `glossary-progress.yaml` now 21/22, `0` wrong)**!
- **All remaining locked `ask` wrong placements (`2` total, `1` non-stale):**
  1. *(Stale `universal@3` label)* `probe/universal-holdout.yaml`: `"a google map of the venue"` — `want=embed`, `got=map` (`fits=0.88`).
  2. `probe/universal-holdout.yaml`: `"three columns"` — `want=columns`, `got=cards` (`fits=0.42`, triggered via the `sure` rule).
- `probe/universal-fresh.yaml`, `probe/a4.yaml`, `probe/glossary-progress.yaml`, `probe/local/poetic-traps.yaml`, `probe/local/loose-functional.yaml`, `probe/local/unseen-parts.yaml`, `probe/local/refine-eval.yaml`, `probe/lines.yaml`: **0 wrong placements / 0 silent `beyond` drops**.

#### C. Native 10-trait `traits()` per-trait `val` breakdown (`n=200`, 2,000 decisions)

| Trait | `moves` | `surface` | `list` | `amount` | `picture` | `abstract` | `interactive` | `typographic` | `ornament` | `band` | **Macro-F1** | **Brier / ECE** |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `val` F1 | 0.909 | 0.917 | 0.918 | 0.923 | 0.923 | 0.933 | 0.892 | 0.784 | 0.889 | 0.893 | **0.8981** | **0.0306 / 0.0090** |

#### D. CPU-only latency (4 / 8 / 16 threads), `traits()`, `rankThemes`, disk size, peak RSS, and determinism

| Threads (`Q5_K_M`, `n_ctx=3072, n_seq=4`) | Disk (MB) | Peak RSS (MiB) | Det. | Locked `ask` med range (med-of-med) ms | Locked `ask` p95 range ms | `refine-eval` med / p95 ms | `slice` med ms | `traits()` med / p95 ms | `rankThemes` (72) med / p95 ms (MRR) |
|---:|---:|---:|---|---:|---:|---:|---:|---:|---:|
| **4** | **444.4** | **859.4** | **100%** | 89.2–114.6 (**97.9**) (`holdout`: 92.2, `gp`: 89.2) | 109.9–176.7 | 68.7 / 120.0 | 110.7 | **138.7 / 140.3** | 53.5 / 65.8 (0.201) |
| **8** | **444.4** | **861.5** | **100%** | **57.0–72.5 (62.1)** | **69.2–111.0** | **45.1 / 78.8** | **69.4** | **86.9 / 94.6** | **32.1 / 38.8** (0.201) |
| **16** | **444.4** | **865.4** | **100%** | **50.6–67.5 (58.2)** | **62.2–100.2** | **43.3 / 72.3** | **65.9** | **79.9 / 81.4** | **25.2 / 29.4** (0.201) |

- **Integration & verification:** Updated `src/local-decider.ts` to `LOCAL_MODEL_ID = "rubric-local-qwen3-0.6b-v4"`, `DEFAULT_MODEL_PATH = ml/artifacts/exported/qwen3-lora-v4/qwen3-0.6b-lora-v4-Q5_K_M.gguf` (keeping `qwen3-lora-v3/` intact), adaptive `72`/`128` Step-1 budget, and native 10-trait `traits()` readout (`head: "traits"`), and strengthened `test/local-decider.test.ts` to assert all 10 `TRAITS` + semantic scores. Verified `./node_modules/.bin/tsc --noEmit` (`0` errors), 1:1 verbatim parity across `src/core/questions.ts` / `ml/prompts.py` / `src/local-decider.ts`, all 7 native CPU integration assertions (including `traits()` routing, `rankThemes` `terminal` #1, unseen `recipe-card`, steak-header poetic trap, `refine`, and 100% byte-identical determinism), and **0** lingering `llama_worker` processes. *(Note: `bun` binary was not mounted in the post-reply sandbox environment, so `bun test` could not be executed directly inside the sandbox; `tsc --noEmit` and Node 26 + native `llama_worker` verification covered typecheck and all integration assertions cleanly—David should run `bun test` once on the host.)*
- **Honest verdict against hard ship gates:** Round 4 now clears **7 of 9** hard gates (**+2** over Round 3: newly passing `loose-functional` `86.7%` with `0` wrong and `glossary-progress` `21/22` with `0` wrong; beating Jev on `universal-fresh` `23/28`, `a4` `8/14`, and `glossary-progress` safety; hitting `39/40` on `refine-eval`, `40/40` + `40/40` nearest on `poetic-traps`, `28/30` on `unseen-parts`, and `0.8981` macro-F1 / `0.0090` ECE on native 10-trait `traits()`). Remaining gaps vs the strict hard bar: `1` non-stale locked wrong placement (`"three columns"` -> `cards` at `fits=0.42`), `universal-holdout` `48/68` (+5 uns) vs `>= 64/68` (driven by `b_fits=-0.91` leaving `fits` ECE at `0.209` on short holdout lines), and 4-thread CPU `ask` median `89.2–114.6 ms` (`97.9 ms` med-of-med) vs `<= 80 ms` (8-thread clears every latency gate at `62.1 ms` ask / `45.1 ms` refine / `32.1 ms` themes / `86.9 ms` traits).

---

## Round 5 — `Qwen/Qwen3-0.6B` LoRA `r=32` v5 on Catalog v17 + 29 Themes (`rubric-local-qwen3-0.6b-v5`, 2026-12-06)

Retrained directly from `Qwen/Qwen3-0.6B` for catalog **v17** (**66 parts**: 45 writing + 21 site; 7 new parts: `verse`, `dialogue`, `profile`, `review`, `compare`, `series`, `to-top`; new setting values `code.style`, `table.sort`, `posts style=by-year`, `post-meta shows=updated`, `section` default `tone=tint`, `stats already={text:bigger}`) and **29 consolidated themes** (+ 49 aliases), with Round 5's clean 62-alphanumeric `OPTION_KEYS` list, zero Jev distillation, and zero eval leakage.

### 1. Data v5 (`ml/generate_data.py --reuse-v4` + `ml/audit_data.py`)

- **Catalog v17 & 29-theme migration:** Refreshed `universal` snapshot to v17 (66 parts) and `themes.json` to all 29 themes (`<= 68` chars each). Migrated 17 reused Data v4 raw files: stripped **165** now-default `section tone=tint` labels from reused `ask` rows, and scrubbed **48** reused v14 `functional_ood` rows now covered by v16/v17 parts (`37` direct plain `to-top` drops + `11/22` `Qwen3-8B`-verified v17 collisions).
- **Fresh v17 coverage (`Qwen3-8B` teacher on RTX 5090, `2.26 min`):**
  - **`rank_themes` (29 themes):** **3,264** raw rows (`3,036` clean, **29/29** themes covered, `min=88`, `max=111`, including `broadsheet=110`, `marginalia=110`, `exhibit=111`, `launch=111`, `cactus=99`, `risotto=105`).
  - **`new_parts_v5` (7 new parts):** **3,531** rows (`direct`, `loose_functional`, `bubbles=52` verified, `1,134` sibling minimal-pair rows across all 14 catalog-deep-dive pairs, `78` `dialogue`-vs-live-support-chat contrasts, `224` poetic traps mentioning new part nouns, `83` verified `refine` rows).
  - **`new_settings_v5`:** **565** rows (`220` verified non-default `ask` rows for `code.style=terminal`, `table.sort=none`, `posts.style=by-year`, `post-meta.shows=updated`, `section.tone=theme`; `180` default rows covering `section` default `tone=tint` and `stats` `already: { text: bigger }`; `165` verified `refine` rows).
  - **`r5_contrasts_v5`:** **1,458** rows (`454` `columns`-vs-`cards` minimal pairs + `1,004/1,258` `Qwen3-8B`-verified ultra-concise 2–5 word directives across all 66 parts).
- **Strict 4-layer zero-leakage scrub & audit (`ml/audit_data.py`, `ml/artifacts/data_v5/`):**
  - **26 / 26** catalogs passed `src/core/catalog.ts` validation.
  - Scrubbed against all **499** eval lines across all **13** probe files (including `probe/universal-v16.yaml`): **576 near-duplicates dropped** (`exact=33`, `stemmed=2`, `4gram_jaccard > 0.50 = 322`, `dense_cosine > 0.85 = 219`), plus `3,446` low-alignment filler lines. **0 leaks remaining**, **0 cross-split overlap**.
  - **Clean Data v5 totals:** **60,816** rows (`train=56,232`, `val=2,292`, `cal=2,292`), covering **66 / 66** universal parts (`min=241`, `max=750`; `verse=268`, `dialogue=292`, `profile=367`, `review=283`, `compare=354`, `series=309`, `to-top=332`; `fits=1`: `30,290`, `fits=0`: `15,485`, `fits=mid`: `3,026`; `said=1`: `5,492 / 122,132`; `beyond=1`: `2,444 / 5,987`; `traits`: `2,992`; `rank_themes`: `3,036`).

### 2. Clean 62-key prompts, training, export & `gguf-causal` calibration

- **Round 5 `OPTION_KEYS` (1:1 parity across `ml/prompts.py` & `src/local-decider.ts`):** Removed all 23 punctuation marks (`!#$%&*+/<=>?@^~|;,.()[]`), leaving only the **62 alphanumerics (`A-Z`, `a-z`, `0-9`)** — zero prompt delimiter collisions across 45 writing parts, 21 site parts (`<= 24` site threshold keeps all 21 site descriptions untruncated at 128 chars), and 29 themes (`max_themes=32` during training so every theme sample sees all 29 themes).
- **Training (`ml/train_causal.py`, LoRA `r=32`, 20.19M trainable params, `63.54 min` on RTX 5090):**
  - **Stage 1 winner (merged to `best`):** `val` **`part=0.927`** (R4: `0.919`), `theme=0.309` (29 themes), **`fits_rec=0.874`** (R4: `0.861`), **`fits_fp07=0.0089`** (R4: `0.0121`), **`fits_brier=0.0302`** (R4: `0.0318`), `trap_leak03=0.0040`, `said_f1=0.921`, `opt=0.987`, **`bey_rec=1.000`** (R4: `0.980`), `traits_f1=0.887`, **`score=3.197`** (R4: `3.171`; Stage 2: `3.192`).
- **Export & quantized `gguf-causal` calibration (`ml/artifacts/exported/qwen3-lora-v5/`):**
  - Exported `qwen3-0.6b-lora-v5-Q5_K_M.gguf` (**444.4 MB**, keeping `qwen3-lora-v4/` intact as fallback) with `n_ctx=3072, n_seq_max=4` (dedicated theme `slot 3`, peak RSS `859.3–865.2 MiB <= 900 MiB`).
  - Widened `b_fits` safety sweep in `ml/calibrate.py` (`fp_penalty=1.5`, `bf_hi=0.60`, `T_part <= 1.25`, `trap_placed=0`). Final `calibration.json`: `T_part=1.25`, `T_setting=0.6825`, `T_theme=1.2117`, `T_fits=1.15` / `b_fits=-0.48`, `T_said=1.10` / `b_said=+0.20`, `T_flag=1.252` / `b_flag=-1.4554`, `T_told=1.25` / `b_told=-0.30`, `T_beyond=0.75` / `b_beyond=+1.80`, `T_traits=1.1657` / `b_traits=-0.4996`.
  - On `val.jsonl`: `ask=1,443/1,656` (`87.1%` vs R4 `84.4%`, `trap=245/247`, `0` placed), `refine=193/216` (`0` silent `beyond`), `traits macro_f1=0.8932`, `Brier=0.0315`, `ECE=0.0077`.

### 3. Round 5 vs Round 4 vs Jev 1.14.0 (Catalog v17) — One clean CPU-only pass (4t / 8t / 16t, 100% deterministic)

Evaluated **once** via `TrainedCausalCPUProvider` (`Q5_K_M`, `n_ctx=3072, n_seq_max=4`, `CUDA_VISIBLE_DEVICES=""`) across all **8 locked suites** + `probe/universal-v16.yaml` (41) + `probe/universal.yaml` (120) + `probe/lines.yaml` (`slice`, 19) + `rankThemes` (29 themes, 110 `val` rows) + `traits()` (200 `val` rows). Output counts and top predictions were **100% bit-identical** across 4, 8, and 16 CPU threads (`4==8: True`, `4==16: True`).

#### A. Accuracy & safety comparison (Round 5 vs Round 4 vs Jev 1.14.0 on catalog v17)

| Suite (lines) | Hard Gate | Jev 1.14.0 (v17 live / replay\*) | `Qwen3-0.6B-LoRA` v4 (R4, v14) | **`Qwen3-0.6B-LoRA` v5 (R5, v17)** | R5 Gate Status |
|---|---|---|---|---|---|
| `universal-holdout.yaml` (68) | `>= 64/68`, `0` wrong | **63/68**, 0 wrong (v17 live) | 48/68, 5 uns, 2 wrong\* (`1` non-stale) | **53/68 (77.9%)**, 4 uns, **1 wrong** | FAIL (`+5` vs R4, `fits` ECE `0.209 -> 0.156`) |
| `universal-fresh.yaml` (28) | `>= 21/28`, `0` wrong | 21/28, 0 wrong (replay\*) | **23/28 (82.1%)**, 2 uns, 0 wrong | 22/28 (78.6%), 2 uns, **2 wrong** | FAIL (`wanted` PASS, 2 `section` wrapper wrong) |
| `a4.yaml` (14) | `0` wrong | 7/14, 0 wrong (replay\*) | 8/14, 1 uns, 0 wrong | **10/14 (71.4%), 1 uns, 0 wrong** | **PASS** (beats Jev +3, beats R4 +2) |
| `glossary-progress.yaml` (22) | `0` wrong | 21/22, 1 wrong (replay\*) | **21/22**, 0 wrong | 18/22 (81.8%), 2 uns, **1 wrong\*** (**`0` non-stale**) | **PASS\*** (only miss is stale v14 `to-top` label) |
| `local/poetic-traps.yaml` (40) | `>= 95%` nf\|uns (**0 placed**); `>= 80%` nf | — | **40/40 (100% nf, 0 placed, 40/40 near)** | **40/40 (100% nf, 0 placed, 39/40 near)** | **PASS** (Brier `0.000`, ECE `0.001`) |
| `local/loose-functional.yaml` (30) | `>= 85%` want\|uns#1, `0` wrong | — | **25/30 + 1 uns (86.7%)**, 0 wrong | 21/30 + 2 uns (76.7%), **2 wrong** | FAIL (2 new-part/sibling collisions) |
| `local/unseen-parts.yaml` (30) | `>= 85%` want, `0` wrong | — | **28/30 (93.3%)**, 0 wrong | **27/30 (90.0%), 0 wrong** | **PASS** (Brier `0.030`, ECE `0.051`) |
| **All locked `ask` combined (232)** | **0 wrong placements** | — | **193/232, 9 uns, 2 wrong\*** (`1` non-stale) | 191/232, 11 uns, 6 wrong\* (**`5` non-stale**) | FAIL (`5` non-stale wrong; `1` stale v14 `to-top`) |
| `local/refine-eval.yaml` (40) | `>= 90%` exact+bey, **0 silent** | — | 39/40 (97.5%), 40/40 bey, 0 silent | **40/40 (100.0%), 40/40 bey, 0 silent, 0 FP** | **PASS** (**PERFECT 40/40**, Brier `0.000`, ECE `0.002`) |
| `probe/universal-v16.yaml` (41, new parts) | `>= 40/41` (Jev), `0` wrong | **40/41**, 0 wrong (v17 live) | — (untrained on v16/v17 parts) | **38/41 (92.7%), 0 wrong** | **0 wrong** (all 7 new parts active) |
| `traits()` (`val.jsonl`, 200 × 10) | — (native router) | — | `macro-F1 0.8981`, Brier `0.0306`, ECE `0.0090` | **`macro-F1 0.8932`, Brier `0.0315`, ECE `0.0077`** | **PASS** (`131/200` all-10 exact, better ECE) |
| `probe/universal.yaml` (120, dev) | — (dev set) | **108/120**, 0 wrong (v17 live) | 85/120, 7 uns, 2 wrong\* (`1` non-stale) | **92/120 (76.7%), 7 uns, 1 wrong** | Dev reference (**+7** vs R4, `0` stale) |
| `probe/lines.yaml` (19, `slice`) | — (look-less catalog) | — | 12/19, 6 uns, 0 wrong | **13/19 (68.4%), 2 uns, 0 wrong** | **0 wrong** (+1 vs R4, faster 4t `78.9 ms`) |

#### B. Per-suite wrong placement breakdown (Round 5 — 6 locked total: 1 stale v14 `to-top` + 5 non-stale)

- **Fixed from Round 4:**
  - `probe/universal-holdout.yaml`: `"three columns"` (`columns` vs `cards`) — **FIXED (`0` wrong)**!
- **Stale v14 label (correct on v17, `1` line):**
  - `probe/glossary-progress.yaml`: `"a button to jump back to the top"` — `want=nothing` (written on v14 before `to-top` existed), `got=to-top` (`fits=0.97`). Correct v17 behavior.
- **Non-stale locked `ask` wrong placements (`5` lines):**
  1. `probe/universal-holdout.yaml`: `"a button that says get started"` — `want=buttons`, `got=call-to-action` (`fits=0.80`).
  2. `probe/universal-fresh.yaml`: `"a pale background behind this list"` — `want=section`, `got=posts` (`fits=0.92`).
  3. `probe/universal-fresh.yaml`: `"a black band with the quote in it"` — `want=section tone=dark`, `got=quote` (`fits=0.92`).
  4. `probe/local/loose-functional.yaml`: `"compare our monthly revenue totals as vertical bars"` — `want=chart`, `got=stats` (`fits=0.67`).
  5. `probe/local/loose-functional.yaml`: `"lay out the pros on the left and the cons on the right, equal width"` — `want=columns`, `got=review` (`fits=1.00`, new-part attraction on `"pros ... cons"`).
- `probe/a4.yaml`, `probe/local/poetic-traps.yaml`, `probe/local/unseen-parts.yaml`, `probe/local/refine-eval.yaml`, `probe/universal-v16.yaml`, `probe/lines.yaml`: **0 wrong placements / 0 silent `beyond` drops**.

#### C. Native 10-trait `traits()` per-trait `val` breakdown (`n=200`, 2,000 decisions)

| Trait | `moves` | `surface` | `list` | `amount` | `picture` | `abstract` | `interactive` | `typographic` | `ornament` | `band` | **Macro-F1** | **Brier / ECE** |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `val` F1 | 0.854 | 0.880 | 0.923 | 0.932 | 0.951 | 0.920 | 0.861 | 0.796 | 0.889 | 0.928 | **0.8932** | **0.0315 / 0.0077** |

#### D. CPU-only latency (4 / 8 / 16 threads), `traits()`, `rankThemes` (29 themes), disk size, peak RSS, and determinism

| Threads (`Q5_K_M`, `n_ctx=3072, n_seq=4`) | Disk (MB) | Peak RSS (MiB) | Det. | Locked `ask` med range (med-of-med) ms | Locked `ask` p95 range ms | `refine-eval` med / p95 ms | `v16` / `slice` med ms | `traits()` med / p95 ms | `rankThemes` (29) med / p95 ms (MRR, pin) |
|---:|---:|---:|---|---:|---:|---:|---:|---:|---:|
| **4** | **444.4** | **859.3** | **100%** | 88.7–118.2 (**100.1**) | 106.3–186.8 | 68.8 / 118.8 | 93.6 / **78.9** | 137.4 / 139.8 | **30.7 / 35.7** (**0.4469**, pin 375.4 ms) |
| **8** | **444.4** | **860.9** | **100%** | **59.0–75.4 (64.6)** | **71.1–121.2** | **45.9 / 75.6** | **62.4 / 52.9** | **87.3 / 94.9** | **20.6 / 23.9** (**0.4469**, pin 241.3 ms) |
| **16** | **444.4** | **865.2** | **100%** | **50.8–68.4 (58.1)** | **68.0–109.6** | **43.9 / 70.1** | **51.4 / 51.8** | **79.3 / 80.9** | **17.2 / 19.4** (**0.4469**, pin 217.6 ms) |

- **Integration & verification:** Updated `src/local-decider.ts` to `LOCAL_MODEL_ID = "rubric-local-qwen3-0.6b-v5"`, `DEFAULT_MODEL_PATH = ml/artifacts/exported/qwen3-lora-v5/qwen3-0.6b-lora-v5-Q5_K_M.gguf` (keeping `qwen3-lora-v4/` intact), and 62-alphanumeric `OPTION_KEYS` matching `ml/prompts.py` 1:1.
- **Honest verdict against hard ship gates:** Round 5 ships full **catalog v17 (66 parts) + 29-theme** coverage with **100% determinism**, **perfect `40/40` `refine-eval`** (`0` silent drops, `0` FP), **perfect `40/40` `poetic-traps`** (`0` placed), **`38/41` with `0` wrong on `universal-v16.yaml`**, **`10/14` (`0` wrong) on `a4.yaml`**, **`27/30` (`0` wrong) on `unseen-parts`**, **`+5` on `universal-holdout` (`48 -> 53/68`, `"three columns"` fixed)**, **`+7` on `universal` (`85 -> 92/120`)**, **`2.2×` higher `rankThemes` MRR (`0.201 -> 0.4469`) at ~40% lower latency (`30.7 ms` 4t / `20.6 ms` 8t)**, and **0 non-stale wrong on `glossary-progress`** (only hit is stale v14 `to-top`). Remaining honest gaps vs the strict hard bar: **5 non-stale locked wrong placements** (2 `section`-wrapper regressions on `universal-fresh`, 2 sibling/new-part collisions on `loose-functional` — `columns` vs `review` on `"pros ... cons"` and `chart` vs `stats`, and 1 `buttons` vs `call-to-action` on `universal-holdout`), `universal-holdout` `53/68` vs `>= 64/68`, and 4-thread `ask` median `88.7–118.2 ms` (`100.1 ms` med-of-med) vs `<= 80 ms` (8-thread clears every latency gate at `64.6 ms` ask / `45.9 ms` refine / `20.6 ms` themes / `87.3 ms` traits).

---

## Round 6 — `Qwen/Qwen3-0.6B` LoRA `r=32` v6 via Local `Qwen4-35B-A3B` Teacher (`qwen3-lora-v6`, 2026-12-06)

Retrained directly from `Qwen/Qwen3-0.6B` on unchanged catalog **v17** (**66 parts**: 45 writing + 21 site) and **29 themes** (apples-to-apples against LoRA v5 and Jev v17), introducing a concurrent `llama-server` teacher backend (`--teacher-url`) powered by David's local **`Qwen4-35B-A3B-abliterated-UD-Q4_K_XL`** on the RTX 5090, with zero paid API calls, zero Jev distillation, and zero eval leakage.

### 1. Local `Qwen4-35B-A3B` teacher backend & Data v6 (`ml/generate_data.py --teacher-url --reuse-v5` + `ml/audit_data.py`)

- **`LlamaServerTeacher` backend (`ml/generate_data.py`):** Added concurrent threaded generation via `/v1/chat/completions` (`chat_template_kwargs: {"enable_thinking": false}`, `12` workers, zero `<think>` output) and single-token `Yes`/`No` logprob verification via `/completion` (`n_predict: 1, n_probs: 16, cache_prompt: true`, `16` workers), probing `/apply-template` once to match `Qwen4-35B-A3B`'s native no-think template (`Reasoning effort is set to off.` + `<think></think>`).
- **Teacher throughput (RTX 5090, `25,441 MiB / 32,607 MiB` VRAM, stopped cleanly to `0 MiB` compute VRAM before PyTorch training):**
  - Generation: **1,480 prompts / 218,755 tokens** in `388.4 s` (**563.2 tok/s** aggregate; peaked at `625.6 tok/s`).
  - Verification: **46,008 single-token `n_probs` checks** in `1,633.6 s` (**28.2 checks/s** aggregate).
- **Data v6 composition & Rubric-rule-aware verification (`ml/artifacts/data_v6/`):**
  - **Legacy conflict-pair audit (`migrate_v5`):** Audited `2,458` borderline reused Data v5 rows across the 4 conflict pairs with `Qwen4-35B-A3B` showing competing sibling descriptions; scrubbed `1,182` noisy legacy rows.
  - **Round 6 minimal-pair contrasts (`r6_contrasts_v6.jsonl` + `r6_polish_v6.jsonl`):** Added **2,051** verified discriminative contrasts (`columns=214`, `review=208`, `chart=307`, `stats=375`, `buttons=224`, `call-to-action=199`, `section=60`, inner parts `posts/quote/table/contact-form/figure/lead/callout=464`) plus a Rubric-rule-aware polish pass adding **412** verified `section`-wrapper rows (pale/tinted/dark bands wrapping lists, quotes, tables, forms, photos, headings), **192** standalone `buttons` rows (including action/CTA labels without pitch blocks), and **375** verified short 1-setting rows across 33 key settings.
  - **Short 2–6 word everyday directives (`r6_short_v6.jsonl`):** **2,481** `Qwen4-35B-A3B`-verified concise directives across all 66 parts (`2,346` default/loose-functional + `135` verified 1-setting/look).
  - **6-angle 29-theme `rankThemes` (`rank_themes.jsonl`, replaced fresh):** **4,840** unique queries across **29/29** themes (`min=163`, `max=168`) spanning mood/aesthetic, site type/industry, typography/font feel, color palette, layout/structure, and terse 2–5 word vibes.
  - **Unified 10-trait `traits` (`traits_v6.jsonl` + `traits_v6_zero.jsonl`, replaced fresh):** **2,847** clean `Qwen4-35B-A3B`-verified rows (`32,210` + `1,270` 10-trait checks) boosting weaker v5 traits (`moves=974`, `surface=554`, `list=1,052`, `amount=472`, `picture=434`, `abstract=791`, `interactive=670`, `typographic=690`, `ornament=406`, `band=466`, `zero-trait=65`).
- **Strict 4-layer zero-leakage scrub & audit (`ml/audit_data.py`):**
  - **26 / 26** catalogs passed `src/core/catalog.ts` validation.
  - Scrubbed against all **499** eval lines across all **13** probe files (`probe/universal-v16.yaml` included): **658 near-duplicates dropped** (`exact=35`, `stemmed=1`, `4gram_jaccard > 0.50 = 376`, `dense_cosine > 0.85 = 246`), plus `3,405` low-alignment filler lines. **0 leaks remaining**, **0 cross-split overlap**.
  - **Clean Data v6 totals:** **66,758** rows (`train=62,146`, `val=2,306`, `cal=2,306`), covering **66 / 66** universal parts (`min=278`, `max=945`; `fits=1`: `34,579`, `fits=0`: `15,485`, `fits=mid`: `3,026`; `said=1`: `5,995 / 139,700`; `beyond=1`: `2,444 / 5,987`; `traits`: `2,847`; `rank_themes`: `4,834`).

### 2. Training, export & strict-safety `gguf-causal` calibration

- **Training (`ml/train_causal.py`, LoRA `r=32`, 20.19M trainable params, `--max-tokens 6144 --grad-accum 2`, `lr=1.5e-4`, `stage2-lr=3e-5`, `72.79 min` on RTX 5090):**
  - **Stage 1 winner (merged to `best`):** `val` **`part=0.927`** (v5: `0.927`), **`theme=0.943`** (v5: `0.309`), `fits_rec=0.871`, `fits_fp07=0.0128`, **`trap_leak03=0.0000`** (v5: `0.0040`), **`said_f1=0.930`** (v5: `0.921`), **`opt=0.989`** (v5: `0.987`), `bey_rec=0.974`, **`traits_f1=0.901`** (v5: `0.887`), `score=3.184` (Stage 2: `3.184`, `traits_f1=0.902`, `bey_rec=0.987`, `fits_brier=0.0328`).
- **Export & quantized `gguf-causal` calibration (`ml/artifacts/exported/qwen3-lora-v6/`):**
  - Exported `qwen3-0.6b-lora-v6-Q5_K_M.gguf` (**444.4 MB**, keeping `qwen3-lora-v5/` and `qwen3-lora-v4/` intact as fallbacks).
  - Tightened `ml/calibrate.py` safety Pareto sweep to enforce `trap_placed=0` on **both** `val` and `cal` across a wider `b_fits` sweep (`-1.20 .. +0.50`) with stronger safety penalty (`-18 * val_wrong - 6 * cal_wrong`).
  - Final `calibration.json`: `T_part=1.25`, `T_setting=1.1801`, `T_theme=1.3346`, `T_fits=1.15` / `b_fits=-0.72`, `T_said=0.80` / `b_said=0.00`, `T_flag=1.2623` / `b_flag=-0.9717`, `T_told=0.65` / `b_told=-0.10`, `T_beyond=0.75` / `b_beyond=+1.40`, `T_traits=1.0810` / `b_traits=-0.5179`.
  - On `data_v6`: `val` `ask=1,408/1,650` (`trap=225/225`, `0` placed on both `val` and `cal`; `cal_wrong=34` vs v5's `48`), `refine=182/197`, **`traits` `val` `macro_f1=0.9010`, `Brier=0.0336`, `ECE=0.0085`** (`cal` `macro_f1=0.9138`, `ECE=0.0052`), `theme` NLL `0.5257` (v5: `2.3509`).

### 3. Round 6 vs Round 5 vs Jev 1.14.0 (Catalog v17) — One clean CPU-only pass (4t / 8t / 16t, 100% deterministic)

Evaluated **once** via `TrainedCausalCPUProvider` (`Q5_K_M`, `n_ctx=3072, n_seq_max=4`, `CUDA_VISIBLE_DEVICES=""`) across all **8 locked suites** + `probe/universal-v16.yaml` (41) + `probe/universal.yaml` (120) + `probe/lines.yaml` (`slice`, 19) + `rankThemes` (29 themes: `159` `v6_val` rows + `110` unseen `v5_val` rows with `0/110` overlap) + `traits()` (`200` `v6_val` rows + `200` unseen `v5_val` rows with `0/200` overlap). Output counts and top predictions were **100% bit-identical** across 4, 8, and 16 CPU threads (`4==8: True`, `4==16: True`).

#### A. Accuracy & safety comparison (Round 6 vs Round 5 vs Jev 1.14.0 on catalog v17)

| Suite (lines) | Hard Gate | Jev 1.14.0 (v17 live / replay\*) | `Qwen3-0.6B-LoRA` v5 (R5, v17) | **`Qwen3-0.6B-LoRA` v6 (R6, v17)** | R6 Gate Status |
|---|---|---|---|---|---|
| `universal-holdout.yaml` (68) | `>= 64/68`, `0` wrong | **63/68**, 0 wrong (v17 live) | 53/68 (77.9%), 4 uns, 1 wrong | **55/68 (80.9%), 4 uns, 1 wrong** | FAIL (`+2` vs v5, `fits` ECE `0.152`, `buttons` fixed) |
| `universal-fresh.yaml` (28) | `>= 21/28`, `0` wrong | 21/28, 0 wrong (replay\*) | 22/28 (78.6%), 2 uns, 2 wrong | **23/28 (82.1%), 3 uns, 0 wrong** | **PASS** (beats Jev +2, both `section` wrong fixed) |
| `a4.yaml` (14) | `0` wrong | 7/14, 0 wrong (replay\*) | **10/14 (71.4%), 1 uns, 0 wrong** | **9/14 (64.3%), 0 uns, 0 wrong** | **PASS** (beats Jev +2, `0` wrong) |
| `glossary-progress.yaml` (22) | `0` wrong | 21/22, 1 wrong (replay\*) | 18/22 (81.8%), 2 uns, 1 wrong\* (`0` non-stale) | **21/22 (95.5%), 0 uns, 1 wrong\* (`0` non-stale)** | **PASS\*** (`+3` vs v5, matches Jev; only hit is stale v14 `to-top`) |
| `local/poetic-traps.yaml` (40) | `>= 95%` nf\|uns (**0 placed**); `>= 80%` nf | — | **40/40 (100% nf, 0 placed, 39/40 near)** | **40/40 (100% nf, 0 placed, 39/40 near)** | **PASS** (Brier `0.000`, ECE `0.000`) |
| `local/loose-functional.yaml` (30) | `>= 85%` want\|uns#1, `0` wrong | — | 21/30 + 2 uns (76.7%), 2 wrong | **26/30 + 1 uns (90.0%), 0 wrong** | **PASS** (`+13.3%` vs v5, both wrong fixed) |
| `local/unseen-parts.yaml` (30) | `>= 85%` want, `0` wrong | — | **27/30 (90.0%), 0 wrong** | **27/30 (90.0%), 0 wrong** | **PASS** (Brier `0.000`, ECE `0.008`) |
| **All locked `ask` combined (232)** | **0 wrong placements** | — | 191/232 (82.3%), 11 uns, 6 wrong\* (`5` non-stale) | **201/232 (86.6%), 8 uns, 2 wrong\* (`1` non-stale)** | FAIL (`+10` wanted, **-80%** non-stale wrong: `5 -> 1`) |
| `local/refine-eval.yaml` (40) | `>= 90%` exact+bey, **0 silent** | — | **40/40 (100.0%), 40/40 bey, 0 silent, 0 FP** | 37/40 (92.5%), **40/40 bey, 0 silent, 0 FP** | **PASS** (clears `>= 90%`, `-3` exact settings vs v5) |
| `probe/universal-v16.yaml` (41, new parts) | `>= 40/41` (Jev), `0` wrong | **40/41**, 0 wrong (v17 live) | **38/41 (92.7%), 0 wrong** | 37/41 (90.2%), 1 uns, **0 wrong** | **0 wrong** (`-1` vs v5, all 7 new parts active) |
| `traits()` (`val.jsonl`, 200 × 10) | — (native router) | — | `macro-F1 0.8932`, Brier `0.0315`, ECE `0.0077` (v5 val) | **`macro-F1 0.9010`, Brier `0.0336`, ECE `0.0085`** (v6 val) / `0.8436` (v5 val) | **PASS** (clears `0.90` on unified Qwen4 labels) |
| `rankThemes` (29 themes) | — (picker order) | — | `MRR 0.4469` (`34/110` top-1 on v5 val) | **`MRR 0.9607` (`150/159` top-1 on v6 val)** / `0.3789` (`27/110` on v5 val) | Sharp on 6-angle v6 queries; softer on noisy Qwen3-8B v5 queries |
| `probe/universal.yaml` (120, dev) | — (dev set) | **108/120**, 0 wrong (v17 live) | 92/120 (76.7%), 7 uns, 1 wrong | **94/120 (78.3%), 5 uns, 0 wrong** | Dev reference (`+2` and **`0` wrong** vs v5) |
| `probe/lines.yaml` (19, `slice`) | — (look-less catalog) | — | **13/19 (68.4%), 2 uns, 0 wrong** | 12/19 (63.2%), 2 uns, **0 wrong** | **0 wrong** (`77.8 ms` 4t) |

#### B. Per-suite wrong placement breakdown (Round 6 — ALL 5 of Round 5's non-stale wrong placements eliminated!)

- **Fixed from Round 5 (`5 / 5` eliminated):**
  1. `probe/universal-holdout.yaml`: `"a button that says get started"` (`buttons` vs `call-to-action`) — **FIXED (`0` wrong)**!
  2. `probe/universal-fresh.yaml`: `"a pale background behind this list"` (`section` vs `posts`) — **FIXED (`0` wrong)**!
  3. `probe/universal-fresh.yaml`: `"a black band with the quote in it"` (`section tone=dark` vs `quote`) — **FIXED (`0` wrong)**!
  4. `probe/local/loose-functional.yaml`: `"compare our monthly revenue totals as vertical bars"` (`chart` vs `stats`) — **FIXED (`0` wrong)**!
  5. `probe/local/loose-functional.yaml`: `"lay out the pros on the left and the cons on the right, equal width"` (`columns` vs `review`) — **FIXED (`0` wrong)**!
- **Stale v14 label (correct on v17, `1` line):**
  - `probe/glossary-progress.yaml`: `"a button to jump back to the top"` — `want=nothing` (v14), `got=to-top` (`fits=0.96`). Correct v17 behavior.
- **Only remaining non-stale locked `ask` wrong placement (`1` line, down from `5` in v5):**
  1. `probe/universal-holdout.yaml`: `"an on-this-page menu beside the article"` — `want=page-contents`, `got=sidebar` (`fits=0.90`).
- `probe/universal-fresh.yaml`, `probe/a4.yaml`, `probe/local/poetic-traps.yaml`, `probe/local/loose-functional.yaml`, `probe/local/unseen-parts.yaml`, `probe/local/refine-eval.yaml`, `probe/universal-v16.yaml`, `probe/universal.yaml`, `probe/lines.yaml`: **0 wrong placements / 0 silent `beyond` drops**.

#### C. Native 10-trait `traits()` per-trait `v6_val` breakdown (`n=200`, 2,000 decisions)

| Trait | `moves` | `surface` | `list` | `amount` | `picture` | `abstract` | `interactive` | `typographic` | `ornament` | `band` | **Macro-F1** | **Brier / ECE** |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `v6_val` F1 | 0.918 | 0.969 | 0.958 | 0.931 | 0.954 | 0.789 | 0.948 | 0.846 | 0.844 | 0.853 | **0.9010** | **0.0336 / 0.0085** |

#### D. CPU-only latency (4 / 8 / 16 threads), `traits()`, `rankThemes` (29 themes), disk size, peak RSS, and determinism

| Threads (`Q5_K_M`, `n_ctx=3072, n_seq=4`) | Disk (MB) | Peak RSS (MiB) | Det. | Locked `ask` med range (med-of-med) ms | Locked `ask` p95 range ms | `refine-eval` med / p95 ms | `v16` / `slice` med ms | `traits()` med / p95 ms | `rankThemes` (29) med / p95 ms (v6 / v5 MRR, pin) |
|---:|---:|---:|---|---:|---:|---:|---:|---:|---:|
| **4** | **444.4** | **858.5** | **100%** | 88.1–118.5 (**94.9**) | 105.6–180.1 | 68.4 / 119.3 | 94.3 / **77.8** | 137.9 / 140.1 | **37.3 / 45.3** (**0.9607** / 0.3789, pin 338.4 ms) |
| **8** | **444.4** | **861.6** | **100%** | **58.5–76.3 (61.9)** | **70.4–118.0** | **44.6 / 75.9** | **63.0 / 52.4** | **88.5 / 92.2** | **24.1 / 29.7** (**0.9607** / 0.3789, pin 216.1 ms) |
| **16** | **444.4** | **864.2** | **100%** | **51.2–69.4 (57.2)** | **66.0–106.2** | **42.7 / 67.9** | **51.4 / 52.6** | **79.3 / 81.0** | **20.1 / 26.3** (**0.9607** / 0.3789, pin 192.5 ms) |

- **Promotion verdict (promoted to `v6` by David after review):** LoRA v6 is a major leap on `ask` safety and accuracy (**80% fewer** non-stale locked wrong placements `5 -> 1`, **+10** locked `ask` wanted `191 -> 201/232`, `loose-functional` `76.7% / 2 wrong -> 90.0% / 0 wrong`, `universal-fresh` `22/28 / 2 wrong -> 23/28 / 0 wrong`, `glossary-progress` `18/22 -> 21/22`, `universal-holdout` `53 -> 55/68`, `universal` dev `92/120 / 1 wrong -> 94/120 / 0 wrong`, `traits()` macro-F1 `0.9010`, and faster 4t/8t CPU latency `94.9 / 61.9 ms`). `refine-eval` still clears its `>= 90%` gate cleanly (`37/40 = 92.5%`, `40/40` beyond, `0` silent drops, `0` FP; all 3 misses are benign `setting_miss`). Promoted `src/local-decider.ts` (`LOCAL_MODEL_ID = "rubric-local-qwen3-0.6b-v6"`) and `CLAUDE.md` to **`v6`**, keeping `qwen3-lora-v5/` and `qwen3-lora-v4/` intact as fallbacks.










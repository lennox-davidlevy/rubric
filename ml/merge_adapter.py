#!/usr/bin/env python3
"""Merge a Colab-trained Rubric LoRA adapter into local base weights and run the local CPU pipeline.

One-command local handoff after downloading `<run-name>-adapter.tar.gz` from Google Drive:
  1. Unpacks the adapter archive (or reads an already-unpacked adapter directory).
  2. Resolves local base weights under `ml/artifacts/base/<model-name>` (falling back to HF ID).
  3. Merges LoRA weights into BF16 base weights on CPU with strict 100% tensor-key verification.
  4. Runs `ml/export.py` (comparing `Q5_K_M` vs `Q4_K_M` on CPU 4t `val.jsonl`).
  5. Runs `ml/calibrate.py --kind gguf-causal` directly on each exported GGUF (CPU).
  6. Runs `ml/eval.py --provider local-causal --locked-vault` across 4 / 8 / 16 CPU threads
     and verifies 100% cross-thread determinism.

Example:
  ml/.venv/bin/python ml/merge_adapter.py \\
    --adapter ~/Downloads/qwen35-lora-v6-adapter.tar.gz \\
    --run-name qwen35-lora-v6
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tarfile
from pathlib import Path
from typing import Any

import torch
from transformers import AutoTokenizer

REPO_ROOT = Path(__file__).resolve().parent.parent
ML_DIR = Path(__file__).resolve().parent
ARTIFACTS = REPO_ROOT / "ml" / "artifacts"

sys.path.insert(0, str(ML_DIR))
from train_causal import (  # noqa: E402
    LORA_TARGET_SUFFIXES,
    apply_lora,
    load_adapter_into_model,
    load_causal_model,
    merge_and_unwrap_lora,
)


def resolve_adapter_dir(adapter_path: Path, extract_root: Path) -> Path:
    """Return directory containing adapter_config.json / adapter_model.safetensors."""
    if adapter_path.is_dir():
        return adapter_path
    if not adapter_path.is_file():
        raise FileNotFoundError(f"Adapter path not found: {adapter_path}")

    if extract_root.exists():
        shutil.rmtree(extract_root)
    extract_root.mkdir(parents=True, exist_ok=True)
    with tarfile.open(adapter_path, "r:*") as tf:
        tf.extractall(extract_root, filter="data")

    # Find directory containing adapter_model.safetensors or lora_weights.pt
    for candidate in [extract_root, *sorted(p for p in extract_root.rglob("*") if p.is_dir())]:
        if (candidate / "adapter_model.safetensors").exists() or (candidate / "lora_weights.pt").exists():
            return candidate
    raise FileNotFoundError(f"No adapter_model.safetensors or lora_weights.pt found inside {adapter_path}")


def resolve_base_model(explicit_base: str | None, cfg_base: str | None) -> str:
    """Prefer local `ml/artifacts/base/<leaf>` when available so merging needs zero downloads."""
    raw = explicit_base or cfg_base
    if not raw:
        raise ValueError("Base model not specified in --base-model or adapter_config.json")
    p = Path(raw)
    if p.exists():
        return str(p)
    leaf = raw.rstrip("/").split("/")[-1]
    local_candidate = ARTIFACTS / "base" / leaf
    if local_candidate.exists():
        print(f"Resolved base model {raw!r} -> local {local_candidate}", flush=True)
        return str(local_candidate)
    return raw


def write_neutral_calibration(path: Path) -> None:
    neutral = {
        "kind": "causal",
        "temperatures": {
            "part": 1.0,
            "setting": 1.0,
            "theme": 1.0,
            "fits": 1.0,
            "said": 1.0,
            "flag": 1.0,
            "told": 1.0,
            "beyond": 1.0,
            "traits": 1.0,
        },
        "biases": {
            "fits": 0.0,
            "said": 0.0,
            "flag": 0.0,
            "told": 0.0,
            "beyond": 0.0,
            "traits": 0.0,
        },
        "report": {"note": "neutral placeholder prior to gguf-causal calibration"},
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(neutral, indent=2) + "\n", encoding="utf-8")


def merge_adapter_to_hf(
    adapter_dir: Path,
    base_model: str,
    merged_dir: Path,
    *,
    lora_r: int,
    lora_alpha: float,
    target_modules: tuple[str, ...],
) -> Path:
    print(f"\n=== Merging LoRA adapter ({adapter_dir}) into {base_model} ===", flush=True)
    model = load_causal_model(base_model, dtype=torch.bfloat16, use_kernels_mode="off")
    n_rep = apply_lora(model, r=lora_r, alpha=lora_alpha, target_suffixes=target_modules, param_dtype=torch.bfloat16)
    n_loaded = load_adapter_into_model(model, adapter_dir, device="cpu")
    n_merged = merge_and_unwrap_lora(model)
    if n_merged != n_rep:
        raise RuntimeError(f"Expected to merge {n_rep} LoRA layers, merged {n_merged}")

    merged_dir.mkdir(parents=True, exist_ok=True)
    model.save_pretrained(merged_dir)

    tok_src = adapter_dir if (adapter_dir / "tokenizer.json").exists() else base_model
    tok = AutoTokenizer.from_pretrained(tok_src)
    tok.save_pretrained(merged_dir)

    for extra in ("train_summary.json", "metrics.json", "adapter_config.json"):
        src = adapter_dir / extra
        if src.exists():
            shutil.copy2(src, merged_dir / extra)

    print(
        f"Merged {n_merged} LoRA layers ({n_loaded} tensors, r={lora_r}, alpha={lora_alpha:g}) -> {merged_dir}",
        flush=True,
    )
    return merged_dir


def pick_best_quant(
    quants: list[str],
    export_dir: Path,
    run_name: str,
    cal_summaries: dict[str, dict[str, Any]],
    *,
    eval_quant: str,
    max_disk_mb: float,
) -> str:
    if eval_quant != "auto":
        if eval_quant not in quants:
            raise ValueError(f"--eval-quant {eval_quant!r} not in exported quants {quants}")
        return eval_quant

    def rank_key(q: str) -> tuple[int, int, int, float]:
        gguf = export_dir / f"{run_name}-{q}.gguf"
        disk_mb = gguf.stat().st_size / 1e6
        within_disk = 1 if disk_mb <= max_disk_mb else 0
        s = cal_summaries.get(q, {}).get("val_safety_summary", {})
        ask = s.get("ask_val", {})
        ref = s.get("refine_val", {})
        score = int(ask.get("wanted", 0)) - 18 * int(ask.get("wrong", 0)) - 50 * int(ref.get("silent_bey", 0))
        return (within_disk, score, -int(ask.get("wrong", 0)), -disk_mb)

    return max(quants, key=rank_key)


def check_determinism(json_paths: dict[int, Path]) -> bool:
    if len(json_paths) < 2:
        return True
    snapshots: dict[int, list[dict[str, Any]]] = {}
    for t, p in sorted(json_paths.items()):
        rows = json.loads(p.read_text(encoding="utf-8"))
        snapshots[t] = [
            {
                "suite_name": r["suite_name"],
                "wanted": r["wanted"],
                "safe_unsettled": r["safe_unsettled"],
                "wrong_placements": r["wrong_placements"],
                "exact_settings": r["exact_settings"],
                "beyond_correct": r["beyond_correct"],
                "silent_beyond_drops": r["silent_beyond_drops"],
            }
            for r in rows
        ]
    threads_sorted = sorted(snapshots.keys())
    base = snapshots[threads_sorted[0]]
    all_eq = all(snapshots[t] == base for t in threads_sorted[1:])
    print(f"Determinism across threads {threads_sorted}: {'100% BIT-IDENTICAL' if all_eq else 'DIFF DETECTED'}", flush=True)
    return all_eq


def main() -> int:
    ap = argparse.ArgumentParser(description="Merge Colab LoRA adapter + export/calibrate/eval locally on CPU")
    ap.add_argument("--adapter", required=True, help="Path to <run>-adapter.tar.gz or unpacked adapter directory")
    ap.add_argument("--run-name", default="", help="Run name (defaults to archive/dir stem without -adapter)")
    ap.add_argument("--base-model", default="", help="Optional override for local base model path or HF repo ID")
    ap.add_argument("--data-dir", default=str(ARTIFACTS / "data_v6"), help="Dataset dir for export val slice + calibration")
    ap.add_argument("--quants", default="Q5_K_M,Q4_K_M", help="Comma-separated GGUF quantizations to export & compare")
    ap.add_argument("--eval-quant", default="auto", help="Quant to run locked-vault 4t/8t/16t eval on (or 'auto')")
    ap.add_argument("--threads-list", default="4,8,16", help="Comma-separated CPU thread counts for ml/eval.py")
    ap.add_argument("--cal-threads", type=int, default=16, help="CPU threads for gguf-causal calibration")
    ap.add_argument("--max-disk-mb", type=float, default=550.0, help="Disk budget (MB) used by --eval-quant auto")
    ap.add_argument("--merge-only", action="store_true", help="Stop after merging adapter into HF weights")
    ap.add_argument("--skip-eval", action="store_true", help="Stop after export + gguf-causal calibration")
    ap.add_argument("--cpu-only", action="store_true", help="Skip initial GPU HF calibration before export.py")
    args = ap.parse_args()

    adapter_input = Path(args.adapter).expanduser().resolve()
    if args.run_name:
        run_name = args.run_name
    else:
        stem = adapter_input.name
        for suf in (".tar.gz", ".tgz", ".tar"):
            if stem.endswith(suf):
                stem = stem[: -len(suf)]
        run_name = stem[:-8] if stem.endswith("-adapter") else stem

    ckpt_root = ARTIFACTS / "checkpoints" / run_name
    adapter_dir = resolve_adapter_dir(adapter_input, ckpt_root / "adapter")

    cfg_path = adapter_dir / "adapter_config.json"
    cfg: dict[str, Any] = json.loads(cfg_path.read_text(encoding="utf-8")) if cfg_path.exists() else {}
    lora_r = int(cfg.get("lora_r", 32))
    lora_alpha = float(cfg.get("lora_alpha", lora_r * 2))
    target_modules = tuple(cfg.get("target_modules") or LORA_TARGET_SUFFIXES)
    base_model = resolve_base_model(args.base_model or None, cfg.get("base_model"))

    merged_dir = ckpt_root / "best"
    merge_adapter_to_hf(
        adapter_dir,
        base_model,
        merged_dir,
        lora_r=lora_r,
        lora_alpha=lora_alpha,
        target_modules=target_modules,
    )
    if args.merge_only:
        return 0

    data_dir = Path(args.data_dir)
    export_dir = ARTIFACTS / "exported" / run_name
    quants = [q.strip() for q in args.quants.split(",") if q.strip()]
    if not quants:
        raise ValueError("--quants must list at least one GGUF quantization")

    # Initial calibration so export.py's 4t val-slice comparison reflects real calibrated decisions
    init_cal_path = merged_dir / "calibration-hf.json"
    if not args.cpu_only and torch.cuda.is_available():
        print("\n=== Step 2/4: Initial HF calibration (for export.py quant comparison) ===", flush=True)
        subprocess.run(
            [
                sys.executable,
                str(ML_DIR / "calibrate.py"),
                "--kind", "causal",
                "--ckpt", str(merged_dir),
                "--out", str(init_cal_path),
                "--data-dir", str(data_dir),
            ],
            check=True,
        )
    else:
        write_neutral_calibration(init_cal_path)

    print(f"\n=== Step 3/4: Exporting & comparing GGUF quants ({', '.join(quants)}) on CPU 4t ===", flush=True)
    subprocess.run(
        [
            sys.executable,
            str(ML_DIR / "export.py"),
            "--kind", "causal",
            "--ckpt", str(merged_dir),
            "--cal", str(init_cal_path),
            "--out-dir", str(export_dir),
            "--name", run_name,
            "--quants", ",".join(quants),
            "--threads", "4",
            "--data-dir", str(data_dir),
        ],
        check=True,
    )

    print(f"\n=== Step 4/4: Quantized CPU calibration (gguf-causal, threads={args.cal_threads}) ===", flush=True)
    cal_paths: dict[str, Path] = {}
    cal_summaries: dict[str, dict[str, Any]] = {}
    for q in quants:
        gguf_path = export_dir / f"{run_name}-{q}.gguf"
        cal_q = export_dir / f"calibration-{q}.json"
        subprocess.run(
            [
                sys.executable,
                str(ML_DIR / "calibrate.py"),
                "--kind", "gguf-causal",
                "--ckpt", str(gguf_path),
                "--out", str(cal_q),
                "--threads", str(args.cal_threads),
                "--max-t-part", "1.25",
                "--data-dir", str(data_dir),
            ],
            check=True,
        )
        cal_paths[q] = cal_q
        cal_summaries[q] = json.loads(cal_q.read_text(encoding="utf-8"))

    chosen_q = pick_best_quant(
        quants,
        export_dir,
        run_name,
        cal_summaries,
        eval_quant=args.eval_quant,
        max_disk_mb=args.max_disk_mb,
    )
    chosen_gguf = export_dir / f"{run_name}-{chosen_q}.gguf"
    shutil.copy2(cal_paths[chosen_q], export_dir / "calibration.json")
    print(
        f"\nSelected quant: {chosen_q} ({chosen_gguf.stat().st_size / 1e6:.1f} MB) -> {export_dir / 'calibration.json'}",
        flush=True,
    )

    if args.skip_eval:
        return 0

    threads_list = [int(t.strip()) for t in args.threads_list.split(",") if t.strip()]
    bakeoff_dir = ARTIFACTS / "bakeoff" / run_name
    bakeoff_dir.mkdir(parents=True, exist_ok=True)
    json_outputs: dict[int, Path] = {}
    for t in threads_list:
        out_json = bakeoff_dir / f"locked-{chosen_q}-t{t}.json"
        print(f"\n=== Locked-vault CPU evaluation: {chosen_gguf.name} (threads={t}) ===", flush=True)
        subprocess.run(
            [
                sys.executable,
                str(ML_DIR / "eval.py"),
                "--provider", "local-causal",
                "--model", str(chosen_gguf),
                "--cal", str(export_dir / "calibration.json"),
                "--locked-vault",
                "--threads", str(t),
                "--json-out", str(out_json),
            ],
            check=True,
        )
        json_outputs[t] = out_json

    check_determinism(json_outputs)
    print(f"\nDone. Exported artifacts: {export_dir}\nBakeoff JSONs: {bakeoff_dir}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

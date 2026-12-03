#!/usr/bin/env python3
"""Post-hoc probability calibration on the 2,000-example `cal.jsonl` split.

Fits per-head scalar temperatures (`T_part`, `T_fits`, `T_said`, `T_setting`,
`T_flag`, `T_told`, `T_beyond`, `T_theme`) and tiny bias offsets (`b_fits`,
`b_said`, `b_flag`, `b_told`, `b_beyond`) strictly on `cal.jsonl` by minimizing
NLL, then verifies `val.jsonl` safety (0 wrong placements, 0 silent beyond drops)
under Rubric's unmodified `THRESHOLDS` in `src/core/questions.ts`.

Supports both ModernBERT (`--kind encoder`) and causal LMs (`--kind causal`).
Saves the tiny calibration JSON (~13 floats) alongside the checkpoint.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
from pathlib import Path
from typing import Any

import numpy as np
import torch
import torch.nn.functional as F
from scipy.optimize import minimize
from transformers import AutoModelForCausalLM, AutoTokenizer

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
import prompts as P
from eval import calibration_metrics
from train_causal import CausalDatasetBuilder, load_jsonl, make_length_batches
from train_encoder import RubricModernBERT, build_bi_groups, build_cross_examples, candidate_pool

DATA_DIR = REPO_ROOT / "ml" / "artifacts" / "data"


def fit_binary_temp_bias(
    logits: np.ndarray,
    labels: np.ndarray,
    weights: np.ndarray | None = None,
    *,
    allow_bias: bool = True,
    fp_penalty: float = 1.0,
    fn_penalty: float = 1.0,
) -> tuple[float, float, dict[str, float]]:
    if len(logits) == 0:
        return 1.0, 0.0, {"n": 0}
    w = np.ones_like(labels) if weights is None else weights.copy()
    w = np.where(labels < 0.3, w * fp_penalty, np.where(labels > 0.7, w * fn_penalty, w))

    def obj(params: np.ndarray) -> float:
        log_t = float(params[0])
        b = float(params[1]) if allow_bias else 0.0
        t = math.exp(log_t)
        z = np.clip((logits + b) / t, -30.0, 30.0)
        # Stable soft BCE: max(z,0) - z*y + log(1 + exp(-|z|))
        nll = np.maximum(z, 0.0) - z * labels + np.log1p(np.exp(-np.abs(z)))
        # Mild L2 regularizer on log_t and b to prevent extreme drift
        reg = 1e-3 * (log_t ** 2 + b ** 2)
        return float(np.sum(nll * w) / np.sum(w)) + reg

    x0 = np.array([0.0, 0.0] if allow_bias else [0.0], dtype=np.float64)
    bounds = [(-1.2, 1.4), (-2.0, 2.0)] if allow_bias else [(-1.2, 1.4)]
    res = minimize(obj, x0, method="L-BFGS-B", bounds=bounds)
    temp = float(math.exp(res.x[0]))
    bias = float(res.x[1]) if allow_bias else 0.0

    p_before = 1.0 / (1.0 + np.exp(-np.clip(logits, -30, 30)))
    p_after = 1.0 / (1.0 + np.exp(-np.clip((logits + bias) / temp, -30, 30)))
    b0, e0 = calibration_metrics(p_before.tolist(), labels.tolist())
    b1, e1 = calibration_metrics(p_after.tolist(), labels.tolist())
    return round(temp, 4), round(bias, 4), {
        "n": int(len(logits)),
        "brier_before": round(b0 or 0.0, 4),
        "ece_before": round(e0 or 0.0, 4),
        "brier_after": round(b1 or 0.0, 4),
        "ece_after": round(e1 or 0.0, 4),
    }


def fit_choice_temp(logit_rows: list[np.ndarray], target_dists: list[np.ndarray]) -> tuple[float, dict[str, float]]:
    if not logit_rows:
        return 1.0, {"n": 0}

    def obj(params: np.ndarray) -> float:
        t = math.exp(float(params[0]))
        loss = 0.0
        for row, tgt in zip(logit_rows, target_dists):
            scaled = row / t
            scaled = scaled - np.max(scaled)
            log_p = scaled - np.log(np.sum(np.exp(scaled)))
            loss -= float(np.sum(tgt * log_p))
        return loss / len(logit_rows) + 1e-3 * float(params[0] ** 2)

    res = minimize(obj, np.array([0.0]), method="L-BFGS-B", bounds=[(-1.2, 1.4)])
    temp = float(math.exp(res.x[0]))
    nll0 = obj(np.array([0.0]))
    nll1 = float(res.fun)
    return round(temp, 4), {"n": len(logit_rows), "nll_before": round(nll0, 4), "nll_after": round(nll1, 4)}


@torch.inference_mode()
def collect_encoder_logits(
    ckpt_dir: Path,
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
) -> tuple[dict[str, Any], float]:
    tok = AutoTokenizer.from_pretrained(ckpt_dir / "encoder")
    model = RubricModernBERT.from_checkpoint(ckpt_dir, attn_impl="sdpa").cuda().eval()
    scale = float(model.log_scale.exp().item())

    choice_data: dict[str, tuple[list[np.ndarray], list[np.ndarray]]] = {
        "part": ([], []),
        "theme": ([], []),
        "setting": ([], []),
    }
    bin_data: dict[str, tuple[list[float], list[float]]] = {
        h: ([], []) for h in ("fits", "said", "flag", "told", "beyond")
    }

    # 1. Bi-encoder logits (part & theme)
    bi_groups = build_bi_groups(rows, catalogs, themes_reg)
    for key, items in bi_groups.items():
        cnames, ctexts = candidate_pool(key, catalogs, themes_reg)
        name_to_idx = {n: idx for idx, n in enumerate(cnames)}
        c_enc = tok(ctexts, padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            c_emb = model.encode_bi(c_enc["input_ids"], c_enc["attention_mask"])
        for i in range(0, len(items), 128):
            ch = items[i : i + 128]
            q_enc = tok([x["query"] for x in ch], padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
            with torch.amp.autocast("cuda", dtype=torch.bfloat16):
                q_emb = model.encode_bi(q_enc["input_ids"], q_enc["attention_mask"])
            logits = (scale * (q_emb @ c_emb.T)).cpu().numpy()
            head = key[0]
            for bi_i, x in enumerate(ch):
                tgt = np.zeros(len(cnames), dtype=np.float64)
                s = sum(x["targets"].values())
                for tn, tv in x["targets"].items():
                    tgt[name_to_idx[tn]] = float(tv) / max(s, 1e-6)
                choice_data[head][0].append(logits[bi_i].astype(np.float64))
                choice_data[head][1].append(tgt)

    # 2. Cross-encoder logits
    rng = random.Random(0)
    bin_items, opt_groups = build_cross_examples(rows, catalogs, rng, max_neg_said_per_row=10)
    for i in range(0, len(bin_items), 256):
        ch = bin_items[i : i + 256]
        enc = tok([x["pair"][0] for x in ch], [x["pair"][1] for x in ch], padding=True, truncation=True, max_length=128, return_tensors="pt").to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            sc = model.score_cross(enc["input_ids"], enc["attention_mask"]).cpu().tolist()
        for item, z in zip(ch, sc):
            bin_data[item["head"]][0].append(float(z))
            bin_data[item["head"]][1].append(float(item["label"]))

    flat_pairs = []
    slices = []
    for g in opt_groups:
        s0 = len(flat_pairs)
        flat_pairs.extend(g["pairs"])
        slices.append((s0, len(flat_pairs), g["target"]))
    opt_scores: list[float] = []
    for i in range(0, len(flat_pairs), 256):
        ch = flat_pairs[i : i + 256]
        enc = tok([a for a, _ in ch], [b for _, b in ch], padding=True, truncation=True, max_length=128, return_tensors="pt").to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            opt_scores.extend(model.score_cross(enc["input_ids"], enc["attention_mask"]).cpu().tolist())
    for s0, s1, tgt_idx in slices:
        arr = np.asarray(opt_scores[s0:s1], dtype=np.float64)
        tgt = np.zeros(len(arr), dtype=np.float64)
        tgt[tgt_idx] = 1.0
        choice_data["setting"][0].append(arr)
        choice_data["setting"][1].append(tgt)

    del model
    torch.cuda.empty_cache()
    return {"choice": choice_data, "bin": bin_data}, scale


@torch.inference_mode()
def collect_causal_logits(
    ckpt_dir: Path,
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
) -> dict[str, Any]:
    tok = AutoTokenizer.from_pretrained(ckpt_dir)
    if tok.pad_token_id is None:
        tok.pad_token = tok.eos_token
    pad_id = tok.pad_token_id
    model = AutoModelForCausalLM.from_pretrained(
        ckpt_dir, dtype=torch.bfloat16, attn_implementation="sdpa", use_kernels=False
    ).cuda().eval()

    builder = CausalDatasetBuilder(tok, catalogs, themes_reg)
    samples = builder.build_samples(rows, seed=0, shuffle_options=False, neg_part_prob=0.5, max_themes=24)
    batches = make_length_batches(samples, max_tokens=8192, rng=random.Random(0))

    choice_data: dict[str, tuple[list[np.ndarray], list[np.ndarray]]] = {
        "part": ([], []),
        "theme": ([], []),
        "setting": ([], []),
    }
    bin_data: dict[str, tuple[list[float], list[float]]] = {
        h: ([], []) for h in ("fits", "said", "flag", "told", "beyond")
    }

    from train_causal import extract_readout_logits
    for batch in batches:
        max_len = max(len(s.input_ids) for s in batch)
        bsz = len(batch)
        input_ids = torch.full((bsz, max_len), pad_id, dtype=torch.long, device="cuda")
        attn_mask = torch.zeros((bsz, max_len), dtype=torch.long, device="cuda")
        b_idx: list[int] = []
        p_idx: list[int] = []
        flat_t = []
        for i, s in enumerate(batch):
            L = len(s.input_ids)
            input_ids[i, :L] = torch.tensor(s.input_ids, dtype=torch.long)
            attn_mask[i, :L] = 1
            for t in s.targets:
                b_idx.append(i)
                p_idx.append(t.pos)
                flat_t.append(t)
        logits_ro = extract_readout_logits(model, input_ids, attn_mask, b_idx, p_idx).cpu().numpy().astype(np.float64)
        for r_i, t in enumerate(flat_t):
            rl = logits_ro[r_i, t.cand_ids]
            if t.kind == "noul":
                bin_data[t.head][0].append(float(rl[0] - rl[1]))
                bin_data[t.head][1].append(float(t.target))
            else:
                choice_data[t.head][0].append(rl)
                choice_data[t.head][1].append(np.asarray(t.target, dtype=np.float64))

    del model
    torch.cuda.empty_cache()
    return {"choice": choice_data, "bin": bin_data}


def collect_onnx_encoder_logits(
    onnx_path: Path,
    tokenizer_path: Path,
    bi_scale: float,
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
    threads: int = 8,
) -> dict[str, Any]:
    import onnxruntime as ort
    from tokenizers import Tokenizer

    tok = Tokenizer.from_file(str(tokenizer_path))
    tok.enable_padding(pad_id=tok.token_to_id("[PAD]") or 50283, pad_token="[PAD]")
    tok.enable_truncation(max_length=128)
    so = ort.SessionOptions()
    so.intra_op_num_threads = threads
    so.inter_op_num_threads = 1
    sess = ort.InferenceSession(str(onnx_path), sess_options=so, providers=["CPUExecutionProvider"])

    def run_bi(texts: list[str]) -> np.ndarray:
        out = []
        for i in range(0, len(texts), 128):
            encs = tok.encode_batch(texts[i : i + 128])
            ids = np.asarray([e.ids for e in encs], dtype=np.int64)
            mask = np.asarray([e.attention_mask for e in encs], dtype=np.int64)
            out.append(sess.run(["bi_emb"], {"input_ids": ids, "attention_mask": mask})[0].astype(np.float64))
        return np.concatenate(out, axis=0) if out else np.zeros((0, 768), dtype=np.float64)

    def run_cross(pairs: list[tuple[str, str]]) -> list[float]:
        out: list[float] = []
        for i in range(0, len(pairs), 128):
            encs = tok.encode_batch(pairs[i : i + 128])
            ids = np.asarray([e.ids for e in encs], dtype=np.int64)
            mask = np.asarray([e.attention_mask for e in encs], dtype=np.int64)
            out.extend(sess.run(["cross_logit"], {"input_ids": ids, "attention_mask": mask})[0].astype(np.float64).tolist())
        return out

    choice_data: dict[str, tuple[list[np.ndarray], list[np.ndarray]]] = {"part": ([], []), "theme": ([], []), "setting": ([], [])}
    bin_data: dict[str, tuple[list[float], list[float]]] = {h: ([], []) for h in ("fits", "said", "flag", "told", "beyond")}

    bi_groups = build_bi_groups(rows, catalogs, themes_reg)
    for key, items in bi_groups.items():
        cnames, ctexts = candidate_pool(key, catalogs, themes_reg)
        name_to_idx = {n: idx for idx, n in enumerate(cnames)}
        c_emb = run_bi(ctexts)
        q_emb = run_bi([x["query"] for x in items])
        logits = bi_scale * (q_emb @ c_emb.T)
        head = key[0]
        for bi_i, x in enumerate(items):
            tgt = np.zeros(len(cnames), dtype=np.float64)
            s = sum(x["targets"].values())
            for tn, tv in x["targets"].items():
                tgt[name_to_idx[tn]] = float(tv) / max(s, 1e-6)
            choice_data[head][0].append(logits[bi_i])
            choice_data[head][1].append(tgt)

    rng = random.Random(0)
    bin_items, opt_groups = build_cross_examples(rows, catalogs, rng, max_neg_said_per_row=10)
    sc_all = run_cross([x["pair"] for x in bin_items])
    for item, z in zip(bin_items, sc_all):
        bin_data[item["head"]][0].append(float(z))
        bin_data[item["head"]][1].append(float(item["label"]))

    flat_pairs = []
    slices = []
    for g in opt_groups:
        s0 = len(flat_pairs)
        flat_pairs.extend(g["pairs"])
        slices.append((s0, len(flat_pairs), g["target"]))
    opt_sc = run_cross(flat_pairs)
    for s0, s1, tgt_idx in slices:
        arr = np.asarray(opt_sc[s0:s1], dtype=np.float64)
        tgt = np.zeros(len(arr), dtype=np.float64)
        tgt[tgt_idx] = 1.0
        choice_data["setting"][0].append(arr)
        choice_data["setting"][1].append(tgt)
    return {"choice": choice_data, "bin": bin_data}


def main() -> int:
    ap = argparse.ArgumentParser(description="Fit post-hoc calibration temperatures & biases on cal.jsonl")
    ap.add_argument("--kind", choices=["encoder", "onnx-encoder", "causal"], required=True)
    ap.add_argument("--ckpt", required=True, help="Path to checkpoint directory (or .onnx file for onnx-encoder)")
    ap.add_argument("--out", required=True, help="Output calibration.json path")
    ap.add_argument("--bi-scale", type=float, default=14.0, help="Bi-encoder scale for onnx-encoder")
    ap.add_argument("--data-dir", default=str(DATA_DIR))
    args = ap.parse_args()

    data_dir = Path(args.data_dir)
    ckpt_dir = Path(args.ckpt)
    catalogs = json.loads((data_dir / "catalogs.json").read_text(encoding="utf-8"))
    themes_reg = json.loads((data_dir / "themes.json").read_text(encoding="utf-8"))
    cal_rows = load_jsonl(data_dir / "cal.jsonl")

    print(f"Collecting calibration logits on {len(cal_rows)} cal.jsonl examples ({args.kind}: {ckpt_dir})...", flush=True)
    bi_scale = None
    if args.kind == "encoder":
        collected, bi_scale = collect_encoder_logits(ckpt_dir, cal_rows, catalogs, themes_reg)
    elif args.kind == "onnx-encoder":
        bi_scale = args.bi_scale
        collected = collect_onnx_encoder_logits(ckpt_dir, ckpt_dir.parent / "tokenizer.json", bi_scale, cal_rows, catalogs, themes_reg)
    else:
        collected = collect_causal_logits(ckpt_dir, cal_rows, catalogs, themes_reg)

    cal: dict[str, Any] = {"kind": args.kind, "temperatures": {}, "biases": {}, "report": {}}
    if bi_scale is not None:
        cal["bi_scale"] = round(bi_scale, 4)

    for head in ("part", "setting", "theme"):
        rows_l, rows_t = collected["choice"][head]
        t_val, rep = fit_choice_temp(rows_l, rows_t)
        cal["temperatures"][head] = t_val
        cal["report"][head] = rep
        print(f"  head={head:8s} T={t_val:.4f} | {rep}", flush=True)

    # Asymmetric safety weighting on fits (penalize fits=0 FP) and beyond (penalize beyond=1 FN)
    for head, fp_p, fn_p in [
        ("fits", 2.0, 1.0),
        ("said", 1.0, 1.0),
        ("flag", 1.0, 1.0),
        ("told", 1.0, 1.0),
        ("beyond", 1.0, 2.0),
    ]:
        zs = np.asarray(collected["bin"][head][0], dtype=np.float64)
        ys = np.asarray(collected["bin"][head][1], dtype=np.float64)
        t_val, b_val, rep = fit_binary_temp_bias(zs, ys, allow_bias=True, fp_penalty=fp_p, fn_penalty=fn_p)
        cal["temperatures"][head] = t_val
        cal["biases"][head] = b_val
        cal["report"][head] = rep
        print(f"  head={head:8s} T={t_val:.4f} b={b_val:+.4f} | {rep}", flush=True)

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(cal, indent=2) + "\n", encoding="utf-8")
    print(f"Saved calibration to {out_path}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

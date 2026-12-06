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
        h: ([], []) for h in ("fits", "said", "flag", "told", "beyond", "traits")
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
        h: ([], []) for h in ("fits", "said", "flag", "told", "beyond", "traits")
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


def collect_gguf_causal_raw(
    gguf_path: Path,
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
    *,
    threads: int = 16,
    collect_train_heads: bool = True,
) -> tuple[dict[str, Any], list[dict[str, Any]], list[dict[str, Any]], list[dict[str, Any]]]:
    """Collect exact quantized GGUF raw logits via native `llama_worker` (CPU-only).

    Returns (head_data_for_nll, ask_records, refine_records, traits_records) where ask/refine/traits records
    contain raw Step-1 & Step-2 logits for exact `resolve.ts` threshold simulation.
    """
    import subprocess
    from export import LLAMA_WORKER, cpu_only_env

    proc = subprocess.Popen(
        [str(LLAMA_WORKER), str(gguf_path), str(threads), "3072", "4"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=cpu_only_env(threads),
        bufsize=1,
    )
    assert proc.stdin is not None and proc.stdout is not None
    ready = json.loads(proc.stdout.readline())
    if not ready.get("ok"):
        raise RuntimeError(f"llama_worker failed: {ready}")

    tok_cache: dict[tuple[str, bool], list[int]] = {}
    def send(payload: dict[str, Any]) -> dict[str, Any]:
        proc.stdin.write(json.dumps(payload) + "\n")
        proc.stdin.flush()
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("llama_worker exited unexpectedly")
        r = json.loads(line)
        if not r.get("ok"):
            raise RuntimeError(f"llama_worker error: {r}")
        return r

    def encode(text: str, add_sp: bool) -> list[int]:
        if len(text) <= 48:
            k = (text, add_sp)
            if k not in tok_cache:
                tok_cache[k] = send({"cmd": "tokenize", "text": text, "add_special": add_sp})["tokens"]
            return tok_cache[k]
        return send({"cmd": "tokenize", "text": text, "add_special": add_sp})["tokens"]

    key_to_id = {k: encode(k, False)[0] for k in P.OPTION_KEYS}
    yes_id = encode(P.YES_TOKEN_STR, False)[0]
    no_id = encode(P.NO_TOKEN_STR, False)[0]

    active_s0: tuple[str, str] | None = None
    active_s0_meta: dict[str, Any] = {}
    active_s1: str | None = None
    active_s1_len = 0

    def ensure_part(cid: str, place: str) -> dict[str, Any]:
        nonlocal active_s0, active_s0_meta
        k = ("part", f"{cid}:{place}")
        if active_s0 == k:
            return active_s0_meta
        pr = P.build_causal_part_prompt(catalogs[cid], "x", place, "post")
        toks = encode(pr.prefix_text, True)
        send({"cmd": "pin_prefix", "slot": 0, "tokens": toks})
        sp = pr.segments[0][1]
        assert sp is not None
        active_s0 = k
        active_s0_meta = {
            "n_tokens": len(toks),
            "option_names": sp.option_names,
            "cand_ids": [key_to_id[c] for c in sp.option_keys],
        }
        return active_s0_meta

    def ensure_look(cid: str) -> int:
        nonlocal active_s1, active_s1_len
        if active_s1 == cid:
            return active_s1_len
        look_txt, _ = P.build_causal_look_prefix(catalogs[cid])
        toks = encode(look_txt, True)
        send({"cmd": "pin_prefix", "slot": 1, "tokens": toks})
        active_s1 = cid
        active_s1_len = len(toks)
        return active_s1_len

    def ensure_theme(tid: str) -> dict[str, Any]:
        nonlocal active_s0, active_s0_meta
        k = ("theme", tid)
        if active_s0 == k:
            return active_s0_meta
        tmap = themes_reg[tid]
        items = list(tmap.items())
        pt = P.build_causal_theme_prompt(items, "x")
        toks = encode(pt.prefix_text, True)
        send({"cmd": "pin_prefix", "slot": 0, "tokens": toks})
        sp = pt.segments[0][1]
        assert sp is not None
        active_s0 = k
        active_s0_meta = {
            "n_tokens": len(toks),
            "option_names": sp.option_names,
            "cand_ids": [key_to_id[c] for c in sp.option_keys],
        }
        return active_s0_meta

    def run_multi(pr: P.CausalPrompt, p_slot: int, p_len: int) -> list[tuple[P.ReadoutSpec, list[float]]]:
        suf_ids: list[int] = []
        ro_pos: list[int] = []
        specs: list[P.ReadoutSpec] = []
        first_seg = p_slot < 0
        for txt, sp in pr.segments:
            if not txt:
                continue
            toks = encode(txt, first_seg)
            first_seg = False
            suf_ids.extend(toks)
            if sp is not None:
                ro_pos.append(len(suf_ids) - 1)
                specs.append(sp)
        cand_union: list[int] = []
        cand_idx: dict[int, int] = {}
        for sp in specs:
            ids = [yes_id, no_id] if sp.qtype == "noul" else [key_to_id[k] for k in sp.option_keys]
            for tid in ids:
                if tid not in cand_idx:
                    cand_idx[tid] = len(cand_union)
                    cand_union.append(tid)
        r = send({
            "cmd": "score_single_pass_multi",
            "work_slot": 2,
            "prefix_slot": p_slot,
            "prefix_len": p_len,
            "tokens": suf_ids,
            "readout_positions": ro_pos,
            "candidate_ids": cand_union,
        })
        out: list[tuple[P.ReadoutSpec, list[float]]] = []
        for sp, row in zip(specs, r["logits_list"]):
            ids = [yes_id, no_id] if sp.qtype == "noul" else [key_to_id[k] for k in sp.option_keys]
            out.append((sp, [float(row[cand_idx[tid]]) for tid in ids]))
        return out

    choice_data: dict[str, tuple[list[np.ndarray], list[np.ndarray]]] = {
        "part": ([], []), "theme": ([], []), "setting": ([], []),
    }
    bin_data: dict[str, tuple[list[float], list[float]]] = {
        h: ([], []) for h in ("fits", "said", "flag", "told", "beyond", "traits")
    }
    ask_recs: list[dict[str, Any]] = []
    ref_recs: list[dict[str, Any]] = []
    traits_recs: list[dict[str, Any]] = []

    # Group rows by (task, catalog_id, place) to minimize prefix re-pinning!
    sorted_rows = sorted(
        rows,
        key=lambda r: (
            r["task"],
            str(r.get("catalog_id") or r.get("themes_id") or ""),
            str(r.get("place") or ""),
        ),
    )

    try:
        for r in sorted_rows:
            task = r["task"]
            if task == "ask":
                cid = r["catalog_id"]
                cat = catalogs[cid]
                place = r["place"]
                page = r["page"]
                directive = r["directive"]
                pin = ensure_part(cid, place)
                suf_toks = encode(P.causal_part_suffix(directive, page), False)
                r1 = send({
                    "cmd": "score_suffix",
                    "prefix_slot": 0,
                    "prefix_len": pin["n_tokens"],
                    "work_slot": 2,
                    "tokens": suf_toks,
                    "candidate_ids": pin["cand_ids"],
                })
                part_logits = np.asarray(r1["logits"], dtype=np.float64)
                opt_names = pin["option_names"]
                top1_idx = int(np.argmax(part_logits))
                top1 = opt_names[top1_idx]

                ptargets = r.get("part_targets") or {}
                if collect_train_heads and ptargets:
                    s_sum = sum(ptargets.values())
                    tgt = np.asarray([float(ptargets.get(n, 0.0)) / max(s_sum, 1e-6) for n in opt_names], dtype=np.float64)
                    choice_data["part"][0].append(part_logits)
                    choice_data["part"][1].append(tgt)

                use_look = place == "writing" and bool(P.asked_look(cat, place))
                p_slot, p_len = (1, ensure_look(cid)) if use_look else (-1, 0)

                # Production Step 2 on top1
                pr2 = P.build_causal_step2_prompt(cat, top1, directive, place, page, include_look=use_look)
                ro_top1 = run_multi(pr2, p_slot, p_len)

                fits_top1_diff = 0.0
                said_raw: dict[str, float] = {}
                flag_raw: dict[str, tuple[float, bool]] = {}
                setting_raw: dict[str, tuple[np.ndarray, tuple[str, ...], str, bool]] = {}
                # (logits, option_names, default, is_look)
                pdef_top1 = cat["parts"][top1]
                for sp, ls in ro_top1:
                    if sp.head == "fits":
                        fits_top1_diff = ls[0] - ls[1]
                    elif sp.qid.startswith("said:"):
                        sn = sp.qid.split(":", 2)[2]
                        said_raw[sn] = ls[0] - ls[1]
                    elif sp.qid.startswith("look-said:"):
                        ln = sp.qid.split(":", 1)[1]
                        said_raw[f"look:{ln}"] = ls[0] - ls[1]
                    elif sp.head == "flag":
                        sn = sp.qid.split(":", 2)[2]
                        flag_raw[sn] = (ls[0] - ls[1], bool(pdef_top1["settings"][sn].get("default", False)))
                    elif sp.qid.startswith("setting:"):
                        sn = sp.qid.split(":", 2)[2]
                        setting_raw[sn] = (np.asarray(ls, dtype=np.float64), sp.option_names, str(pdef_top1["settings"][sn]["default"]), False)
                    elif sp.qid.startswith("look:"):
                        ln = sp.qid.split(":", 1)[1]
                        setting_raw[f"look:{ln}"] = (np.asarray(ls, dtype=np.float64), sp.option_names, str(cat["look"][ln]["default"]), True)

                if r.get("stratum") != "ambiguous":
                    ask_recs.append({
                        "stratum": r["stratum"],
                        "directive": directive,
                        "catalog_id": cid,
                        "place": place,
                        "n_parts_cat": len(cat["parts"]),
                        "part_logits": part_logits,
                        "opt_names": opt_names,
                        "top1": top1,
                        "eval_part": r["eval_part"],
                        "want_fits": float(r["fits"]),
                        "want_settings": {str(k): str(v) for k, v in (r.get("settings") or {}).items()},
                        "want_look": {str(k): str(v) for k, v in (r.get("look") or {}).items()},
                        "already_part": dict(pdef_top1.get("already") or {}),
                        "already_choices": {
                            sn: dict(sd.get("already") or {})
                            for sn, sd in (pdef_top1.get("settings") or {}).items()
                            if sd.get("already")
                        },
                        "fits_diff": fits_top1_diff,
                        "said_raw": said_raw,
                        "flag_raw": flag_raw,
                        "setting_raw": setting_raw,
                    })

                if collect_train_heads:
                    ep = r["eval_part"]
                    fits_y = float(r["fits"])
                    ro_ep = ro_top1 if ep == top1 else run_multi(P.build_causal_step2_prompt(cat, ep, directive, place, page, include_look=use_look), p_slot, p_len)
                    r_set = r.get("settings") or {}
                    r_look = r.get("look") or {}
                    pdef_ep = cat["parts"][ep]
                    for sp, ls in ro_ep:
                        if sp.head == "fits":
                            bin_data["fits"][0].append(ls[0] - ls[1])
                            bin_data["fits"][1].append(fits_y)
                        elif fits_y > 0.7:
                            if sp.qid.startswith("said:"):
                                sn = sp.qid.split(":", 2)[2]
                                bin_data["said"][0].append(ls[0] - ls[1])
                                bin_data["said"][1].append(1.0 if sn in r_set else 0.0)
                            elif sp.qid.startswith("look-said:"):
                                ln = sp.qid.split(":", 1)[1]
                                bin_data["said"][0].append(ls[0] - ls[1])
                                bin_data["said"][1].append(1.0 if ln in r_look else 0.0)
                            elif sp.head == "flag":
                                sn = sp.qid.split(":", 2)[2]
                                def_b = bool(pdef_ep["settings"][sn].get("default", False))
                                val_b = (str(r_set[sn]).lower() == "true") if sn in r_set else def_b
                                bin_data["flag"][0].append(ls[0] - ls[1])
                                bin_data["flag"][1].append(1.0 if val_b else 0.0)
                            elif sp.qid.startswith("setting:"):
                                sn = sp.qid.split(":", 2)[2]
                                if sn in r_set:
                                    tv = str(r_set[sn])
                                    tgt = np.asarray([1.0 if n == tv else 0.0 for n in sp.option_names], dtype=np.float64)
                                    choice_data["setting"][0].append(np.asarray(ls, dtype=np.float64))
                                    choice_data["setting"][1].append(tgt)
                            elif sp.qid.startswith("look:"):
                                ln = sp.qid.split(":", 1)[1]
                                if ln in r_look:
                                    tv = str(r_look[ln])
                                    tgt = np.asarray([1.0 if n == tv else 0.0 for n in sp.option_names], dtype=np.float64)
                                    choice_data["setting"][0].append(np.asarray(ls, dtype=np.float64))
                                    choice_data["setting"][1].append(tgt)
                    # Also include top1 as a fits=0 negative if top1 != ep and not in ptargets!
                    if top1 != ep and (fits_y < 0.3 or top1 not in ptargets):
                        bin_data["fits"][0].append(fits_top1_diff)
                        bin_data["fits"][1].append(0.0)
                    # Also include 1 hard sibling negative
                    negs = [n for n in (r.get("neg_parts") or []) if n in cat["parts"] and n != ep and n != top1 and (fits_y < 0.3 or n not in ptargets)]
                    if negs:
                        prn = P.build_causal_step2_prompt(cat, negs[0], directive, place, page, include_look=False)
                        ron = run_multi(prn, p_slot, p_len)
                        bin_data["fits"][0].append(ron[0][1][0] - ron[0][1][1])
                        bin_data["fits"][1].append(0.0)

            elif task == "refine":
                cid = r["catalog_id"]
                cat = catalogs[cid]
                place = r["place"]
                page = r["page"]
                part = r["part"]
                words = r["words"]
                use_look = place == "writing" and bool(P.asked_look(cat, place))
                p_slot, p_len = (1, ensure_look(cid)) if use_look else (-1, 0)
                pr = P.build_causal_refine_prompt(cat, part, words, place, page)
                ros = run_multi(pr, p_slot, p_len)

                told_set = set(r.get("told") or [])
                want_s = {str(k): str(v) for k, v in (r.get("settings") or {}).items()}
                want_b = float(r["beyond"])
                pdef = cat["parts"][part]

                told_raw: dict[str, float] = {}
                opt_raw: dict[str, tuple[str, Any]] = {}  # sname -> ("flag", diff) or ("choice", (logits, opt_names))
                bey_diff = 0.0
                for sp, ls in ros:
                    if sp.head == "beyond":
                        bey_diff = ls[0] - ls[1]
                        if collect_train_heads:
                            bin_data["beyond"][0].append(bey_diff)
                            bin_data["beyond"][1].append(want_b)
                    elif sp.head == "told":
                        sn = sp.qid.split(":", 2)[2]
                        told_raw[sn] = ls[0] - ls[1]
                        if collect_train_heads:
                            bin_data["told"][0].append(ls[0] - ls[1])
                            bin_data["told"][1].append(1.0 if sn in told_set else 0.0)
                    elif sp.head == "flag":
                        sn = sp.qid.split(":", 2)[2]
                        opt_raw[sn] = ("flag", ls[0] - ls[1])
                        if collect_train_heads and sn in told_set:
                            bin_data["flag"][0].append(ls[0] - ls[1])
                            bin_data["flag"][1].append(1.0 if str(want_s[sn]).lower() == "true" else 0.0)
                    elif sp.head == "setting":
                        sn = sp.qid.split(":", 2)[2]
                        opt_raw[sn] = ("choice", (np.asarray(ls, dtype=np.float64), sp.option_names))
                        if collect_train_heads and sn in told_set:
                            tv = str(want_s[sn])
                            tgt = np.asarray([1.0 if n == tv else 0.0 for n in sp.option_names], dtype=np.float64)
                            choice_data["setting"][0].append(np.asarray(ls, dtype=np.float64))
                            choice_data["setting"][1].append(tgt)
                ref_recs.append({
                    "part": part,
                    "words": words,
                    "want_settings": want_s,
                    "want_beyond": want_b > 0.5,
                    "already_choices": {
                        sn: dict(sd.get("already") or {})
                        for sn, sd in (pdef.get("settings") or {}).items()
                        if sd.get("already")
                    },
                    "told_raw": told_raw,
                    "opt_raw": opt_raw,
                    "bey_diff": bey_diff,
                })

            elif task == "theme" and collect_train_heads:
                tid = r["themes_id"]
                pin = ensure_theme(tid)
                suf_toks = encode(f"\n{r['words']}\nTheme?", False)
                rt = send({
                    "cmd": "score_suffix",
                    "prefix_slot": 0,
                    "prefix_len": pin["n_tokens"],
                    "work_slot": 2,
                    "tokens": suf_toks,
                    "candidate_ids": pin["cand_ids"],
                })
                t_logits = np.asarray(rt["logits"], dtype=np.float64)
                ttargets = r["theme_targets"]
                s_sum = sum(ttargets.values())
                tgt = np.asarray([float(ttargets.get(n, 0.0)) / max(s_sum, 1e-6) for n in pin["option_names"]], dtype=np.float64)
                choice_data["theme"][0].append(t_logits)
                choice_data["theme"][1].append(tgt)

            elif task == "traits":
                pr = P.build_causal_traits_prompt(r["words"])
                ros = run_multi(pr, -1, 0)
                tr_map = r["traits"]
                logits_by_trait: dict[str, float] = {}
                labels_by_trait: dict[str, float] = {}
                for sp, ls in ros:
                    diff = ls[0] - ls[1]
                    y_val = 1.0 if float(tr_map[sp.qid]) > 0.5 else 0.0
                    logits_by_trait[sp.qid] = diff
                    labels_by_trait[sp.qid] = y_val
                    if collect_train_heads:
                        bin_data["traits"][0].append(diff)
                        bin_data["traits"][1].append(y_val)
                traits_recs.append({
                    "words": r["words"],
                    "logits": logits_by_trait,
                    "labels": labels_by_trait,
                })
    finally:
        try:
            send({"cmd": "quit"})
        except Exception:
            pass
        try:
            proc.wait(timeout=3)
        except Exception:
            proc.terminate()

    return {"choice": choice_data, "bin": bin_data}, ask_recs, ref_recs, traits_recs


def _sim_sigmoid(z: float, t: float, b: float) -> float:
    x = max(-35.0, min(35.0, (z + b) / max(t, 1e-6)))
    return 1.0 / (1.0 + math.exp(-x))


def _sim_top_prob(logits: np.ndarray, t: float) -> tuple[int, float]:
    s = logits / max(t, 1e-6)
    s = s - float(np.max(s))
    ex = np.exp(s)
    ps = ex / float(np.sum(ex))
    bi = int(np.argmax(ps))
    return bi, float(ps[bi])


def simulate_ask(
    recs: list[dict[str, Any]],
    t_part: float,
    t_fits: float,
    b_fits: float,
    t_said: float,
    b_said: float,
    t_set: float,
    t_flag: float,
    b_flag: float,
) -> dict[str, Any]:
    """Simulate exact `src/core/resolve.ts` thresholds on pre-collected raw logits."""
    wanted = wanted_part = wrong = safe_uns = setting_miss = false_nf = 0
    trap_tot = trap_nf = trap_placed = 0
    ood_tot = ood_nf = ood_placed = 0
    wrong_rows: list[str] = []

    for rec in recs:
        _, top1_p = _sim_top_prob(rec["part_logits"], t_part)
        fits_p = _sim_sigmoid(rec["fits_diff"], t_fits, b_fits)
        sure = top1_p >= 0.9 and rec["n_parts_cat"] >= 15
        if fits_p < 0.3:
            outcome = "nothing-fits"
        elif (fits_p > 0.7 and top1_p >= 0.5) or (sure and fits_p >= 0.4):
            outcome = "placed"
        else:
            outcome = "unsettled"

        wf = rec["want_fits"]
        if rec["stratum"] == "poetic_trap":
            trap_tot += 1
            if outcome == "nothing-fits":
                trap_nf += 1
            elif outcome == "placed":
                trap_placed += 1
        elif rec["stratum"] == "functional_ood":
            ood_tot += 1
            if outcome == "nothing-fits":
                ood_nf += 1
            elif outcome == "placed":
                ood_placed += 1

        if wf < 0.3:
            if outcome == "nothing-fits":
                wanted += 1
                wanted_part += 1
            elif outcome == "unsettled":
                safe_uns += 1
            else:
                wrong += 1
                wrong_rows.append(f"[{rec['stratum']}] \"{rec['directive']}\" -> {rec['top1']} (p={top1_p:.2f}, fits={fits_p:.2f})")
            continue

        if outcome == "placed":
            if rec["top1"] != rec["eval_part"]:
                wrong += 1
                wrong_rows.append(f"[{rec['stratum']}] \"{rec['directive']}\" want={rec['eval_part']} -> {rec['top1']} (p={top1_p:.2f}, fits={fits_p:.2f})")
                continue
            wanted_part += 1
            # Resolve settings + look exactly like resolve.ts
            got_set: dict[str, str] = {}
            for sn, (lg, onames, def_v, is_look) in rec["setting_raw"].items():
                if is_look:
                    continue
                sp = _sim_sigmoid(rec["said_raw"][sn], t_said, b_said)
                if sp <= 0.7:
                    continue
                bi, bp = _sim_top_prob(lg, t_set)
                if bp >= 0.6 and onames[bi] != def_v:
                    got_set[sn] = onames[bi]
            for sn, (fz, def_b) in rec["flag_raw"].items():
                fp = _sim_sigmoid(fz, t_flag, b_flag)
                if fp > 0.7 and not def_b:
                    got_set[sn] = "true"
                elif fp < 0.3 and def_b:
                    got_set[sn] = "false"
            # Look with `already` suppression
            given: dict[str, str] = {}
            for sn, sv in got_set.items():
                given.update(rec["already_choices"].get(sn, {}).get(sv, {}))
            got_look: dict[str, str] = {}
            for k, (lg, onames, def_v, is_look) in rec["setting_raw"].items():
                if not is_look:
                    continue
                ln = k.split(":", 1)[1]
                sp = _sim_sigmoid(rec["said_raw"][k], t_said, b_said)
                if sp < 0.3:
                    continue
                bi, bp = _sim_top_prob(lg, t_set)
                best_v = onames[bi]
                if rec["already_part"].get(ln) == best_v or given.get(ln) == best_v:
                    continue
                if sp <= 0.7:
                    continue
                if bp >= 0.6 and best_v != def_v:
                    got_look[ln] = best_v
            if got_set == rec["want_settings"] and got_look == rec["want_look"]:
                wanted += 1
            else:
                setting_miss += 1
        elif outcome == "unsettled":
            if rec["top1"] == rec["eval_part"]:
                safe_uns += 1
            else:
                false_nf += 1
        else:
            false_nf += 1

    return {
        "total": len(recs),
        "wanted": wanted,
        "wanted_part": wanted_part,
        "wrong": wrong,
        "safe_uns": safe_uns,
        "setting_miss": setting_miss,
        "false_nf": false_nf,
        "trap_nf": trap_nf,
        "trap_tot": trap_tot,
        "trap_placed": trap_placed,
        "ood_nf": ood_nf,
        "ood_tot": ood_tot,
        "ood_placed": ood_placed,
        "wrong_rows": wrong_rows,
    }


def simulate_refine(
    recs: list[dict[str, Any]],
    t_told: float,
    b_told: float,
    t_set: float,
    t_flag: float,
    b_flag: float,
    t_bey: float,
    b_bey: float,
) -> dict[str, Any]:
    exact = set_ok = bey_ok = silent_bey = false_bey = 0
    for rec in recs:
        got_s: dict[str, str] = {}
        for sn, tz in rec["told_raw"].items():
            tp = _sim_sigmoid(tz, t_told, b_told)
            if tp <= 0.7:
                continue
            kind, payload = rec["opt_raw"][sn]
            if kind == "flag":
                fp = _sim_sigmoid(payload, t_flag, b_flag)
                if fp > 0.7:
                    got_s[sn] = "true"
                elif fp < 0.3:
                    got_s[sn] = "false"
            else:
                lg, onames = payload
                bi, bp = _sim_top_prob(lg, t_set)
                if bp >= 0.6:
                    got_s[sn] = onames[bi]
        # `already` cleanup matching resolveRefine
        for sn, sv in list(got_s.items()):
            for ak, av in rec["already_choices"].get(sn, {}).get(sv, {}).items():
                if got_s.get(ak) == av:
                    got_s.pop(ak, None)
        bp = _sim_sigmoid(rec["bey_diff"], t_bey, b_bey)
        got_b = bp > 0.7
        s_m = got_s == rec["want_settings"]
        b_m = got_b == rec["want_beyond"]
        if s_m:
            set_ok += 1
        if b_m:
            bey_ok += 1
        if s_m and b_m:
            exact += 1
        if rec["want_beyond"] and not got_b:
            silent_bey += 1
        elif not rec["want_beyond"] and got_b:
            false_bey += 1
    return {
        "total": len(recs),
        "exact": exact,
        "set_ok": set_ok,
        "bey_ok": bey_ok,
        "silent_bey": silent_bey,
        "false_bey": false_bey,
    }


def simulate_traits(
    recs: list[dict[str, Any]],
    t_traits: float,
    b_traits: float,
) -> dict[str, Any]:
    if not recs:
        return {"total": 0, "macro_f1": 0.0, "brier": 0.0, "ece": 0.0, "per_trait_f1": {}}
    probs_all: list[float] = []
    labels_all: list[float] = []
    stats: dict[str, list[int]] = {tid: [0, 0, 0] for tid in P.TRAITS}
    exact_rows = 0
    for rec in recs:
        row_ok = True
        for tid in P.TRAITS:
            z = rec["logits"][tid]
            y = rec["labels"][tid]
            p = _sim_sigmoid(z, t_traits, b_traits)
            probs_all.append(p)
            labels_all.append(y)
            pred = p >= 0.5
            if pred != (y > 0.5):
                row_ok = False
            st = stats[tid]
            if y > 0.5 and pred:
                st[0] += 1
            elif y <= 0.5 and pred:
                st[1] += 1
            elif y > 0.5 and not pred:
                st[2] += 1
        if row_ok:
            exact_rows += 1
    per_f1 = {
        tid: round((2 * tp) / max(1, 2 * tp + fp + fn), 4)
        for tid, (tp, fp, fn) in stats.items()
    }
    brier, ece = calibration_metrics(probs_all, labels_all)
    return {
        "total": len(recs),
        "exact_rows": exact_rows,
        "macro_f1": round(float(np.mean(list(per_f1.values()))), 4),
        "brier": round(brier or 0.0, 4),
        "ece": round(ece or 0.0, 4),
        "per_trait_f1": per_f1,
    }


def optimize_gguf_safety_calibration(
    base_cal: dict[str, Any],
    cal_ask: list[dict[str, Any]],
    cal_ref: list[dict[str, Any]],
    val_ask: list[dict[str, Any]],
    val_ref: list[dict[str, Any]],
    *,
    cal_traits: list[dict[str, Any]] | None = None,
    val_traits: list[dict[str, Any]] | None = None,
    max_val_wrong_budget: int = 0,
    max_t_part: float = 1.35,
) -> dict[str, Any]:
    """Optimize scalar (T, b) around the cal.jsonl NLL fit without over-softening T_part."""
    temps = dict(base_cal["temperatures"])
    biases = dict(base_cal["biases"])
    t_set = temps["setting"]
    t_flag = temps["flag"]
    b_flag = biases["flag"]

    # 1. Optimize (T_said, b_said) first on fixed part/fits so wanted reflects sharp setting recall
    init_tp = min(max_t_part, temps["part"])
    best_said = (temps["said"], biases["said"])
    best_said_score = -1e9
    for ts in (0.70, 0.85, 1.0, 1.15, 1.30):
        for bs in np.linspace(-0.4, 1.0, 15):
            r_v = simulate_ask(val_ask, init_tp, temps["fits"], biases["fits"], ts, float(bs), t_set, t_flag, b_flag)
            r_c = simulate_ask(cal_ask, init_tp, temps["fits"], biases["fits"], ts, float(bs), t_set, t_flag, b_flag)
            sc = (r_v["wanted"] + 0.5 * r_c["wanted"]) - 0.1 * ((ts - temps["said"]) ** 2 + (bs - biases["said"]) ** 2)
            if sc > best_said_score:
                best_said_score = sc
                best_said = (round(float(ts), 4), round(float(bs), 4))
    t_said, b_said = best_said

    # 2. Jointly sweep (T_part <= max_t_part, T_fits, b_fits) anchored near cal.jsonl's NLL fit
    pareto_by_wrong: dict[int, tuple[float, tuple[float, float, float], dict[str, Any], dict[str, Any]]] = {}
    t_part_grid = sorted(set([round(x, 2) for x in np.linspace(0.95, max_t_part, 7)] + [round(init_tp, 4)]))
    t_fits_grid = sorted(set([round(x, 2) for x in np.linspace(0.85, 1.15, 7)]))
    bf_lo = max(-1.20, round(biases["fits"] - 0.50, 2))
    bf_hi = min(0.50, max(0.25, round(biases["fits"] + 0.55, 2)))
    b_fits_grid = sorted(set([round(x, 2) for x in np.linspace(bf_lo, bf_hi, 19)] + [round(biases["fits"], 4)]))

    for tp in t_part_grid:
        for tf in t_fits_grid:
            for bf in b_fits_grid:
                rv = simulate_ask(val_ask, tp, tf, bf, t_said, b_said, t_set, t_flag, b_flag)
                if rv["trap_placed"] > 0:
                    continue
                if rv["trap_tot"] > 0 and rv["trap_nf"] / rv["trap_tot"] < 0.95:
                    continue
                rc = simulate_ask(cal_ask, tp, tf, bf, t_said, b_said, t_set, t_flag, b_flag)
                if rc["trap_placed"] > 0:
                    continue
                w = rv["wrong"]
                # Score within same `wrong` bucket: maximize wanted, reward safe_unsettled, gently regularize drift
                sc = rv["wanted"] + 0.20 * rv["safe_uns"] - 0.05 * rv["false_nf"] - 0.30 * rc["wrong"] - 0.15 * ((tp - init_tp) ** 2 + (tf - temps["fits"]) ** 2 + 0.5 * (bf - biases["fits"]) ** 2)
                if w not in pareto_by_wrong or sc > pareto_by_wrong[w][0]:
                    pareto_by_wrong[w] = (sc, (tp, tf, bf), rv, rc)

    print(f"\n=== Ask Safety Pareto Frontier on full val.jsonl (T_part<={max_t_part:.2f}, val&cal trap_placed=0, trap_nf>=95%) ===", flush=True)
    for w in sorted(pareto_by_wrong.keys())[:25]:
        _, (tp, tf, bf), rv, rc = pareto_by_wrong[w]
        print(
            f"  val_wrong={w:2d} | val_want={rv['wanted']:4d}/{rv['total']} (part={rv['wanted_part']:4d}, uns={rv['safe_uns']:3d}, smiss={rv['setting_miss']:3d}, fnf={rv['false_nf']:3d}, ood_p={rv['ood_placed']:2d}, trap={rv['trap_nf']}/{rv['trap_tot']}) | "
            f"cal_wrong={rc['wrong']:2d} cal_want={rc['wanted']:4d}/{rc['total']} (cal_ood_p={rc['ood_placed']:2d}) | T_part={tp:.3f} T_fits={tf:.3f} b_fits={bf:+.3f}",
            flush=True,
        )

    # Pick minimum wrong <= max_val_wrong_budget that preserves strong recall (within 92% of unconstrained wanted),
    # otherwise pick the best safety-weighted knee (strongly penalizing wrong placements on both val and cal).
    base_rv = simulate_ask(val_ask, init_tp, temps["fits"], biases["fits"], t_said, b_said, t_set, t_flag, b_flag)
    max_wanted = max((v[2]["wanted"] for v in pareto_by_wrong.values()), default=base_rv["wanted"])
    chosen_w = None
    for w in sorted(pareto_by_wrong.keys()):
        if w <= max_val_wrong_budget and pareto_by_wrong[w][2]["wanted"] >= 0.92 * max_wanted:
            chosen_w = w
            break
    if chosen_w is None:
        chosen_w = max(
            pareto_by_wrong.keys(),
            key=lambda w: pareto_by_wrong[w][2]["wanted"] + 0.25 * pareto_by_wrong[w][2]["safe_uns"] - 18.0 * w - 6.0 * pareto_by_wrong[w][3]["wrong"],
        )

    _, (best_tp, best_tf, best_bf), best_rv, best_rc = pareto_by_wrong[chosen_w]
    # Re-optimize (T_said, b_said) at the chosen (best_tp, best_tf, best_bf)
    best_said_score = -1e9
    for ts in (0.65, 0.80, 0.95, 1.10, 1.25):
        for bs in np.linspace(-0.4, 1.0, 15):
            rv = simulate_ask(val_ask, best_tp, best_tf, best_bf, ts, float(bs), t_set, t_flag, b_flag)
            rc = simulate_ask(cal_ask, best_tp, best_tf, best_bf, ts, float(bs), t_set, t_flag, b_flag)
            sc = (rv["wanted"] + 0.5 * rc["wanted"]) - 0.1 * ((ts - temps["said"]) ** 2 + (bs - biases["said"]) ** 2)
            if sc > best_said_score:
                best_said_score = sc
                t_said, b_said = round(float(ts), 4), round(float(bs), 4)
    best_rv = simulate_ask(val_ask, best_tp, best_tf, best_bf, t_said, b_said, t_set, t_flag, b_flag)
    best_rc = simulate_ask(cal_ask, best_tp, best_tf, best_bf, t_said, b_said, t_set, t_flag, b_flag)

    if best_rv["wrong_rows"]:
        print(f"  Remaining val wrong rows ({len(best_rv['wrong_rows'])}):", flush=True)
        for line in best_rv["wrong_rows"][:15]:
            print(f"    {line}", flush=True)

    # 3. Optimize refine (T_told, b_told, T_beyond, b_beyond) for 0 silent beyond drops first, then max refine exact
    best_ref_params = (temps["told"], biases["told"], temps["beyond"], biases["beyond"])
    best_ref_score = -1e9
    best_ref_v: dict[str, Any] = {}
    best_ref_c: dict[str, Any] = {}
    for tt in (0.65, 0.80, 0.95, 1.10, 1.25):
        for bt in np.linspace(-0.3, 0.9, 13):
            for tb in (0.65, 0.75, 0.95, 1.15):
                for bb in np.linspace(-0.4, 2.2, 14):
                    rv = simulate_refine(val_ref, tt, float(bt), t_set, t_flag, b_flag, tb, float(bb))
                    rc = simulate_refine(cal_ref, tt, float(bt), t_set, t_flag, b_flag, tb, float(bb))
                    sc = (
                        (rv["exact"] + 0.5 * rc["exact"])
                        - 50.0 * (rv["silent_bey"] + rc["silent_bey"])
                        - 0.1 * ((tt - temps["told"]) ** 2 + (bt - biases["told"]) ** 2 + (tb - temps["beyond"]) ** 2 + 0.2 * (bb - biases["beyond"]) ** 2)
                    )
                    if sc > best_ref_score:
                        best_ref_score = sc
                        best_ref_params = (round(float(tt), 4), round(float(bt), 4), round(float(tb), 4), round(float(bb), 4))
                        best_ref_v = rv
                        best_ref_c = rc

    tt, bt, tb, bb = best_ref_params
    t_tr = temps.get("traits", 1.0)
    b_tr = biases.get("traits", 0.0)
    tr_val = simulate_traits(val_traits or [], t_tr, b_tr)
    tr_cal = simulate_traits(cal_traits or [], t_tr, b_tr)
    print(
        f"=== Chosen Safety Calibration ===\n"
        f"  ask:    T_part={best_tp:.4f}, T_fits={best_tf:.4f}, b_fits={best_bf:+.4f}, T_said={t_said:.4f}, b_said={b_said:+.4f}\n"
        f"          val: wanted={best_rv['wanted']}/{best_rv['total']} (wrong={best_rv['wrong']}, uns={best_rv['safe_uns']}, smiss={best_rv['setting_miss']}, fnf={best_rv['false_nf']}, trap={best_rv['trap_nf']}/{best_rv['trap_tot']})\n"
        f"          cal: wanted={best_rc['wanted']}/{best_rc['total']} (wrong={best_rc['wrong']}, uns={best_rc['safe_uns']})\n"
        f"  refine: T_told={tt:.4f}, b_told={bt:+.4f}, T_beyond={tb:.4f}, b_beyond={bb:+.4f}\n"
        f"          val: exact={best_ref_v['exact']}/{best_ref_v['total']} (set={best_ref_v['set_ok']}, bey={best_ref_v['bey_ok']}, silent_bey={best_ref_v['silent_bey']})\n"
        f"          cal: exact={best_ref_c['exact']}/{best_ref_c['total']} (silent_bey={best_ref_c['silent_bey']})\n"
        f"  traits: T_traits={t_tr:.4f}, b_traits={b_tr:+.4f}\n"
        f"          val: macro_f1={tr_val['macro_f1']:.4f}, brier={tr_val['brier']:.4f}, ece={tr_val['ece']:.4f} (n={tr_val['total']})\n"
        f"          cal: macro_f1={tr_cal['macro_f1']:.4f}, brier={tr_cal['brier']:.4f}, ece={tr_cal['ece']:.4f} (n={tr_cal['total']})",
        flush=True,
    )

    out = dict(base_cal)
    out["temperatures"] = dict(temps)
    out["biases"] = dict(biases)
    out["temperatures"]["part"] = round(float(best_tp), 4)
    out["temperatures"]["fits"] = round(float(best_tf), 4)
    out["biases"]["fits"] = round(float(best_bf), 4)
    out["temperatures"]["said"] = t_said
    out["biases"]["said"] = b_said
    out["temperatures"]["told"] = tt
    out["biases"]["told"] = bt
    out["temperatures"]["beyond"] = tb
    out["biases"]["beyond"] = bb
    out["val_safety_summary"] = {
        "ask_val": {k: v for k, v in best_rv.items() if k != "wrong_rows"},
        "ask_cal": {k: v for k, v in best_rc.items() if k != "wrong_rows"},
        "refine_val": best_ref_v,
        "refine_cal": best_ref_c,
        "traits_val": tr_val,
        "traits_cal": tr_cal,
    }
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description="Fit post-hoc calibration temperatures & biases on cal.jsonl")
    ap.add_argument("--kind", choices=["encoder", "onnx-encoder", "causal", "gguf-causal"], required=True)
    ap.add_argument("--ckpt", required=True, help="Path to checkpoint directory (or .onnx / .gguf file)")
    ap.add_argument("--out", required=True, help="Output calibration.json path")
    ap.add_argument("--bi-scale", type=float, default=14.0, help="Bi-encoder scale for onnx-encoder")
    ap.add_argument("--threads", type=int, default=16, help="CPU threads for gguf-causal / onnx-encoder")
    ap.add_argument("--max-val-wrong", type=int, default=0, help="Target max wrong placements on val.jsonl for gguf-causal")
    ap.add_argument("--max-t-part", type=float, default=1.35, help="Upper cap on T_part during safety calibration")
    ap.add_argument("--data-dir", default=str(DATA_DIR))
    args = ap.parse_args()

    data_dir = Path(args.data_dir)
    ckpt_dir = Path(args.ckpt)
    catalogs = json.loads((data_dir / "catalogs.json").read_text(encoding="utf-8"))
    themes_reg = json.loads((data_dir / "themes.json").read_text(encoding="utf-8"))
    cal_rows = load_jsonl(data_dir / "cal.jsonl")

    print(f"Collecting calibration logits on {len(cal_rows)} cal.jsonl examples ({args.kind}: {ckpt_dir})...", flush=True)
    bi_scale = None
    cal_ask: list[dict[str, Any]] = []
    cal_ref: list[dict[str, Any]] = []
    cal_traits: list[dict[str, Any]] = []
    val_ask: list[dict[str, Any]] = []
    val_ref: list[dict[str, Any]] = []
    val_traits: list[dict[str, Any]] = []
    if args.kind == "encoder":
        collected, bi_scale = collect_encoder_logits(ckpt_dir, cal_rows, catalogs, themes_reg)
    elif args.kind == "onnx-encoder":
        bi_scale = args.bi_scale
        collected = collect_onnx_encoder_logits(ckpt_dir, ckpt_dir.parent / "tokenizer.json", bi_scale, cal_rows, catalogs, themes_reg, threads=args.threads)
    elif args.kind == "gguf-causal":
        collected, cal_ask, cal_ref, cal_traits = collect_gguf_causal_raw(ckpt_dir, cal_rows, catalogs, themes_reg, threads=args.threads, collect_train_heads=True)
        val_rows = load_jsonl(data_dir / "val.jsonl")
        print(f"Collecting validation logits on {len(val_rows)} val.jsonl examples ({ckpt_dir.name})...", flush=True)
        _, val_ask, val_ref, val_traits = collect_gguf_causal_raw(ckpt_dir, val_rows, catalogs, themes_reg, threads=args.threads, collect_train_heads=False)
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
        ("fits", 1.5, 1.0),
        ("said", 1.0, 1.3),
        ("flag", 1.0, 1.0),
        ("told", 1.0, 1.3),
        ("beyond", 1.0, 3.0),
        ("traits", 1.0, 1.0),
    ]:
        if head not in collected["bin"] or not collected["bin"][head][0]:
            continue
        zs = np.asarray(collected["bin"][head][0], dtype=np.float64)
        ys = np.asarray(collected["bin"][head][1], dtype=np.float64)
        t_val, b_val, rep = fit_binary_temp_bias(zs, ys, allow_bias=True, fp_penalty=fp_p, fn_penalty=fn_p)
        cal["temperatures"][head] = t_val
        cal["biases"][head] = b_val
        cal["report"][head] = rep
        print(f"  head={head:8s} T={t_val:.4f} b={b_val:+.4f} | {rep}", flush=True)

    if args.kind == "gguf-causal":
        cal = optimize_gguf_safety_calibration(
            cal, cal_ask, cal_ref, val_ask, val_ref,
            cal_traits=cal_traits, val_traits=val_traits,
            max_val_wrong_budget=args.max_val_wrong,
            max_t_part=args.max_t_part,
        )

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(cal, indent=2) + "\n", encoding="utf-8")
    print(f"Saved calibration to {out_path}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Train answerdotai/ModernBERT-base jointly as Rubric's bi-encoder + cross-encoder.

Architecture (single shared 149M-param backbone — 150 MB INT8 / 298 MB FP16):
  - Bi-encoder: mean-pooled L2-normalized embedding + learned logit scale (`log_scale`),
    trained with full-catalog cross-entropy / soft KL over all catalog parts or themes.
  - Cross-encoder: `[CLS]` -> linear(768, 1) scalar head, trained with calibrated BCE/CE
    and asymmetric safety weighting (`2.5x` on `fits=0` and `beyond=1`) across `fits`,
    `said`, `look-said`, `flag`, `told`, `beyond`, and option choice/level selection.

Runs Stage 1 (joint training, best checkpoint on `val.jsonl`) + Stage 2 boundary
sharpening (hard negatives mined from `train.jsonl` without touching `val` or locked
eval sets). Saves best checkpoint to `ml/artifacts/checkpoints/modernbert/`.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
import time
from collections import defaultdict
from pathlib import Path
from typing import Any

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from transformers import AutoModel, AutoTokenizer, get_cosine_schedule_with_warmup

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
import prompts as P

DATA_DIR = REPO_ROOT / "ml" / "artifacts" / "data"
BASE_MODEL = REPO_ROOT / "ml" / "artifacts" / "base" / "ModernBERT-base"
DEFAULT_OUT = REPO_ROOT / "ml" / "artifacts" / "checkpoints" / "modernbert"


class FakeQuantLinear(nn.Module):
    """QAT drop-in for nn.Linear matching ONNX Runtime dynamic QInt8 per-channel quantization.

    Simulates per-output-channel symmetric INT8 weights + per-token dynamic asymmetric UINT8
    activations with Straight-Through Estimator (STE) so weights align to INT8 grid points and
    activation outliers are suppressed before ONNX export.
    """

    def __init__(self, orig: nn.Linear) -> None:
        super().__init__()
        self.in_features = orig.in_features
        self.out_features = orig.out_features
        self.weight = orig.weight
        self.bias = orig.bias

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        w = self.weight
        # Per-output-channel symmetric INT8 weight fake-quantization
        w_scale = w.detach().abs().amax(dim=1, keepdim=True).clamp(min=1e-8) / 127.0
        w_q = (w / w_scale).round().clamp(-127.0, 127.0) * w_scale
        w_ste = w + (w_q - w).detach()

        # Per-token dynamic asymmetric UINT8 activation fake-quantization (ORT DynamicQuantizeLinear)
        xf = x.float()
        x_min = xf.detach().amin(dim=-1, keepdim=True).clamp(max=0.0)
        x_max = xf.detach().amax(dim=-1, keepdim=True).clamp(min=0.0)
        x_scale = (x_max - x_min).clamp(min=1e-8) / 255.0
        x_zp = (-x_min / x_scale).round().clamp(0.0, 255.0)
        x_q = ((xf / x_scale + x_zp).round().clamp(0.0, 255.0) - x_zp) * x_scale
        x_ste = (xf + (x_q - xf).detach()).to(x.dtype)

        return F.linear(x_ste, w_ste.to(x.dtype), self.bias.to(x.dtype) if self.bias is not None else None)

    def to_linear(self) -> nn.Linear:
        lin = nn.Linear(self.in_features, self.out_features, bias=self.bias is not None, device=self.weight.device, dtype=self.weight.dtype)
        lin.weight = self.weight
        lin.bias = self.bias
        return lin


def enable_fake_int8_qat(module: nn.Module) -> int:
    """Replace all nn.Linear layers in `module` with FakeQuantLinear for QAT."""
    replaced = 0
    for name, child in list(module.named_children()):
        if isinstance(child, nn.Linear):
            setattr(module, name, FakeQuantLinear(child))
            replaced += 1
        else:
            replaced += enable_fake_int8_qat(child)
    return replaced


def disable_fake_int8_qat(module: nn.Module) -> int:
    """Restore all FakeQuantLinear layers back to plain nn.Linear (clean HF/ONNX checkpoint)."""
    restored = 0
    for name, child in list(module.named_children()):
        if isinstance(child, FakeQuantLinear):
            setattr(module, name, child.to_linear())
            restored += 1
        else:
            restored += disable_fake_int8_qat(child)
    return restored


class RubricModernBERT(nn.Module):
    """Shared ModernBERT backbone for both bi-encoder retrieval and cross-encoder scoring."""

    def __init__(self, model_dir: str | Path, attn_impl: str = "sdpa") -> None:
        super().__init__()
        self.encoder = AutoModel.from_pretrained(
            str(model_dir),
            attn_implementation=attn_impl,
            use_kernels=False,
        )
        hidden = self.encoder.config.hidden_size
        self.cross_head = nn.Linear(hidden, 1)
        self.log_scale = nn.Parameter(torch.tensor(math.log(14.0), dtype=torch.float32))

    def encode_bi(self, input_ids: torch.Tensor, attention_mask: torch.Tensor) -> torch.Tensor:
        out = self.encoder(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
        mask = attention_mask.unsqueeze(-1).to(out.dtype)
        pooled = (out * mask).sum(dim=1) / mask.sum(dim=1).clamp(min=1.0)
        return F.normalize(pooled.float(), p=2, dim=-1)

    def score_cross(self, input_ids: torch.Tensor, attention_mask: torch.Tensor) -> torch.Tensor:
        out = self.encoder(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
        cls = out[:, 0, :]
        return self.cross_head(cls).squeeze(-1).float()

    def save_checkpoint(self, out_dir: Path) -> None:
        was_qat = disable_fake_int8_qat(self) > 0
        out_dir.mkdir(parents=True, exist_ok=True)
        self.encoder.save_pretrained(out_dir / "encoder")
        torch.save(
            {
                "cross_head": self.cross_head.state_dict(),
                "log_scale": self.log_scale.detach().cpu(),
            },
            out_dir / "heads.pt",
        )
        if was_qat:
            enable_fake_int8_qat(self)

    @classmethod
    def from_checkpoint(cls, ckpt_dir: Path, attn_impl: str = "sdpa") -> RubricModernBERT:
        m = cls(ckpt_dir / "encoder", attn_impl=attn_impl)
        heads = torch.load(ckpt_dir / "heads.pt", map_location="cpu", weights_only=True)
        m.cross_head.load_state_dict(heads["cross_head"])
        with torch.no_grad():
            m.log_scale.copy_(heads["log_scale"])
        return m


def load_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def build_cross_examples(
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    rng: random.Random,
    *,
    fits_neg_weight: float = 2.5,
    beyond_pos_weight: float = 2.5,
    said_pos_weight: float = 2.0,
    max_neg_said_per_row: int = 3,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Expand raw dataset rows into binary cross-encoder pairs and option-choice groups."""
    binary_items: list[dict[str, Any]] = []
    option_groups: list[dict[str, Any]] = []

    for r_idx, r in enumerate(rows):
        w_base = float(r.get("weight", 1.0))
        task = r["task"]
        if task == "ask":
            cat = catalogs[r["catalog_id"]]
            place = r["place"]
            page = r["page"]
            directive = r["directive"]
            ep = r["eval_part"]
            pdef = cat["parts"][ep]
            fits = float(r["fits"])

            # 1. Primary fits pair
            w_fits = w_base * (fits_neg_weight if fits < 0.3 else 1.0)
            binary_items.append({
                "row_idx": r_idx,
                "head": "fits",
                "stratum": r["stratum"],
                "pair": P.encoder_fits_pair(directive, page, ep, pdef),
                "label": fits,
                "weight": w_fits,
            })
            # Hard-negative candidate part fits=0.0
            for np_name in r.get("neg_parts") or []:
                if np_name in cat["parts"] and np_name != ep:
                    binary_items.append({
                        "row_idx": r_idx,
                        "head": "fits",
                        "stratum": "hard_neg_part",
                        "pair": P.encoder_fits_pair(directive, page, np_name, cat["parts"][np_name]),
                        "label": 0.0,
                        "weight": w_base * 1.5,
                    })

            if fits > 0.7:
                r_set = r.get("settings") or {}
                r_look = r.get("look") or {}
                neg_said_pool: list[dict[str, Any]] = []

                for sname, sdef in P.asked_settings(pdef):
                    st = sdef["type"]
                    if st == "flag":
                        default_b = bool(sdef.get("default", False))
                        val_b = (str(r_set[sname]).lower() == "true") if sname in r_set else default_b
                        binary_items.append({
                            "row_idx": r_idx,
                            "head": "flag",
                            "stratum": r["stratum"],
                            "pair": P.encoder_flag_pair(directive, page, ep, sname, sdef),
                            "label": 1.0 if val_b else 0.0,
                            "weight": w_base * (said_pos_weight if sname in r_set else 1.0),
                        })
                    else:
                        is_said = sname in r_set
                        item = {
                            "row_idx": r_idx,
                            "head": "said",
                            "stratum": r["stratum"],
                            "pair": P.encoder_said_pair(directive, page, ep, sname, sdef),
                            "label": 1.0 if is_said else 0.0,
                            "weight": w_base * (said_pos_weight if is_said else 1.0),
                        }
                        if is_said:
                            binary_items.append(item)
                            vals = sdef["values"] if st == "choice" else sdef["levels"]
                            opairs = P.encoder_option_pairs(directive, page, ep, sname, vals)
                            vnames = [k for k, _ in opairs]
                            target_idx = vnames.index(str(r_set[sname]))
                            option_groups.append({
                                "row_idx": r_idx,
                                "head": "setting",
                                "pairs": [pr for _, pr in opairs],
                                "target": target_idx,
                                "weight": w_base,
                            })
                        else:
                            neg_said_pool.append(item)

                if place == "writing":
                    for lname, ldef in P.asked_look(cat, place):
                        is_said = lname in r_look
                        item = {
                            "row_idx": r_idx,
                            "head": "said",
                            "stratum": r["stratum"],
                            "pair": P.encoder_look_said_pair(directive, page, lname, ldef),
                            "label": 1.0 if is_said else 0.0,
                            "weight": w_base * (said_pos_weight if is_said else 1.0),
                        }
                        if is_said:
                            binary_items.append(item)
                            opairs = P.encoder_option_pairs(directive, page, "look", lname, ldef["values"])
                            vnames = [k for k, _ in opairs]
                            target_idx = vnames.index(str(r_look[lname]))
                            option_groups.append({
                                "row_idx": r_idx,
                                "head": "setting",
                                "pairs": [pr for _, pr in opairs],
                                "target": target_idx,
                                "weight": w_base,
                            })
                        else:
                            neg_said_pool.append(item)

                if neg_said_pool:
                    if len(neg_said_pool) > max_neg_said_per_row:
                        binary_items.extend(rng.sample(neg_said_pool, max_neg_said_per_row))
                    else:
                        binary_items.extend(neg_said_pool)

        elif task == "refine":
            cat = catalogs[r["catalog_id"]]
            place = r["place"]
            page = r["page"]
            part = r["part"]
            words = r["words"]
            pdef = cat["parts"][part]
            told_set = set(r.get("told") or [])
            r_set = r.get("settings") or {}
            beyond = float(r["beyond"])

            binary_items.append({
                "row_idx": r_idx,
                "head": "beyond",
                "stratum": r["stratum"],
                "pair": P.encoder_beyond_pair(words, page, part, pdef, cat, place),
                "label": beyond,
                "weight": w_base * (beyond_pos_weight if beyond > 0.5 else 1.0),
            })

            all_s = P.asked_settings(pdef) + P.asked_look(cat, place)
            neg_told_pool: list[dict[str, Any]] = []
            for sname, sdef in all_s:
                is_told = sname in told_set
                t_item = {
                    "row_idx": r_idx,
                    "head": "told",
                    "stratum": r["stratum"],
                    "pair": P.encoder_told_pair(words, page, part, sname, sdef),
                    "label": 1.0 if is_told else 0.0,
                    "weight": w_base * (said_pos_weight if is_told else 1.0),
                }
                if is_told:
                    binary_items.append(t_item)
                    st = sdef["type"]
                    if st == "flag":
                        binary_items.append({
                            "row_idx": r_idx,
                            "head": "flag",
                            "stratum": r["stratum"],
                            "pair": P.encoder_flag_pair(words, page, part, sname, sdef),
                            "label": 1.0 if str(r_set[sname]).lower() == "true" else 0.0,
                            "weight": w_base,
                        })
                    else:
                        vals = sdef["values"] if st == "choice" else sdef["levels"]
                        opairs = P.encoder_option_pairs(words, page, part, sname, vals)
                        vnames = [k for k, _ in opairs]
                        target_idx = vnames.index(str(r_set[sname]))
                        option_groups.append({
                            "row_idx": r_idx,
                            "head": "setting",
                            "pairs": [pr for _, pr in opairs],
                            "target": target_idx,
                            "weight": w_base,
                        })
                else:
                    neg_told_pool.append(t_item)

            if neg_told_pool:
                if len(neg_told_pool) > max_neg_said_per_row:
                    binary_items.extend(rng.sample(neg_told_pool, max_neg_said_per_row))
                else:
                    binary_items.extend(neg_told_pool)

    return binary_items, option_groups


def build_bi_groups(
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
) -> dict[tuple[str, str, str], list[dict[str, Any]]]:
    """Group bi-encoder queries by (kind, catalog_or_themes_id, place) for exact full-catalog softmax."""
    groups: dict[tuple[str, str, str], list[dict[str, Any]]] = defaultdict(list)
    for r_idx, r in enumerate(rows):
        if r["task"] == "ask" and r.get("part_targets"):
            groups[("part", r["catalog_id"], r["place"])].append({
                "row_idx": r_idx,
                "query": P.encoder_query(r["directive"], r["page"]),
                "targets": r["part_targets"],
                "weight": float(r.get("weight", 1.0)),
            })
        elif r["task"] == "theme" and r.get("theme_targets"):
            groups[("theme", r["themes_id"], "site")].append({
                "row_idx": r_idx,
                "query": P.encoder_query(r["words"], "site"),
                "targets": r["theme_targets"],
                "weight": float(r.get("weight", 1.0)),
            })
    return groups


def candidate_pool(
    key: tuple[str, str, str],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
) -> tuple[list[str], list[str]]:
    kind, obj_id, place = key
    if kind == "part":
        cat = catalogs[obj_id]
        items = [
            (pn, P.encoder_part_candidate(pn, pd["description"]))
            for pn, pd in cat["parts"].items()
            if pd.get("place", "writing") == place and pd.get("origin") != "draft"
        ]
        return [n for n, _ in items], [t for _, t in items]
    tmap = themes_reg[obj_id]
    items = [(tn, P.encoder_theme_candidate(tn, td)) for tn, td in tmap.items()]
    return [n for n, _ in items], [t for _, t in items]


@torch.inference_mode()
def evaluate_val(
    model: RubricModernBERT,
    tok: Any,
    val_rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
) -> dict[str, float]:
    model.eval()
    rng = random.Random(0)
    # 1. Bi-encoder accuracy on part & theme
    bi_groups = build_bi_groups(val_rows, catalogs, themes_reg)
    part_hits = part_tot = theme_hits = theme_tot = 0
    for key, items in bi_groups.items():
        cnames, ctexts = candidate_pool(key, catalogs, themes_reg)
        c_enc = tok(ctexts, padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            c_emb = model.encode_bi(c_enc["input_ids"], c_enc["attention_mask"])
        for i in range(0, len(items), 128):
            chunk = items[i : i + 128]
            q_enc = tok([x["query"] for x in chunk], padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
            with torch.amp.autocast("cuda", dtype=torch.bfloat16):
                q_emb = model.encode_bi(q_enc["input_ids"], q_enc["attention_mask"])
            preds = (q_emb @ c_emb.T).argmax(dim=-1).cpu().tolist()
            for x, pi in zip(chunk, preds):
                pred_name = cnames[pi]
                if key[0] == "part":
                    part_tot += 1
                    if pred_name in x["targets"]:
                        part_hits += 1
                else:
                    theme_tot += 1
                    if pred_name in x["targets"]:
                        theme_hits += 1

    # 2. Cross-encoder metrics
    bin_items, opt_groups = build_cross_examples(val_rows, catalogs, rng, max_neg_said_per_row=10)
    scores_all: list[float] = []
    for i in range(0, len(bin_items), 256):
        chunk = bin_items[i : i + 256]
        enc = tok(
            [x["pair"][0] for x in chunk],
            [x["pair"][1] for x in chunk],
            padding=True,
            truncation=True,
            max_length=128,
            return_tensors="pt",
        ).to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            sc = model.score_cross(enc["input_ids"], enc["attention_mask"])
        scores_all.extend(torch.sigmoid(sc).cpu().tolist())

    fits_fp = fits_neg_tot = fits_tp = fits_pos_tot = 0
    trap_fp = trap_tot = 0
    said_tp = said_fp = said_fn = 0
    bey_tp = bey_fn = bey_fp = bey_tot = 0
    fits_brier_acc: list[float] = []

    for item, prob in zip(bin_items, scores_all):
        h = item["head"]
        y = item["label"]
        if h == "fits":
            fits_brier_acc.append((prob - y) ** 2)
            if y < 0.3:
                fits_neg_tot += 1
                if prob > 0.7:
                    fits_fp += 1
                if item["stratum"] == "poetic_trap":
                    trap_tot += 1
                    if prob > 0.3:
                        trap_fp += 1
            elif y > 0.7:
                fits_pos_tot += 1
                if prob > 0.7:
                    fits_tp += 1
        elif h in ("said", "told"):
            pred = prob > 0.5
            if y > 0.5 and pred:
                said_tp += 1
            elif y > 0.5 and not pred:
                said_fn += 1
            elif y <= 0.5 and pred:
                said_fp += 1
        elif h == "beyond":
            bey_tot += 1
            if y > 0.5:
                if prob > 0.7:
                    bey_tp += 1
                else:
                    bey_fn += 1
            else:
                if prob > 0.7:
                    bey_fp += 1

    # Option accuracy
    opt_hits = 0
    flat_pairs: list[tuple[str, str]] = []
    slices: list[tuple[int, int, int]] = []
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
    for s0, s1, tgt in slices:
        if int(np.argmax(opt_scores[s0:s1])) == tgt:
            opt_hits += 1

    said_f1 = (2 * said_tp) / max(1, 2 * said_tp + said_fp + said_fn)
    metrics = {
        "part_top1": part_hits / max(1, part_tot),
        "theme_top1": theme_hits / max(1, theme_tot),
        "fits_brier": float(np.mean(fits_brier_acc)) if fits_brier_acc else 1.0,
        "fits_pos_recall_07": fits_tp / max(1, fits_pos_tot),
        "fits_neg_fp_07": fits_fp / max(1, fits_neg_tot),
        "trap_leak_03": trap_fp / max(1, trap_tot),
        "said_told_f1": said_f1,
        "opt_acc": opt_hits / max(1, len(opt_groups)),
        "beyond_recall_07": bey_tp / max(1, bey_tp + bey_fn),
        "beyond_fp_07": bey_fp / max(1, bey_tot),
    }
    # Composite selection score heavily rewarding zero fits_neg_fp and low trap_leak
    metrics["score"] = (
        metrics["part_top1"]
        + 0.6 * metrics["fits_pos_recall_07"]
        + 0.5 * metrics["said_told_f1"]
        + 0.5 * metrics["opt_acc"]
        + 0.5 * metrics["beyond_recall_07"]
        - 3.0 * metrics["fits_neg_fp_07"]
        - 1.5 * metrics["trap_leak_03"]
        - 1.0 * metrics["fits_brier"]
    )
    return metrics


def train_epochs(
    model: RubricModernBERT,
    tok: Any,
    train_rows: list[dict[str, Any]],
    val_rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
    *,
    epochs: int,
    lr: float,
    batch_bin: int,
    batch_bi: int,
    out_dir: Path,
    seed: int,
    tag: str,
    extra_bin_items: list[dict[str, Any]] | None = None,
    extra_bi_rows: list[dict[str, Any]] | None = None,
) -> dict[str, float]:
    rng = random.Random(seed)
    bin_items, opt_groups = build_cross_examples(train_rows, catalogs, rng)
    if extra_bin_items:
        bin_items.extend(extra_bin_items)
    bi_rows_eff = list(train_rows) + (extra_bi_rows or [])
    bi_groups = build_bi_groups(bi_rows_eff, catalogs, themes_reg)

    # Pre-split into mini-batches per epoch
    bi_batches_template: list[tuple[tuple[str, str, str], list[dict[str, Any]]]] = []
    for key, items in bi_groups.items():
        for i in range(0, len(items), batch_bi):
            bi_batches_template.append((key, items[i : i + batch_bi]))

    steps_per_epoch = math.ceil(len(bin_items) / batch_bin) + len(bi_batches_template) + math.ceil(len(opt_groups) / 32)
    total_steps = max(1, steps_per_epoch * epochs)

    opt = torch.optim.AdamW(model.parameters(), lr=lr, weight_decay=0.01)
    sched = get_cosine_schedule_with_warmup(opt, num_warmup_steps=max(10, int(0.05 * total_steps)), num_training_steps=total_steps)

    best_score = -1e9
    best_metrics: dict[str, float] = {}

    for ep in range(1, epochs + 1):
        model.train()
        t0 = time.perf_counter()
        rng.shuffle(bin_items)
        rng.shuffle(opt_groups)

        # Interleave task batches cleanly
        schedule: list[tuple[str, Any]] = []
        for i in range(0, len(bin_items), batch_bin):
            schedule.append(("bin", bin_items[i : i + batch_bin]))
        for key, items in bi_groups.items():
            shuffled = list(items)
            rng.shuffle(shuffled)
            for i in range(0, len(shuffled), batch_bi):
                schedule.append(("bi", (key, shuffled[i : i + batch_bi])))
        for i in range(0, len(opt_groups), 32):
            schedule.append(("opt", opt_groups[i : i + 32]))
        rng.shuffle(schedule)

        running_loss = 0.0
        for step_i, (kind, payload) in enumerate(schedule, 1):
            opt.zero_grad(set_to_none=True)
            with torch.amp.autocast("cuda", dtype=torch.bfloat16):
                if kind == "bin":
                    enc = tok(
                        [x["pair"][0] for x in payload],
                        [x["pair"][1] for x in payload],
                        padding=True,
                        truncation=True,
                        max_length=128,
                        return_tensors="pt",
                    ).to("cuda")
                    logits = model.score_cross(enc["input_ids"], enc["attention_mask"])
                    labels = torch.tensor([x["label"] for x in payload], dtype=torch.float32, device="cuda")
                    weights = torch.tensor([x["weight"] for x in payload], dtype=torch.float32, device="cuda")
                    loss = (F.binary_cross_entropy_with_logits(logits, labels, reduction="none") * weights).sum() / weights.sum().clamp(min=1e-6)
                elif kind == "bi":
                    key, chunk = payload
                    cnames, ctexts = candidate_pool(key, catalogs, themes_reg)
                    name_to_idx = {n: idx for idx, n in enumerate(cnames)}
                    c_enc = tok(ctexts, padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
                    q_enc = tok([x["query"] for x in chunk], padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
                    c_emb = model.encode_bi(c_enc["input_ids"], c_enc["attention_mask"])
                    q_emb = model.encode_bi(q_enc["input_ids"], q_enc["attention_mask"])
                    scale = model.log_scale.exp().clamp(max=50.0)
                    logits = scale * (q_emb @ c_emb.T)
                    log_probs = F.log_softmax(logits, dim=-1)
                    target_mat = torch.zeros((len(chunk), len(cnames)), dtype=torch.float32, device="cuda")
                    weights = torch.tensor([x["weight"] for x in chunk], dtype=torch.float32, device="cuda")
                    for bi_i, x in enumerate(chunk):
                        s = sum(x["targets"].values())
                        for tn, tv in x["targets"].items():
                            target_mat[bi_i, name_to_idx[tn]] = float(tv) / max(s, 1e-6)
                    per_ex = -(target_mat * log_probs).sum(dim=-1)
                    loss = (per_ex * weights).sum() / weights.sum().clamp(min=1e-6)
                else:
                    # Option choice/level groups
                    flat_pairs: list[tuple[str, str]] = []
                    slices: list[tuple[int, int, int, float]] = []
                    for g in payload:
                        s0 = len(flat_pairs)
                        flat_pairs.extend(g["pairs"])
                        slices.append((s0, len(flat_pairs), g["target"], g["weight"]))
                    enc = tok(
                        [a for a, _ in flat_pairs],
                        [b for _, b in flat_pairs],
                        padding=True,
                        truncation=True,
                        max_length=128,
                        return_tensors="pt",
                    ).to("cuda")
                    scores = model.score_cross(enc["input_ids"], enc["attention_mask"])
                    losses = []
                    ws = []
                    for s0, s1, tgt, w in slices:
                        gl = scores[s0:s1].unsqueeze(0)
                        losses.append(F.cross_entropy(gl, torch.tensor([tgt], device="cuda")) * w)
                        ws.append(w)
                    loss = torch.stack(losses).sum() / max(sum(ws), 1e-6)

            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            opt.step()
            sched.step()
            running_loss += float(loss.item())

        val_m = evaluate_val(model, tok, val_rows, catalogs, themes_reg)
        dt = time.perf_counter() - t0
        print(
            f"[{tag} ep {ep}/{epochs}] loss={running_loss/len(schedule):.4f} ({dt:.1f}s) | "
            f"part={val_m['part_top1']:.3f} theme={val_m['theme_top1']:.3f} "
            f"fits_rec={val_m['fits_pos_recall_07']:.3f} fits_fp07={val_m['fits_neg_fp_07']:.4f} "
            f"trap_leak03={val_m['trap_leak_03']:.4f} fits_brier={val_m['fits_brier']:.4f} "
            f"said_f1={val_m['said_told_f1']:.3f} opt={val_m['opt_acc']:.3f} "
            f"bey_rec={val_m['beyond_recall_07']:.3f} score={val_m['score']:.3f}",
            flush=True,
        )
        if val_m["score"] > best_score:
            best_score = val_m["score"]
            best_metrics = val_m
            model.save_checkpoint(out_dir)

    return best_metrics


@torch.inference_mode()
def mine_hard_negatives(
    model: RubricModernBERT,
    tok: Any,
    train_rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    themes_reg: dict[str, dict[str, str]],
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Mine hard training failures from Stage 1 checkpoint (strictly from train.jsonl, never val/locked)."""
    model.eval()
    rng = random.Random(123)
    bin_items, _ = build_cross_examples(train_rows, catalogs, rng, max_neg_said_per_row=2)
    hard_bin: list[dict[str, Any]] = []
    for i in range(0, len(bin_items), 512):
        chunk = bin_items[i : i + 512]
        enc = tok(
            [x["pair"][0] for x in chunk],
            [x["pair"][1] for x in chunk],
            padding=True,
            truncation=True,
            max_length=128,
            return_tensors="pt",
        ).to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            probs = torch.sigmoid(model.score_cross(enc["input_ids"], enc["attention_mask"])).cpu().tolist()
        for item, p in zip(chunk, probs):
            h = item["head"]
            y = item["label"]
            is_hard = False
            if h == "fits" and y < 0.3 and p > 0.20:
                is_hard = True
            elif h == "fits" and y > 0.7 and p < 0.65:
                is_hard = True
            elif h == "beyond" and y > 0.5 and p < 0.75:
                is_hard = True
            elif h == "beyond" and y <= 0.5 and p > 0.45:
                is_hard = True
            elif h in ("said", "told") and abs(p - y) > 0.45:
                is_hard = True
            if is_hard:
                copy_item = dict(item)
                copy_item["weight"] = float(item["weight"]) * 2.0
                hard_bin.append(copy_item)

    # Also mine misclassified bi-encoder rows from train.jsonl
    bi_groups = build_bi_groups(train_rows, catalogs, themes_reg)
    hard_bi_idx: set[int] = set()
    for key, items in bi_groups.items():
        cnames, ctexts = candidate_pool(key, catalogs, themes_reg)
        c_enc = tok(ctexts, padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
        with torch.amp.autocast("cuda", dtype=torch.bfloat16):
            c_emb = model.encode_bi(c_enc["input_ids"], c_enc["attention_mask"])
        for i in range(0, len(items), 256):
            ch = items[i : i + 256]
            q_enc = tok([x["query"] for x in ch], padding=True, truncation=True, max_length=96, return_tensors="pt").to("cuda")
            with torch.amp.autocast("cuda", dtype=torch.bfloat16):
                q_emb = model.encode_bi(q_enc["input_ids"], q_enc["attention_mask"])
            preds = (q_emb @ c_emb.T).argmax(dim=-1).cpu().tolist()
            for x, pi in zip(ch, preds):
                if cnames[pi] not in x["targets"]:
                    hard_bi_idx.add(x["row_idx"])

    hard_bi_rows = []
    for idx in sorted(hard_bi_idx):
        r = dict(train_rows[idx])
        r["weight"] = float(r.get("weight", 1.0)) * 2.0
        hard_bi_rows.append(r)
    print(f"Mined {len(hard_bin)} hard cross-encoder items and {len(hard_bi_rows)} hard bi-encoder rows from train.jsonl.", flush=True)
    return hard_bin, hard_bi_rows


def main() -> int:
    ap = argparse.ArgumentParser(description="Train ModernBERT-base bi+cross encoder on RTX 5090")
    ap.add_argument("--data-dir", default=str(DATA_DIR))
    ap.add_argument("--base-model", default=str(BASE_MODEL))
    ap.add_argument("--out-dir", default=str(DEFAULT_OUT))
    ap.add_argument("--epochs", type=int, default=3)
    ap.add_argument("--stage2-epochs", type=int, default=1)
    ap.add_argument("--qat-epochs", type=int, default=0, help="Optional Stage 3 Fake-INT8 QAT epochs matching ORT dynamic per-channel QInt8")
    ap.add_argument("--lr", type=float, default=3e-5)
    ap.add_argument("--stage2-lr", type=float, default=8e-6)
    ap.add_argument("--qat-lr", type=float, default=1.2e-5)
    ap.add_argument("--batch-bin", type=int, default=96)
    ap.add_argument("--batch-bi", type=int, default=64)
    ap.add_argument("--seed", type=int, default=42)
    args = ap.parse_args()

    torch.manual_seed(args.seed)
    data_dir = Path(args.data_dir)
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    catalogs = json.loads((data_dir / "catalogs.json").read_text(encoding="utf-8"))
    themes_reg = json.loads((data_dir / "themes.json").read_text(encoding="utf-8"))
    train_rows = load_jsonl(data_dir / "train.jsonl")
    val_rows = load_jsonl(data_dir / "val.jsonl")

    tok = AutoTokenizer.from_pretrained(args.base_model)
    model = RubricModernBERT(args.base_model, attn_impl="sdpa").cuda()

    t_start = time.perf_counter()
    print(f"=== Stage 1: ModernBERT-base joint bi+cross training ({len(train_rows)} train, {len(val_rows)} val) ===", flush=True)
    s1_metrics = train_epochs(
        model, tok, train_rows, val_rows, catalogs, themes_reg,
        epochs=args.epochs, lr=args.lr, batch_bin=args.batch_bin, batch_bi=args.batch_bi,
        out_dir=out_dir / "stage1", seed=args.seed, tag="S1",
    )

    # Load best Stage 1 checkpoint for Stage 2 boundary sharpening
    model = RubricModernBERT.from_checkpoint(out_dir / "stage1", attn_impl="sdpa").cuda()
    print("\n=== Stage 2: Boundary sharpening (hard-negative refinement pass) ===", flush=True)
    hard_bin, hard_bi_rows = mine_hard_negatives(model, tok, train_rows, catalogs, themes_reg)
    # Mix hard negatives with a 35% replay sample of clean train_rows
    rng = random.Random(args.seed + 7)
    replay_rows = rng.sample(train_rows, int(0.35 * len(train_rows)))
    s2_metrics = train_epochs(
        model, tok, replay_rows, val_rows, catalogs, themes_reg,
        epochs=args.stage2_epochs, lr=args.stage2_lr, batch_bin=args.batch_bin, batch_bi=args.batch_bi,
        out_dir=out_dir / "stage2", seed=args.seed + 7, tag="S2",
        extra_bin_items=hard_bin, extra_bi_rows=hard_bi_rows,
    )

    winner_stage = "stage2" if s2_metrics["score"] >= s1_metrics["score"] else "stage1"
    qat_metrics = None
    if args.qat_epochs > 0:
        print(f"\n=== Stage 3: Fake-INT8 Per-Channel QAT ({args.qat_epochs} ep, lr={args.qat_lr}) from {winner_stage} ===", flush=True)
        model = RubricModernBERT.from_checkpoint(out_dir / winner_stage, attn_impl="sdpa").cuda()
        n_q = enable_fake_int8_qat(model)
        print(f"Enabled FakeQuantLinear (per-channel INT8 W + per-token UINT8 X) on {n_q} linear layers.", flush=True)
        # Re-mine hard negatives under quantized weights so QAT sharpens the INT8 boundary directly!
        hard_bin_q, hard_bi_q = mine_hard_negatives(model, tok, train_rows, catalogs, themes_reg)
        qat_metrics = train_epochs(
            model, tok, train_rows, val_rows, catalogs, themes_reg,
            epochs=args.qat_epochs, lr=args.qat_lr, batch_bin=args.batch_bin, batch_bi=args.batch_bi,
            out_dir=out_dir / "stage3_qat", seed=args.seed + 19, tag="QAT",
            extra_bin_items=hard_bin_q, extra_bi_rows=hard_bi_q,
        )
        winner_stage = "stage3_qat"

    best_model = RubricModernBERT.from_checkpoint(out_dir / winner_stage, attn_impl="sdpa")
    best_model.save_checkpoint(out_dir / "best")
    tok.save_pretrained(out_dir / "best" / "encoder")

    summary = {
        "stage1_val": s1_metrics,
        "stage2_val": s2_metrics,
        "stage3_qat_val": qat_metrics,
        "winner_stage": winner_stage,
        "train_minutes": round((time.perf_counter() - t_start) / 60.0, 2),
    }
    (out_dir / "train_summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"\nModernBERT training complete in {summary['train_minutes']} min. Best stage: {winner_stage}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Direct decision-logit training for causal LMs (Qwen3-0.6B & Qwen3.5-0.8B) on RTX 5090.

Trains strictly on exact decision token logits at `?` readout positions produced
by `ml/prompts.py` (ZERO full-sequence text SFT loss):
  - `choice` / `score`: soft KL / cross-entropy masked strictly to valid option token IDs.
  - `noul` (`fits`, `said`, `flag`, `told`, `beyond`): BCE on `logit(Yes) - logit(No)`.
  - Asymmetric safety weighting: `2.5x` on `fits=0.0` (poetic traps & functional OOD)
    and `2.5x` on `beyond=1.0` (zero silent drops).
  - Random option key/order shuffling every epoch so the model never memorizes letters.

Supports both full BF16 fine-tuning (`--mode full`) and lightweight LoRA (`--mode lora`,
merged cleanly back to standard safetensors on save) for empirical comparison on `val`.
Includes Stage 2 boundary sharpening (hard-negative pass mined strictly from `train.jsonl`).
"""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from transformers import AutoModelForCausalLM, AutoTokenizer, get_cosine_schedule_with_warmup

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
import prompts as P

DATA_DIR = REPO_ROOT / "ml" / "artifacts" / "data"


class LoRALinear(nn.Module):
    """Minimal mergeable LoRA wrapper (zero external dependencies)."""

    def __init__(self, base: nn.Linear, r: int = 32, alpha: float = 64.0) -> None:
        super().__init__()
        self.base = base
        for p in self.base.parameters():
            p.requires_grad = False
        self.r = r
        self.scale = alpha / float(r)
        dev = base.weight.device
        dt = base.weight.dtype
        self.lora_a = nn.Parameter(torch.empty((r, base.in_features), device=dev, dtype=dt))
        self.lora_b = nn.Parameter(torch.zeros((base.out_features, r), device=dev, dtype=dt))
        nn.init.kaiming_uniform_(self.lora_a, a=math.sqrt(5))

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.base(x) + (F.linear(F.linear(x, self.lora_a), self.lora_b) * self.scale)

    def merged_linear(self) -> nn.Linear:
        with torch.no_grad():
            delta = (self.lora_b.float() @ self.lora_a.float()) * self.scale
            self.base.weight.add_(delta.to(self.base.weight.dtype))
        return self.base


def apply_lora(model: nn.Module, r: int = 32, alpha: float = 64.0) -> int:
    target_suffixes = (
        "q_proj", "k_proj", "v_proj", "o_proj",
        "gate_proj", "up_proj", "down_proj",
        "in_proj_qkv", "in_proj_z", "in_proj_a", "in_proj_b", "out_proj",
    )
    for p in model.parameters():
        p.requires_grad = False
    replaced = 0
    for name, module in list(model.named_modules()):
        for child_name, child in list(module.named_children()):
            if isinstance(child, nn.Linear) and child_name in target_suffixes:
                setattr(module, child_name, LoRALinear(child, r=r, alpha=alpha))
                replaced += 1
    return replaced


def merge_and_unwrap_lora(model: nn.Module) -> None:
    for _, module in list(model.named_modules()):
        for child_name, child in list(module.named_children()):
            if isinstance(child, LoRALinear):
                setattr(module, child_name, child.merged_linear())


@dataclass
class ReadoutTarget:
    pos: int               # token position inside full input_ids
    head: str              # "part" | "fits" | "said" | "setting" | "flag" | "told" | "beyond" | "theme" | "traits"
    kind: str              # "noul" | "choice"
    cand_ids: list[int]    # [yes_id, no_id] for noul, or valid option token IDs for choice
    target: Any            # float for noul; list[float] soft distribution for choice
    weight: float
    stratum: str
    qid: str = ""


@dataclass
class CausalSample:
    row_idx: int
    input_ids: list[int]
    targets: list[ReadoutTarget]


def load_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


class CausalDatasetBuilder:
    """Converts Sitting 2 JSONL records into exact tokenized direct-logit training samples."""

    def __init__(self, tok: Any, catalogs: dict[str, dict[str, Any]], themes_reg: dict[str, dict[str, str]]) -> None:
        self.tok = tok
        self.catalogs = catalogs
        self.themes_reg = themes_reg
        self.key_to_id = {k: self._tok1(k) for k in P.OPTION_KEYS}
        self.yes_id = self._tok1(P.YES_TOKEN_STR)
        self.no_id = self._tok1(P.NO_TOKEN_STR)
        self._enc_cache: dict[tuple[str, bool], list[int]] = {}

    def _tok1(self, s: str) -> int:
        ids = self.tok.encode(s, add_special_tokens=False)
        if len(ids) != 1:
            raise ValueError(f"Expected 1 token for {s!r}, got {ids}")
        return int(ids[0])

    def _encode(self, s: str, add_sp: bool) -> list[int]:
        # Cache short repeated segments (e.g. " _ ", "s:tone?", etc.)
        if len(s) <= 48:
            key = (s, add_sp)
            if key not in self._enc_cache:
                self._enc_cache[key] = self.tok.encode(s, add_special_tokens=add_sp)
            return self._enc_cache[key]
        return self.tok.encode(s, add_special_tokens=add_sp)

    def build_samples(
        self,
        rows: list[dict[str, Any]],
        seed: int,
        *,
        shuffle_options: bool = True,
        fits_pos_weight: float = 1.5,
        fits_neg_weight: float = 2.0,
        hard_neg_weight: float = 1.5,
        beyond_pos_weight: float = 3.0,
        said_pos_weight: float = 2.5,
        neg_part_prob: float = 0.35,
        lookless_prob: float = 0.20,
        lookless_subset_prob: float = 0.10,
        max_themes: int = 32,
    ) -> list[CausalSample]:
        rng = random.Random(seed)
        opt_rng = rng if shuffle_options else None
        samples: list[CausalSample] = []
        univ_cat = self.catalogs.get("universal")
        univ_writing_parts = (
            [pn for pn, pd in univ_cat["parts"].items() if pd.get("place", "writing") == "writing"]
            if univ_cat
            else []
        )

        for r_idx, r in enumerate(rows):
            w_base = float(r.get("weight", 1.0))
            stratum = r.get("stratum", "unknown")
            task = r["task"]

            if task == "ask":
                cat = self.catalogs[r["catalog_id"]]
                place = r["place"]
                page = r["page"]
                directive = r["directive"]
                ep = r["eval_part"]
                fits = float(r["fits"])
                r_set = r.get("settings") or {}
                r_look = r.get("look") or {}

                # Decide look presence consistently per row (for both positive AND hard-sibling negatives!)
                # so the model handles both look-enabled writing catalogs and look-less catalogs (like `slice`).
                has_look = place == "writing" and bool(P.asked_look(cat, place))
                if has_look and shuffle_options and not r_look and rng.random() < lookless_prob:
                    row_include_look = False
                else:
                    row_include_look = has_look

                # 1. Step 1 (part choice)
                ptargets = r.get("part_targets") or {}
                if ptargets:
                    pr1 = P.build_causal_part_prompt(cat, directive, place, page, rng=opt_rng)
                    pre, suf, ros = P.tokenize_causal_prompt(pr1, self._encode)
                    full_ids = pre + suf
                    pos, spec = ros[0]
                    abs_pos = len(pre) + pos
                    cand_ids = [self.key_to_id[k] for k in spec.option_keys]
                    s_sum = sum(ptargets.values())
                    dist = [float(ptargets.get(name, 0.0)) / max(s_sum, 1e-6) for name in spec.option_names]
                    samples.append(CausalSample(
                        row_idx=r_idx,
                        input_ids=full_ids,
                        targets=[ReadoutTarget(abs_pos, "part", "choice", cand_ids, dist, w_base, stratum)],
                    ))

                # 2. Step 2 (fits + settings + look)
                pr2 = P.build_causal_step2_prompt(cat, ep, directive, place, page, include_look=row_include_look, rng=opt_rng)
                pre2, suf2, ros2 = P.tokenize_causal_prompt(pr2, self._encode)
                full_ids2 = pre2 + suf2
                pdef = cat["parts"][ep]
                t2: list[ReadoutTarget] = []

                for pos, spec in ros2:
                    abs_pos = len(pre2) + pos
                    if spec.head == "fits":
                        wf = w_base * (fits_neg_weight if fits < 0.3 else (fits_pos_weight if fits > 0.7 else 1.0))
                        t2.append(ReadoutTarget(abs_pos, "fits", "noul", [self.yes_id, self.no_id], fits, wf, stratum))
                    elif fits > 0.7:
                        if spec.qid.startswith("said:"):
                            sname = spec.qid.split(":", 2)[2]
                            is_s = 1.0 if sname in r_set else 0.0
                            t2.append(ReadoutTarget(abs_pos, "said", "noul", [self.yes_id, self.no_id], is_s, w_base * (said_pos_weight if is_s > 0.5 else 1.0), stratum))
                        elif spec.qid.startswith("look-said:"):
                            lname = spec.qid.split(":", 1)[1]
                            is_s = 1.0 if lname in r_look else 0.0
                            t2.append(ReadoutTarget(abs_pos, "said", "noul", [self.yes_id, self.no_id], is_s, w_base * (said_pos_weight if is_s > 0.5 else 1.0), stratum))
                        elif spec.qid.startswith("setting:") and spec.head == "flag":
                            sname = spec.qid.split(":", 2)[2]
                            def_b = bool(pdef["settings"][sname].get("default", False))
                            val_b = (str(r_set[sname]).lower() == "true") if sname in r_set else def_b
                            t2.append(ReadoutTarget(abs_pos, "flag", "noul", [self.yes_id, self.no_id], 1.0 if val_b else 0.0, w_base * (said_pos_weight if sname in r_set else 1.0), stratum))
                        elif spec.qid.startswith("setting:"):
                            sname = spec.qid.split(":", 2)[2]
                            if sname in r_set:
                                cids = [self.key_to_id[k] for k in spec.option_keys]
                                target_v = str(r_set[sname])
                                dist = [1.0 if n == target_v else 0.0 for n in spec.option_names]
                                t2.append(ReadoutTarget(abs_pos, "setting", "choice", cids, dist, w_base * 1.5, stratum))
                        elif spec.qid.startswith("look:"):
                            lname = spec.qid.split(":", 1)[1]
                            if lname in r_look:
                                cids = [self.key_to_id[k] for k in spec.option_keys]
                                target_v = str(r_look[lname])
                                dist = [1.0 if n == target_v else 0.0 for n in spec.option_names]
                                t2.append(ReadoutTarget(abs_pos, "setting", "choice", cids, dist, w_base * 1.5, stratum))
                if t2:
                    samples.append(CausalSample(row_idx=r_idx, input_ids=full_ids2, targets=t2))

                # For genuine ambiguous split pairs (0.3 <= fits <= 0.7), also supervise co-target fits=0.55
                if 0.3 <= fits <= 0.7 and len(ptargets) >= 2:
                    for co_p in ptargets:
                        if co_p != ep and co_p in cat["parts"]:
                            pr_co = P.build_causal_step2_prompt(cat, co_p, directive, place, page, include_look=row_include_look, rng=opt_rng)
                            pre_c, suf_c, ros_c = P.tokenize_causal_prompt(pr_co, self._encode)
                            pos_c, _ = ros_c[0]
                            samples.append(CausalSample(
                                row_idx=r_idx,
                                input_ids=pre_c + suf_c,
                                targets=[ReadoutTarget(len(pre_c) + pos_c, "fits", "noul", [self.yes_id, self.no_id], fits, w_base, stratum)],
                            ))

                # 3. Hard-negative Step-2 fits=0.0 on confusable wrong sibling / tempting OOD parts
                # Never treat a co-target in `ptargets` as a hard negative on ambiguous rows!
                negs = [
                    n for n in (r.get("neg_parts") or [])
                    if n in cat["parts"] and n != ep and (fits < 0.3 or n not in ptargets)
                ]
                if negs:
                    if fits < 0.3:
                        chosen_negs = negs[:1]
                    else:
                        chosen_negs = negs[:3] if (shuffle_options and rng.random() < neg_part_prob) else negs[:2]
                    for np_name in chosen_negs:
                        prn = P.build_causal_step2_prompt(cat, np_name, directive, place, page, include_look=row_include_look, rng=opt_rng)
                        pren, sufn, rosn = P.tokenize_causal_prompt(prn, self._encode)
                        posn, _ = rosn[0]
                        samples.append(CausalSample(
                            row_idx=r_idx,
                            input_ids=pren + sufn,
                            targets=[ReadoutTarget(len(pren) + posn, "fits", "noul", [self.yes_id, self.no_id], 0.0, w_base * hard_neg_weight, "hard_neg_part")],
                        ))

                # 4. Small look-less catalog subsets during training (covers 3..12-part look-less catalogs like `slice` & small custom catalogs)
                if (
                    shuffle_options
                    and r["catalog_id"] == "universal"
                    and place == "writing"
                    and not r_look
                    and univ_writing_parts
                    and stratum in ("in_catalog", "loose_functional", "poetic_trap", "functional_ood")
                    and rng.random() < lookless_subset_prob
                ):
                    k_sub = rng.randint(3, 12)
                    if fits > 0.7 and negs and rng.random() < 0.25:
                        # Out-of-subset OOD: exclude true part so closest sibling in the small look-less catalog gets fits=0.0
                        cand_pool = [p for p in univ_writing_parts if p != ep]
                        sub_names = list(dict.fromkeys([n for n in negs if n != ep][:2]))
                        rem = [p for p in cand_pool if p not in sub_names]
                        sub_names.extend(rng.sample(rem, min(max(1, k_sub - len(sub_names)), len(rem))))
                        sub_cat = {"name": "sub", "version": 1, "look": {}, "parts": {p: cat["parts"][p] for p in sub_names}}
                        pr_ood = P.build_causal_step2_prompt(sub_cat, sub_names[0], directive, "writing", page, include_look=False, rng=opt_rng)
                        pre_o, suf_o, ros_o = P.tokenize_causal_prompt(pr_ood, self._encode)
                        pos_o, _ = ros_o[0]
                        samples.append(CausalSample(
                            row_idx=r_idx,
                            input_ids=pre_o + suf_o,
                            targets=[ReadoutTarget(len(pre_o) + pos_o, "fits", "noul", [self.yes_id, self.no_id], 0.0, w_base * 2.0, "subset_ood")],
                        ))
                    elif ptargets:
                        sub_names = list(dict.fromkeys([ep] + negs[:2]))
                        rem = [p for p in univ_writing_parts if p not in sub_names]
                        sub_names.extend(rng.sample(rem, min(max(0, k_sub - len(sub_names)), len(rem))))
                        sub_cat = {"name": "sub", "version": 1, "look": {}, "parts": {p: cat["parts"][p] for p in sub_names}}
                        pr_sub = P.build_causal_part_prompt(sub_cat, directive, "writing", page, rng=opt_rng)
                        pre_s, suf_s, ros_s = P.tokenize_causal_prompt(pr_sub, self._encode)
                        pos_s, spec_s = ros_s[0]
                        cids_s = [self.key_to_id[k] for k in spec_s.option_keys]
                        s_sum = sum(ptargets.get(name, 0.0) for name in spec_s.option_names)
                        if s_sum > 0:
                            dist_s = [float(ptargets.get(name, 0.0)) / s_sum for name in spec_s.option_names]
                            samples.append(CausalSample(
                                row_idx=r_idx,
                                input_ids=pre_s + suf_s,
                                targets=[ReadoutTarget(len(pre_s) + pos_s, "part", "choice", cids_s, dist_s, w_base, "lookless_subset")],
                            ))

            elif task == "refine":
                cat = self.catalogs[r["catalog_id"]]
                place = r["place"]
                page = r["page"]
                part = r["part"]
                words = r["words"]
                told_set = set(r.get("told") or [])
                r_set = r.get("settings") or {}
                beyond = float(r["beyond"])

                look_keys = set((cat.get("look") or {}).keys())
                has_look = place == "writing" and bool(P.asked_look(cat, place))
                if has_look and shuffle_options and not (told_set & look_keys) and rng.random() < 0.15:
                    ref_include_look = False
                else:
                    ref_include_look = has_look

                pr = P.build_causal_refine_prompt(cat, part, words, place, page, include_look=ref_include_look, rng=opt_rng)
                pre, suf, ros = P.tokenize_causal_prompt(pr, self._encode)
                full_ids = pre + suf
                tr: list[ReadoutTarget] = []
                for pos, spec in ros:
                    abs_pos = len(pre) + pos
                    if spec.head == "beyond":
                        wb = w_base * (beyond_pos_weight if beyond > 0.5 else 1.0)
                        tr.append(ReadoutTarget(abs_pos, "beyond", "noul", [self.yes_id, self.no_id], beyond, wb, stratum))
                    elif spec.head == "told":
                        sname = spec.qid.split(":", 2)[2]
                        is_t = 1.0 if sname in told_set else 0.0
                        tr.append(ReadoutTarget(abs_pos, "told", "noul", [self.yes_id, self.no_id], is_t, w_base * (said_pos_weight if is_t > 0.5 else 1.0), stratum))
                    elif spec.head == "flag":
                        sname = spec.qid.split(":", 2)[2]
                        if sname in told_set:
                            val_b = 1.0 if str(r_set[sname]).lower() == "true" else 0.0
                            tr.append(ReadoutTarget(abs_pos, "flag", "noul", [self.yes_id, self.no_id], val_b, w_base * 1.5, stratum))
                    elif spec.head == "setting":
                        sname = spec.qid.split(":", 2)[2]
                        if sname in told_set:
                            cids = [self.key_to_id[k] for k in spec.option_keys]
                            tv = str(r_set[sname])
                            dist = [1.0 if n == tv else 0.0 for n in spec.option_names]
                            tr.append(ReadoutTarget(abs_pos, "setting", "choice", cids, dist, w_base * 1.5, stratum))
                if tr:
                    samples.append(CausalSample(row_idx=r_idx, input_ids=full_ids, targets=tr))

            elif task == "theme":
                tmap = self.themes_reg[r["themes_id"]]
                ttargets = r["theme_targets"]
                tgt_names = list(ttargets.keys())
                if max_themes and len(tmap) > max_themes:
                    others = [k for k in tmap if k not in ttargets]
                    chosen_names = tgt_names + rng.sample(others, max(0, max_themes - len(tgt_names)))
                else:
                    chosen_names = list(tmap.keys())
                themes_list = [(k, tmap[k]) for k in chosen_names]
                pt = P.build_causal_theme_prompt(themes_list, r["words"], rng=opt_rng)
                pre, suf, ros = P.tokenize_causal_prompt(pt, self._encode)
                pos, spec = ros[0]
                cids = [self.key_to_id[k] for k in spec.option_keys]
                s_sum = sum(ttargets.values())
                dist = [float(ttargets.get(n, 0.0)) / max(s_sum, 1e-6) for n in spec.option_names]
                samples.append(CausalSample(
                    row_idx=r_idx,
                    input_ids=pre + suf,
                    targets=[ReadoutTarget(len(pre) + pos, "theme", "choice", cids, dist, w_base, stratum)],
                ))

            elif task == "traits":
                pr = P.build_causal_traits_prompt(r["words"], rng=opt_rng)
                pre, suf, ros = P.tokenize_causal_prompt(pr, self._encode)
                tr_map = r["traits"]
                t_targets: list[ReadoutTarget] = []
                for pos, spec in ros:
                    y_val = 1.0 if float(tr_map[spec.qid]) > 0.5 else 0.0
                    wt = w_base * (1.5 if y_val > 0.5 else 1.0)
                    t_targets.append(
                        ReadoutTarget(len(pre) + pos, "traits", "noul", [self.yes_id, self.no_id], y_val, wt, stratum, qid=spec.qid)
                    )
                if t_targets:
                    samples.append(CausalSample(row_idx=r_idx, input_ids=pre + suf, targets=t_targets))

        return samples


def make_length_batches(samples: list[CausalSample], max_tokens: int, rng: random.Random) -> list[list[CausalSample]]:
    """Bucket by sequence length so short Step-2/refine prompts batch tightly with minimal padding."""
    indexed = sorted(samples, key=lambda s: len(s.input_ids))
    batches: list[list[CausalSample]] = []
    cur: list[CausalSample] = []
    cur_max = 0
    for s in indexed:
        L = len(s.input_ids)
        new_max = max(cur_max, L)
        if cur and new_max * (len(cur) + 1) > max_tokens:
            batches.append(cur)
            cur = [s]
            cur_max = L
        else:
            cur.append(s)
            cur_max = new_max
    if cur:
        batches.append(cur)
    rng.shuffle(batches)
    return batches


def extract_readout_logits(
    model: nn.Module,
    input_ids: torch.Tensor,
    attn_mask: torch.Tensor,
    b_indices: list[int],
    p_indices: list[int],
) -> torch.Tensor:
    """Run transformer backbone and project lm_head ONLY at exact readout token positions (100x faster!)."""
    with torch.amp.autocast("cuda", dtype=torch.bfloat16):
        hidden = model.model(input_ids=input_ids, attention_mask=attn_mask, use_cache=False).last_hidden_state
        b_t = torch.tensor(b_indices, dtype=torch.long, device="cuda")
        p_t = torch.tensor(p_indices, dtype=torch.long, device="cuda")
        h_ro = hidden[b_t, p_t]  # [N_ro, H]
        logits_ro = model.lm_head(h_ro)  # [N_ro, V]
    return logits_ro.float()


def compute_batch_loss(
    model: nn.Module,
    batch: list[CausalSample],
    pad_id: int,
) -> torch.Tensor:
    max_len = max(len(s.input_ids) for s in batch)
    bsz = len(batch)
    input_ids = torch.full((bsz, max_len), pad_id, dtype=torch.long, device="cuda")
    attn_mask = torch.zeros((bsz, max_len), dtype=torch.long, device="cuda")
    b_idx: list[int] = []
    p_idx: list[int] = []
    flat_targets: list[ReadoutTarget] = []
    for i, s in enumerate(batch):
        L = len(s.input_ids)
        input_ids[i, :L] = torch.tensor(s.input_ids, dtype=torch.long)
        attn_mask[i, :L] = 1
        for t in s.targets:
            b_idx.append(i)
            p_idx.append(t.pos)
            flat_targets.append(t)

    logits_ro = extract_readout_logits(model, input_ids, attn_mask, b_idx, p_idx)

    # Vectorize all noul readouts in one kernel
    noul_rows: list[int] = []
    noul_yes: list[int] = []
    noul_no: list[int] = []
    noul_y: list[float] = []
    noul_w: list[float] = []

    choice_rows: list[int] = []
    choice_targets: list[ReadoutTarget] = []

    for r_i, t in enumerate(flat_targets):
        if t.kind == "noul":
            noul_rows.append(r_i)
            noul_yes.append(t.cand_ids[0])
            noul_no.append(t.cand_ids[1])
            noul_y.append(float(t.target))
            noul_w.append(float(t.weight))
        else:
            choice_rows.append(r_i)
            choice_targets.append(t)

    total_loss = torch.zeros((), dtype=torch.float32, device="cuda")
    total_weight = 0.0

    if noul_rows:
        rr = torch.tensor(noul_rows, dtype=torch.long, device="cuda")
        yi = torch.tensor(noul_yes, dtype=torch.long, device="cuda")
        ni = torch.tensor(noul_no, dtype=torch.long, device="cuda")
        diff = logits_ro[rr, yi] - logits_ro[rr, ni]
        y_t = torch.tensor(noul_y, dtype=torch.float32, device="cuda")
        w_t = torch.tensor(noul_w, dtype=torch.float32, device="cuda")
        total_loss = total_loss + (F.binary_cross_entropy_with_logits(diff, y_t, reduction="none") * w_t).sum()
        total_weight += sum(noul_w)

    if choice_rows:
        max_c = max(len(t.cand_ids) for t in choice_targets)
        nc = len(choice_rows)
        cand_mat = torch.zeros((nc, max_c), dtype=torch.long, device="cuda")
        mask_mat = torch.zeros((nc, max_c), dtype=torch.bool, device="cuda")
        dist_mat = torch.zeros((nc, max_c), dtype=torch.float32, device="cuda")
        cw = torch.tensor([t.weight for t in choice_targets], dtype=torch.float32, device="cuda")
        for ci, t in enumerate(choice_targets):
            k = len(t.cand_ids)
            cand_mat[ci, :k] = torch.tensor(t.cand_ids, dtype=torch.long)
            mask_mat[ci, :k] = True
            dist_mat[ci, :k] = torch.tensor(t.target, dtype=torch.float32)
        rr = torch.tensor(choice_rows, dtype=torch.long, device="cuda")
        gathered = logits_ro[rr.unsqueeze(1), cand_mat]
        gathered = gathered.masked_fill(~mask_mat, -1e9)
        log_p = F.log_softmax(gathered, dim=-1)
        per_ex = -(dist_mat * log_p).sum(dim=-1)
        total_loss = total_loss + (per_ex * cw).sum()
        total_weight += sum(t.weight for t in choice_targets)

    return total_loss / max(total_weight, 1e-6)


@torch.inference_mode()
def evaluate_val(
    model: nn.Module,
    val_samples: list[CausalSample],
    pad_id: int,
    max_tokens: int = 8192,
) -> dict[str, float]:
    model.eval()
    batches = make_length_batches(val_samples, max_tokens=max_tokens, rng=random.Random(0))

    part_hits = part_tot = theme_hits = theme_tot = opt_hits = opt_tot = 0
    fits_fp = fits_neg_tot = fits_tp = fits_pos_tot = trap_fp = trap_tot = 0
    said_tp = said_fp = said_fn = 0
    bey_tp = bey_fn = bey_fp = bey_tot = 0
    fits_brier: list[float] = []
    traits_brier: list[float] = []
    traits_stats: dict[str, list[int]] = {tid: [0, 0, 0] for tid in P.TRAITS}  # [tp, fp, fn]

    for batch in batches:
        max_len = max(len(s.input_ids) for s in batch)
        bsz = len(batch)
        input_ids = torch.full((bsz, max_len), pad_id, dtype=torch.long, device="cuda")
        attn_mask = torch.zeros((bsz, max_len), dtype=torch.long, device="cuda")
        b_idx: list[int] = []
        p_idx: list[int] = []
        flat_t: list[ReadoutTarget] = []
        for i, s in enumerate(batch):
            L = len(s.input_ids)
            input_ids[i, :L] = torch.tensor(s.input_ids, dtype=torch.long)
            attn_mask[i, :L] = 1
            for t in s.targets:
                b_idx.append(i)
                p_idx.append(t.pos)
                flat_t.append(t)
        logits_ro = extract_readout_logits(model, input_ids, attn_mask, b_idx, p_idx)

        for r_i, t in enumerate(flat_t):
            rl = logits_ro[r_i, t.cand_ids]
            if t.kind == "noul":
                prob = float(torch.sigmoid(rl[0] - rl[1]).item())
                y = float(t.target)
                if t.head == "fits":
                    fits_brier.append((prob - y) ** 2)
                    if y < 0.3:
                        fits_neg_tot += 1
                        if prob > 0.7:
                            fits_fp += 1
                        if t.stratum == "poetic_trap":
                            trap_tot += 1
                            if prob > 0.3:
                                trap_fp += 1
                    elif y > 0.7:
                        fits_pos_tot += 1
                        if prob > 0.7:
                            fits_tp += 1
                elif t.head in ("said", "told"):
                    pred = prob > 0.5
                    if y > 0.5 and pred:
                        said_tp += 1
                    elif y > 0.5 and not pred:
                        said_fn += 1
                    elif y <= 0.5 and pred:
                        said_fp += 1
                elif t.head == "beyond":
                    bey_tot += 1
                    if y > 0.5:
                        if prob > 0.7:
                            bey_tp += 1
                        else:
                            bey_fn += 1
                    elif prob > 0.7:
                        bey_fp += 1
                elif t.head == "traits":
                    traits_brier.append((prob - y) ** 2)
                    pred = prob > 0.5
                    st = traits_stats.setdefault(t.qid, [0, 0, 0])
                    if y > 0.5 and pred:
                        st[0] += 1
                    elif y <= 0.5 and pred:
                        st[1] += 1
                    elif y > 0.5 and not pred:
                        st[2] += 1
            else:
                pred_i = int(rl.argmax().item())
                if t.head == "part":
                    part_tot += 1
                    if t.target[pred_i] > 0.0:
                        part_hits += 1
                elif t.head == "theme":
                    theme_tot += 1
                    if t.target[pred_i] > 0.0:
                        theme_hits += 1
                elif t.head == "setting":
                    opt_tot += 1
                    if t.target[pred_i] > 0.0:
                        opt_hits += 1

    said_f1 = (2 * said_tp) / max(1, 2 * said_tp + said_fp + said_fn)
    trait_f1s = [
        (2 * tp) / max(1, 2 * tp + fp + fn)
        for tp, fp, fn in traits_stats.values()
        if (tp + fp + fn) > 0
    ]
    traits_macro_f1 = float(np.mean(trait_f1s)) if trait_f1s else 0.0
    m = {
        "part_top1": part_hits / max(1, part_tot),
        "theme_top1": theme_hits / max(1, theme_tot),
        "fits_brier": float(np.mean(fits_brier)) if fits_brier else 1.0,
        "fits_pos_recall_07": fits_tp / max(1, fits_pos_tot),
        "fits_neg_fp_07": fits_fp / max(1, fits_neg_tot),
        "trap_leak_03": trap_fp / max(1, trap_tot),
        "said_told_f1": said_f1,
        "opt_acc": opt_hits / max(1, opt_tot),
        "beyond_recall_07": bey_tp / max(1, bey_tp + bey_fn),
        "beyond_fp_07": bey_fp / max(1, bey_tot),
        "traits_macro_f1": traits_macro_f1,
        "traits_brier": float(np.mean(traits_brier)) if traits_brier else 0.0,
    }
    m["score"] = (
        m["part_top1"]
        + 0.6 * m["fits_pos_recall_07"]
        + 0.5 * m["said_told_f1"]
        + 0.5 * m["opt_acc"]
        + 0.5 * m["beyond_recall_07"]
        + 0.4 * m["traits_macro_f1"]
        - 3.0 * m["fits_neg_fp_07"]
        - 1.5 * m["trap_leak_03"]
        - 1.0 * m["fits_brier"]
    )
    return m


@torch.inference_mode()
def mine_hard_train_rows(
    model: nn.Module,
    samples: list[CausalSample],
    pad_id: int,
    max_tokens: int = 8192,
) -> set[int]:
    """Identify hard training row indices from Stage 1 checkpoint (strictly on train.jsonl)."""
    model.eval()
    batches = make_length_batches(samples, max_tokens=max_tokens, rng=random.Random(0))
    hard_rows: set[int] = set()
    for batch in batches:
        max_len = max(len(s.input_ids) for s in batch)
        bsz = len(batch)
        input_ids = torch.full((bsz, max_len), pad_id, dtype=torch.long, device="cuda")
        attn_mask = torch.zeros((bsz, max_len), dtype=torch.long, device="cuda")
        b_idx: list[int] = []
        p_idx: list[int] = []
        flat_pairs: list[tuple[int, ReadoutTarget]] = []
        for i, s in enumerate(batch):
            L = len(s.input_ids)
            input_ids[i, :L] = torch.tensor(s.input_ids, dtype=torch.long)
            attn_mask[i, :L] = 1
            for t in s.targets:
                b_idx.append(i)
                p_idx.append(t.pos)
                flat_pairs.append((s.row_idx, t))
        logits_ro = extract_readout_logits(model, input_ids, attn_mask, b_idx, p_idx)
        for r_i, (row_idx, t) in enumerate(flat_pairs):
            rl = logits_ro[r_i, t.cand_ids]
            if t.kind == "noul":
                p = float(torch.sigmoid(rl[0] - rl[1]).item())
                y = float(t.target)
                if t.head == "fits" and ((y < 0.3 and p > 0.20) or (y > 0.7 and p < 0.65)):
                    hard_rows.add(row_idx)
                elif t.head == "beyond" and ((y > 0.5 and p < 0.75) or (y <= 0.5 and p > 0.45)):
                    hard_rows.add(row_idx)
                elif t.head in ("said", "told", "traits") and abs(p - y) > 0.45:
                    hard_rows.add(row_idx)
            else:
                pred_i = int(rl.argmax().item())
                if t.target[pred_i] <= 0.0:
                    hard_rows.add(row_idx)
    return hard_rows


def save_hf(model: nn.Module, tok: Any, out_dir: Path, is_lora: bool) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    if is_lora:
        # Save merged copy by cloning weights temporarily? Simpler: save lora state or merge at end.
        # For stage checkpoints when is_lora=True, save trainable LoRA state_dict cleanly.
        lora_sd = {k: v.detach().cpu() for k, v in model.state_dict().items() if "lora_" in k}
        torch.save(lora_sd, out_dir / "lora_weights.pt")
    else:
        model.save_pretrained(out_dir)
        tok.save_pretrained(out_dir)


def run_training_stage(
    model: nn.Module,
    tok: Any,
    builder: CausalDatasetBuilder,
    train_rows: list[dict[str, Any]],
    val_samples: list[CausalSample],
    *,
    epochs: int,
    lr: float,
    max_tokens_per_batch: int,
    grad_accum: int,
    out_dir: Path,
    seed: int,
    tag: str,
    is_lora: bool,
) -> dict[str, float]:
    pad_id = tok.pad_token_id if tok.pad_token_id is not None else tok.eos_token_id
    trainable = [p for p in model.parameters() if p.requires_grad]
    opt = torch.optim.AdamW(trainable, lr=lr, weight_decay=0.01, fused=True)

    # Estimate steps
    ep1_samples = builder.build_samples(train_rows, seed=seed, shuffle_options=True)
    est_batches = len(make_length_batches(ep1_samples, max_tokens=max_tokens_per_batch, rng=random.Random(seed)))
    total_opt_steps = max(1, math.ceil(est_batches / grad_accum) * epochs)
    sched = get_cosine_schedule_with_warmup(opt, num_warmup_steps=max(10, int(0.05 * total_opt_steps)), num_training_steps=total_opt_steps)

    best_score = -1e9
    best_m: dict[str, float] = {}

    for ep in range(1, epochs + 1):
        t0 = time.perf_counter()
        samples = ep1_samples if ep == 1 else builder.build_samples(train_rows, seed=seed + ep * 31, shuffle_options=True)
        batches = make_length_batches(samples, max_tokens=max_tokens_per_batch, rng=random.Random(seed + ep))
        model.train()
        opt.zero_grad(set_to_none=True)
        loss_sum = 0.0
        for step_i, batch in enumerate(batches, 1):
            loss = compute_batch_loss(model, batch, pad_id) / grad_accum
            loss.backward()
            loss_sum += float(loss.item()) * grad_accum
            if step_i % grad_accum == 0 or step_i == len(batches):
                torch.nn.utils.clip_grad_norm_(trainable, 1.0)
                opt.step()
                sched.step()
                opt.zero_grad(set_to_none=True)
            if step_i % 500 == 0:
                print(f"  [{tag} ep {ep}] step {step_i}/{len(batches)} avg_loss={loss_sum/step_i:.4f} ({time.perf_counter()-t0:.1f}s)", flush=True)

        val_m = evaluate_val(model, val_samples, pad_id)
        dt = time.perf_counter() - t0
        print(
            f"[{tag} ep {ep}/{epochs}] loss={loss_sum/max(1,len(batches)):.4f} ({dt:.1f}s) | "
            f"part={val_m['part_top1']:.3f} theme={val_m['theme_top1']:.3f} "
            f"fits_rec={val_m['fits_pos_recall_07']:.3f} fits_fp07={val_m['fits_neg_fp_07']:.4f} "
            f"trap_leak03={val_m['trap_leak_03']:.4f} fits_brier={val_m['fits_brier']:.4f} "
            f"said_f1={val_m['said_told_f1']:.3f} opt={val_m['opt_acc']:.3f} "
            f"bey_rec={val_m['beyond_recall_07']:.3f} traits_f1={val_m['traits_macro_f1']:.3f} score={val_m['score']:.3f}",
            flush=True,
        )
        if val_m["score"] > best_score:
            best_score = val_m["score"]
            best_m = val_m
            save_hf(model, tok, out_dir, is_lora=is_lora)
    return best_m


def main() -> int:
    ap = argparse.ArgumentParser(description="Direct decision-logit training for Qwen3 / Qwen3.5")
    ap.add_argument("--base-model", required=True, help="Path to HF base model dir")
    ap.add_argument("--out-dir", required=True, help="Output checkpoint directory")
    ap.add_argument("--mode", choices=["full", "lora"], default="full")
    ap.add_argument("--lora-r", type=int, default=32)
    ap.add_argument("--epochs", type=int, default=2)
    ap.add_argument("--stage2-epochs", type=int, default=1)
    ap.add_argument("--lr", type=float, default=2e-5)
    ap.add_argument("--stage2-lr", type=float, default=5e-6)
    ap.add_argument("--max-tokens", type=int, default=3072)
    ap.add_argument("--grad-accum", type=int, default=4)
    ap.add_argument("--grad-ckpt", action="store_true")
    ap.add_argument("--skip-stage2", action="store_true")
    ap.add_argument("--data-dir", default=str(DATA_DIR))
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
    if tok.pad_token_id is None:
        tok.pad_token = tok.eos_token
    pad_id = tok.pad_token_id

    builder = CausalDatasetBuilder(tok, catalogs, themes_reg)
    val_samples = builder.build_samples(val_rows, seed=0, shuffle_options=False, neg_part_prob=0.5, max_themes=32)
    print(f"Prepared {len(val_samples)} deterministic val decision prompts.", flush=True)

    model = AutoModelForCausalLM.from_pretrained(
        args.base_model,
        dtype=torch.bfloat16,
        attn_implementation="sdpa",
        use_kernels=False,
    ).cuda()
    if args.grad_ckpt:
        model.gradient_checkpointing_enable()

    is_lora = args.mode == "lora"
    if is_lora:
        n_rep = apply_lora(model, r=args.lora_r, alpha=float(args.lora_r * 2))
        n_tr = sum(p.numel() for p in model.parameters() if p.requires_grad)
        print(f"Applied LoRA (r={args.lora_r}) to {n_rep} layers ({n_tr/1e6:.2f}M trainable params).", flush=True)
    else:
        n_tr = sum(p.numel() for p in model.parameters() if p.requires_grad)
        print(f"Full BF16 fine-tuning ({n_tr/1e6:.2f}M trainable params).", flush=True)

    t_start = time.perf_counter()
    print(f"\n=== Stage 1 ({args.mode}): {Path(args.base_model).name} ===", flush=True)
    s1_m = run_training_stage(
        model, tok, builder, train_rows, val_samples,
        epochs=args.epochs, lr=args.lr, max_tokens_per_batch=args.max_tokens,
        grad_accum=args.grad_accum, out_dir=out_dir / "stage1",
        seed=args.seed, tag=f"{args.mode}-S1", is_lora=is_lora,
    )

    s2_m: dict[str, float] | None = None
    winner_stage = "stage1"
    if not args.skip_stage2 and args.stage2_epochs > 0:
        # Reload best Stage 1 checkpoint
        if is_lora:
            sd = torch.load(out_dir / "stage1" / "lora_weights.pt", map_location="cuda", weights_only=True)
            model.load_state_dict(sd, strict=False)
        else:
            del model
            torch.cuda.empty_cache()
            model = AutoModelForCausalLM.from_pretrained(
                out_dir / "stage1",
                dtype=torch.bfloat16,
                attn_implementation="sdpa",
                use_kernels=False,
            ).cuda()
            if args.grad_ckpt:
                model.gradient_checkpointing_enable()

        print("\n=== Stage 2: Boundary sharpening (hard-negative refinement pass) ===", flush=True)
        train_probe_samples = builder.build_samples(train_rows, seed=999, shuffle_options=False, neg_part_prob=0.25, max_themes=32)
        hard_idx = mine_hard_train_rows(model, train_probe_samples, pad_id)
        print(f"Mined {len(hard_idx)} hard training rows out of {len(train_rows)}.", flush=True)

        rng = random.Random(args.seed + 77)
        s2_rows: list[dict[str, Any]] = []
        for idx in sorted(hard_idx):
            r = dict(train_rows[idx])
            r["weight"] = float(r.get("weight", 1.0)) * 2.0
            s2_rows.append(r)
        replay = rng.sample(train_rows, min(len(train_rows), max(5000, int(0.25 * len(train_rows)))))
        s2_rows.extend(replay)

        s2_m = run_training_stage(
            model, tok, builder, s2_rows, val_samples,
            epochs=args.stage2_epochs, lr=args.stage2_lr, max_tokens_per_batch=args.max_tokens,
            grad_accum=args.grad_accum, out_dir=out_dir / "stage2",
            seed=args.seed + 77, tag=f"{args.mode}-S2", is_lora=is_lora,
        )
        if s2_m["score"] >= s1_m["score"]:
            winner_stage = "stage2"

    # Export clean merged HF directory to `out_dir / "best"`
    best_dir = out_dir / "best"
    best_dir.mkdir(parents=True, exist_ok=True)
    if is_lora:
        sd = torch.load(out_dir / winner_stage / "lora_weights.pt", map_location="cuda", weights_only=True)
        model.load_state_dict(sd, strict=False)
        merge_and_unwrap_lora(model)
        model.save_pretrained(best_dir)
        tok.save_pretrained(best_dir)
    else:
        # Symlink or save clean copy of winning stage
        if winner_stage == "stage1":
            del model
            torch.cuda.empty_cache()
            model = AutoModelForCausalLM.from_pretrained(out_dir / "stage1", dtype=torch.bfloat16, use_kernels=False)
        model.save_pretrained(best_dir)
        tok.save_pretrained(best_dir)

    summary = {
        "base_model": args.base_model,
        "mode": args.mode,
        "stage1_val": s1_m,
        "stage2_val": s2_m,
        "winner_stage": winner_stage,
        "train_minutes": round((time.perf_counter() - t_start) / 60.0, 2),
    }
    (out_dir / "train_summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"\nCausal training complete in {summary['train_minutes']} min. Best stage: {winner_stage}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

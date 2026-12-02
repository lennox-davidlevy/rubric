#!/usr/bin/env python3
"""Sitting 1 CPU latency physics & zero-shot dev-set benchmark.

Measures honest CPU-only (`CUDA_VISIBLE_DEVICES=""`, `n_gpu_layers=0`,
`CPUExecutionProvider`) 2-step `ask` latency at 4, 8, and 16 threads, disk size,
peak worker RSS, and zero-shot baseline accuracy on `probe/universal.yaml`
(dev set ONLY — never touches the locked eval vault) for:

  1. Qwen/Qwen3-0.6B (Q4_K_M GGUF, pinned catalog prefix + 1-step logit readout)
  2. Qwen/Qwen3.5-0.8B (Q4_K_M GGUF, hybrid prefix reuse + 1-step logit readout)
  3. answerdotai/ModernBERT-base (INT8 ONNX, cached bi-encoder + batched cross-encoder)

Also measures single-pass multi-readout Step-2 physics for the causal LMs (the
exact Sitting-3 trained architecture) alongside the zero-shot branched Step-2
path so the 150 ms 4-thread physics gate is judged with full clarity.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import resource
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np

REPO_ROOT = Path(__file__).resolve().parent.parent
ARTIFACTS = REPO_ROOT / "ml" / "artifacts"
LLAMA_WORKER = ARTIFACTS / "llama_worker"
DEFAULT_DEV_SUITE = REPO_ROOT / "probe" / "universal.yaml"
DEFAULT_CATALOG = REPO_ROOT / "catalogs" / "universal" / "catalog.yaml"

OPTION_KEYS = (
    [chr(c) for c in range(ord("A"), ord("Z") + 1)]
    + [chr(c) for c in range(ord("a"), ord("z") + 1)]
    + [str(d) for d in range(10)]
)


def softmax(logits: list[float], temp: float = 1.0) -> list[float]:
    arr = np.asarray(logits, dtype=np.float64) / max(temp, 1e-6)
    arr = arr - np.max(arr)
    ex = np.exp(arr)
    return (ex / np.sum(ex)).tolist()


def sigmoid_pair(yes_logit: float, no_logit: float, temp: float = 1.0) -> float:
    diff = (yes_logit - no_logit) / max(temp, 1e-6)
    diff = max(-40.0, min(40.0, diff))
    return 1.0 / (1.0 + math.exp(-diff))


def pct_stats(xs: list[float]) -> dict[str, float]:
    if not xs:
        return {"median": 0.0, "p90": 0.0, "p95": 0.0, "max": 0.0}
    arr = np.sort(np.asarray(xs, dtype=np.float64))
    return {
        "median": round(float(np.percentile(arr, 50)), 2),
        "p90": round(float(np.percentile(arr, 90)), 2),
        "p95": round(float(np.percentile(arr, 95)), 2),
        "max": round(float(arr[-1]), 2),
    }


def cpu_only_env(threads: int) -> dict[str, str]:
    env = os.environ.copy()
    env["CUDA_VISIBLE_DEVICES"] = ""
    env["OMP_NUM_THREADS"] = str(threads)
    env["OPENBLAS_NUM_THREADS"] = str(threads)
    env["MKL_NUM_THREADS"] = str(threads)
    env["NUMEXPR_NUM_THREADS"] = str(threads)
    return env


# ── Causal LM provider (Qwen3-0.6B / Qwen3.5-0.8B via llama_worker) ─────────


class LlamaDecisionProvider:
    """CPU-only 2-step causal LM provider with pinned catalog prefix + 1-step logit readout."""

    def __init__(self, name: str, gguf_path: Path, threads: int, n_ctx: int = 2048, n_seq_max: int = 12) -> None:
        self.name = name
        self.gguf_path = gguf_path
        self.threads = threads
        self.n_ctx = n_ctx
        self.n_seq_max = n_seq_max
        self._proc = subprocess.Popen(
            [str(LLAMA_WORKER), str(gguf_path), str(threads), str(n_ctx), str(n_seq_max)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=cpu_only_env(threads),
            bufsize=1,
        )
        ready = json.loads(self._proc.stdout.readline())
        if not ready.get("ok"):
            raise RuntimeError(f"llama_worker failed to start: {ready}")

        # Verify single-token ids for option keys + Yes/No
        self.key_ids = [self._tok1(k) for k in OPTION_KEYS]
        self.yes_id = self._tok1("Yes")
        self.no_id = self._tok1("No")

        self._pinned: dict[tuple[str, str], dict[str, Any]] = {}
        self.step1_ms: list[float] = []
        self.step2_ms: list[float] = []
        self.total_ms: list[float] = []
        self.prefix_prefill_ms: dict[str, float] = {}
        self.prefix_tokens: dict[str, int] = {}

    def _send(self, payload: dict[str, Any]) -> dict[str, Any]:
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._proc.stdin.write(json.dumps(payload) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"llama_worker crashed: {err}")
        resp = json.loads(line)
        if not resp.get("ok"):
            raise RuntimeError(f"llama_worker error: {resp.get('error')}")
        return resp

    def _tok1(self, text: str) -> int:
        toks = self._send({"cmd": "tokenize", "text": text, "add_special": False})["tokens"]
        if len(toks) != 1:
            raise ValueError(f"Expected 1 token for {text!r}, got {toks}")
        return int(toks[0])

    def peak_rss_mib(self) -> float:
        return float(self._send({"cmd": "rss"})["peak_rss_mib"])

    def close(self) -> None:
        if self._proc.poll() is None:
            try:
                self._send({"cmd": "quit"})
            except Exception:
                pass
            try:
                self._proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self._proc.terminate()
                self._proc.wait(timeout=3)

    def _ensure_pinned(self, catalog: dict[str, Any], cat_id: str, place: str) -> dict[str, Any]:
        cache_key = (cat_id, place)
        if cache_key in self._pinned:
            return self._pinned[cache_key]

        slot = 0 if place == "writing" else 1
        place_parts = [
            (pname, pdef["description"])
            for pname, pdef in catalog["parts"].items()
            if pdef.get("place", "writing") == place and pdef.get("origin") != "draft"
        ]
        if len(place_parts) > len(OPTION_KEYS):
            raise ValueError(f"Catalog has {len(place_parts)} parts > {len(OPTION_KEYS)} option keys")

        lines = [
            "<|im_start|>system\nYou pick the single best web page part matching a writer's directive. Reply with ONLY the single option key.<|im_end|>\n"
            "<|im_start|>user\nCatalog parts:\n"
        ]
        part_names: list[str] = []
        cand_ids: list[int] = []
        for idx, (pname, desc) in enumerate(place_parts):
            key = OPTION_KEYS[idx]
            lines.append(f"{key}: {pname} - {desc}\n")
            part_names.append(pname)
            cand_ids.append(self.key_ids[idx])

        prefix_text = "".join(lines)
        resp = self._send({"cmd": "pin_prefix", "slot": slot, "text": prefix_text, "add_special": False})
        info = {
            "slot": slot,
            "n_tokens": int(resp["n_tokens"]),
            "part_names": part_names,
            "cand_ids": cand_ids,
        }
        self._pinned[cache_key] = info
        self.prefix_prefill_ms[place] = round(float(resp["ms"]), 2)
        self.prefix_tokens[place] = int(resp["n_tokens"])
        return info

    def ask(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        directive: str,
        place: str,
        page: str,
        bridge: Any,
    ) -> tuple[dict[str, Any], float]:
        pin = self._ensure_pinned(catalog, cat_id, place)

        # ── Step 1: Part choice via pinned catalog prefix + 1-step logit readout ──
        suffix = (
            f"\nPage: {page}\nDirective: {directive}\nWhich part key matches best?<|im_end|>\n"
            "<|im_start|>assistant\n<think>\n\n</think>\n\n"
        )
        r1 = self._send(
            {
                "cmd": "score_suffix",
                "prefix_slot": pin["slot"],
                "prefix_len": pin["n_tokens"],
                "work_slot": self.n_seq_max - 1,
                "text": suffix,
                "candidate_ids": pin["cand_ids"],
            }
        )
        s1_ms = float(r1["ms"])
        probs = softmax(r1["logits"])
        part_probs = {name: p for name, p in zip(pin["part_names"], probs)}
        ranked = sorted(part_probs.items(), key=lambda kv: kv[1], reverse=True)
        top2 = [name for name, _ in ranked[:2]]

        answers: dict[str, Any] = {
            "part": {
                "type": "choice",
                "choice": ranked[0][0],
                "confidence": ranked[0][1],
                "probabilities": part_probs,
            }
        }

        # ── Step 2: Top-2 part details + look via shared directive prefix + batched suffixes ──
        # Collect Step-2a noul questions (fits + said + flag + look-said).
        # Lossless short-circuit: only score runner-up settings if runner-up can be shown
        # (top2_p >= 0.3 or top1_p < 0.5 or fits_top1 <= 0.7 — evaluated together in batch 2a
        # for top1 + fits:top2, then batch 2b for any triggered setting/look values!).
        step2_prefix = (
            "<|im_start|>system\nAnswer strictly with Yes, No, or the single option key.<|im_end|>\n"
            f"<|im_start|>user\nPage: {page}\nDirective: {directive}\n"
        )

        # Build Batch 2a: fits for top1 & top2 + said/flag for top1 + look-said (writing only)
        q2a_meta: list[tuple[str, str]] = []  # (qid, kind)
        q2a_suffixes: list[str] = []
        q2a_cands: list[list[int]] = []

        def add_noul(qid: str, prompt_body: str) -> None:
            q2a_meta.append((qid, "noul"))
            q2a_suffixes.append(f"{prompt_body} Answer Yes or No.<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
            q2a_cands.append([self.yes_id, self.no_id])

        # Ask fits for top-2 parts, plus said/flags for top-2 (only top-1 if top-1 >= 0.90)
        detail_parts = top2[:1] if ranked[0][1] >= 0.90 else top2
        for pname in top2:
            pdef = catalog["parts"][pname]
            add_noul(f"fits:{pname}", f"Part `{pname}`: {pdef['description']}\nDoes the directive ask for this part?")

        for pname in detail_parts:
            pdef = catalog["parts"][pname]
            for sname, sdef in (pdef.get("settings") or {}).items():
                stype = sdef["type"]
                if stype in ("choice", "level"):
                    vals = sdef["values"] if stype == "choice" else sdef["levels"]
                    non_def = "; ".join(f"{k}={v}" for k, v in vals.items() if k != sdef["default"])
                    add_noul(
                        f"said:{pname}:{sname}",
                        f"For `{pname}` setting `{sname}` (non-default options: {non_def}), does the directive ask for one of those?",
                    )
                elif stype == "flag":
                    desc = sdef.get("true") or f"the {pname} is {sname}"
                    add_noul(f"setting:{pname}:{sname}", f"Does the directive ask for `{pname}` to have `{sname}` ({desc})?")

        if place == "writing":
            for lname, ldef in (catalog.get("look") or {}).items():
                if ldef["type"] != "choice":
                    continue
                non_def = "; ".join(f"{k}={v}" for k, v in ldef["values"].items() if k != ldef["default"])
                add_noul(
                    f"look-said:{lname}",
                    f"For visual look `{lname}` (non-default options: {non_def}), does the directive ask for one of those?",
                )

        r2a = self._send(
            {
                "cmd": "score_batch_from_prefix",
                "tmp_slot": 2,
                "prefix_text": step2_prefix,
                "add_special": False,
                "suffix_texts": q2a_suffixes,
                "candidate_ids_list": q2a_cands,
            }
        )
        s2_ms = float(r2a["total_ms"])

        for (qid, _), logits in zip(q2a_meta, r2a["logits_list"]):
            answers[qid] = {"type": "noul", "noul": sigmoid_pair(logits[0], logits[1])}

        # Fill runner-up unasked said/flags with 0.0 if top1 >= 0.90 (and only score runner-up if fits >= 0.3)
        if len(detail_parts) < len(top2):
            rname = top2[1]
            rdef = catalog["parts"][rname]
            for sname, sdef in (rdef.get("settings") or {}).items():
                if sdef["type"] in ("choice", "level"):
                    answers[f"said:{rname}:{sname}"] = {"type": "noul", "noul": 0.0}
                elif sdef["type"] == "flag":
                    answers[f"setting:{rname}:{sname}"] = {"type": "noul", "noul": 0.0}

        # Build Batch 2b: only choice/level values whose `said` >= 0.3 (lossless per src/core/resolve.ts!)
        q2b_meta: list[tuple[str, str, list[str]]] = []  # (qid, stype, keys)
        q2b_suffixes: list[str] = []
        q2b_cands: list[list[int]] = []

        fits_top1 = answers[f"fits:{top2[0]}"]["noul"]
        if fits_top1 >= 0.3:
            for pname in top2:
                pdef = catalog["parts"][pname]
                for sname, sdef in (pdef.get("settings") or {}).items():
                    stype = sdef["type"]
                    if stype not in ("choice", "level"):
                        continue
                    vals = sdef["values"] if stype == "choice" else sdef["levels"]
                    val_keys = list(vals.keys())
                    said_p = answers.get(f"said:{pname}:{sname}", {}).get("noul", 0.0)
                    if said_p > 0.7:
                        opts = "\n".join(f"{OPTION_KEYS[i]}: {k} - {v}" for i, (k, v) in enumerate(vals.items()))
                        q2b_meta.append((f"setting:{pname}:{sname}", stype, val_keys))
                        q2b_suffixes.append(
                            f"Which `{sname}` for `{pname}`?\n{opts}\nReply with one key.<|im_end|>\n"
                            "<|im_start|>assistant\n<think>\n\n</think>\n\n"
                        )
                        q2b_cands.append([self.key_ids[i] for i in range(len(val_keys))])
                    else:
                        # Schema-complete fallback (never read by resolve.ts when said <= 0.7)
                        if stype == "choice":
                            answers[f"setting:{pname}:{sname}"] = {
                                "type": "choice",
                                "choice": sdef["default"],
                                "confidence": 1.0,
                                "probabilities": {k: (1.0 if k == sdef["default"] else 0.0) for k in val_keys},
                            }
                        else:
                            didx = val_keys.index(sdef["default"])
                            answers[f"setting:{pname}:{sname}"] = {
                                "type": "score",
                                "score": float(didx),
                                "probabilities": {str(i): (1.0 if i == didx else 0.0) for i in range(len(val_keys))},
                            }

            if place == "writing":
                for lname, ldef in (catalog.get("look") or {}).items():
                    if ldef["type"] != "choice":
                        continue
                    val_keys = list(ldef["values"].keys())
                    said_p = answers.get(f"look-said:{lname}", {}).get("noul", 0.0)
                    if said_p >= 0.3:
                        opts = "\n".join(f"{OPTION_KEYS[i]}: {k} - {v}" for i, (k, v) in enumerate(ldef["values"].items()))
                        q2b_meta.append((f"look:{lname}", "choice", val_keys))
                        q2b_suffixes.append(
                            f"Which `{lname}` look?\n{opts}\nReply with one key.<|im_end|>\n"
                            "<|im_start|>assistant\n<think>\n\n</think>\n\n"
                        )
                        q2b_cands.append([self.key_ids[i] for i in range(len(val_keys))])
                    else:
                        answers[f"look:{lname}"] = {
                            "type": "choice",
                            "choice": ldef["default"],
                            "confidence": 1.0,
                            "probabilities": {k: (1.0 if k == ldef["default"] else 0.0) for k in val_keys},
                        }

        if q2b_meta:
            r2b = self._send(
                {
                    "cmd": "score_batch_from_prefix",
                    "tmp_slot": 2,
                    "prefix_text": step2_prefix,
                    "add_special": False,
                    "suffix_texts": q2b_suffixes,
                    "candidate_ids_list": q2b_cands,
                }
            )
            s2_ms += float(r2b["total_ms"])
            for (qid, stype, val_keys), logits in zip(q2b_meta, r2b["logits_list"]):
                ps = softmax(logits)
                if stype == "choice":
                    best_i = int(np.argmax(ps))
                    answers[qid] = {
                        "type": "choice",
                        "choice": val_keys[best_i],
                        "confidence": ps[best_i],
                        "probabilities": {k: p for k, p in zip(val_keys, ps)},
                    }
                else:
                    answers[qid] = {
                        "type": "score",
                        "score": sum(i * p for i, p in enumerate(ps)),
                        "probabilities": {str(i): p for i, p in enumerate(ps)},
                    }

        tot_ms = s1_ms + s2_ms
        self.step1_ms.append(s1_ms)
        self.step2_ms.append(s2_ms)
        self.total_ms.append(tot_ms)
        return answers, tot_ms

    def refine(self, *args: Any, **kwargs: Any) -> tuple[dict[str, Any], float]:
        raise NotImplementedError("Refine benchmark runs in Sitting 3")


def bench_causal_single_pass_physics(gguf_path: Path, threads: int, catalog_path: Path) -> dict[str, Any]:
    """Measure best-case Sitting-3 trained architecture: Step 1 pinned + Step 2 single-pass multi-readout.

    Uses lean production context (`n_ctx=2048, n_seq_max=4`) so RSS reflects production deployment.
    """
    import yaml

    cat = yaml.safe_load(catalog_path.read_text(encoding="utf-8"))
    writing_parts = [(n, p["description"]) for n, p in cat["parts"].items() if p.get("place", "writing") == "writing"]

    p = subprocess.Popen(
        [str(LLAMA_WORKER), str(gguf_path), str(threads), "2048", "4"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=cpu_only_env(threads),
        bufsize=1,
    )
    try:
        def send(obj: dict[str, Any]) -> dict[str, Any]:
            assert p.stdin is not None and p.stdout is not None
            p.stdin.write(json.dumps(obj) + "\n")
            p.stdin.flush()
            r = json.loads(p.stdout.readline())
            if not r.get("ok"):
                raise RuntimeError(f"llama_worker error: {r}")
            return r

        _ready = json.loads(p.stdout.readline())
        prefix = "Parts:\n" + "".join(f"{OPTION_KEYS[i]}: {n} - {d}\n" for i, (n, d) in enumerate(writing_parts))
        pin = send({"cmd": "pin_prefix", "slot": 0, "text": prefix, "add_special": True})
        prefix_len = int(pin["n_tokens"])
        cands = [send({"cmd": "tokenize", "text": OPTION_KEYS[i], "add_special": False})["tokens"][0] for i in range(len(writing_parts))]
        yn = [send({"cmd": "tokenize", "text": t, "add_special": False})["tokens"][0] for t in ("Yes", "No")]

        sample_dirs = [
            "a big centered quote from the interview",
            "a shaded box around the next few paragraphs",
            "a warning before the next step",
            "photos four across",
            "a countdown to launch day",
        ]
        s1_ts: list[float] = []
        s2_standalone_ts: list[float] = []
        s2_pinned_look_ts: list[float] = []

        # Pin static look definitions in slot 1 for Step-2 prefix reuse
        look_prefix = (
            "Look:\n"
            "- shadow: none / soft (light shadow) / deep (strong shadow)\n"
            "- border: none / outlined (thin line around)\n"
            "- corners: theme / square / round\n"
            "- text: normal / smaller / bigger\n"
        )
        pin_look = send({"cmd": "pin_prefix", "slot": 1, "text": look_prefix, "add_special": True})
        look_len = int(pin_look["n_tokens"])

        for it in range(15):
            d = sample_dirs[it % len(sample_dirs)]
            # Step 1
            r1 = send(
                {
                    "cmd": "score_suffix",
                    "prefix_slot": 0,
                    "prefix_len": prefix_len,
                    "work_slot": 3,
                    "text": f"\nPage: post\nDirective: {d}\nPart:",
                    "candidate_ids": cands,
                }
            )
            # Step 2a: standalone single-pass (~95 toks)
            step2_full = (
                f"Page: post\nDirective: {d}\n"
                "Part: quote - A quotation of words someone said or wrote.\n"
                "Fits? _\n"
                "size (normal/large: pull quote): said? _ val? _\n"
                "align (left/center): said? _ val? _\n"
                "Look shadow? _ _ border? _ _ corners? _ _ text? _ _"
            )
            toks_full = send({"cmd": "tokenize", "text": step2_full, "add_special": True})["tokens"]
            pos_full = [max(0, len(toks_full) - 1 - k * 4) for k in range(8)]
            r2_full = send(
                {
                    "cmd": "score_single_pass_multi",
                    "work_slot": 3,
                    "text": step2_full,
                    "readout_positions": pos_full,
                    "candidate_ids": yn,
                }
            )
            # Step 2b: continuing off pinned static look prefix (~55 new toks)
            step2_short = (
                f"Page: post\nDirective: {d}\n"
                "Part: quote (size: normal/large; align: left/center)\n"
                "Fits? _ size? _ _ align? _ _ look? _ _ _ _"
            )
            toks_short = send({"cmd": "tokenize", "text": step2_short, "add_special": False})["tokens"]
            pos_short = [max(0, len(toks_short) - 1 - k * 3) for k in range(8)]
            r2_short = send(
                {
                    "cmd": "score_single_pass_multi",
                    "prefix_slot": 1,
                    "prefix_len": look_len,
                    "work_slot": 3,
                    "text": step2_short,
                    "add_special": False,
                    "readout_positions": pos_short,
                    "candidate_ids": yn,
                }
            )
            if it >= 3:
                s1_ts.append(float(r1["ms"]))
                s2_standalone_ts.append(float(r2_full["ms"]))
                s2_pinned_look_ts.append(float(r2_short["ms"]))

        rss = float(send({"cmd": "rss"})["peak_rss_mib"])
        send({"cmd": "quit"})
        return {
            "prefix_tokens": prefix_len,
            "prefix_prefill_ms": round(float(pin["ms"]), 2),
            "step1_ms": pct_stats(s1_ts),
            "step2_single_pass_standalone_ms": pct_stats(s2_standalone_ts),
            "step2_single_pass_pinned_look_ms": pct_stats(s2_pinned_look_ts),
            "total_single_pass_standalone_ms": pct_stats([a + b for a, b in zip(s1_ts, s2_standalone_ts)]),
            "total_single_pass_pinned_look_ms": pct_stats([a + b for a, b in zip(s1_ts, s2_pinned_look_ts)]),
            "lean_peak_rss_mib": round(rss, 1),
        }
    finally:
        if p.poll() is None:
            p.terminate()
            p.wait(timeout=3)


# ── ModernBERT-base INT8 ONNX isolated worker ───────────────────────────────


def run_modernbert_worker(onnx_path: str, tokenizer_path: str, threads: int) -> int:
    """Isolated lightweight ONNX Runtime + tokenizers worker (no torch/transformers loaded)."""
    import onnxruntime as ort
    from tokenizers import Tokenizer

    tok = Tokenizer.from_file(tokenizer_path)
    tok.enable_padding(pad_id=tok.token_to_id("[PAD]") or 50283, pad_token="[PAD]")
    tok.enable_truncation(max_length=128)

    so = ort.SessionOptions()
    so.intra_op_num_threads = threads
    so.inter_op_num_threads = 1
    so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    sess = ort.InferenceSession(onnx_path, sess_options=so, providers=["CPUExecutionProvider"])

    def encode_pool(texts: list[str]) -> tuple[np.ndarray, float]:
        t0 = time.perf_counter()
        encs = tok.encode_batch(texts)
        ids = np.asarray([e.ids for e in encs], dtype=np.int64)
        mask = np.asarray([e.attention_mask for e in encs], dtype=np.int64)
        out = sess.run(None, {"input_ids": ids, "attention_mask": mask})[0]
        m = mask[:, :, None].astype(np.float32)
        pooled = (out * m).sum(axis=1) / np.maximum(m.sum(axis=1), 1.0)
        norms = np.linalg.norm(pooled, axis=-1, keepdims=True)
        pooled = pooled / np.maximum(norms, 1e-8)
        dt = (time.perf_counter() - t0) * 1000.0
        return pooled, dt

    def encode_pairs(pairs: list[tuple[str, str]]) -> tuple[np.ndarray, float]:
        t0 = time.perf_counter()
        encs = tok.encode_batch(pairs)
        ids = np.asarray([e.ids for e in encs], dtype=np.int64)
        mask = np.asarray([e.attention_mask for e in encs], dtype=np.int64)
        out = sess.run(None, {"input_ids": ids, "attention_mask": mask})[0]
        # CLS representation (position 0) as cross-encoder readout
        cls = out[:, 0, :]
        dt = (time.perf_counter() - t0) * 1000.0
        return cls, dt

    def peak_rss() -> float:
        return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024.0

    # Warmup once
    encode_pool(["warmup text"])
    print(json.dumps({"ok": True, "ready": True, "peak_rss_mib": round(peak_rss(), 1)}), flush=True)

    cached_parts: dict[str, tuple[list[str], np.ndarray]] = {}
    cached_opts: dict[str, tuple[list[str], np.ndarray]] = {}

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        req = json.loads(line)
        cmd = req["cmd"]
        if cmd == "cache_catalog":
            place = req["place"]
            names = req["part_names"]
            descs = req["part_descs"]
            emb, dt = encode_pool(descs)
            cached_parts[place] = (names, emb)
            for key, texts in req.get("option_groups", {}).items():
                oemb, _ = encode_pool(texts)
                cached_opts[key] = (req["option_keys"][key], oemb)
            print(json.dumps({"ok": True, "ms": round(dt, 2), "n_parts": len(names)}), flush=True)
        elif cmd == "ask":
            place = req["place"]
            directive = req["directive"]
            # Step 1: Bi-encoder encode of directive + cosine against cached parts
            d_emb, s1_ms = encode_pool([directive])
            names, p_emb = cached_parts[place]
            sims = (p_emb @ d_emb[0]).astype(np.float64)
            # Zero-shot temperature scaling (0.08) for sharper cosine softmax
            logits = (sims / 0.08).tolist()
            probs = softmax(logits)
            ranked_idx = np.argsort(-sims)
            top2_idx = ranked_idx[:2].tolist()
            top2_names = [names[i] for i in top2_idx]

            # Step 2: Batched cross-encoder over top-2 parts + look (exact realistic batch size)
            # Build pairs for: fits(2) + said(top2 settings) + look-said(4 if writing)
            ce_pairs: list[tuple[str, str]] = []
            part_schemas = req["part_schemas"]
            look_schemas = req["look_schemas"]
            for pn in top2_names:
                ps = part_schemas[pn]
                ce_pairs.append((directive, f"Part {pn}: {ps['description']}"))
                for sn, sd in ps["settings"].items():
                    ce_pairs.append((directive, f"{pn} {sn}: {sd['non_default_text']}"))
            if place == "writing":
                for ln, ld in look_schemas.items():
                    ce_pairs.append((directive, f"look {ln}: {ld['non_default_text']}"))

            _cls, s2_ms = encode_pairs(ce_pairs)

            # Produce zero-shot Jev Answers using raw cosine heuristics (untrained baseline)
            answers: dict[str, Any] = {
                "part": {
                    "type": "choice",
                    "choice": top2_names[0],
                    "confidence": probs[top2_idx[0]],
                    "probabilities": {n: p for n, p in zip(names, probs)},
                }
            }
            for idx, pn in zip(top2_idx, top2_names):
                # Map cosine similarity [0.55..0.85] -> [0..1] for zero-shot fits probe
                fits_p = 1.0 / (1.0 + math.exp(-(float(sims[idx]) - 0.72) * 14.0))
                answers[f"fits:{pn}"] = {"type": "noul", "noul": fits_p}
                ps = part_schemas[pn]
                for sn, sd in ps["settings"].items():
                    okeys, oemb = cached_opts[f"{pn}:{sn}"]
                    osims = (oemb @ d_emb[0]).astype(np.float64)
                    ops = softmax((osims / 0.08).tolist())
                    best_i = int(np.argmax(ops))
                    if sd["type"] == "flag":
                        flag_p = 1.0 / (1.0 + math.exp(-(float(osims[0]) - 0.74) * 14.0))
                        answers[f"setting:{pn}:{sn}"] = {"type": "noul", "noul": flag_p}
                    else:
                        # said: high only if a non-default option beats default by margin
                        def_i = okeys.index(sd["default"])
                        max_non_def = max(float(osims[i]) for i in range(len(okeys)) if i != def_i)
                        said_p = 1.0 / (1.0 + math.exp(-(max_non_def - float(osims[def_i]) - 0.03) * 20.0))
                        answers[f"said:{pn}:{sn}"] = {"type": "noul", "noul": said_p}
                        if sd["type"] == "choice":
                            answers[f"setting:{pn}:{sn}"] = {
                                "type": "choice",
                                "choice": okeys[best_i],
                                "confidence": ops[best_i],
                                "probabilities": {k: p for k, p in zip(okeys, ops)},
                            }
                        else:
                            answers[f"setting:{pn}:{sn}"] = {
                                "type": "score",
                                "score": sum(i * p for i, p in enumerate(ops)),
                                "probabilities": {str(i): p for i, p in enumerate(ops)},
                            }
            if place == "writing":
                for ln, ld in look_schemas.items():
                    okeys, oemb = cached_opts[f"look:{ln}"]
                    osims = (oemb @ d_emb[0]).astype(np.float64)
                    ops = softmax((osims / 0.08).tolist())
                    best_i = int(np.argmax(ops))
                    def_i = okeys.index(ld["default"])
                    max_non_def = max(float(osims[i]) for i in range(len(okeys)) if i != def_i)
                    said_p = 1.0 / (1.0 + math.exp(-(max_non_def - float(osims[def_i]) - 0.04) * 20.0))
                    answers[f"look-said:{ln}"] = {"type": "noul", "noul": said_p}
                    answers[f"look:{ln}"] = {
                        "type": "choice",
                        "choice": okeys[best_i],
                        "confidence": ops[best_i],
                        "probabilities": {k: p for k, p in zip(okeys, ops)},
                    }

            print(
                json.dumps(
                    {
                        "ok": True,
                        "answers": answers,
                        "step1_ms": s1_ms,
                        "step2_ms": s2_ms,
                        "total_ms": s1_ms + s2_ms,
                        "ce_batch_size": len(ce_pairs),
                    }
                ),
                flush=True,
            )
        elif cmd == "rss":
            print(json.dumps({"ok": True, "peak_rss_mib": round(peak_rss(), 1)}), flush=True)
        elif cmd == "quit":
            print(json.dumps({"ok": True}), flush=True)
            break
    return 0


class ModernBERTDecisionProvider:
    """Client wrapper for the isolated ModernBERT INT8 ONNX CPU worker."""

    def __init__(self, onnx_path: Path, tokenizer_path: Path, threads: int) -> None:
        self.name = f"ModernBERT-base-INT8(t={threads})"
        self.threads = threads
        self._proc = subprocess.Popen(
            [
                sys.executable,
                str(Path(__file__).resolve()),
                "--modernbert-worker",
                str(onnx_path),
                str(tokenizer_path),
                str(threads),
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=cpu_only_env(threads),
            bufsize=1,
        )
        ready = json.loads(self._proc.stdout.readline())
        if not ready.get("ok"):
            raise RuntimeError(f"ModernBERT worker failed: {ready}")
        self._cached_places: set[tuple[str, str]] = set()
        self._part_schemas: dict[str, Any] = {}
        self._look_schemas: dict[str, Any] = {}
        self.step1_ms: list[float] = []
        self.step2_ms: list[float] = []
        self.total_ms: list[float] = []
        self.ce_batch_sizes: list[int] = []
        self.catalog_cache_ms: dict[str, float] = {}

    def _send(self, payload: dict[str, Any]) -> dict[str, Any]:
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._proc.stdin.write(json.dumps(payload) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"ModernBERT worker crashed: {err}")
        resp = json.loads(line)
        if not resp.get("ok"):
            raise RuntimeError(f"ModernBERT worker error: {resp}")
        return resp

    def peak_rss_mib(self) -> float:
        return float(self._send({"cmd": "rss"})["peak_rss_mib"])

    def close(self) -> None:
        if self._proc.poll() is None:
            try:
                self._send({"cmd": "quit"})
            except Exception:
                pass
            try:
                self._proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self._proc.terminate()
                self._proc.wait(timeout=3)

    def _ensure_cached(self, catalog: dict[str, Any], cat_id: str, place: str) -> None:
        key = (cat_id, place)
        if key in self._cached_places:
            return
        part_names: list[str] = []
        part_descs: list[str] = []
        option_groups: dict[str, list[str]] = {}
        option_keys: dict[str, list[str]] = {}

        for pn, pd in catalog["parts"].items():
            if pd.get("place", "writing") != place or pd.get("origin") == "draft":
                continue
            part_names.append(pn)
            part_descs.append(f"{pn}: {pd['description']}")
            smap: dict[str, Any] = {}
            for sn, sd in (pd.get("settings") or {}).items():
                st = sd["type"]
                if st in ("choice", "level"):
                    vals = sd["values"] if st == "choice" else sd["levels"]
                    ok = list(vals.keys())
                    option_keys[f"{pn}:{sn}"] = ok
                    option_groups[f"{pn}:{sn}"] = [f"{sn} {k}: {v}" for k, v in vals.items()]
                    nd = "; ".join(f"{k} ({v})" for k, v in vals.items() if k != sd["default"])
                    smap[sn] = {"type": st, "default": sd["default"], "non_default_text": nd}
                elif st == "flag":
                    option_keys[f"{pn}:{sn}"] = ["true", "false"]
                    option_groups[f"{pn}:{sn}"] = [
                        sd.get("true") or f"{pn} is {sn}",
                        sd.get("false") or f"{pn} is not {sn}",
                    ]
                    smap[sn] = {"type": "flag", "default": str(sd.get("default", False)).lower(), "non_default_text": sd.get("true") or sn}
            self._part_schemas[pn] = {"description": pd["description"], "settings": smap}

        if place == "writing":
            for ln, ld in (catalog.get("look") or {}).items():
                if ld["type"] != "choice":
                    continue
                vals = ld["values"]
                option_keys[f"look:{ln}"] = list(vals.keys())
                option_groups[f"look:{ln}"] = [f"{ln} {k}: {v}" for k, v in vals.items()]
                nd = "; ".join(f"{k} ({v})" for k, v in vals.items() if k != ld["default"])
                self._look_schemas[ln] = {"type": "choice", "default": ld["default"], "non_default_text": nd}

        r = self._send(
            {
                "cmd": "cache_catalog",
                "place": place,
                "part_names": part_names,
                "part_descs": part_descs,
                "option_groups": option_groups,
                "option_keys": option_keys,
            }
        )
        self.catalog_cache_ms[place] = float(r["ms"])
        self._cached_places.add(key)

    def ask(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        directive: str,
        place: str,
        page: str,
        bridge: Any,
    ) -> tuple[dict[str, Any], float]:
        self._ensure_cached(catalog, cat_id, place)
        r = self._send(
            {
                "cmd": "ask",
                "place": place,
                "directive": directive,
                "part_schemas": self._part_schemas,
                "look_schemas": self._look_schemas,
            }
        )
        self.step1_ms.append(float(r["step1_ms"]))
        self.step2_ms.append(float(r["step2_ms"]))
        self.total_ms.append(float(r["total_ms"]))
        self.ce_batch_sizes.append(int(r["ce_batch_size"]))
        return r["answers"], float(r["total_ms"])

    def refine(self, *args: Any, **kwargs: Any) -> tuple[dict[str, Any], float]:
        raise NotImplementedError("Refine benchmark runs in Sitting 3")


# ── Benchmark harness ───────────────────────────────────────────────────────


def compute_top1_part_acc(
    provider: Any,
    suite_path: Path,
    catalog_path: Path,
    bridge: Any,
) -> tuple[dict[str, Any], int, int]:
    """Run full ml/eval.py evaluation AND capture raw top-1 part choice accuracy on in-catalog lines."""
    from eval import evaluate_suite, load_suite, parse_plain_want

    # Wrap provider.ask to record top-1 part hits without re-running inference
    orig_ask = provider.ask
    spec = load_suite(suite_path)
    want_by_dir = {(e["directive"], e.get("place", "writing")): e["want"] for e in spec.entries}
    top1_hits = 0
    top1_total = 0

    def wrapped_ask(catalog, cat_id, directive, place, page, br):
        ans, ms = orig_ask(catalog, cat_id, directive, place, page, br)
        want = want_by_dir[(directive, place)]
        wpart, _ = parse_plain_want(want)
        if wpart != "nothing":
            top1_total_ref[0] += 1
            if ans["part"]["choice"] == wpart:
                top1_hits_ref[0] += 1
        return ans, ms

    top1_hits_ref = [0]
    top1_total_ref = [0]
    provider.ask = wrapped_ask
    try:
        res = evaluate_suite(suite_path, provider, bridge, catalog_path)
    finally:
        provider.ask = orig_ask
    top1_hits, top1_total = top1_hits_ref[0], top1_total_ref[0]
    return res.__dict__, top1_hits, top1_total


def main() -> int:
    # Fast path for isolated ModernBERT worker subprocess
    if len(sys.argv) >= 5 and sys.argv[1] == "--modernbert-worker":
        return run_modernbert_worker(sys.argv[2], sys.argv[3], int(sys.argv[4]))

    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from eval import ResolveBridge

    ap = argparse.ArgumentParser(description="Sitting 1 CPU physics & zero-shot dev-set benchmark")
    ap.add_argument("--candidates", nargs="+", choices=["qwen3", "qwen35", "modernbert"], default=["qwen3", "qwen35", "modernbert"])
    ap.add_argument("--threads", nargs="+", type=int, default=[4, 8, 16])
    ap.add_argument("--suite", default=str(DEFAULT_DEV_SUITE), help="Dev suite YAML (default: probe/universal.yaml)")
    ap.add_argument("--out", default=str(ARTIFACTS / "physics_results.json"))
    args = ap.parse_args()

    suite_path = Path(args.suite)
    if "local/" in str(suite_path) or "holdout" in str(suite_path) or "fresh" in str(suite_path):
        raise ValueError(f"Refusing to run Sitting 1 physics bench on locked eval suite: {suite_path}")

    candidates_cfg = {
        "qwen3": {
            "label": "Qwen/Qwen3-0.6B (Q4_K_M GGUF)",
            "kind": "llama",
            "path": ARTIFACTS / "gguf" / "Qwen3-0.6B-Q4_K_M.gguf",
        },
        "qwen35": {
            "label": "Qwen/Qwen3.5-0.8B (Q4_K_M GGUF)",
            "kind": "llama",
            "path": ARTIFACTS / "gguf" / "Qwen3.5-0.8B-Q4_K_M.gguf",
        },
        "modernbert": {
            "label": "answerdotai/ModernBERT-base (INT8 ONNX)",
            "kind": "onnx",
            "path": ARTIFACTS / "onnx" / "ModernBERT-base-int8.onnx",
            "tokenizer": ARTIFACTS / "base" / "ModernBERT-base" / "tokenizer.json",
        },
    }

    all_results: dict[str, Any] = {}
    with ResolveBridge() as bridge:
        for cid in args.candidates:
            cfg = candidates_cfg[cid]
            disk_mb = cfg["path"].stat().st_size / 1e6
            disk_mib = cfg["path"].stat().st_size / (1024 * 1024)
            print(f"\n================ {cfg['label']} ({disk_mb:.1f} MB / {disk_mib:.1f} MiB) ================", flush=True)
            cand_out: dict[str, Any] = {
                "label": cfg["label"],
                "disk_mb": round(disk_mb, 2),
                "disk_mib": round(disk_mib, 2),
                "threads": {},
            }

            for t in args.threads:
                print(f"  Running CPU-only (threads={t}) on {suite_path.name}...", flush=True)
                if cfg["kind"] == "llama":
                    prov = LlamaDecisionProvider(cfg["label"], cfg["path"], threads=t, n_ctx=2048, n_seq_max=12)
                else:
                    prov = ModernBERTDecisionProvider(cfg["path"], cfg["tokenizer"], threads=t)

                try:
                    eval_res, top1_hits, top1_total = compute_top1_part_acc(prov, suite_path, DEFAULT_CATALOG, bridge)
                    worker_rss = prov.peak_rss_mib()
                finally:
                    prov.close()

                t_entry: dict[str, Any] = {
                    "step1_ms": pct_stats(prov.step1_ms),
                    "step2_ms": pct_stats(prov.step2_ms),
                    "total_2step_ms": pct_stats(prov.total_ms),
                    "worker_peak_rss_mib": round(worker_rss, 1),
                    "top1_part_hits": top1_hits,
                    "top1_part_total": top1_total,
                    "wanted": eval_res["wanted"],
                    "total": eval_res["total"],
                    "safe_unsettled": eval_res["safe_unsettled"],
                    "wrong_placements": eval_res["wrong_placements"],
                    "setting_miss": eval_res["setting_miss"],
                    "false_nothing": eval_res["false_nothing"],
                    "fits_brier": eval_res["fits_brier"],
                    "fits_ece": eval_res["fits_ece"],
                    "said_brier": eval_res["said_brier"],
                    "said_ece": eval_res["said_ece"],
                }
                if cfg["kind"] == "llama":
                    t_entry["prefix_prefill_ms"] = prov.prefix_prefill_ms
                    t_entry["prefix_tokens"] = prov.prefix_tokens
                    t_entry["single_pass_physics"] = bench_causal_single_pass_physics(cfg["path"], t, DEFAULT_CATALOG)
                else:
                    t_entry["catalog_cache_ms"] = prov.catalog_cache_ms
                    t_entry["ce_batch_median"] = int(np.median(prov.ce_batch_sizes))

                cand_out["threads"][str(t)] = t_entry
                tot = t_entry["total_2step_ms"]
                s1 = t_entry["step1_ms"]
                s2 = t_entry["step2_ms"]
                print(
                    f"    t={t:2d}: 2-step med={tot['median']:6.1f}ms (p90={tot['p90']:6.1f}, p95={tot['p95']:6.1f}, max={tot['max']:6.1f}) "
                    f"[step1={s1['median']:.1f}ms, step2={s2['median']:.1f}ms] | RSS={worker_rss:.1f} MiB | "
                    f"zero-shot wanted={eval_res['wanted']}/{eval_res['total']}, top1={top1_hits}/{top1_total}, wrong={eval_res['wrong_placements']}",
                    flush=True,
                )
                if cfg["kind"] == "llama":
                    sp = t_entry["single_pass_physics"]
                    print(
                        f"          single-pass Step-2 physics: standalone={sp['total_single_pass_standalone_ms']['median']:.1f}ms, "
                        f"pinned-look={sp['total_single_pass_pinned_look_ms']['median']:.1f}ms, lean RSS={sp['lean_peak_rss_mib']:.1f} MiB",
                        flush=True,
                    )

            all_results[cid] = cand_out

    Path(args.out).write_text(json.dumps(all_results, indent=2) + "\n", encoding="utf-8")
    print(f"\nSaved full physics results to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Export and quantize trained Rubric decision models + compare quantization drop on val.

Supports:
  - Causal LMs (`Qwen3-0.6B`, `Qwen3.5-0.8B`): HF -> F16 GGUF -> Q8_0 / Q5_K_M / Q4_K_M
    via our CPU-built `llama.cpp`, plus native CPU evaluation on `val.jsonl` through
    `ml/llama_worker` and Rubric's real `src/core/resolve.ts`.
  - Encoder (`ModernBERT-base`): PyTorch `RubricModernBERT` -> unified dual-output ONNX
    `(bi_emb, cross_logit)` in FP32, INT8-MatMul, and full INT8, plus ONNX Runtime CPU
    evaluation on `val.jsonl` through Rubric's real `src/core/resolve.ts`.

Also exposes reusable CPU-only `TrainedLlamaProvider` and `TrainedModernBERTProvider`
classes so `ml/eval.py` runs the exact quantized production artifacts on CPU in the
Sitting 3 locked-vault bake-off!
"""

from __future__ import annotations

import argparse
import json
import math
import os
import resource
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np

REPO_ROOT = Path(__file__).resolve().parent.parent
ARTIFACTS = REPO_ROOT / "ml" / "artifacts"
LLAMA_DIR = ARTIFACTS / "llama.cpp"
LLAMA_QUANTIZE = LLAMA_DIR / "build" / "bin" / "llama-quantize"
LLAMA_WORKER = ARTIFACTS / "llama_worker"

sys.path.insert(0, str(Path(__file__).resolve().parent))
import prompts as P


def softmax_t(logits: list[float], temp: float = 1.0) -> list[float]:
    arr = np.asarray(logits, dtype=np.float64) / max(temp, 1e-6)
    arr = arr - np.max(arr)
    ex = np.exp(arr)
    return (ex / np.sum(ex)).tolist()


def sigmoid_tb(diff: float, temp: float = 1.0, bias: float = 0.0) -> float:
    z = max(-35.0, min(35.0, (diff + bias) / max(temp, 1e-6)))
    return 1.0 / (1.0 + math.exp(-z))


def cpu_only_env(threads: int) -> dict[str, str]:
    env = os.environ.copy()
    env["CUDA_VISIBLE_DEVICES"] = ""
    env["OMP_NUM_THREADS"] = str(threads)
    env["OPENBLAS_NUM_THREADS"] = str(threads)
    env["MKL_NUM_THREADS"] = str(threads)
    env["NUMEXPR_NUM_THREADS"] = str(threads)
    return env


# ── Unified dual-output ONNX export for trained RubricModernBERT ────────────


def export_modernbert(ckpt_dir: Path, cal_path: Path, out_dir: Path) -> dict[str, Path]:
    import torch
    import torch.nn as nn
    import torch.nn.functional as F
    from onnxruntime.quantization import QuantType, quantize_dynamic
    from transformers import AutoTokenizer
    from train_encoder import RubricModernBERT

    class DualModernBERTWrapper(nn.Module):
        def __init__(self, m: Any) -> None:
            super().__init__()
            self.encoder = m.encoder
            self.cross_head = m.cross_head

        def forward(self, input_ids: torch.Tensor, attention_mask: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
            out = self.encoder(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
            mask = attention_mask.unsqueeze(-1).to(out.dtype)
            pooled = (out * mask).sum(dim=1) / mask.sum(dim=1).clamp(min=1.0)
            bi_emb = F.normalize(pooled, p=2, dim=-1)
            cross_logit = self.cross_head(out[:, 0, :]).squeeze(-1)
            return bi_emb, cross_logit

    out_dir.mkdir(parents=True, exist_ok=True)
    tok = AutoTokenizer.from_pretrained(ckpt_dir / "encoder")
    model = RubricModernBERT.from_checkpoint(ckpt_dir, attn_impl="eager").cpu().eval()
    wrapper = DualModernBERTWrapper(model).eval()

    fp32_path = out_dir / "modernbert-fp32.onnx"
    int8_mm_path = out_dir / "modernbert-int8-matmul.onnx"
    int8_full_path = out_dir / "modernbert-int8.onnx"

    dummy = tok(["a big centered pull quote", "quote: words quoted from someone"], padding=True, return_tensors="pt")
    with torch.no_grad():
        torch.onnx.export(
            wrapper,
            (dummy["input_ids"], dummy["attention_mask"]),
            str(fp32_path),
            input_names=["input_ids", "attention_mask"],
            output_names=["bi_emb", "cross_logit"],
            dynamic_axes={
                "input_ids": {0: "batch", 1: "seq"},
                "attention_mask": {0: "batch", 1: "seq"},
                "bi_emb": {0: "batch"},
                "cross_logit": {0: "batch"},
            },
            opset_version=18,
            dynamo=False,
        )
    print(f"Exported FP32 ONNX: {fp32_path.stat().st_size/1e6:.1f} MB", flush=True)

    quantize_dynamic(str(fp32_path), str(int8_mm_path), weight_type=QuantType.QInt8, per_channel=True, op_types_to_quantize=["MatMul"])
    print(f"Exported INT8-MatMul ONNX (per-channel): {int8_mm_path.stat().st_size/1e6:.1f} MB", flush=True)

    quantize_dynamic(str(fp32_path), str(int8_full_path), weight_type=QuantType.QInt8, per_channel=True)
    print(f"Exported INT8-Full ONNX (per-channel): {int8_full_path.stat().st_size/1e6:.1f} MB", flush=True)

    shutil.copy2(cal_path, out_dir / "calibration.json")
    shutil.copy2(ckpt_dir / "encoder" / "tokenizer.json", out_dir / "tokenizer.json")
    return {"fp32": fp32_path, "int8_matmul": int8_mm_path, "int8": int8_full_path}


def export_causal_gguf(
    ckpt_dir: Path,
    cal_path: Path,
    out_dir: Path,
    name: str,
    quants: tuple[str, ...] = ("Q8_0", "Q5_K_M", "Q4_K_M"),
) -> dict[str, Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    f16_path = out_dir / f"{name}-f16.gguf"
    subprocess.run(
        [sys.executable, str(LLAMA_DIR / "convert_hf_to_gguf.py"), str(ckpt_dir), "--outfile", str(f16_path), "--outtype", "f16"],
        check=True,
    )
    out_paths: dict[str, Path] = {}
    for q in quants:
        qp = out_dir / f"{name}-{q}.gguf"
        subprocess.run([str(LLAMA_QUANTIZE), str(f16_path), str(qp), q], check=True)
        print(f"Quantized {qp.name}: {qp.stat().st_size/1e6:.1f} MB", flush=True)
        out_paths[q] = qp
    f16_path.unlink(missing_ok=True)
    shutil.copy2(cal_path, out_dir / "calibration.json")
    return out_paths


# ── Production-faithful CPU-only providers (single-pass causal & ONNX encoder) ─


class TrainedCausalCPUProvider:
    """CPU-only provider running exported GGUF via `llama_worker` with exact `ml/prompts.py` + `calibration.json`."""

    def __init__(self, name: str, gguf_path: Path, cal_path: Path, threads: int, n_ctx: int = 3072, n_seq_max: int = 4) -> None:
        self.name = name
        self.gguf_path = gguf_path
        self.threads = threads
        self.cal = json.loads(cal_path.read_text(encoding="utf-8"))
        self.temps: dict[str, float] = self.cal["temperatures"]
        self.biases: dict[str, float] = self.cal["biases"]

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
            raise RuntimeError(f"llama_worker failed: {ready}")

        self._tok_cache: dict[tuple[str, bool], list[int]] = {}
        self.key_to_id = {k: self._tok1(k) for k in P.OPTION_KEYS}
        self.yes_id = self._tok1(P.YES_TOKEN_STR)
        self.no_id = self._tok1(P.NO_TOKEN_STR)
        self._active_part_key: tuple[str, str] | None = None
        self._active_part_info: dict[str, Any] = {}
        self._active_look_cat: str | None = None
        self._active_look_info: dict[str, Any] = {}
        self._active_theme_key: tuple[tuple[str, str], ...] | None = None
        self._active_theme_info: dict[str, Any] = {}

    def _send(self, payload: dict[str, Any]) -> dict[str, Any]:
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._proc.stdin.write(json.dumps(payload) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"llama_worker exited: {err}")
        r = json.loads(line)
        if not r.get("ok"):
            raise RuntimeError(f"llama_worker error: {r.get('error')}")
        return r

    def _encode(self, text: str, add_sp: bool) -> list[int]:
        if len(text) <= 48:
            k = (text, add_sp)
            if k not in self._tok_cache:
                self._tok_cache[k] = self._send({"cmd": "tokenize", "text": text, "add_special": add_sp})["tokens"]
            return self._tok_cache[k]
        return self._send({"cmd": "tokenize", "text": text, "add_special": add_sp})["tokens"]

    def _tok1(self, s: str) -> int:
        toks = self._encode(s, False)
        if len(toks) != 1:
            raise ValueError(f"Expected 1 token for {s!r}, got {toks}")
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

    def _ensure_part_prefix(self, catalog: dict[str, Any], cat_id: str, place: str) -> dict[str, Any]:
        key = (cat_id, place)
        if self._active_part_key == key:
            return self._active_part_info
        pr = P.build_causal_part_prompt(catalog, "x", place, "post")
        pre_toks = self._encode(pr.prefix_text, True)
        spec = pr.segments[0][1]
        assert spec is not None
        self._send({"cmd": "pin_prefix", "slot": 0, "tokens": pre_toks})
        self._active_part_key = key
        self._active_part_info = {
            "slot": 0,
            "n_tokens": len(pre_toks),
            "option_names": spec.option_names,
            "cand_ids": [self.key_to_id[k] for k in spec.option_keys],
        }
        return self._active_part_info

    def _ensure_look_prefix(self, catalog: dict[str, Any], cat_id: str) -> dict[str, Any]:
        if self._active_look_cat == cat_id:
            return self._active_look_info
        look_text, _ = P.build_causal_look_prefix(catalog)
        pre_toks = self._encode(look_text, True)
        self._send({"cmd": "pin_prefix", "slot": 1, "tokens": pre_toks})
        self._active_look_cat = cat_id
        self._active_look_info = {"slot": 1, "n_tokens": len(pre_toks)}
        return self._active_look_info

    def _run_multi(self, prompt: P.CausalPrompt, prefix_slot: int, prefix_len: int) -> tuple[list[list[float]], list[P.ReadoutSpec], float]:
        # Tokenize suffix segments independently (matching ml/prompts.py training exactly!)
        suffix_ids: list[int] = []
        readout_pos: list[int] = []
        specs: list[P.ReadoutSpec] = []
        first_seg = prefix_slot < 0
        for text, spec in prompt.segments:
            if not text:
                continue
            toks = self._encode(text, first_seg)
            first_seg = False
            suffix_ids.extend(toks)
            if spec is not None:
                readout_pos.append(len(suffix_ids) - 1)
                specs.append(spec)
        # Union of all needed candidate IDs across readouts
        cand_union: list[int] = []
        cand_idx: dict[int, int] = {}
        for sp in specs:
            ids = [self.yes_id, self.no_id] if sp.qtype == "noul" else [self.key_to_id[k] for k in sp.option_keys]
            for tid in ids:
                if tid not in cand_idx:
                    cand_idx[tid] = len(cand_union)
                    cand_union.append(tid)

        r = self._send(
            {
                "cmd": "score_single_pass_multi",
                "work_slot": 2,
                "prefix_slot": prefix_slot,
                "prefix_len": prefix_len,
                "tokens": suffix_ids,
                "readout_positions": readout_pos,
                "candidate_ids": cand_union,
            }
        )
        # Map back per-spec logits
        out_logits: list[list[float]] = []
        for sp, row in zip(specs, r["logits_list"]):
            ids = [self.yes_id, self.no_id] if sp.qtype == "noul" else [self.key_to_id[k] for k in sp.option_keys]
            out_logits.append([row[cand_idx[tid]] for tid in ids])
        return out_logits, specs, float(r["ms"])

    def _decode_readouts(self, logits_list: list[list[float]], specs: list[P.ReadoutSpec]) -> dict[str, Any]:
        answers: dict[str, Any] = {}
        for sp, ls in zip(specs, logits_list):
            t = self.temps.get(sp.head, 1.0)
            b = self.biases.get(sp.head, 0.0)
            if sp.qtype == "noul":
                answers[sp.qid] = {"type": "noul", "noul": sigmoid_tb(ls[0] - ls[1], t, b)}
            elif sp.qtype == "choice":
                ps = softmax_t(ls, t)
                bi = int(np.argmax(ps))
                answers[sp.qid] = {
                    "type": "choice",
                    "choice": sp.option_names[bi],
                    "confidence": ps[bi],
                    "probabilities": {n: p for n, p in zip(sp.option_names, ps)},
                }
            else:
                ps = softmax_t(ls, t)
                answers[sp.qid] = {
                    "type": "score",
                    "score": sum(i * p for i, p in enumerate(ps)),
                    "probabilities": {str(i): p for i, p in enumerate(ps)},
                }
        return answers

    def ask(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        directive: str,
        place: str,
        page: str,
        bridge: Any,
    ) -> tuple[dict[str, Any], float]:
        pin = self._ensure_part_prefix(catalog, cat_id, place)
        suf = P.causal_part_suffix(directive, page)
        suf_toks = self._encode(suf, False)
        r1 = self._send(
            {
                "cmd": "score_suffix",
                "prefix_slot": pin["slot"],
                "prefix_len": pin["n_tokens"],
                "work_slot": 2,
                "tokens": suf_toks,
                "candidate_ids": pin["cand_ids"],
            }
        )
        total_ms = float(r1["ms"])
        ps = softmax_t(r1["logits"], self.temps.get("part", 1.0))
        part_probs = {n: p for n, p in zip(pin["option_names"], ps)}
        ranked = sorted(part_probs.items(), key=lambda kv: kv[1], reverse=True)
        top1, top1_p = ranked[0]
        top2 = ranked[1][0] if len(ranked) > 1 else None
        top2_p = ranked[1][1] if len(ranked) > 1 else 0.0

        answers: dict[str, Any] = {
            "part": {"type": "choice", "choice": top1, "confidence": top1_p, "probabilities": part_probs}
        }

        # Step 2 for top1 (single-pass multi-readout, pinning static `look` for writing parts)
        use_look = place == "writing" and bool(P.asked_look(catalog, place))
        if use_look:
            lpin = self._ensure_look_prefix(catalog, cat_id)
            p_slot, p_len = lpin["slot"], lpin["n_tokens"]
        else:
            p_slot, p_len = -1, 0

        pr2 = P.build_causal_step2_prompt(catalog, top1, directive, place, page, include_look=use_look)
        ls2, sp2, ms2 = self._run_multi(pr2, p_slot, p_len)
        total_ms += ms2
        answers.update(self._decode_readouts(ls2, sp2))

        # Only evaluate runnerUp if resolve.ts will read it (fits >= 0.3 AND (top2 close or unsettled))
        fits1 = answers[f"fits:{top1}"]["noul"]
        sure = top1_p >= 0.9 and len(catalog["parts"]) >= 15
        placed = (fits1 > 0.7 and top1_p >= 0.5) or (sure and fits1 >= 0.4)
        need_runner = top2 is not None and fits1 >= 0.3 and (top2_p >= 0.3 or not placed)
        if need_runner and top2 is not None:
            pr2b = P.build_causal_step2_prompt(catalog, top2, directive, place, page, include_look=False)
            ls2b, sp2b, ms2b = self._run_multi(pr2b, p_slot, p_len)
            total_ms += ms2b
            answers.update(self._decode_readouts(ls2b, sp2b))
        elif top2 is not None:
            # Populate minimal schema defaults for top2 (resolve.ts ignores runnerUp when placed alone)
            answers[f"fits:{top2}"] = {"type": "noul", "noul": 0.0}
            for sn, sd in P.asked_settings(catalog["parts"][top2]):
                if sd["type"] == "flag":
                    answers[f"setting:{top2}:{sn}"] = {"type": "noul", "noul": 1.0 if sd.get("default") else 0.0}
                else:
                    answers[f"said:{top2}:{sn}"] = {"type": "noul", "noul": 0.0}
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    vk = list(vals.keys())
                    if sd["type"] == "choice":
                        answers[f"setting:{top2}:{sn}"] = {"type": "choice", "choice": sd["default"], "confidence": 1.0, "probabilities": {k: (1.0 if k == sd["default"] else 0.0) for k in vk}}
                    else:
                        di = vk.index(sd["default"])
                        answers[f"setting:{top2}:{sn}"] = {"type": "score", "score": float(di), "probabilities": {str(i): (1.0 if i == di else 0.0) for i in range(len(vk))}}

        return answers, total_ms

    def refine(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        part: str,
        current: dict[str, Any],
        words: str,
        place: str,
        page: str,
        bridge: Any,
    ) -> tuple[dict[str, Any], float]:
        use_look = place == "writing" and bool(P.asked_look(catalog, place))
        if use_look:
            lpin = self._ensure_look_prefix(catalog, cat_id)
            p_slot, p_len = lpin["slot"], lpin["n_tokens"]
        else:
            p_slot, p_len = -1, 0
        pr = P.build_causal_refine_prompt(catalog, part, words, place, page)
        ls, sp, ms = self._run_multi(pr, p_slot, p_len)
        return self._decode_readouts(ls, sp), ms

    def traits(self, words: str, traits: dict[str, str] | None = None) -> tuple[dict[str, float], dict[str, Any], float]:
        pr = P.build_causal_traits_prompt(words, traits=traits)
        ls, sp, ms = self._run_multi(pr, -1, 0)
        answers = self._decode_readouts(ls, sp)
        scores = {qid: float(ans["noul"]) for qid, ans in answers.items()}
        return scores, answers, ms

    def rank_themes(self, themes: list[tuple[str, str]], words: str) -> tuple[list[tuple[str, float]], float]:
        key = tuple(themes)
        if self._active_theme_key != key:
            pr0 = P.build_causal_theme_prompt(themes, "x")
            pre_toks = self._encode(pr0.prefix_text, True)
            spec = pr0.segments[0][1]
            assert spec is not None
            self._send({"cmd": "pin_prefix", "slot": 3, "tokens": pre_toks})
            self._active_theme_key = key
            self._active_theme_info = {
                "slot": 3,
                "n_tokens": len(pre_toks),
                "option_names": spec.option_names,
                "cand_ids": [self.key_to_id[k] for k in spec.option_keys],
            }
        pin = self._active_theme_info
        suf_toks = self._encode(f"\n{words}\nTheme?", False)
        r = self._send(
            {
                "cmd": "score_suffix",
                "prefix_slot": pin["slot"],
                "prefix_len": pin["n_tokens"],
                "work_slot": 2,
                "tokens": suf_toks,
                "candidate_ids": pin["cand_ids"],
            }
        )
        ps = softmax_t(r["logits"], self.temps.get("theme", 1.0))
        ranked = sorted(zip(pin["option_names"], ps), key=lambda kv: kv[1], reverse=True)
        return ranked, float(r["ms"])


# ── Isolated ONNX Runtime CPU worker for trained ModernBERT-base ────────────


def run_trained_modernbert_worker(onnx_path: str, tokenizer_path: str, cal_path: str, threads: int) -> int:
    import onnxruntime as ort
    from tokenizers import Tokenizer

    cal = json.loads(Path(cal_path).read_text(encoding="utf-8"))
    temps = cal["temperatures"]
    biases = cal["biases"]
    bi_scale = float(cal.get("bi_scale", 14.0))

    tok = Tokenizer.from_file(tokenizer_path)
    tok.enable_padding(pad_id=tok.token_to_id("[PAD]") or 50283, pad_token="[PAD]")
    tok.enable_truncation(max_length=128)

    so = ort.SessionOptions()
    so.intra_op_num_threads = threads
    so.inter_op_num_threads = 1
    so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    sess = ort.InferenceSession(onnx_path, sess_options=so, providers=["CPUExecutionProvider"])

    def run_bi(texts: list[str]) -> tuple[np.ndarray, float]:
        t0 = time.perf_counter()
        encs = tok.encode_batch(texts)
        ids = np.asarray([e.ids for e in encs], dtype=np.int64)
        mask = np.asarray([e.attention_mask for e in encs], dtype=np.int64)
        bi_emb = sess.run(["bi_emb"], {"input_ids": ids, "attention_mask": mask})[0]
        return bi_emb.astype(np.float64), (time.perf_counter() - t0) * 1000.0

    def run_cross(pairs: list[tuple[str, str]]) -> tuple[np.ndarray, float]:
        if not pairs:
            return np.zeros((0,), dtype=np.float64), 0.0
        t0 = time.perf_counter()
        encs = tok.encode_batch(pairs)
        ids = np.asarray([e.ids for e in encs], dtype=np.int64)
        mask = np.asarray([e.attention_mask for e in encs], dtype=np.int64)
        logits = sess.run(["cross_logit"], {"input_ids": ids, "attention_mask": mask})[0]
        return logits.astype(np.float64), (time.perf_counter() - t0) * 1000.0

    def peak_rss() -> float:
        return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024.0

    run_bi(["warmup"])
    print(json.dumps({"ok": True, "ready": True, "peak_rss_mib": round(peak_rss(), 1)}), flush=True)

    cached_parts: dict[tuple[str, str], tuple[list[str], np.ndarray]] = {}

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        req = json.loads(line)
        cmd = req["cmd"]
        if cmd == "cache_catalog":
            key = (req["cat_id"], req["place"])
            emb, dt = run_bi(req["part_texts"])
            cached_parts[key] = (req["part_names"], emb)
            print(json.dumps({"ok": True, "ms": round(dt, 2)}), flush=True)
        elif cmd == "ask":
            cat_id = req["cat_id"]
            place = req["place"]
            page = req["page"]
            directive = req["directive"]
            catalog = req["catalog"]

            # Step 1: Bi-encoder
            q_emb, ms1 = run_bi([P.encoder_query(directive, page)])
            pnames, pemb = cached_parts[(cat_id, place)]
            raw_logits = (bi_scale * (pemb @ q_emb[0])).tolist()
            ps = softmax_t(raw_logits, temps.get("part", 1.0))
            part_probs = {n: p for n, p in zip(pnames, ps)}
            ranked = sorted(part_probs.items(), key=lambda kv: kv[1], reverse=True)
            top1, top1_p = ranked[0]
            top2 = ranked[1][0] if len(ranked) > 1 else None
            top2_p = ranked[1][1] if len(ranked) > 1 else 0.0

            answers: dict[str, Any] = {
                "part": {"type": "choice", "choice": top1, "confidence": top1_p, "probabilities": part_probs}
            }

            # Step 2a: batched cross-encoder for fits + said + flag + look-said
            eval_parts = [top1] + ([top2] if (top2 and (top2_p >= 0.3 or top1_p < 0.5)) else [])
            pairs_2a: list[tuple[str, str]] = []
            meta_2a: list[tuple[str, str]] = []  # (qid, head)

            for pn in eval_parts:
                pdef = catalog["parts"][pn]
                pairs_2a.append(P.encoder_fits_pair(directive, page, pn, pdef))
                meta_2a.append((f"fits:{pn}", "fits"))
                for sn, sd in P.asked_settings(pdef):
                    if sd["type"] == "flag":
                        pairs_2a.append(P.encoder_flag_pair(directive, page, pn, sn, sd))
                        meta_2a.append((f"setting:{pn}:{sn}", "flag"))
                    else:
                        pairs_2a.append(P.encoder_said_pair(directive, page, pn, sn, sd))
                        meta_2a.append((f"said:{pn}:{sn}", "said"))
            if place == "writing":
                for ln, ld in P.asked_look(catalog, place):
                    pairs_2a.append(P.encoder_look_said_pair(directive, page, ln, ld))
                    meta_2a.append((f"look-said:{ln}", "said"))

            sc2a, ms2a = run_cross(pairs_2a)
            for (qid, head), z in zip(meta_2a, sc2a.tolist()):
                answers[qid] = {"type": "noul", "noul": sigmoid_tb(z, temps.get(head, 1.0), biases.get(head, 0.0))}

            # If top1 wasn't placed clearly and we skipped top2, evaluate top2 now so unsettled candidates are complete
            fits1 = answers[f"fits:{top1}"]["noul"]
            ms2_extra = 0.0
            if top2 and top2 not in eval_parts:
                if fits1 >= 0.3 and fits1 <= 0.7:
                    pdef2 = catalog["parts"][top2]
                    ex_pairs = [P.encoder_fits_pair(directive, page, top2, pdef2)]
                    ex_meta = [(f"fits:{top2}", "fits")]
                    for sn, sd in P.asked_settings(pdef2):
                        if sd["type"] == "flag":
                            ex_pairs.append(P.encoder_flag_pair(directive, page, top2, sn, sd))
                            ex_meta.append((f"setting:{top2}:{sn}", "flag"))
                        else:
                            ex_pairs.append(P.encoder_said_pair(directive, page, top2, sn, sd))
                            ex_meta.append((f"said:{top2}:{sn}", "said"))
                    sce, mse = run_cross(ex_pairs)
                    ms2_extra += mse
                    for (qid, head), z in zip(ex_meta, sce.tolist()):
                        answers[qid] = {"type": "noul", "noul": sigmoid_tb(z, temps.get(head, 1.0), biases.get(head, 0.0))}
                    eval_parts.append(top2)
                else:
                    answers[f"fits:{top2}"] = {"type": "noul", "noul": 0.0}
                    for sn, sd in P.asked_settings(catalog["parts"][top2]):
                        if sd["type"] == "flag":
                            answers[f"setting:{top2}:{sn}"] = {"type": "noul", "noul": 1.0 if sd.get("default") else 0.0}
                        else:
                            answers[f"said:{top2}:{sn}"] = {"type": "noul", "noul": 0.0}

            # Step 2b: option scoring ONLY for choice/level settings with said >= 0.3 (when fits1 >= 0.3)
            opt_pairs: list[tuple[str, str]] = []
            opt_groups: list[tuple[str, str, list[str], int, int]] = []
            if fits1 >= 0.3:
                for pn in eval_parts:
                    for sn, sd in P.asked_settings(catalog["parts"][pn]):
                        if sd["type"] not in ("choice", "level"):
                            continue
                        vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                        vkeys = list(vals.keys())
                        if answers.get(f"said:{pn}:{sn}", {}).get("noul", 0.0) > 0.7:
                            op = P.encoder_option_pairs(directive, page, pn, sn, vals)
                            s0 = len(opt_pairs)
                            opt_pairs.extend(pr for _, pr in op)
                            opt_groups.append((f"setting:{pn}:{sn}", sd["type"], vkeys, s0, len(opt_pairs)))
                        else:
                            if sd["type"] == "choice":
                                answers[f"setting:{pn}:{sn}"] = {"type": "choice", "choice": sd["default"], "confidence": 1.0, "probabilities": {k: (1.0 if k == sd["default"] else 0.0) for k in vkeys}}
                            else:
                                di = vkeys.index(sd["default"])
                                answers[f"setting:{pn}:{sn}"] = {"type": "score", "score": float(di), "probabilities": {str(i): (1.0 if i == di else 0.0) for i in range(len(vkeys))}}
                if place == "writing":
                    for ln, ld in P.asked_look(catalog, place):
                        vkeys = list(ld["values"].keys())
                        if answers.get(f"look-said:{ln}", {}).get("noul", 0.0) >= 0.3:
                            op = P.encoder_option_pairs(directive, page, "look", ln, ld["values"])
                            s0 = len(opt_pairs)
                            opt_pairs.extend(pr for _, pr in op)
                            opt_groups.append((f"look:{ln}", "choice", vkeys, s0, len(opt_pairs)))
                        else:
                            answers[f"look:{ln}"] = {"type": "choice", "choice": ld["default"], "confidence": 1.0, "probabilities": {k: (1.0 if k == ld["default"] else 0.0) for k in vkeys}}

            sc2b, ms2b = run_cross(opt_pairs)
            for qid, stype, vkeys, s0, s1 in opt_groups:
                ps_o = softmax_t(sc2b[s0:s1].tolist(), temps.get("setting", 1.0))
                if stype == "choice":
                    bi = int(np.argmax(ps_o))
                    answers[qid] = {"type": "choice", "choice": vkeys[bi], "confidence": ps_o[bi], "probabilities": {k: p for k, p in zip(vkeys, ps_o)}}
                else:
                    answers[qid] = {"type": "score", "score": sum(i * p for i, p in enumerate(ps_o)), "probabilities": {str(i): p for i, p in enumerate(ps_o)}}

            print(json.dumps({"ok": True, "answers": answers, "ms": ms1 + ms2a + ms2_extra + ms2b}), flush=True)

        elif cmd == "refine":
            catalog = req["catalog"]
            part = req["part"]
            words = req["words"]
            place = req["place"]
            page = req["page"]
            pdef = catalog["parts"][part]
            all_s = P.asked_settings(pdef) + P.asked_look(catalog, place)

            pairs_1 = [P.encoder_beyond_pair(words, page, part, pdef, catalog, place)]
            meta_1 = [("beyond", "beyond")]
            for sn, sd in all_s:
                pairs_1.append(P.encoder_told_pair(words, page, part, sn, sd))
                meta_1.append((f"told:{part}:{sn}", "told"))

            sc1, ms1 = run_cross(pairs_1)
            answers: dict[str, Any] = {}
            for (qid, head), z in zip(meta_1, sc1.tolist()):
                answers[qid] = {"type": "noul", "noul": sigmoid_tb(z, temps.get(head, 1.0), biases.get(head, 0.0))}

            opt_pairs: list[tuple[str, str]] = []
            opt_groups: list[tuple[str, str, list[str], int, int]] = []
            flag_pairs: list[tuple[str, str]] = []
            flag_qids: list[str] = []

            for sn, sd in all_s:
                if answers[f"told:{part}:{sn}"]["noul"] > 0.7:
                    if sd["type"] == "flag":
                        flag_pairs.append(P.encoder_flag_pair(words, page, part, sn, sd))
                        flag_qids.append(f"setting:{part}:{sn}")
                    else:
                        vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                        vkeys = list(vals.keys())
                        op = P.encoder_option_pairs(words, page, part, sn, vals)
                        s0 = len(opt_pairs)
                        opt_pairs.extend(pr for _, pr in op)
                        opt_groups.append((f"setting:{part}:{sn}", sd["type"], vkeys, s0, len(opt_pairs)))

            sc2, ms2 = run_cross(opt_pairs + flag_pairs)
            for qid, stype, vkeys, s0, s1 in opt_groups:
                ps_o = softmax_t(sc2[s0:s1].tolist(), temps.get("setting", 1.0))
                if stype == "choice":
                    bi = int(np.argmax(ps_o))
                    answers[qid] = {"type": "choice", "choice": vkeys[bi], "confidence": ps_o[bi], "probabilities": {k: p for k, p in zip(vkeys, ps_o)}}
                else:
                    answers[qid] = {"type": "score", "score": sum(i * p for i, p in enumerate(ps_o)), "probabilities": {str(i): p for i, p in enumerate(ps_o)}}
            off = len(opt_pairs)
            for idx_f, qid in enumerate(flag_qids):
                answers[qid] = {"type": "noul", "noul": sigmoid_tb(float(sc2[off + idx_f]), temps.get("flag", 1.0), biases.get("flag", 0.0))}

            print(json.dumps({"ok": True, "answers": answers, "ms": ms1 + ms2}), flush=True)

        elif cmd == "rss":
            print(json.dumps({"ok": True, "peak_rss_mib": round(peak_rss(), 1)}), flush=True)
        elif cmd == "quit":
            print(json.dumps({"ok": True}), flush=True)
            break
    return 0


class TrainedModernBERTCPUProvider:
    """Client wrapper for isolated trained ModernBERT ONNX Runtime CPU worker."""

    def __init__(self, name: str, onnx_path: Path, tokenizer_path: Path, cal_path: Path, threads: int) -> None:
        self.name = name
        self._proc = subprocess.Popen(
            [
                sys.executable,
                str(Path(__file__).resolve()),
                "--onnx-worker",
                str(onnx_path),
                str(tokenizer_path),
                str(cal_path),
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
            raise RuntimeError(f"ONNX worker failed: {ready}")
        self._cached: set[tuple[str, str]] = set()

    def _send(self, payload: dict[str, Any]) -> dict[str, Any]:
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._proc.stdin.write(json.dumps(payload) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"ONNX worker exited: {err}")
        r = json.loads(line)
        if not r.get("ok"):
            raise RuntimeError(f"ONNX worker error: {r}")
        return r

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
        if (cat_id, place) in self._cached:
            return
        items = [
            (pn, P.encoder_part_candidate(pn, pd["description"]))
            for pn, pd in catalog["parts"].items()
            if pd.get("place", "writing") == place and pd.get("origin") != "draft"
        ]
        self._send({"cmd": "cache_catalog", "cat_id": cat_id, "place": place, "part_names": [n for n, _ in items], "part_texts": [t for _, t in items]})
        self._cached.add((cat_id, place))

    def ask(self, catalog: dict[str, Any], cat_id: str, directive: str, place: str, page: str, bridge: Any) -> tuple[dict[str, Any], float]:
        self._ensure_cached(catalog, cat_id, place)
        r = self._send({"cmd": "ask", "cat_id": cat_id, "place": place, "page": page, "directive": directive, "catalog": catalog})
        return r["answers"], float(r["ms"])

    def refine(self, catalog: dict[str, Any], cat_id: str, part: str, current: dict[str, Any], words: str, place: str, page: str, bridge: Any) -> tuple[dict[str, Any], float]:
        r = self._send({"cmd": "refine", "part": part, "words": words, "place": place, "page": page, "catalog": catalog})
        return r["answers"], float(r["ms"])


def eval_on_val_slice(provider: Any, val_rows: list[dict[str, Any]], catalogs: dict[str, dict[str, Any]], bridge: Any, max_ask: int = 300, max_ref: int = 120) -> dict[str, Any]:
    """Quick end-to-end quantization check on val.jsonl through Rubric's real src/core/resolve.ts."""
    cat_ids: dict[str, str] = {}
    def get_cid(cid_name: str) -> str:
        if cid_name not in cat_ids:
            cat_ids[cid_name], _ = bridge.parse_catalog(catalogs[cid_name])
        return cat_ids[cid_name]

    ask_rows = [r for r in val_rows if r["task"] == "ask" and r["stratum"] != "ambiguous"][:max_ask]
    ref_rows = [r for r in val_rows if r["task"] == "refine"][:max_ref]

    ask_wanted = ask_wrong = ask_safe_uns = 0
    trap_placed = trap_nf = trap_tot = 0
    ms_ask: list[float] = []
    for r in ask_rows:
        cat = catalogs[r["catalog_id"]]
        cid = get_cid(r["catalog_id"])
        ans, ms = provider.ask(cat, cid, r["directive"], r["place"], r["page"], bridge)
        ms_ask.append(ms)
        res = bridge.resolve(cid, r["place"], ans)["resolution"]
        want_fits = float(r["fits"])
        if r["stratum"] == "poetic_trap":
            trap_tot += 1
            if res["outcome"] == "placed":
                trap_placed += 1
            elif res["outcome"] == "nothing-fits":
                trap_nf += 1
        if want_fits < 0.3:
            if res["outcome"] == "nothing-fits":
                ask_wanted += 1
            elif res["outcome"] == "unsettled":
                ask_safe_uns += 1
            elif res["outcome"] == "placed":
                ask_wrong += 1
        else:
            if res["outcome"] == "placed":
                if res["candidates"][0]["part"] == r["eval_part"]:
                    ask_wanted += 1
                else:
                    ask_wrong += 1
            elif res["outcome"] == "unsettled" and res["candidates"][0]["part"] == r["eval_part"]:
                ask_safe_uns += 1

    ref_exact = ref_silent_bey = 0
    ms_ref: list[float] = []
    for r in ref_rows:
        cat = catalogs[r["catalog_id"]]
        cid = get_cid(r["catalog_id"])
        ans, ms = provider.refine(cat, cid, r["part"], {}, r["words"], r["place"], r["page"], bridge)
        ms_ref.append(ms)
        out = bridge.resolve_refine(cid, r["place"], r["part"], {}, ans)["refined"]
        got_s = {str(k): str(v) for k, v in out["settings"].items()}
        want_s = {str(k): str(v) for k, v in (r.get("settings") or {}).items()}
        got_b = float(out["beyond"]) > 0.7
        want_b = float(r["beyond"]) > 0.5
        if got_s == want_s and got_b == want_b:
            ref_exact += 1
        if want_b and not got_b:
            ref_silent_bey += 1

    return {
        "ask_total": len(ask_rows),
        "ask_wanted": ask_wanted,
        "ask_safe_uns": ask_safe_uns,
        "ask_wrong": ask_wrong,
        "trap_nf": f"{trap_nf}/{trap_tot}",
        "trap_placed": trap_placed,
        "ask_med_ms": round(float(np.median(ms_ask)), 1) if ms_ask else 0.0,
        "ref_exact": f"{ref_exact}/{len(ref_rows)}",
        "ref_silent_bey": ref_silent_bey,
        "ref_med_ms": round(float(np.median(ms_ref)), 1) if ms_ref else 0.0,
        "rss_mib": round(provider.peak_rss_mib(), 1),
    }


def main() -> int:
    if len(sys.argv) >= 6 and sys.argv[1] == "--onnx-worker":
        return run_trained_modernbert_worker(sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5]))

    from eval import ResolveBridge
    from train_causal import load_jsonl

    ap = argparse.ArgumentParser(description="Export, quantize, and compare quantization drop on val.jsonl")
    ap.add_argument("--kind", choices=["encoder", "causal"], required=True)
    ap.add_argument("--ckpt", required=True)
    ap.add_argument("--cal", required=True)
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--name", default="model")
    ap.add_argument("--quants", default="Q8_0,Q5_K_M,Q4_K_M", help="Comma-separated GGUF quantizations for causal export")
    ap.add_argument("--threads", type=int, default=4)
    ap.add_argument("--data-dir", default=str(ARTIFACTS / "data"))
    args = ap.parse_args()

    out_dir = Path(args.out_dir)
    cal_path = Path(args.cal)
    data_dir = Path(args.data_dir)
    catalogs = json.loads((data_dir / "catalogs.json").read_text(encoding="utf-8"))
    val_rows = load_jsonl(data_dir / "val.jsonl")

    if args.kind == "encoder":
        exported = export_modernbert(Path(args.ckpt), cal_path, out_dir)
    else:
        quants = tuple(q.strip() for q in args.quants.split(",") if q.strip())
        exported = export_causal_gguf(Path(args.ckpt), cal_path, out_dir, args.name, quants=quants)

    report: dict[str, Any] = {}
    with ResolveBridge() as bridge:
        for qname, path in exported.items():
            print(f"\nEvaluating exported {qname} ({path.stat().st_size/1e6:.1f} MB) on val slice (CPU t={args.threads})...", flush=True)
            if args.kind == "encoder":
                prov = TrainedModernBERTCPUProvider(qname, path, out_dir / "tokenizer.json", out_dir / "calibration.json", threads=args.threads)
            else:
                prov = TrainedCausalCPUProvider(qname, path, out_dir / "calibration.json", threads=args.threads)
            try:
                res = eval_on_val_slice(prov, val_rows, catalogs, bridge)
            finally:
                prov.close()
            res["disk_mb"] = round(path.stat().st_size / 1e6, 1)
            report[qname] = res
            print(f"  {qname:12s}: {res}", flush=True)

    (out_dir / "quant_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

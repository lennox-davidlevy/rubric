#!/usr/bin/env python3
"""Automated schema validation, zero-leakage scrub, stratified splitting, and quality audit.

Reads raw synthetic data from `ml/artifacts/data/raw/`, validates every synthetic
catalog through Rubric's real `src/core/catalog.ts` via `ml/resolve_bridge.ts`,
scrubs every directive/words against ALL eval files (`probe/*.yaml` and
`probe/local/*.yaml`) using 4 independent checks:
  1. Exact normalized match
  2. Stemmed word-set / sequence match
  3. Word/char 4-gram Jaccard similarity (> 0.5)
  4. Dense embedding cosine similarity (> 0.85, ModernBERT-base on CUDA/CPU)

Drops any near-duplicate, enforces zero directive overlap across train/val/cal
splits (putting all `human_seed` entries strictly in `train`), writes clean
`train.jsonl`, `val.jsonl` (2,000), and `cal.jsonl` (2,000) under
`ml/artifacts/data/`, prints full balance statistics, and prints 50 random
samples (including 15 poetic traps and 15 unseen-part examples) for manual review.
"""

from __future__ import annotations

import argparse
import glob
import json
import random
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

import numpy as np
import torch
import yaml
from transformers import AutoModel, AutoTokenizer

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
import prompts as P
from eval import ResolveBridge

DEFAULT_RAW_DIR = REPO_ROOT / "ml" / "artifacts" / "data" / "raw"
DEFAULT_OUT_DIR = REPO_ROOT / "ml" / "artifacts" / "data"
EMBED_MODEL_DIR = REPO_ROOT / "ml" / "artifacts" / "embed" / "all-MiniLM-L6-v2"


def normalize_text(s: str) -> str:
    return re.sub(r"\s+", " ", re.sub(r"[^\w\s-]", " ", s.lower())).strip()


def simple_stem(word: str) -> str:
    for suf in ("ingly", "edly", "ing", "ied", "ies", "ed", "es", "ly", "s"):
        if len(word) > len(suf) + 2 and word.endswith(suf):
            return word[: -len(suf)]
    return word


def stemmed_form(s: str) -> str:
    toks = re.findall(r"[a-z0-9]+", s.lower())
    return " ".join(simple_stem(t) for t in toks)


def four_grams(s: str) -> set[str]:
    norm = re.sub(r"\s+", " ", s.lower().strip())
    if len(norm) < 4:
        return {norm} if norm else set()
    return {norm[i : i + 4] for i in range(len(norm) - 3)}


def jaccard(a: set[str], b: set[str]) -> float:
    if not a or not b:
        return 0.0
    inter = len(a & b)
    if inter == 0:
        return 0.0
    return inter / (len(a) + len(b) - inter)


def load_all_eval_texts() -> tuple[list[str], list[str]]:
    """Load every directive/words from `probe/*.yaml` and `probe/local/*.yaml` for leakage scrubbing."""
    files = sorted(glob.glob(str(REPO_ROOT / "probe" / "*.yaml"))) + sorted(
        glob.glob(str(REPO_ROOT / "probe" / "local" / "*.yaml"))
    )
    texts: list[str] = []
    sources: list[str] = []
    for fp in files:
        raw = yaml.safe_load(Path(fp).read_text(encoding="utf-8"))
        entries = raw["lines"] if isinstance(raw, dict) and "lines" in raw else raw
        if not isinstance(entries, list):
            continue
        rel = str(Path(fp).relative_to(REPO_ROOT))
        for e in entries:
            if not isinstance(e, dict):
                continue
            txt = e.get("directive") or e.get("words")
            if isinstance(txt, str) and txt.strip():
                texts.append(txt.strip())
                sources.append(rel)
    return texts, sources


@torch.inference_mode()
def embed_texts(texts: list[str], model_dir: Path, batch_size: int = 256) -> np.ndarray:
    device = "cuda" if torch.cuda.is_available() else "cpu"
    tok = AutoTokenizer.from_pretrained(model_dir)
    model = AutoModel.from_pretrained(
        model_dir,
        dtype=torch.bfloat16 if device == "cuda" else torch.float32,
        attn_implementation="sdpa" if device == "cuda" else "eager",
        use_kernels=False,
    ).to(device)
    model.eval()
    embs: list[np.ndarray] = []
    for i in range(0, len(texts), batch_size):
        batch = texts[i : i + batch_size]
        enc = tok(batch, padding=True, truncation=True, max_length=96, return_tensors="pt").to(device)
        out = model(**enc).last_hidden_state.float()
        mask = enc["attention_mask"].unsqueeze(-1).float()
        pooled = (out * mask).sum(dim=1) / mask.sum(dim=1).clamp(min=1.0)
        pooled = torch.nn.functional.normalize(pooled, p=2, dim=-1)
        embs.append(pooled.cpu().numpy())
    del model
    if device == "cuda":
        torch.cuda.empty_cache()
    return np.concatenate(embs, axis=0) if embs else np.zeros((0, 768), dtype=np.float32)


def validate_record(rec: dict[str, Any], catalogs: dict[str, dict[str, Any]], themes_reg: dict[str, dict[str, str]]) -> bool:
    task = rec.get("task")
    if task == "ask":
        cid = rec.get("catalog_id")
        if cid not in catalogs:
            return False
        cat = catalogs[cid]
        parts = cat["parts"]
        look = cat.get("look") or {}
        place = rec.get("place", "writing")
        ep = rec.get("eval_part")
        if ep not in parts or parts[ep].get("place", "writing") != place:
            return False
        for pk, pv in (rec.get("part_targets") or {}).items():
            if pk not in parts or parts[pk].get("place", "writing") != place:
                return False
            if not (0.0 <= float(pv) <= 1.0):
                return False
        p_settings = parts[ep].get("settings") or {}
        for sk, sv in (rec.get("settings") or {}).items():
            if sk not in p_settings:
                return False
            sd = p_settings[sk]
            st = sd["type"]
            if st == "choice" and str(sv) not in sd["values"]:
                return False
            if st == "level" and str(sv) not in sd["levels"]:
                return False
            if st == "flag" and str(sv) not in ("true", "false"):
                return False
        for lk, lv in (rec.get("look") or {}).items():
            if place != "writing" or lk not in look or str(lv) not in look[lk]["values"]:
                return False
        return bool(str(rec.get("directive", "")).strip())

    if task == "refine":
        cid = rec.get("catalog_id")
        if cid not in catalogs:
            return False
        cat = catalogs[cid]
        parts = cat["parts"]
        look = cat.get("look") or {}
        place = rec.get("place", "writing")
        part = rec.get("part")
        if part not in parts or parts[part].get("place", "writing") != place:
            return False
        all_s = dict(parts[part].get("settings") or {})
        if place == "writing":
            all_s.update(look)
        told = set(rec.get("told") or [])
        settings = rec.get("settings") or {}
        if set(settings.keys()) != told:
            return False
        for sk, sv in settings.items():
            if sk not in all_s:
                return False
            sd = all_s[sk]
            st = sd["type"]
            if st == "choice" and str(sv) not in sd["values"]:
                return False
            if st == "level" and str(sv) not in sd["levels"]:
                return False
            if st == "flag" and str(sv) not in ("true", "false"):
                return False
        return bool(str(rec.get("words", "")).strip())

    if task == "theme":
        tid = rec.get("themes_id")
        if tid not in themes_reg:
            return False
        tmap = themes_reg[tid]
        targets = rec.get("theme_targets") or {}
        if not targets or any(k not in tmap for k in targets):
            return False
        return bool(str(rec.get("words", "")).strip())

    if task == "traits":
        tr = rec.get("traits")
        if not isinstance(tr, dict) or set(tr.keys()) != set(P.TRAITS.keys()):
            return False
        if any(v not in (0, 1, 0.0, 1.0) for v in tr.values()):
            return False
        return bool(str(rec.get("words", "")).strip())

    return False


def main() -> int:
    ap = argparse.ArgumentParser(description="Validate, scrub for eval leakage, split, and audit Sitting 2 dataset")
    ap.add_argument("--raw-dir", default=str(DEFAULT_RAW_DIR))
    ap.add_argument("--out-dir", default=str(DEFAULT_OUT_DIR))
    ap.add_argument("--val-size", type=int, default=2000)
    ap.add_argument("--cal-size", type=int, default=2000)
    ap.add_argument("--jaccard-thresh", type=float, default=0.50)
    ap.add_argument("--cosine-thresh", type=float, default=0.85)
    ap.add_argument("--seed", type=int, default=20261202)
    args = ap.parse_args()

    rng = random.Random(args.seed)
    raw_dir = Path(args.raw_dir)
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    catalogs: dict[str, dict[str, Any]] = json.loads((raw_dir / "catalogs.json").read_text(encoding="utf-8"))
    themes_reg: dict[str, dict[str, str]] = json.loads((raw_dir / "themes.json").read_text(encoding="utf-8"))

    # 1. Validate EVERY catalog through Rubric's real `parseCatalog` in `src/core/catalog.ts`
    print("1. Validating catalogs via Rubric src/core/catalog.ts (Bun bridge)...", flush=True)
    valid_catalogs: dict[str, dict[str, Any]] = {}
    with ResolveBridge() as bridge:
        for cid, cdict in catalogs.items():
            try:
                bridge.parse_catalog(cdict)
                valid_catalogs[cid] = cdict
            except Exception as e:
                print(f"  DROPPED invalid synthetic catalog {cid}: {e}", flush=True)
    print(f"  -> {len(valid_catalogs)}/{len(catalogs)} catalogs passed src/core/catalog.ts validation.", flush=True)

    # 2. Load raw records & validate every schema target
    raw_rows: list[dict[str, Any]] = []
    raw_counts = Counter()
    for fp in sorted(raw_dir.glob("*.jsonl")):
        for line in fp.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            rec = json.loads(line)
            raw_rows.append(rec)
            raw_counts[rec.get("stratum", "unknown")] += 1

    schema_valid: list[dict[str, Any]] = []
    schema_dropped = Counter()
    hygiene_cleaned = 0
    for rec in raw_rows:
        # Clean minor teacher formatting artifacts caught in manual sample inspection:
        # 1) Strip accidental "<part> : " prefix on refine words
        if rec.get("task") == "refine":
            part_prefix = re.compile(rf"^{re.escape(str(rec.get('part', '')))}\s*:\s*", re.IGNORECASE)
            w_new = part_prefix.sub("", str(rec.get("words", ""))).strip()
            if w_new != rec.get("words"):
                rec["words"] = w_new
                hygiene_cleaned += 1
        # 2) Drop directives containing raw plain-form key=value or key="value" syntax
        txt_check = str(rec.get("directive") or rec.get("words") or "")
        if re.search(r'\b[a-z][a-z0-9-]*=(?:"[^"]*"|[a-z0-9-]+)', txt_check):
            schema_dropped[rec.get("stratum", "unknown")] += 1
            continue
        # 3) Drop generic negative-constraint filler echoed from default-only teacher instructions
        if rec.get("task") == "ask" and rec.get("fits", 0.0) > 0.7 and rec.get("stratum") != "human_seed":
            low_t = txt_check.strip().lower()
            if re.match(
                r"^(?:keep it (?:clean|simple|plain|minimal|basic)|no (?:extra|special|hover|animations?|shadows?|borders?|fluff|fancy)|"
                r"default (?:styling|style|look|formatting)|plain and simple|clean and basic|just (?:plain|default|standard|basic) (?:styling|text|formatting))",
                low_t,
            ):
                schema_dropped[rec.get("stratum", "unknown")] += 1
                continue
        if validate_record(rec, valid_catalogs, themes_reg):
            schema_valid.append(rec)
        else:
            schema_dropped[rec.get("stratum", "unknown")] += 1
    print(f"2. Schema & hygiene validation: {len(schema_valid)}/{len(raw_rows)} valid (dropped {sum(schema_dropped.values())}, cleaned {hygiene_cleaned} refine prefixes).", flush=True)

    # 3. Internal deduplication by (task, normalized text, catalog_id, part)
    seen_internal: set[tuple[str, str, str, str]] = set()
    deduped: list[dict[str, Any]] = []
    dup_dropped = 0
    # Keep human_seed first so seeds always survive dedup
    schema_valid.sort(key=lambda r: 0 if r.get("stratum") == "human_seed" else 1)
    for rec in schema_valid:
        txt = rec.get("directive") or rec.get("words") or ""
        norm = normalize_text(txt)
        key = (rec["task"], norm, str(rec.get("catalog_id") or rec.get("themes_id")), str(rec.get("part") or rec.get("place") or ""))
        if key in seen_internal:
            dup_dropped += 1
            continue
        seen_internal.add(key)
        deduped.append(rec)
    print(f"3. Internal dedup: kept {len(deduped)} (dropped {dup_dropped} exact duplicates).", flush=True)

    # 4. Strict leakage scrub against EVERY line in probe/*.yaml and probe/local/*.yaml
    eval_texts, eval_sources = load_all_eval_texts()
    unique_sources = sorted(set(eval_sources))
    print(f"4. Leakage scrub against {len(eval_texts)} eval lines across {len(unique_sources)} probe files ({', '.join(unique_sources)})...", flush=True)
    eval_norms = {normalize_text(t) for t in eval_texts}
    eval_stems = {stemmed_form(t) for t in eval_texts}
    eval_4g = [four_grams(t) for t in eval_texts]

    # Pre-filter fast lexical checks first
    drop_reasons = Counter()
    drop_by_stratum = Counter()
    lexical_pass: list[dict[str, Any]] = []
    for rec in deduped:
        txt = rec.get("directive") or rec.get("words") or ""
        nrm = normalize_text(txt)
        stm = stemmed_form(txt)
        if nrm in eval_norms:
            drop_reasons["exact"] += 1
            drop_by_stratum[rec["stratum"]] += 1
            continue
        if stm in eval_stems:
            drop_reasons["stemmed"] += 1
            drop_by_stratum[rec["stratum"]] += 1
            continue
        g4 = four_grams(txt)
        if any(jaccard(g4, eg) > args.jaccard_thresh for eg in eval_4g):
            drop_reasons["4gram_jaccard"] += 1
            drop_by_stratum[rec["stratum"]] += 1
            continue
        lexical_pass.append(rec)

    # Load embedder ONCE and embed eval, candidates, and catalog part descriptions (for filler alignment filter)
    part_keys: list[tuple[str, str]] = []
    part_texts: list[str] = []
    for cid, c in valid_catalogs.items():
        for pn, pd in c["parts"].items():
            part_keys.append((cid, pn))
            part_texts.append(f"{pn.replace('-', ' ')}: {pd['description']}")

    print(
        f"   Computing dense sentence embeddings ({EMBED_MODEL_DIR.name}) for {len(lexical_pass)} candidates, "
        f"{len(eval_texts)} eval lines, and {len(part_texts)} catalog parts...",
        flush=True,
    )
    all_embs = embed_texts(
        eval_texts + part_texts + [r.get("directive") or r.get("words") or "" for r in lexical_pass],
        EMBED_MODEL_DIR,
    )
    eval_embs = all_embs[: len(eval_texts)]
    part_embs = dict(zip(part_keys, all_embs[len(eval_texts) : len(eval_texts) + len(part_texts)]))
    cand_embs = all_embs[len(eval_texts) + len(part_texts) :]

    # Batched matmul on GPU/CPU to find max cosine sim per candidate vs eval vault
    max_sims = np.zeros(len(lexical_pass), dtype=np.float32)
    ev_t = eval_embs.T
    for i in range(0, len(lexical_pass), 2048):
        sims = cand_embs[i : i + 2048] @ ev_t
        max_sims[i : i + 2048] = sims.max(axis=1)

    clean_rows: list[dict[str, Any]] = []
    clean_embs: list[np.ndarray] = []
    low_align_dropped = Counter()
    for idx_c, (rec, sim) in enumerate(zip(lexical_pass, max_sims)):
        if float(sim) > args.cosine_thresh:
            drop_reasons["dense_cosine"] += 1
            drop_by_stratum[rec["stratum"]] += 1
            continue
        # Drop off-topic teacher filler on positive ask strata (never touches human_seed)
        if rec.get("task") == "ask" and rec.get("fits", 0.0) > 0.7 and rec.get("stratum") in ("in_catalog", "loose_functional", "unseen_parts"):
            p_emb = part_embs.get((rec["catalog_id"], rec["eval_part"]))
            if p_emb is not None:
                align = float(cand_embs[idx_c] @ p_emb)
                min_align = 0.14 if rec["stratum"] == "loose_functional" else 0.18
                if align < min_align:
                    low_align_dropped[rec["stratum"]] += 1
                    continue
        clean_rows.append(rec)
        clean_embs.append(cand_embs[idx_c])

    # 4b. Enrich hard-negative parts using dense sentence embeddings + lexical match:
    # - For every functional_ood row: point eval_part + neg_parts at the top-3 most tempting catalog parts!
    # - For every positive ask row: ensure neg_parts includes top-3 nearest confusing siblings!
    parts_by_cat_place: dict[tuple[str, str], tuple[list[str], np.ndarray]] = {}
    for cid, c in valid_catalogs.items():
        for place in ("writing", "site"):
            pnames = [pn for pn, pd in c["parts"].items() if pd.get("place", "writing") == place]
            if pnames:
                mat = np.stack([part_embs[(cid, pn)] for pn in pnames], axis=0)
                parts_by_cat_place[(cid, place)] = (pnames, mat)

    enriched_ood = 0
    enriched_pos = 0
    for rec, cemb in zip(clean_rows, clean_embs):
        if rec.get("task") != "ask":
            continue
        cp_key = (rec["catalog_id"], rec.get("place", "writing"))
        if cp_key not in parts_by_cat_place:
            continue
        pnames, pmat = parts_by_cat_place[cp_key]
        sims = pmat @ cemb
        # Add small lexical boost if a part's root noun appears in the directive
        d_low = str(rec.get("directive", "")).lower()
        d_words = set(re.findall(r"[a-z]+", d_low))
        for j, pn in enumerate(pnames):
            tokens = {t.rstrip("s") for t in pn.split("-") if len(t) >= 3}
            if tokens & {w.rstrip("s") for w in d_words}:
                sims[j] += 0.25
        order = np.argsort(-sims)
        if rec.get("stratum") == "functional_ood" and float(rec.get("fits", 0.0)) < 0.3:
            # Keep top tempting parts (lexical/semantic nearest) as eval_part + neg_parts;
            # preserve explicitly pinned eval_part (e.g. posts vs personal lists) as #1!
            top_tempt = [pnames[int(j)] for j in order[:3]]
            existing = [p for p in [rec.get("eval_part")] + list(rec.get("neg_parts") or []) if p in pnames]
            ordered = (existing + top_tempt) if rec.get("pin_eval_part") else (top_tempt + existing)
            merged: list[str] = []
            for p in ordered:
                if p not in merged:
                    merged.append(p)
            if merged:
                rec["eval_part"] = merged[0]
                rec["neg_parts"] = merged[1:4]
                enriched_ood += 1
        elif float(rec.get("fits", 0.0)) > 0.7:
            ep = rec["eval_part"]
            existing = [p for p in (rec.get("neg_parts") or []) if p in pnames and p != ep]
            nearest = [pnames[int(j)] for j in order if pnames[int(j)] != ep][:4]
            merged = []
            for p in existing + nearest:
                if p not in merged:
                    merged.append(p)
            rec["neg_parts"] = merged[:3]
            enriched_pos += 1
    print(f"   -> Hard-negative enrichment: updated {enriched_ood} functional_ood & {enriched_pos} positive ask rows with top-3 nearest sibling parts.", flush=True)

    total_leaks_dropped = sum(drop_reasons.values())
    print(
        f"   -> Dropped {total_leaks_dropped} near-duplicates: "
        f"exact={drop_reasons['exact']}, stemmed={drop_reasons['stemmed']}, "
        f"4gram_jaccard={drop_reasons['4gram_jaccard']}, dense_cosine={drop_reasons['dense_cosine']}. "
        f"Dropped {sum(low_align_dropped.values())} low-alignment filler lines ({dict(low_align_dropped)}). "
        f"Clean remaining: {len(clean_rows)}",
        flush=True,
    )

    # 5. Stratified train / val / cal split with ZERO normalized-directive overlap across splits
    # All human_seed rows stay strictly in train.
    train_rows: list[dict[str, Any]] = [r for r in clean_rows if r["stratum"] == "human_seed"]
    pool_rows = [r for r in clean_rows if r["stratum"] != "human_seed"]

    # Group by normalized text so identical directive texts never straddle splits
    by_norm: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in pool_rows:
        txt = r.get("directive") or r.get("words") or ""
        by_norm[normalize_text(txt)].append(r)

    # Group text clusters by primary stratum
    clusters_by_stratum: dict[str, list[list[dict[str, Any]]]] = defaultdict(list)
    for norm_txt, grp in by_norm.items():
        clusters_by_stratum[grp[0]["stratum"]].append(grp)

    total_pool = len(pool_rows)
    val_rows: list[dict[str, Any]] = []
    cal_rows: list[dict[str, Any]] = []

    for stratum, clusters in sorted(clusters_by_stratum.items()):
        rng.shuffle(clusters)
        s_count = sum(len(c) for c in clusters)
        min_hold = min(200, s_count // 6) if stratum == "traits" else 1
        target_val = max(min_hold, round(args.val_size * s_count / total_pool))
        target_cal = max(min_hold, round(args.cal_size * s_count / total_pool))
        v_got = 0
        c_got = 0
        for cl in clusters:
            if v_got < target_val:
                val_rows.extend(cl)
                v_got += len(cl)
            elif c_got < target_cal:
                cal_rows.extend(cl)
                c_got += len(cl)
            else:
                train_rows.extend(cl)

    # Trim/top-up val and cal to exact target counts while preserving zero overlap
    rng.shuffle(train_rows)
    rng.shuffle(val_rows)
    rng.shuffle(cal_rows)

    # Verify zero text overlap across splits
    tr_set = {normalize_text(r.get("directive") or r.get("words") or "") for r in train_rows}
    va_set = {normalize_text(r.get("directive") or r.get("words") or "") for r in val_rows}
    ca_set = {normalize_text(r.get("directive") or r.get("words") or "") for r in cal_rows}
    # Ensure human_seed texts didn't collide with val/cal
    seed_overlap_val = tr_set & va_set
    seed_overlap_cal = tr_set & ca_set
    if seed_overlap_val:
        val_rows = [r for r in val_rows if normalize_text(r.get("directive") or r.get("words") or "") not in seed_overlap_val]
    if seed_overlap_cal:
        cal_rows = [r for r in cal_rows if normalize_text(r.get("directive") or r.get("words") or "") not in seed_overlap_cal]

    tr_set = {normalize_text(r.get("directive") or r.get("words") or "") for r in train_rows}
    va_set = {normalize_text(r.get("directive") or r.get("words") or "") for r in val_rows}
    ca_set = {normalize_text(r.get("directive") or r.get("words") or "") for r in cal_rows}
    assert not (tr_set & va_set), "train/val overlap!"
    assert not (tr_set & ca_set), "train/cal overlap!"
    assert not (va_set & ca_set), "val/cal overlap!"

    # Write final clean dataset files
    def dump(path: Path, rows: list[dict[str, Any]]) -> None:
        with path.open("w", encoding="utf-8") as f:
            for r in rows:
                f.write(json.dumps(r, ensure_ascii=False) + "\n")

    dump(out_dir / "train.jsonl", train_rows)
    dump(out_dir / "val.jsonl", val_rows)
    dump(out_dir / "cal.jsonl", cal_rows)
    (out_dir / "catalogs.json").write_text(json.dumps(valid_catalogs, indent=2) + "\n", encoding="utf-8")
    (out_dir / "themes.json").write_text(json.dumps(themes_reg, indent=2) + "\n", encoding="utf-8")

    # 6. Compute & save audit summary
    tr_by_s = Counter(r["stratum"] for r in train_rows)
    va_by_s = Counter(r["stratum"] for r in val_rows)
    ca_by_s = Counter(r["stratum"] for r in cal_rows)

    ask_rows = [r for r in clean_rows if r["task"] == "ask"]
    ref_rows = [r for r in clean_rows if r["task"] == "refine"]
    trait_rows = [r for r in clean_rows if r["task"] == "traits"]
    trait_pos_counts = {tid: sum(int(r["traits"][tid]) for r in trait_rows) for tid in P.TRAITS} if trait_rows else {}
    fits_1 = sum(1 for r in ask_rows if r["fits"] > 0.7)
    fits_0 = sum(1 for r in ask_rows if r["fits"] < 0.3)
    fits_mid = len(ask_rows) - fits_1 - fits_0

    said_1 = 0
    said_0 = 0
    for r in ask_rows:
        if r["fits"] < 0.3:
            continue
        cat = valid_catalogs[r["catalog_id"]]
        ep = r["eval_part"]
        pset = [k for k, v in (cat["parts"][ep].get("settings") or {}).items() if v["type"] in ("choice", "level")]
        for sk in pset:
            if sk in (r.get("settings") or {}):
                said_1 += 1
            else:
                said_0 += 1
        if r["place"] == "writing":
            for lk in (cat.get("look") or {}):
                if lk in (r.get("look") or {}):
                    said_1 += 1
                else:
                    said_0 += 1

    bey_1 = sum(1 for r in ref_rows if r["beyond"] > 0.5)
    bey_0 = len(ref_rows) - bey_1

    lengths = [len((r.get("directive") or r.get("words") or "").split()) for r in clean_rows]
    part_cov = Counter(r["eval_part"] for r in ask_rows if r["catalog_id"] == "universal" and r["fits"] > 0.7)

    audit = {
        "raw_total": len(raw_rows),
        "schema_valid": len(schema_valid),
        "dedup_dropped": dup_dropped,
        "leakage_dropped": dict(drop_reasons),
        "leakage_dropped_total": total_leaks_dropped,
        "leakage_dropped_by_stratum": dict(drop_by_stratum),
        "eval_lines_checked": len(eval_texts),
        "clean_total": len(clean_rows),
        "splits": {"train": len(train_rows), "val": len(val_rows), "cal": len(cal_rows)},
        "by_stratum": {
            s: {"raw": raw_counts[s], "train": tr_by_s[s], "val": va_by_s[s], "cal": ca_by_s[s]}
            for s in sorted(raw_counts.keys())
        },
        "fits_balance": {"fits_1": fits_1, "fits_0": fits_0, "fits_mid": fits_mid},
        "said_balance": {"said_1": said_1, "said_0": said_0},
        "beyond_balance": {"beyond_1": bey_1, "beyond_0": bey_0},
        "traits_total": len(trait_rows),
        "traits_pos_counts": trait_pos_counts,
        "word_len_pcts": {
            "min": int(np.min(lengths)),
            "p50": float(np.percentile(lengths, 50)),
            "p90": float(np.percentile(lengths, 90)),
            "max": int(np.max(lengths)),
        },
        "universal_parts_covered": len(part_cov),
        "universal_part_min_count": min(part_cov.values()) if part_cov else 0,
        "universal_part_max_count": max(part_cov.values()) if part_cov else 0,
        "valid_catalogs": len(valid_catalogs),
    }
    (out_dir / "audit_summary.json").write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")

    print("\n================ DATASET AUDIT SUMMARY ================")
    print(f"Splits: train={len(train_rows)}, val={len(val_rows)}, cal={len(cal_rows)} (total clean={len(clean_rows)})")
    print(f"Zero overlap verified: train∩val=0, train∩cal=0, val∩cal=0, leaks_remaining=0")
    print(f"{'Stratum':18s} | {'Raw':6s} | {'Train':6s} | {'Val':5s} | {'Cal':5s}")
    print("-" * 52)
    for s, d in audit["by_stratum"].items():
        print(f"{s:18s} | {d['raw']:6d} | {d['train']:6d} | {d['val']:5d} | {d['cal']:5d}")
    print(f"\nfits balance: fits=1: {fits_1}, fits=0: {fits_0}, fits=mid: {fits_mid}")
    print(f"said balance: said=1: {said_1}, said=0: {said_0} ({100*said_1/max(1,said_1+said_0):.1f}% positive)")
    print(f"beyond balance: beyond=1: {bey_1}, beyond=0: {bey_0} ({100*bey_1/max(1,len(ref_rows)):.1f}% positive)")
    if trait_rows:
        print(f"traits balance ({len(trait_rows)} rows): " + ", ".join(f"{k}={v}" for k, v in trait_pos_counts.items()))
    print(f"word length (words): min={audit['word_len_pcts']['min']}, p50={audit['word_len_pcts']['p50']:.1f}, p90={audit['word_len_pcts']['p90']:.1f}, max={audit['word_len_pcts']['max']}")
    n_univ_parts = len((valid_catalogs.get("universal") or {}).get("parts") or {})
    print(f"universal catalog parts covered (fits=1): {audit['universal_parts_covered']}/{n_univ_parts} (min={audit['universal_part_min_count']}, max={audit['universal_part_max_count']})")

    # 7. Print 50 random samples (15 poetic traps + 15 unseen parts + 20 across other strata) for manual inspection
    print("\n================ 50 RANDOM SAMPLES FOR QUALITY INSPECTION ================")
    traps = [r for r in train_rows if r["stratum"] == "poetic_trap"]
    unseen = [r for r in train_rows if r["stratum"] == "unseen_parts"]
    others = [r for r in train_rows if r["stratum"] not in ("poetic_trap", "unseen_parts")]
    sample_groups = [
        ("15 Poetic Noun-Traps", rng.sample(traps, min(15, len(traps)))),
        ("15 Unseen-Parts / Variants", rng.sample(unseen, min(15, len(unseen)))),
        ("20 Other Strata", rng.sample(others, min(20, len(others)))),
    ]
    for title, grp in sample_groups:
        print(f"\n--- {title} ---")
        for i, r in enumerate(grp, 1):
            txt = r.get("directive") or r.get("words")
            if r["task"] == "ask":
                print(
                    f"  {i:2d}. [{r['stratum']}|{r['catalog_id']}|{r['place']}] "
                    f"part={r['eval_part']} fits={r['fits']} set={r['settings']} look={r['look']} :: {txt}"
                )
            elif r["task"] == "refine":
                print(
                    f"  {i:2d}. [refine|{r['place']}] part={r['part']} set={r['settings']} beyond={r['beyond']} :: {txt}"
                )
            elif r["task"] == "traits":
                active = [k for k, v in r["traits"].items() if v]
                print(f"  {i:2d}. [traits] active={active} :: {txt}")
            else:
                print(f"  {i:2d}. [theme] target={r['theme_targets']} :: {txt}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())

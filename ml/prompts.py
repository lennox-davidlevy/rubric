#!/usr/bin/env python3
"""Exact deterministic prompt & pair serialization for Rubric's local decision models.

Maps 1:1 to `src/core/questions.ts` (`partQuestion`, `detailQuestions`,
`lookQuestions`, `refineQuestions`, `themeQuestion`) so any catalog, skin,
custom user part, or variant works dynamically at inference time with zero
fixed-class heads.

Two representations share the exact same schema helpers:
  1. Causal LMs (`Qwen3-0.6B`, `Qwen3.5-0.8B`):
     - Step 1 (`part` / `theme`): static pinned catalog/theme prefix with
       single-token option keys + short dynamic suffix (~20 tokens), single-step
       logit readout over valid option key tokens. Option order is shuffled
       during training so the model always reads descriptions.
     - Step 2 (`ask` details + `look`) and `refine`: single-pass multi-position
       logit readout (`Segment` list with explicit `ReadoutSpec` boundaries).
       Each readout happens at the final token of a segment before a fixed
       neutral placeholder token (`" _\n"`), preventing BPE boundary merges and
       ensuring zero train/inference mismatch and ~50–65 ms 4-thread CPU cost.
  2. Encoder (`ModernBERT-base`):
     - Bi-encoder pairs `(query_text, candidate_text)` for `part` and `theme`.
     - Cross-encoder pairs `(query_text, structured_question_text)` for `fits`,
       `said`, `flag`, `look-said`, `told`, `beyond`, and option scoring.
"""

from __future__ import annotations

import random
from dataclasses import dataclass, field
from typing import Any, Callable

# 85 ASCII symbols verified as single tokens in both Qwen3 and Qwen3.5 tokenizers.
# Covers up to 85 parts or themes (universal writing=40, site=19, themes=72).
OPTION_KEYS: tuple[str, ...] = tuple(
    [chr(c) for c in range(ord("A"), ord("Z") + 1)]
    + [chr(c) for c in range(ord("a"), ord("z") + 1)]
    + [str(d) for d in range(10)]
    + list("!#$%&*+/<=>?@^~|;,.()[]")
)

YES_TOKEN_STR = "Yes"
NO_TOKEN_STR = "No"
PLACEHOLDER_SEG = " _ "


@dataclass(frozen=True)
class ReadoutSpec:
    """One decision logit readout attached to the last token of a prompt segment."""

    qid: str  # Exact Jev question id: "part", "fits:quote", "said:quote:size", "setting:quote:size", "look-said:shadow", "look:shadow", "told:quote:size", "beyond", "theme"
    head: str  # Calibration head group: "part", "fits", "said", "setting", "flag", "told", "beyond", "theme"
    qtype: str  # "noul" | "choice" | "score"
    option_names: tuple[str, ...]  # e.g. ("Yes", "No") or ("normal", "large") or part names
    option_keys: tuple[str, ...]  # Exact single-token strings whose logits are read


@dataclass
class CausalPrompt:
    """Segmented causal prompt supporting prefix pinning and exact multi-position readout.

    `prefix_text` is static per `(catalog, place)` (or static `look` schema) and
    can be pinned once in KV/recurrent memory. `segments` are tokenized and
    appended sequentially after `prefix_text`; whenever `slot` is not None, the
    decision logit is read at the LAST token of that segment (right before the
    next segment's neutral placeholder `" _\\n"`).
    """

    prefix_text: str
    segments: list[tuple[str, ReadoutSpec | None]] = field(default_factory=list)


def tokenize_causal_prompt(
    prompt: CausalPrompt,
    encode_fn: Callable[[str, bool], list[int]],
    *,
    add_special_to_prefix: bool = True,
) -> tuple[list[int], list[int], list[tuple[int, ReadoutSpec]]]:
    """Tokenize a CausalPrompt into (prefix_ids, suffix_ids, [(pos_in_suffix, spec)]).

    Tokenizes each segment independently so BPE merges can never cross a readout
    boundary, guaranteeing bit-identical readout indices between HuggingFace
    training and llama.cpp C++ inference.
    """
    prefix_ids = encode_fn(prompt.prefix_text, add_special_to_prefix) if prompt.prefix_text else []
    suffix_ids: list[int] = []
    readouts: list[tuple[int, ReadoutSpec]] = []
    first_seg = not bool(prefix_ids)
    for text, spec in prompt.segments:
        if not text:
            continue
        toks = encode_fn(text, add_special_to_prefix and first_seg)
        first_seg = False
        suffix_ids.extend(toks)
        if spec is not None:
            if not suffix_ids:
                raise ValueError(f"Empty token sequence before readout {spec.qid}")
            readouts.append((len(suffix_ids) - 1, spec))
    return prefix_ids, suffix_ids, readouts


# ── Catalog schema helpers ──────────────────────────────────────────────────


def asked_settings(part_def: dict[str, Any]) -> list[tuple[str, dict[str, Any]]]:
    """Return only settings asked of Jev (choice, level, flag), matching src/core/questions.ts."""
    out: list[tuple[str, dict[str, Any]]] = []
    for sname, sdef in (part_def.get("settings") or {}).items():
        if sdef.get("type") in ("choice", "level", "flag"):
            out.append((sname, sdef))
    return out


def asked_look(catalog: dict[str, Any], place: str) -> list[tuple[str, dict[str, Any]]]:
    if place != "writing":
        return []
    return [(k, v) for k, v in (catalog.get("look") or {}).items() if v.get("type") == "choice"]


def compact_setting_line(sname: str, sdef: dict[str, Any], option_order: list[tuple[str, str]] | None = None) -> tuple[str, tuple[str, ...], tuple[str, ...]]:
    """Format one setting compactly with single-token option keys.

    Returns (formatted_line, option_names, option_keys).
    For flag settings, returns Yes/No keys.
    """
    stype = sdef["type"]
    if stype == "flag":
        t_desc = sdef.get("true") or f"is {sname}"
        f_desc = sdef.get("false") or f"not {sname}"
        line = f"- {sname} (flag): Yes={t_desc}; No={f_desc}\n"
        return line, (YES_TOKEN_STR, NO_TOKEN_STR), (YES_TOKEN_STR, NO_TOKEN_STR)

    vals: dict[str, str] = sdef["values"] if stype == "choice" else sdef["levels"]
    default = sdef["default"]
    items = option_order if option_order is not None else list(vals.items())
    keys = OPTION_KEYS[: len(items)]
    parts_str = " | ".join(
        f"{k}:{v}{'*' if v == default else ''}={desc}" for k, (v, desc) in zip(keys, items)
    )
    line = f"- {sname}: {parts_str}\n"
    return line, tuple(v for v, _ in items), keys


def compact_settings_summary(part_def: dict[str, Any]) -> str:
    items: list[str] = []
    for sname, sdef in asked_settings(part_def):
        st = sdef["type"]
        if st == "flag":
            items.append(f"{sname}(flag)")
        else:
            vals = sdef["values"] if st == "choice" else sdef["levels"]
            items.append(f"{sname}({','.join(vals.keys())})")
    return "; ".join(items) if items else "none"


# ── Causal LM prompts (Step 1 part, Step 2 details+look, refine, theme) ─────


def build_causal_part_prompt(
    catalog: dict[str, Any],
    directive: str,
    place: str,
    page: str,
    *,
    rng: random.Random | None = None,
) -> CausalPrompt:
    """Step 1 (`part` choice): pinned catalog prefix + ~20-token directive suffix."""
    place_parts = [
        (pname, pdef["description"])
        for pname, pdef in catalog["parts"].items()
        if pdef.get("place", "writing") == place and pdef.get("origin") != "draft"
    ]
    if len(place_parts) > len(OPTION_KEYS):
        raise ValueError(f"Catalog has {len(place_parts)} parts (> {len(OPTION_KEYS)} option keys)")
    if rng is not None:
        place_parts = list(place_parts)
        rng.shuffle(place_parts)

    keys = OPTION_KEYS[: len(place_parts)]
    prefix_lines = ["Pick the closest web page part key.\nParts:\n"]
    for key, (pname, desc) in zip(keys, place_parts):
        prefix_lines.append(f"{key}: {pname} - {desc}\n")
    prefix_text = "".join(prefix_lines)

    spec = ReadoutSpec(
        qid="part",
        head="part",
        qtype="choice",
        option_names=tuple(pname for pname, _ in place_parts),
        option_keys=keys,
    )
    suffix = f"\nPage: {page}\nDirective: {directive}\nPart?"
    return CausalPrompt(prefix_text=prefix_text, segments=[(suffix, spec)])


def build_causal_look_prefix(
    catalog: dict[str, Any],
    *,
    rng: random.Random | None = None,
) -> tuple[str, dict[str, tuple[tuple[str, ...], tuple[str, ...]]]]:
    """Static pinned `look` prefix for writing Step-2 queries (~55 tokens)."""
    look_items = asked_look(catalog, "writing")
    lines = ["Look (*=default):\n"]
    look_meta: dict[str, tuple[tuple[str, ...], tuple[str, ...]]] = {}
    for lname, ldef in look_items:
        items = list(ldef["values"].items())
        if rng is not None:
            rng.shuffle(items)
        line, opt_names, opt_keys = compact_setting_line(lname, ldef, option_order=items)
        lines.append(line)
        look_meta[lname] = (opt_names, opt_keys)
    return "".join(lines), look_meta


def build_causal_step2_prompt(
    catalog: dict[str, Any],
    part_name: str,
    directive: str,
    place: str,
    page: str,
    *,
    include_look: bool = True,
    rng: random.Random | None = None,
) -> CausalPrompt:
    """Step 2 (`fits` + part settings + `look`) as ONE single-pass multi-readout prompt.

    For `writing` parts with `include_look=True`, `prefix_text` is the static
    `look` schema (pinnable once in KV/recurrent cache), so only ~45–65 new
    tokens are decoded per directive!
    """
    part_def = catalog["parts"][part_name]
    use_look = include_look and place == "writing" and bool(asked_look(catalog, place))

    prefix_text = ""
    look_meta: dict[str, tuple[tuple[str, ...], tuple[str, ...]]] = {}
    if use_look:
        prefix_text, look_meta = build_causal_look_prefix(catalog, rng=rng)

    header_lines = [
        f"\nPage: {page}\nDirective: {directive}\nPart: {part_name} - {part_def['description']}\n",
    ]
    p_settings = asked_settings(part_def)
    if rng is not None and len(p_settings) > 1:
        p_settings = list(p_settings)
        rng.shuffle(p_settings)

    setting_meta: list[tuple[str, dict[str, Any], tuple[str, ...], tuple[str, ...]]] = []
    if p_settings:
        header_lines.append("Settings (*=default):\n")
        for sname, sdef in p_settings:
            opt_order = None
            if sdef["type"] == "choice":
                opt_order = list(sdef["values"].items())
                if rng is not None:
                    rng.shuffle(opt_order)
            elif sdef["type"] == "level":
                # Keep ordered level descriptions in catalog order for `score` indices
                opt_order = list(sdef["levels"].items())
            line, opt_names, opt_keys = compact_setting_line(sname, sdef, option_order=opt_order)
            header_lines.append(line)
            setting_meta.append((sname, sdef, opt_names, opt_keys))

    header_lines.append("Q: f?")
    segments: list[tuple[str, ReadoutSpec | None]] = [
        (
            "".join(header_lines),
            ReadoutSpec(
                qid=f"fits:{part_name}",
                head="fits",
                qtype="noul",
                option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
                option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
            ),
        )
    ]

    for sname, sdef, opt_names, opt_keys in setting_meta:
        stype = sdef["type"]
        if stype == "flag":
            segments.append((PLACEHOLDER_SEG + f"g:{sname}?", ReadoutSpec(
                qid=f"setting:{part_name}:{sname}",
                head="flag",
                qtype="noul",
                option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
                option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
            )))
        else:
            segments.append((PLACEHOLDER_SEG + f"s:{sname}?", ReadoutSpec(
                qid=f"said:{part_name}:{sname}",
                head="said",
                qtype="noul",
                option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
                option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
            )))
            segments.append((PLACEHOLDER_SEG + f"v:{sname}?", ReadoutSpec(
                qid=f"setting:{part_name}:{sname}",
                head="setting",
                qtype="choice" if stype == "choice" else "score",
                option_names=opt_names,
                option_keys=opt_keys,
            )))

    if use_look:
        for lname, (opt_names, opt_keys) in look_meta.items():
            segments.append((PLACEHOLDER_SEG + f"ls:{lname}?", ReadoutSpec(
                qid=f"look-said:{lname}",
                head="said",
                qtype="noul",
                option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
                option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
            )))
            segments.append((PLACEHOLDER_SEG + f"lv:{lname}?", ReadoutSpec(
                qid=f"look:{lname}",
                head="setting",
                qtype="choice",
                option_names=opt_names,
                option_keys=opt_keys,
            )))

    return CausalPrompt(prefix_text=prefix_text, segments=segments)


def build_causal_refine_prompt(
    catalog: dict[str, Any],
    part_name: str,
    words: str,
    place: str,
    page: str,
    *,
    rng: random.Random | None = None,
) -> CausalPrompt:
    """Single-pass multi-readout prompt for `refineQuestions(catalog, part)`.

    Reuses the static pinned `look` prefix for `writing` parts so refine only
    decodes ~70–100 new tokens on CPU.
    """
    part_def = catalog["parts"][part_name]
    use_look = place == "writing" and bool(asked_look(catalog, place))
    prefix_text = ""
    look_meta: dict[str, tuple[tuple[str, ...], tuple[str, ...]]] = {}
    if use_look:
        prefix_text, look_meta = build_causal_look_prefix(catalog, rng=rng)

    p_settings = asked_settings(part_def)
    if rng is not None and len(p_settings) > 1:
        p_settings = list(p_settings)
        rng.shuffle(p_settings)

    lines = [
        f"\nRefine.\nPage: {page}\nPart: {part_name} - {part_def['description']}\nWords: {words}\n"
    ]
    meta: list[tuple[str, dict[str, Any], tuple[str, ...], tuple[str, ...]]] = []
    if p_settings:
        lines.append("Settings (*=default):\n")
        for sname, sdef in p_settings:
            opt_order = None
            if sdef["type"] == "choice":
                opt_order = list(sdef["values"].items())
                if rng is not None:
                    rng.shuffle(opt_order)
            elif sdef["type"] == "level":
                opt_order = list(sdef["levels"].items())
            line, opt_names, opt_keys = compact_setting_line(sname, sdef, option_order=opt_order)
            lines.append(line)
            meta.append((sname, sdef, opt_names, opt_keys))

    lines.append("Q: ")
    segments: list[tuple[str, ReadoutSpec | None]] = []
    prefix_chunk = "".join(lines)

    for idx, (sname, sdef, opt_names, opt_keys) in enumerate(meta):
        lead = prefix_chunk if idx == 0 else PLACEHOLDER_SEG
        segments.append((lead + f"t:{sname}?", ReadoutSpec(
            qid=f"told:{part_name}:{sname}",
            head="told",
            qtype="noul",
            option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
            option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
        )))
        stype = sdef["type"]
        if stype == "flag":
            segments.append((PLACEHOLDER_SEG + f"g:{sname}?", ReadoutSpec(
                qid=f"setting:{part_name}:{sname}",
                head="flag",
                qtype="noul",
                option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
                option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
            )))
        else:
            segments.append((PLACEHOLDER_SEG + f"v:{sname}?", ReadoutSpec(
                qid=f"setting:{part_name}:{sname}",
                head="setting",
                qtype="choice" if stype == "choice" else "score",
                option_names=opt_names,
                option_keys=opt_keys,
            )))

    if use_look:
        for lname, (opt_names, opt_keys) in look_meta.items():
            lead = prefix_chunk if not segments else PLACEHOLDER_SEG
            segments.append((lead + f"t:{lname}?", ReadoutSpec(
                qid=f"told:{part_name}:{lname}",
                head="told",
                qtype="noul",
                option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
                option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
            )))
            segments.append((PLACEHOLDER_SEG + f"v:{lname}?", ReadoutSpec(
                qid=f"setting:{part_name}:{lname}",
                head="setting",
                qtype="choice",
                option_names=opt_names,
                option_keys=opt_keys,
            )))

    lead = prefix_chunk if not segments else PLACEHOLDER_SEG
    segments.append((lead + "b?", ReadoutSpec(
        qid="beyond",
        head="beyond",
        qtype="noul",
        option_names=(YES_TOKEN_STR, NO_TOKEN_STR),
        option_keys=(YES_TOKEN_STR, NO_TOKEN_STR),
    )))
    return CausalPrompt(prefix_text=prefix_text, segments=segments)


def build_causal_theme_prompt(
    themes: list[tuple[str, str]],
    words: str,
    *,
    rng: random.Random | None = None,
) -> CausalPrompt:
    """Single-step pinned prompt for `rankThemes(themes, words)`."""
    if len(themes) > len(OPTION_KEYS):
        raise ValueError(f"Too many themes ({len(themes)} > {len(OPTION_KEYS)})")
    items = list(themes)
    if rng is not None:
        rng.shuffle(items)
    keys = OPTION_KEYS[: len(items)]
    prefix_lines = ["Pick the best website theme key.\nThemes:\n"]
    for key, (name, desc) in zip(keys, items):
        prefix_lines.append(f"{key}: {name} - {desc}\n")
    spec = ReadoutSpec(
        qid="theme",
        head="theme",
        qtype="choice",
        option_names=tuple(name for name, _ in items),
        option_keys=keys,
    )
    return CausalPrompt(
        prefix_text="".join(prefix_lines),
        segments=[(f"\nDirective: {words}\nTheme?", spec)],
    )


# ── ModernBERT encoder pair builders ────────────────────────────────────────


def encoder_query(directive: str, page: str) -> str:
    return f"[{page}] {directive}"


def encoder_part_candidate(part_name: str, description: str) -> str:
    return f"{part_name}: {description}"


def encoder_theme_candidate(theme_name: str, description: str) -> str:
    return f"theme {theme_name}: {description}"


def encoder_fits_pair(directive: str, page: str, part_name: str, part_def: dict[str, Any]) -> tuple[str, str]:
    summary = compact_settings_summary(part_def)
    return (
        encoder_query(directive, page),
        f"fits | {part_name}: {part_def['description']} | settings: {summary}",
    )


def encoder_said_pair(directive: str, page: str, part_name: str, sname: str, sdef: dict[str, Any]) -> tuple[str, str]:
    vals = sdef["values"] if sdef["type"] == "choice" else sdef["levels"]
    non_def = "; ".join(f"{k}={v}" for k, v in vals.items() if k != sdef["default"])
    return (
        encoder_query(directive, page),
        f"said | {part_name}.{sname} (non-default: {non_def})",
    )


def encoder_look_said_pair(directive: str, page: str, lname: str, ldef: dict[str, Any]) -> tuple[str, str]:
    non_def = "; ".join(f"{k}={v}" for k, v in ldef["values"].items() if k != ldef["default"])
    return (
        encoder_query(directive, page),
        f"look-said | {lname} (non-default: {non_def})",
    )


def encoder_flag_pair(directive: str, page: str, part_name: str, sname: str, sdef: dict[str, Any]) -> tuple[str, str]:
    t_desc = sdef.get("true") or f"{part_name} is {sname}"
    f_desc = sdef.get("false") or f"{part_name} is not {sname}"
    return (
        encoder_query(directive, page),
        f"flag | {part_name}.{sname}: yes={t_desc}; no={f_desc}",
    )


def encoder_option_pairs(
    directive: str,
    page: str,
    scope: str,
    sname: str,
    values: dict[str, str],
) -> list[tuple[str, tuple[str, str]]]:
    q = encoder_query(directive, page)
    return [(v, (q, f"option | {scope}.{sname} = {v}: {desc}")) for v, desc in values.items()]


def encoder_told_pair(words: str, page: str, part_name: str, sname: str, sdef: dict[str, Any]) -> tuple[str, str]:
    if sdef["type"] == "flag":
        vals_str = f"yes={sdef.get('true') or sname}; no={sdef.get('false') or 'not ' + sname}"
    else:
        vals = sdef["values"] if sdef["type"] == "choice" else sdef["levels"]
        vals_str = "; ".join(f"{k}={v}" for k, v in vals.items())
    return (
        f"[refine:{part_name}:{page}] {words}",
        f"told | {part_name}.{sname} ({vals_str})",
    )


def encoder_beyond_pair(words: str, page: str, part_name: str, part_def: dict[str, Any], catalog: dict[str, Any], place: str) -> tuple[str, str]:
    all_s = asked_settings(part_def) + asked_look(catalog, place)
    covered = "; ".join(
        f"{n}({','.join((s['values'] if s['type']=='choice' else s['levels']).keys()) if s['type']!='flag' else 'flag'})"
        for n, s in all_s
    ) or "none"
    return (
        f"[refine:{part_name}:{page}] {words}",
        f"beyond | {part_name}: {part_def['description']} | covered: {covered}",
    )

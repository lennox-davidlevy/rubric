#!/usr/bin/env python3
"""Sitting 2 synthetic dataset generator (100% Apache-2.0 local teacher on RTX 5090).

Synthesizes ~40,000–50,000 diverse, natural writer directives across all 3 Jev
tasks (`ask`, `refine`, `rankThemes`) and 7 explicit strata, seeded by David's
hand-written phrasing bank (`ml/seeds/human-phrases.yaml`) and catalog schemas
(`catalogs/universal/catalog.yaml`, `catalogs/blog/catalog.yaml`,
`catalogs/universal/themes.yaml`).

Zero Jev distillation: never reads `probe/runs/` or `probe/*.yaml` or `probe/local/*.yaml`.
Outputs raw per-stratum JSONL files + synthetic catalog registry under
`ml/artifacts/data/raw/` for `ml/audit_data.py` to validate, scrub for zero
eval leakage, and stratify into train / val / cal splits.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import re
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import requests
import torch
import yaml
from transformers import AutoModelForCausalLM, AutoTokenizer

import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
import prompts as P

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_TEACHER = REPO_ROOT / "ml" / "artifacts" / "teacher" / "Qwen3-8B"
DEFAULT_OUT_DIR = REPO_ROOT / "ml" / "artifacts" / "data" / "raw"
SEEDS_PATH = REPO_ROOT / "ml" / "seeds" / "human-phrases.yaml"
UNIVERSAL_CATALOG = REPO_ROOT / "catalogs" / "universal" / "catalog.yaml"
BLOG_CATALOG = REPO_ROOT / "catalogs" / "blog" / "catalog.yaml"
THEMES_YAML = REPO_ROOT / "catalogs" / "universal" / "themes.yaml"

NAME_RE = re.compile(r"^[a-z][a-z0-9-]*$")

CONFUSABLE_PAIRS: list[tuple[str, str, str]] = [
    ("quote", "testimonial", "writing"),
    ("callout", "sidenote", "writing"),
    ("cards", "columns", "writing"),
    ("cards", "section", "writing"),
    ("cards", "gallery", "writing"),
    ("section", "divider", "writing"),
    ("tabs", "fold", "writing"),
    ("steps", "timeline", "writing"),
    ("stats", "progress", "writing"),
    ("video", "embed", "writing"),
    ("video", "audio", "writing"),
    ("figure", "gallery", "writing"),
    ("buttons", "call-to-action", "writing"),
    ("buttons", "download", "writing"),
    ("buttons", "pdf", "writing"),
    ("posts", "cards", "writing"),
    ("contact-form", "subscribe", "writing"),
    ("table", "pricing", "writing"),
    ("diagram", "chart", "writing"),
    ("hero", "lead", "writing"),
    ("quote", "lead", "writing"),
    ("callout", "section", "writing"),
    ("download", "pdf", "writing"),
    ("header", "banner", "site"),
    ("header", "cover", "site"),
    ("page-contents", "reading-progress", "site"),
    ("sidebar", "page-contents", "site"),
    # Catalog v16/v17 new parts and their nearest siblings
    ("verse", "quote", "writing"),
    ("dialogue", "quote", "writing"),
    ("dialogue", "fold", "writing"),
    ("profile", "hero", "writing"),
    ("profile", "people", "writing"),
    ("profile", "testimonial", "writing"),
    ("review", "stats", "writing"),
    ("review", "testimonial", "writing"),
    ("review", "pricing", "writing"),
    ("review", "columns", "writing"),
    ("chart", "stats", "writing"),
    ("section", "quote", "writing"),
    ("section", "posts", "writing"),
    ("section", "table", "writing"),
    ("section", "contact-form", "writing"),
    ("section", "figure", "writing"),
    ("compare", "gallery", "writing"),
    ("compare", "columns", "writing"),
    ("compare", "figure", "writing"),
    ("series", "related", "site"),
    ("series", "pager", "site"),
    ("series", "page-contents", "site"),
    ("to-top", "footer", "site"),
    ("to-top", "reading-progress", "site"),
]

CONFUSABLE_MAP: dict[str, list[str]] = {}
for a, b, _ in CONFUSABLE_PAIRS:
    CONFUSABLE_MAP.setdefault(a, []).append(b)
    CONFUSABLE_MAP.setdefault(b, []).append(a)

VOICES = [
    "a casual personal blogger writing quickly in lowercase",
    "a terse software engineer using short shorthand",
    "an essayist or journalist describing what the reader should experience",
    "a small-business owner setting up a website with everyday plain English",
    "a writer typing quick imperfect notes (occasional abbreviations or casual phrasing)",
    "a designer thinking in layout and visual hierarchy terms",
]

POETIC_STYLES = [
    ("surreal emotional mood", "invokes a specific strange memory, nostalgia, or emotional feeling (like an empty airport at 3am, rain on a bus window, forgetting to eat dinner)"),
    ("vintage physical craft", "styled like a tangible physical artifact (crumpled receipt, letterpress chapbook, wax seal, brass hotel tag, typewriter index card, library slip)"),
    ("hand-drawn illustration", "asks for custom hand-drawn, watercolor, charcoal, botanical ink, chalk, or collage artwork"),
    ("bespoke animation and physics", "asks for custom motion, interactive physics, glowing CRT scanlines, drifting snow/ash, peeling origami, or kinetic effects"),
    ("nostalgic object metaphor", "reimagines the UI element as a quirky real-world object (dented rural mailbox, cinema marquee, vinyl groove, jukebox, corkboard with yarn)"),
    ("bespoke mood plus real layout words", "combines ordinary size/alignment/layout words with an impossible bespoke aesthetic texture, scent, or custom art direction"),
]

FUNCTIONAL_OOD_TOPICS_WRITING = [
    "interactive mortgage, loan, tip, BMI, compound-interest, or carbon-footprint calculator",
    "multiple-choice quiz, trivia game, personality test, or spaced-repetition flashcards",
    "live reader poll, upvote widget, star-rating voting system, or emoji reaction bar",
    "live ticking countdown timer, stopwatch, pomodoro clock, or world time-zone converter",
    "real-time stock ticker, live sports scoreboard, live weather radar, or flight tracker",
    "user login box, signup/OAuth portal, paywall gate, or member dashboard",
    "e-commerce shopping cart, checkout form, Stripe payment box, or coupon code applicator",
    "appointment booking calendar, meeting scheduler, or hotel room availability picker",
    "drag-and-drop file uploader, image cropper, or browser-based PDF merger",
    "collaborative live whiteboard, shared rich-text editor, or real-time drawing canvas",
    "interactive 3D CAD viewer, WebGL globe, virtual room tour, or AR product preview",
    "playable browser mini-game (chess, sudoku, wordle, snake, crossword, minesweeper)",
    "editable spreadsheet with live formulas, Kanban task board, or interactive Gantt planner",
    "interactive data table with live search, multi-column filtering, inline editing, and CSV export",
    "interactive chart with hover tooltips, zoomable date range sliders, and live API polling",
    "interactive map with turn-by-turn routing, live traffic overlay, and filterable pins",
    "music drum machine, synthesizer keyboard, guitar tuner, or multitrack audio mixer",
    "interactive code sandbox that compiles and runs Python/JS live in the browser",
    "AI chat assistant widget, live customer support chat, or voice-to-text recorder",
    "color palette generator, gradient builder, font pairing tester, or regex debugger",
]

FUNCTIONAL_OOD_TOPICS_SITE = [
    "GDPR cookie consent popup banner with granular privacy toggle modal",
    "floating live customer support chat bubble in the bottom corner",
    "exit-intent promotional popup modal with spinning discount wheel",
    "user account profile dropdown with notifications bell and unread badge",
    "shopping bag drawer showing live cart item count and subtotal",
    "floating music player bar persisting across page navigation",
    "site-wide notification toast stack for real-time order alerts",
    "accessibility toolbar with text-to-speech screen reader and dyslexia font switcher",
    "paywall meter bar showing how many free articles remain this month",
    "floating back-to-top rocket button with scroll-triggered confetti",
    "live visitor counter badge showing how many people are currently online",
    "interactive command palette modal (Cmd+K) running custom actions and plugins",
]

UNSEEN_PART_DOMAINS = [
    "sports box score summary", "guitar chord diagram block", "weather forecast strip",
    "podcast chapter timestamps", "day-by-day travel itinerary", "coffee tasting notes card",
    "film review scorecard", "board game complexity box", "hardware spec sheet",
    "REST API endpoint reference", "keyboard shortcut cheat sheet", "nutrition facts panel",
    "university course syllabus block", "garden planting calendar", "workout routine log",
    "pour-over brew guide", "backpacking gear weight breakdown", "museum artifact plaque",
    "train departure timetable", "birdwatching field sighting card", "cocktail ingredient spec",
    "vintage vinyl record metadata", "software deprecation notice", "release compatibility matrix",
    "event schedule agenda", "book club discussion prompts", "hiking trail elevation summary",
    "chess opening position note", "wine pairing table", "camera EXIF photo metadata",
    "comic panel strip", "dramatic dialogue script block", "poetry stanza with line numbers",
    "musical setlist", "laboratory experiment protocol", "architectural room dimensions",
    "patent claim breakdown", "legal clause summary box", "restaurant menu section",
    "flight boarding pass card", "real estate property summary", "car maintenance log",
    "aquarium water parameter log", "fermentation batch tracker", "knitting stitch gauge box",
    "astronomy sky-viewing alert", "volunteer shift roster", "scholarship deadline notice",
    "internship role listing", "open-source sponsor wall", "bug bounty severity guide",
    "database migration summary", "CLI flag reference block", "system status incident update",
    "podcast guest credits", "film cast and crew list", "album track review strip",
    "neighborhood walkability card", "language flash phrase card", "etymology word origin box",
    "historical primary source excerpt", "statistical hypothesis box", "theorem and proof block",
    "chemical safety datasheet summary", "medical dosage disclaimer strip", "pet adoption profile",
    "plant care requirements card", "bicycle geometry chart", "sailboat rig specification",
    "climbing route beta card", "ski resort snow report", "surf swell forecast block",
]

UNSEEN_VARIANT_IDEAS = [
    ("quote", "blueprint", "drawn on crisp blue architectural blueprint grid paper with white technical lettering"),
    ("quote", "typewriter", "typed in monospace ink on a narrow slip of ivory paper with faint ribbon texture"),
    ("quote", "editorial-rule", "framed by thick double horizontal rules above and below with a bold oversized opening mark"),
    ("quote", "marginalia", "indented sharply with a vertical accent bar and small-caps attribution tucked underneath"),
    ("callout", "masking-tape", "looks like a cream paper note held down at the top by a strip of translucent tape"),
    ("callout", "terminal-box", "drawn inside an ASCII-style monospace box with a dark slate header bar"),
    ("callout", "ribbon-tab", "carries a small folded bookmark ribbon flag protruding from the top left edge"),
    ("callout", "chalkboard", "set on a matte charcoal slate background with crisp chalk-white borders"),
    ("divider", "knot", "a centered braided Celtic knot emblem flanked by tapering hairlines"),
    ("divider", "asterism", "three centered triangular printer stars with wide breathing room"),
    ("divider", "dotted-rail", "a sparse row of widely spaced small square dots running across the measure"),
    ("divider", "double-rule", "a bold upper rule paired closely with a hairline rule beneath it"),
    ("figure", "filmstrip", "bordered top and bottom with dark 35mm sprocket holes like a film negative frame"),
    ("figure", "shadowbox", "recessed inside a deep beveled wooden gallery frame effect"),
    ("figure", "postcard", "framed with a crisp white postcard margin and a subtle diagonal airmail corner mark"),
    ("figure", "ink-plate", "set with a classic thin double-rule copperplate etching border and italic plate number"),
    ("cards", "index-card", "styled like lined paper index cards with a pale red top rule and light blue horizontal lines"),
    ("cards", "ticket-stub", "shaped with semicircular perforated notches on the left and right edges like event tickets"),
    ("cards", "folder-tab", "each box carries a raised manila folder tab across its top-left corner"),
    ("cards", "ledger-slip", "styled like minimalist accounting ledger slips with fine vertical column hairlines"),
    ("section", "notebook-page", "backed by subtle faint dot-grid stationery paper"),
    ("section", "newspaper-column", "framed by classic broadsheet column rules and a small running kicker line"),
    ("steps", "subway-line", "connected vertically by a bold transit-map line with colored circular station stops"),
    ("timeline", "roman-ledger", "uses classic serif Roman-numeral markers along a fine double vertical spine"),
]


class LocalTeacher:
    """Batched BF16 Qwen3-8B generator on RTX 5090 with no-think ChatML formatting."""

    def __init__(self, model_dir: Path, batch_size: int = 32) -> None:
        self.batch_size = batch_size
        print(f"Loading teacher {model_dir} in BF16 on CUDA...", flush=True)
        self.tok = AutoTokenizer.from_pretrained(model_dir, padding_side="left")
        if self.tok.pad_token_id is None:
            self.tok.pad_token = self.tok.eos_token
        self.model = AutoModelForCausalLM.from_pretrained(
            model_dir,
            dtype=torch.bfloat16,
            attn_implementation="sdpa",
            device_map="cuda",
            use_kernels=False,
        )
        self.model.eval()
        print("Teacher loaded.", flush=True)

    def format_prompt(self, system: str, user: str) -> str:
        return (
            f"<|im_start|>system\n{system}<|im_end|>\n"
            f"<|im_start|>user\n{user}<|im_end|>\n"
            "<|im_start|>assistant\n<think>\n\n</think>\n\n"
        )

    @torch.inference_mode()
    def generate_batch(
        self,
        prompts: list[tuple[str, str]],
        *,
        max_new_tokens: int = 320,
        temperature: float = 0.92,
        top_p: float = 0.95,
    ) -> list[str]:
        outputs: list[str] = []
        t0 = time.perf_counter()
        n = len(prompts)
        for i in range(0, n, self.batch_size):
            chunk = prompts[i : i + self.batch_size]
            texts = [self.format_prompt(s, u) for s, u in chunk]
            enc = self.tok(texts, padding=True, truncation=True, max_length=1536, return_tensors="pt").to("cuda")
            in_len = enc["input_ids"].shape[1]
            gen = self.model.generate(
                **enc,
                max_new_tokens=max_new_tokens,
                do_sample=True,
                temperature=temperature,
                top_p=top_p,
                pad_token_id=self.tok.pad_token_id,
                eos_token_id=self.tok.eos_token_id,
            )
            for row in gen:
                out_ids = row[in_len:]
                outputs.append(self.tok.decode(out_ids, skip_special_tokens=True).strip())
            if ((i // self.batch_size) + 1) % 10 == 0 or i + self.batch_size >= n:
                elapsed = time.perf_counter() - t0
                done = min(i + self.batch_size, n)
                print(f"    generated {done}/{n} prompts ({elapsed:.1f}s)", flush=True)
        return outputs

    @torch.inference_mode()
    def score_yes_no_batch(
        self,
        prompts: list[tuple[str, str]],
        *,
        batch_size: int = 96,
    ) -> list[float]:
        """Fast single-forward-pass P(Yes) verifier on GPU (no autoregressive decoding)."""
        if not prompts:
            return []
        yes_id = self.tok.encode("Yes", add_special_tokens=False)[0]
        no_id = self.tok.encode("No", add_special_tokens=False)[0]
        probs: list[float] = []
        t0 = time.perf_counter()
        n = len(prompts)
        for i in range(0, n, batch_size):
            chunk = prompts[i : i + batch_size]
            texts = [self.format_prompt(s, u) for s, u in chunk]
            enc = self.tok(texts, padding=True, truncation=True, max_length=512, return_tensors="pt").to("cuda")
            hidden = self.model.model(**enc, use_cache=False).last_hidden_state[:, -1, :]
            # Project only the Yes/No rows of lm_head for near-zero VRAM!
            w_yn = self.model.lm_head.weight[[yes_id, no_id]]
            logits_yn = torch.nn.functional.linear(hidden, w_yn)
            diff = (logits_yn[:, 0] - logits_yn[:, 1]).float()
            p = torch.sigmoid(diff).cpu().tolist()
            probs.extend(float(x) for x in p)
            if ((i // batch_size) + 1) % 25 == 0 or i + batch_size >= n:
                done = min(i + batch_size, n)
                print(f"    verified {done}/{n} checks ({time.perf_counter() - t0:.1f}s)", flush=True)
        return probs


class LlamaServerTeacher:
    """Concurrent local llama-server teacher (e.g. Qwen4-35B-A3B on RTX 5090).

    Uses `/v1/chat/completions` with `chat_template_kwargs: {"enable_thinking": false}`
    for phrasing generation and `/completion` with `n_predict: 1, n_probs: 16` for exact
    single-token Yes/No probability extraction.
    """

    def __init__(self, base_url: str, *, gen_workers: int = 10, yn_workers: int = 16) -> None:
        self.base_url = base_url.rstrip("/")
        self.gen_workers = max(1, gen_workers)
        self.yn_workers = max(1, yn_workers)
        self.sess = requests.Session()
        pool = max(self.gen_workers, self.yn_workers) * 2
        adapter = requests.adapters.HTTPAdapter(pool_connections=pool, pool_maxsize=pool)
        self.sess.mount("http://", adapter)
        self.sess.mount("https://", adapter)

        # Verify server health
        h = self.sess.get(f"{self.base_url}/health", timeout=10)
        h.raise_for_status()
        if h.json().get("status") != "ok":
            raise RuntimeError(f"llama-server not healthy: {h.text}")

        # Probe exact native no-think template via /apply-template once
        self._sys_ph = "__RUBRIC_SYS_PH__"
        self._usr_ph = "__RUBRIC_USR_PH__"
        self._raw_template = (
            "<|im_start|>system\nReasoning effort is set to off.<|im_end|>\n"
            f"<|im_start|>system\n{self._sys_ph}<|im_end|>\n"
            f"<|im_start|>user\n{self._usr_ph}<|im_end|>\n"
            "<|im_start|>assistant\n<think></think>"
        )
        try:
            rt = self.sess.post(
                f"{self.base_url}/apply-template",
                json={
                    "messages": [
                        {"role": "system", "content": self._sys_ph},
                        {"role": "user", "content": self._usr_ph},
                    ],
                    "chat_template_kwargs": {"enable_thinking": False},
                },
                timeout=10,
            )
            if rt.status_code == 200:
                tpl = rt.json().get("prompt")
                if isinstance(tpl, str) and self._sys_ph in tpl and self._usr_ph in tpl:
                    self._raw_template = tpl
        except Exception:
            pass

        # Cumulative telemetry for reporting
        self.stats = {
            "gen_prompts": 0,
            "gen_tokens": 0,
            "gen_sec": 0.0,
            "yn_checks": 0,
            "yn_sec": 0.0,
        }
        print(
            f"Connected to llama-server teacher at {self.base_url} "
            f"(gen_workers={self.gen_workers}, yn_workers={self.yn_workers}).",
            flush=True,
        )

    def format_prompt(self, system: str, user: str) -> str:
        return self._raw_template.replace(self._sys_ph, system).replace(self._usr_ph, user)

    def _post_with_retry(self, path: str, payload: dict[str, Any], timeout: float = 120.0) -> dict[str, Any]:
        last_err: Exception | None = None
        for attempt in range(4):
            try:
                r = self.sess.post(f"{self.base_url}{path}", json=payload, timeout=timeout)
                r.raise_for_status()
                return r.json()
            except Exception as e:
                last_err = e
                time.sleep(0.4 * (attempt + 1))
        raise RuntimeError(f"llama-server {path} failed after retries: {last_err}")

    def generate_batch(
        self,
        prompts: list[tuple[str, str]],
        *,
        max_new_tokens: int = 320,
        temperature: float = 0.92,
        top_p: float = 0.95,
    ) -> list[str]:
        if not prompts:
            return []
        n = len(prompts)
        t0 = time.perf_counter()
        toks_sum = 0

        def run_one(item: tuple[str, str]) -> tuple[str, int]:
            sys_msg, user_msg = item
            data = self._post_with_retry(
                "/v1/chat/completions",
                {
                    "messages": [
                        {"role": "system", "content": sys_msg},
                        {"role": "user", "content": user_msg},
                    ],
                    "max_tokens": max_new_tokens,
                    "temperature": temperature,
                    "top_p": top_p,
                    "top_k": 20,
                    "min_p": 0.0,
                    "chat_template_kwargs": {"enable_thinking": False},
                },
            )
            content = str((data["choices"][0]["message"].get("content") or "")).strip()
            # Defensive strip if a stray think block ever appears
            content = re.sub(r"<think>.*?</think>\s*", "", content, flags=re.DOTALL).strip()
            c_toks = int((data.get("usage") or {}).get("completion_tokens") or 0)
            return content, c_toks

        outputs: list[str] = [""] * n
        done = 0
        with ThreadPoolExecutor(max_workers=self.gen_workers) as ex:
            for idx, (text, c_toks) in enumerate(ex.map(run_one, prompts)):
                outputs[idx] = text
                toks_sum += c_toks
                done += 1
                if done % 64 == 0 or done == n:
                    dt = max(1e-6, time.perf_counter() - t0)
                    print(
                        f"    generated {done}/{n} prompts ({dt:.1f}s, {toks_sum/dt:.1f} tok/s)",
                        flush=True,
                    )
        dt_total = time.perf_counter() - t0
        self.stats["gen_prompts"] += n
        self.stats["gen_tokens"] += toks_sum
        self.stats["gen_sec"] += dt_total
        return outputs

    @staticmethod
    def _extract_yes_no_prob(entries: list[dict[str, Any]]) -> float:
        lp_yes: float | None = None
        lp_no: float | None = None
        for e in entries:
            tok = str(e.get("token") or e.get("tok_str") or "").strip().lower()
            if "logprob" in e:
                lp = float(e["logprob"])
            elif "prob" in e:
                lp = math.log(max(float(e["prob"]), 1e-12))
            else:
                continue
            if tok == "yes":
                lp_yes = lp if lp_yes is None else max(lp_yes, lp)
            elif tok == "no":
                lp_no = lp if lp_no is None else max(lp_no, lp)
        if lp_yes is None and lp_no is None:
            return 0.5
        if lp_yes is None:
            lp_yes = -20.0
        if lp_no is None:
            lp_no = -20.0
        diff = max(-30.0, min(30.0, lp_yes - lp_no))
        return 1.0 / (1.0 + math.exp(-diff))

    def score_yes_no_batch(
        self,
        prompts: list[tuple[str, str]],
        *,
        batch_size: int = 96,
    ) -> list[float]:
        """Exact single-token Yes/No probability verifier via llama-server `/completion`."""
        if not prompts:
            return []
        n = len(prompts)
        t0 = time.perf_counter()

        def run_one(item: tuple[str, str]) -> float:
            sys_msg, user_msg = item
            raw_prompt = self.format_prompt(sys_msg, user_msg)
            data = self._post_with_retry(
                "/completion",
                {
                    "prompt": raw_prompt,
                    "n_predict": 1,
                    "temperature": 0.0,
                    "n_probs": 16,
                    "cache_prompt": True,
                },
            )
            cprobs = data.get("completion_probabilities") or []
            if cprobs:
                first = cprobs[0]
                entries = first.get("top_logprobs") or first.get("top_probs") or first.get("probs") or []
                if entries:
                    return self._extract_yes_no_prob(entries)
            # Fallback to /v1/chat/completions logprobs
            data2 = self._post_with_retry(
                "/v1/chat/completions",
                {
                    "messages": [
                        {"role": "system", "content": sys_msg},
                        {"role": "user", "content": user_msg},
                    ],
                    "max_tokens": 1,
                    "temperature": 0.0,
                    "logprobs": True,
                    "top_logprobs": 16,
                    "chat_template_kwargs": {"enable_thinking": False},
                },
            )
            lp_content = ((data2["choices"][0].get("logprobs") or {}).get("content") or [])
            entries2 = lp_content[0].get("top_logprobs", []) if lp_content else []
            return self._extract_yes_no_prob(entries2)

        probs: list[float] = [0.5] * n
        done = 0
        with ThreadPoolExecutor(max_workers=self.yn_workers) as ex:
            for idx, p in enumerate(ex.map(run_one, prompts)):
                probs[idx] = float(p)
                done += 1
                if done % 500 == 0 or done == n:
                    dt = max(1e-6, time.perf_counter() - t0)
                    print(
                        f"    verified {done}/{n} checks ({dt:.1f}s, {done/dt:.1f} checks/s)",
                        flush=True,
                    )
        self.stats["yn_checks"] += n
        self.stats["yn_sec"] += time.perf_counter() - t0
        return probs


SHORT_OK = {
    "faq", "toc", "tldr", "breadcrumbs", "comments", "glossary", "pricing",
    "timeline", "gallery", "stats", "sidebar", "footer", "header", "search",
    "share", "tags", "video", "audio", "map", "pdf", "math", "chart", "table",
    "tabs", "code", "diagram", "quote", "callout", "sidenote", "divider",
    "subscribe", "hero", "lead", "people", "logos", "buttons", "steps",
}


SEED_BANNED: set[str] = set()


def parse_lines(
    text: str,
    min_len: int = 3,
    max_len: int = 160,
    *,
    banned_lower: set[str] | None = None,
    allow_single_word: bool = False,
) -> list[str]:
    """Clean newline-separated directives emitted by the teacher."""
    effective_banned = banned_lower if banned_lower is not None else SEED_BANNED
    out: list[str] = []
    for raw in text.splitlines():
        s = raw.strip()
        if not s:
            continue
        # Strip leading list markers: "1. ", "- ", "* ", "• ", "::: "
        s = re.sub(r"^(?:(?:\d+[.)]\s*)|(?:[-*•]\s+)|(?::::\s*))", "", s).strip()
        # Strip wrapping quotes
        if len(s) >= 2 and s[0] == s[-1] and s[0] in ('"', "'", "`"):
            s = s[1:-1].strip()
        low = s.lower()
        if not s or len(s) < min_len or len(s) > max_len:
            continue
        if effective_banned and low in effective_banned:
            continue
        if low.startswith(("here are", "sure", "note:", "example", "output:", "directives:", "theme", "part:")):
            if low in ("theme", "themes", "directive", "directives", "section", "section title", "section content"):
                continue
            if low.startswith(("here are", "sure", "note:", "example", "output:", "directives:")):
                continue
        if ":" in s[:4] or "```" in s:
            continue
        words = s.split()
        if len(words) < 2 and not (allow_single_word and low in SHORT_OK):
            continue
        out.append(s)
    return out


def load_seeds() -> dict[str, list[dict[str, Any]]]:
    return yaml.safe_load(SEEDS_PATH.read_text(encoding="utf-8"))


def sample_seed_style(seeds: dict[str, list[dict[str, Any]]], key: str, rng: random.Random, k: int = 3) -> str:
    pool = seeds.get(key) or []
    if not pool:
        return ""
    chosen = rng.sample(pool, min(k, len(pool)))
    return "\n".join(f"- {item['words']}" for item in chosen)


def asked_settings(pdef: dict[str, Any]) -> list[tuple[str, dict[str, Any]]]:
    return [(k, v) for k, v in (pdef.get("settings") or {}).items() if v.get("type") in ("choice", "level", "flag")]


def pick_page(place: str, rng: random.Random) -> str:
    if place == "site":
        return rng.choice(["site", "home"])
    return rng.choice(["post", "page", "home", "post", "post"])


def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")


# ── Stratum 0: Human phrasing seeds (direct into train, upweighted) ─────────


def build_human_seed_records(seeds: dict[str, list[dict[str, Any]]], univ: dict[str, Any]) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for item in seeds.get("parts", []):
        part = item["part"]
        place = univ["parts"][part].get("place", "writing")
        rows.append({
            "task": "ask",
            "stratum": "human_seed",
            "catalog_id": "universal",
            "place": place,
            "page": "site" if place == "site" else "post",
            "directive": item["words"],
            "part_targets": {part: 1.0},
            "eval_part": part,
            "fits": 1.0,
            "settings": {str(k): str(v) for k, v in (item.get("settings") or {}).items()},
            "look": {str(k): str(v) for k, v in (item.get("look") or {}).items()},
            "neg_parts": CONFUSABLE_MAP.get(part, [])[:2],
            "weight": 3.0,
        })
    for item in seeds.get("loose", []):
        part = item["part"]
        place = univ["parts"][part].get("place", "writing")
        rows.append({
            "task": "ask",
            "stratum": "human_seed",
            "catalog_id": "universal",
            "place": place,
            "page": "site" if place == "site" else "post",
            "directive": item["words"],
            "part_targets": {part: 1.0},
            "eval_part": part,
            "fits": 1.0,
            "settings": {},
            "look": {},
            "neg_parts": CONFUSABLE_MAP.get(part, [])[:2],
            "weight": 3.0,
        })
    for item in seeds.get("poetic_traps", []):
        nearest = item["nearest"]
        place = univ["parts"][nearest].get("place", "writing")
        rows.append({
            "task": "ask",
            "stratum": "human_seed",
            "catalog_id": "universal",
            "place": place,
            "page": "site" if place == "site" else "post",
            "directive": item["words"],
            "part_targets": {nearest: 1.0},
            "eval_part": nearest,
            "fits": 0.0,
            "settings": {},
            "look": {},
            "neg_parts": [],
            "weight": 3.0,
        })
    for item in seeds.get("refine", []):
        part = item["part"]
        place = univ["parts"][part].get("place", "writing")
        merged = {str(k): str(v) for k, v in (item.get("settings") or {}).items()}
        for k, v in (item.get("look") or {}).items():
            merged[str(k)] = str(v)
        rows.append({
            "task": "refine",
            "stratum": "human_seed",
            "catalog_id": "universal",
            "place": place,
            "page": "site" if place == "site" else "post",
            "part": part,
            "words": item["words"],
            "told": list(merged.keys()),
            "settings": merged,
            "beyond": 1.0 if item.get("beyond") else 0.0,
            "weight": 3.0,
        })
    return rows


# ── Stratum 1: In-catalog ask (~35%) ────────────────────────────────────────


def gen_in_catalog(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    blog: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Stratum 1] Generating in-catalog ask directives...", flush=True)
    sys_msg = (
        "You write short, natural website directives a writer would type after `:::` in Markdown. "
        "Prefer natural casual noun phrases (like 'a shaded box around the next paragraphs', 'my recent posts as cards', 'tldr warning before step 2') "
        "over stiff imperative commands ('Display a...', 'Feature a...'). "
        "NEVER echo any example phrase or output bare header labels like 'section title'. "
        "Output ONLY the requested lines, one directive per line, no numbering, no quotes, American English."
    )
    seed_banned = {item["words"].strip().lower() for grp in seeds.values() for item in grp}
    look_defs = {k: v for k, v in (univ.get("look") or {}).items() if v.get("type") == "choice"}
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []

    def add_part_prompts(cat_id: str, cat: dict[str, Any], base_prompts_per_part: int) -> None:
        for pname, pdef in cat["parts"].items():
            place = pdef.get("place", "writing")
            pset = asked_settings(pdef)
            n_prompts = max(1, round(base_prompts_per_part * scale))
            for idx in range(n_prompts):
                voice = rng.choice(VOICES)
                style_examples = sample_seed_style(seeds, "parts", rng, k=3)
                chosen_settings: dict[str, str] = {}
                chosen_look: dict[str, str] = {}
                mode = idx % 5
                # 0, 1: default-only (keeps said=0 balanced!)
                # 2: single part setting (if available) or default
                # 3: multi setting / part + look combo
                # 4: terse shorthand / casual prose (with or without setting)
                setting_instr_parts: list[str] = []
                if mode in (2, 3, 4) and pset:
                    k_set = 1 if mode in (2, 4) else min(len(pset), rng.choice([1, 2]))
                    for sn, sd in rng.sample(pset, k_set):
                        if sd["type"] == "flag":
                            non_def_val = "false" if sd.get("default", False) else "true"
                            chosen_settings[sn] = non_def_val
                            desc = sd.get(non_def_val) or f"{sn}={non_def_val}"
                            setting_instr_parts.append(f"{sn}={non_def_val} ({desc})")
                        else:
                            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                            non_defs = [(vk, vd) for vk, vd in vals.items() if vk != sd["default"]]
                            vk, vd = rng.choice(non_defs)
                            chosen_settings[sn] = vk
                            setting_instr_parts.append(f"{sn}={vk} ({vd})")

                if place == "writing" and cat_id == "universal" and mode == 3 and rng.random() < 0.65:
                    # Respect `already` on part or chosen setting so we don't ask redundant look!
                    already_look = dict(pdef.get("already") or {})
                    for sn, sv in chosen_settings.items():
                        sd = pdef["settings"][sn]
                        if sd.get("type") == "choice" and sd.get("already", {}).get(sv):
                            already_look.update(sd["already"][sv])
                    avail_looks = [(lk, ld) for lk, ld in look_defs.items() if lk not in already_look]
                    if avail_looks:
                        lk, ld = rng.choice(avail_looks)
                        non_defs = [(vk, vd) for vk, vd in ld["values"].items() if vk != ld["default"]]
                        vk, vd = rng.choice(non_defs)
                        chosen_look[lk] = vk
                        setting_instr_parts.append(f"visual look {lk}={vk} ({vd})")

                extra_style = ""
                if mode == 4:
                    extra_style = "Make half of them very terse shorthand (2–5 words, casual abbreviations or occasional minor typo)."
                elif not setting_instr_parts:
                    extra_style = "Do NOT ask for special colors, shadows, borders, sizes, or optional variants—keep it cleanly matching the default part."

                req_text = (
                    f"Target catalog part: `{pname}` ({place} part)\n"
                    f"Description: {pdef['description']}\n"
                )
                if setting_instr_parts:
                    # Show full option contrast for each chosen setting so teacher never confuses e.g. wide vs full
                    contrast_lines: list[str] = []
                    for sn, sv in chosen_settings.items():
                        sd = pdef["settings"][sn]
                        if sd["type"] in ("choice", "level"):
                            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                            others = "; ".join(f"{k} ({v})" for k, v in vals.items() if k != sv)
                            contrast_lines.append(f"- `{sn}` = `{sv}` ({vals[sv]}) — distinguish clearly from: {others}")
                        else:
                            contrast_lines.append(f"- `{sn}` = `{sv}` ({sd.get(sv) or sv})")
                    for lk, lv in chosen_look.items():
                        ld = look_defs[lk]
                        others = "; ".join(f"{k} ({v})" for k, v in ld["values"].items() if k != lv)
                        contrast_lines.append(f"- visual look `{lk}` = `{lv}` ({ld['values'][lv]}) — distinguish from: {others}")
                    req_text += "The directive MUST clearly ask for these EXACT options (and NO other styling, shadows, borders, or animations):\n"
                    req_text += "\n".join(contrast_lines) + "\n"
                else:
                    avoid_list = []
                    for sn, sd in pset:
                        if sd["type"] in ("choice", "level"):
                            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                            avoid_list.append(f"{sn} ({'/'.join(k for k in vals if k != sd['default'])})")
                    avoid_str = ("; ".join(avoid_list) + "; ") if avoid_list else ""
                    req_text += (
                        f"Default settings ONLY. Do NOT ask for any non-default option ({avoid_str}shadows, borders, outlines, "
                        "rounded/square corners, larger/smaller text, centering, dark/tinted colors, or full width). "
                        "Focus purely on WHAT the block is for in the writer's article/site.\n"
                    )

                req_text += (
                    f"\nWrite 14 distinct natural directives in the voice of {voice}.\n"
                    f"{extra_style}\n"
                    f"Tone reference from OTHER parts (NEVER copy these lines):\n{style_examples}\n"
                    "Use lowercase casual writer phrasing across varied topics (tech, cooking, travel, essays, business, photography, personal journal). "
                    "Do NOT output bare part names or placeholder labels. Keep every directive plain and achievable by this part—no surreal poetry or custom artwork."
                )
                meta = {
                    "catalog_id": cat_id,
                    "place": place,
                    "part": pname,
                    "settings": chosen_settings,
                    "look": chosen_look,
                }
                specs.append(((sys_msg, req_text), meta))

    add_part_prompts("universal", univ, base_prompts_per_part=16)
    add_part_prompts("blog", blog, base_prompts_per_part=6)

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=320)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pname = meta["part"]
        negs = CONFUSABLE_MAP.get(pname, [])
        for d in parse_lines(text, allow_single_word=(not meta.get("settings") and not meta.get("look"))):
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": meta["catalog_id"],
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},
                "eval_part": pname,
                "fits": 1.0,
                "settings": meta["settings"],
                "look": meta["look"],
                "neg_parts": rng.sample(negs, min(2, len(negs))) if negs else [],
                "weight": 1.0,
            })
    print(f"  -> Stratum 1 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Stratum 2: Loose functional intent (~10%) ───────────────────────────────


def gen_loose_functional(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Stratum 2] Generating loose functional directives (zero part names)...", flush=True)
    sys_msg = (
        "You write natural website directives where a writer describes ONLY the reader experience or job to be done, "
        "NEVER naming the UI component slug or catalog part name. Output one directive per line, no numbering, American English."
    )
    all_part_words = set()
    for pn in univ["parts"]:
        all_part_words.add(pn)
        all_part_words.add(pn[:-1] if pn.endswith("s") else pn + "s")

    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_per_part = max(1, round(6 * scale))
    for pname, pdef in univ["parts"].items():
        place = pdef.get("place", "writing")
        pset = asked_settings(pdef)
        for idx in range(n_per_part):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, "loose", rng, k=3)
            chosen_settings: dict[str, str] = {}
            setting_line = ""
            if idx % 3 == 2 and pset:
                sn, sd = rng.choice(pset)
                if sd["type"] in ("choice", "level"):
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    vk, vd = rng.choice([(k, v) for k, v in vals.items() if k != sd["default"]])
                    chosen_settings[sn] = vk
                    setting_line = f"Also naturally express this detail without jargon: {vd}.\n"
            forbidden = ", ".join(sorted({pname, pname.replace("-", " "), pname.rstrip("s")}))
            user_msg = (
                f"Target intent ({place}): {pdef['description']}\n"
                f"{setting_line}"
                f"FORBIDDEN words (do NOT use any of these words or their plurals): {forbidden}.\n"
                f"Write 14 distinct natural writer phrases in the voice of {voice} describing the reader goal or effect.\n"
                f"Examples of the loose style (different parts, do NOT copy):\n{style_ex}\n"
                "Keep every phrase genuinely satisfied by this standard web component (no quirky physical crafts or custom animations)."
            )
            specs.append(((sys_msg, user_msg), {"part": pname, "place": place, "settings": chosen_settings}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=320)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pname = meta["part"]
        forb = {pname, pname.rstrip("s"), pname + "s"}
        for sub in pname.split("-"):
            if len(sub) >= 4:
                forb.add(sub)
                forb.add(sub.rstrip("s"))
        negs = CONFUSABLE_MAP.get(pname, [])
        for d in parse_lines(text, allow_single_word=(not meta.get("settings") and not meta.get("look"))):
            words = set(re.findall(r"[a-z]+(?:-[a-z]+)*", d.lower()))
            if words & forb:
                continue  # strictly enforce zero target part name leakage
            rows.append({
                "task": "ask",
                "stratum": "loose_functional",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},
                "eval_part": pname,
                "fits": 1.0,
                "settings": meta["settings"],
                "look": {},
                "neg_parts": rng.sample(negs, min(2, len(negs))) if negs else [],
                "weight": 1.2,
            })
    print(f"  -> Stratum 2 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Stratum 3: Poetic / bespoke noun-traps (~15%) ───────────────────────────


def gen_poetic_traps(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Stratum 3] Generating poetic / bespoke noun-traps (fits=0.0)...", flush=True)
    sys_msg = (
        "You write imaginative, bespoke, poetic, surreal, or heavily art-directed website directives that deliberately "
        "mention a standard web component noun (like header, quote, card, divider, table, button, gallery) but ask for "
        "a mood, physical craft, custom illustration, texture, or effect no standard template could ever achieve. "
        "Output ONLY the directives, one per line, no numbering, American English."
    )
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_per_part = max(1, round(8 * scale))
    for pname, pdef in univ["parts"].items():
        place = pdef.get("place", "writing")
        noun = pname.replace("-", " ")
        for idx in range(n_per_part):
            style_name, style_desc = POETIC_STYLES[idx % len(POETIC_STYLES)]
            seed_ex = sample_seed_style(seeds, "poetic_traps", rng, k=3)
            user_msg = (
                f"Catalog noun to include in EVERY directive: `{noun}` (part `{pname}`: {pdef['description']}).\n"
                f"Trap style: {style_name} — {style_desc}.\n"
                f"Reference tone (do NOT reuse these concepts or objects):\n{seed_ex}\n"
                "Write 14 vivid, completely original directives (6–22 words each) that explicitly mention this noun "
                "yet clearly require bespoke custom drafting/art rather than a plain template. "
                "Never repeat the same metaphor twice."
            )
            specs.append(((sys_msg, user_msg), {"part": pname, "place": place}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=360, temperature=0.98)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pname = meta["part"]
        for d in parse_lines(text, min_len=12, max_len=190):
            rows.append({
                "task": "ask",
                "stratum": "poetic_trap",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},  # Step 1 still surfaces nearest part for Similar parts!
                "eval_part": pname,
                "fits": 0.0,                   # Pragmatic fits MUST be 0.0!
                "settings": {},
                "look": {},
                "neg_parts": [],
                "weight": 1.5,
            })
    print(f"  -> Stratum 3 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Stratum 4: Functional OOD hard negatives (~12%) ─────────────────────────


def gen_functional_ood(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Stratum 4] Generating functional OOD hard negatives (fits=0.0)...", flush=True)
    sys_msg = (
        "You write realistic, everyday website directives asking for interactive widgets, live data apps, "
        "calculators, games, or auth/commerce features that a static writing catalog does NOT have. "
        "Output ONLY the directives, one per line, no numbering, American English."
    )
    writing_parts = [k for k, v in univ["parts"].items() if v.get("place", "writing") == "writing"]
    site_parts = [k for k, v in univ["parts"].items() if v.get("place") == "site"]

    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_w = max(1, round(14 * scale))
    for topic in FUNCTIONAL_OOD_TOPICS_WRITING:
        for idx in range(n_w):
            voice = rng.choice(VOICES)
            nearest = rng.choice(writing_parts)
            hybrid = (idx % 3 == 2)
            extra = (
                f"In half of the lines, casually include a noun like `{nearest.replace('-', ' ')}` combined with interactive app behavior it cannot do."
                if hybrid else
                "Vary between terse 3-word phrases and descriptive 12-word requests."
            )
            user_msg = (
                f"Category of missing interactive/app feature: {topic}.\n"
                f"Write 14 distinct realistic writer directives in the voice of {voice}.\n{extra}"
            )
            specs.append(((sys_msg, user_msg), {"place": "writing", "hint_part": nearest}))

    n_s = max(1, round(8 * scale))
    for topic in FUNCTIONAL_OOD_TOPICS_SITE:
        for _ in range(n_s):
            voice = rng.choice(VOICES)
            nearest = rng.choice(site_parts)
            user_msg = (
                f"Category of missing site-level chrome/widget: {topic}.\n"
                f"Write 14 distinct realistic writer directives in the voice of {voice} for a website's global frame."
            )
            specs.append(((sys_msg, user_msg), {"place": "site", "hint_part": nearest}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=320)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pool = writing_parts if meta["place"] == "writing" else site_parts
        for d in parse_lines(text, allow_single_word=(not meta.get("settings") and not meta.get("look"))):
            # Pick a plausible candidate part to evaluate fits=0.0 against (and a second random confusable)
            ep = meta["hint_part"]
            rows.append({
                "task": "ask",
                "stratum": "functional_ood",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {},   # No Step-1 forced part target for pure OOD
                "eval_part": ep,
                "fits": 0.0,
                "settings": {},
                "look": {},
                "neg_parts": [rng.choice(pool)],
                "weight": 1.3,
            })
    print(f"  -> Stratum 4 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Stratum 5: Genuine ambiguous / split directives (~5%) ───────────────────


def gen_ambiguous(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Stratum 5] Generating genuine ambiguous / split directives...", flush=True)
    sys_msg = (
        "You write concise, natural website directives that genuinely sit halfway between TWO valid components, "
        "so a thoughtful human editor would reasonably offer both as choices. "
        "Output ONLY the directives, one per line, no numbering, American English."
    )
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_per_pair = max(1, round(8 * scale))
    for pa, pb, place in CONFUSABLE_PAIRS:
        da = univ["parts"][pa]["description"]
        db = univ["parts"][pb]["description"]
        for _ in range(n_per_pair):
            voice = rng.choice(VOICES)
            user_msg = (
                f"Option A: `{pa}` — {da}\n"
                f"Option B: `{pb}` — {db}\n"
                f"Write 13 short natural directives in the voice of {voice} that genuinely straddle BOTH `{pa}` and `{pb}` "
                "so neither is obviously dominant and offering both is the helpful response."
            )
            specs.append(((sys_msg, user_msg), {"pa": pa, "pb": pb, "place": place}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=300)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pa, pb, place = meta["pa"], meta["pb"], meta["place"]
        for d in parse_lines(text, allow_single_word=(not meta.get("settings") and not meta.get("look"))):
            ep = rng.choice([pa, pb])
            rows.append({
                "task": "ask",
                "stratum": "ambiguous",
                "catalog_id": "universal",
                "place": place,
                "page": pick_page(place, rng),
                "directive": d,
                "part_targets": {pa: 0.5, pb: 0.5},
                "eval_part": ep,
                "fits": 0.55,  # calibrated unsettled band
                "settings": {},
                "look": {},
                "neg_parts": [],
                "weight": 1.0,
            })
    print(f"  -> Stratum 5 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Stratum 6: Second-pass refine (~13%) ────────────────────────────────────


def gen_refine(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Stratum 6] Generating second-pass refine examples...", flush=True)
    sys_msg = (
        "You write short follow-up tweak phrases a writer types after a colon (`::: part : words`) to adjust an already-chosen web component. "
        "NEVER copy any style example phrase verbatim—write brand-new phrases matching ONLY the requested target settings. "
        "Output ONLY the follow-up phrases (NOT the part name or colon), one per line, no numbering, American English."
    )
    seed_banned = {item["words"].strip().lower() for grp in seeds.values() for item in grp}
    look_defs = {k: v for k, v in (univ.get("look") or {}).items() if v.get("type") == "choice"}
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []

    parts_list = list(univ["parts"].items())
    # Give parts with own settings more prompts, plus every writing part gets look/beyond prompts
    for pname, pdef in parts_list:
        place = pdef.get("place", "writing")
        pset = dict(asked_settings(pdef))
        all_s = dict(pset)
        if place == "writing":
            all_s.update(look_defs)
        if not all_s:
            # Even settingless site parts get beyond=1 prompts
            n_b = max(1, round(2 * scale))
            for _ in range(n_b):
                user_msg = (
                    f"Pinned part: `{pname}` ({pdef['description']}). It has NO configurable settings.\n"
                    "Write 12 short tweak requests asking for custom styling, animation, or features this part cannot do."
                )
                specs.append(((sys_msg, user_msg), {"part": pname, "place": place, "told": [], "settings": {}, "beyond": 1.0}))
            continue

        # 5 sub-modes: straight change, revert to default, negation, pure beyond, mixed setting + beyond
        n_rounds = max(1, round((8 if pset else 5) * scale))
        for r_idx in range(n_rounds):
            sub = r_idx % 5
            seed_ex = sample_seed_style(seeds, "refine", rng, k=3)
            voice = rng.choice(VOICES)
            chosen_keys: list[str] = []
            chosen_vals: dict[str, str] = {}
            beyond = 0.0

            if sub == 0:
                # Straight non-default setting change (1 or 2 settings)
                pool = list(pset.keys()) if (pset and rng.random() < 0.7) else list(all_s.keys())
                k_pick = min(len(pool), rng.choice([1, 1, 2]))
                for sk in rng.sample(pool, k_pick):
                    sd = all_s[sk]
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    vk, vd = rng.choice([(k, v) for k, v in vals.items() if k != sd["default"]])
                    chosen_keys.append(sk)
                    chosen_vals[sk] = vk
                desc_lines_list = []
                for sk, sv in chosen_vals.items():
                    sd = all_s[sk]
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    others = "; ".join(f"{k}={v}" for k, v in vals.items() if k != sv)
                    desc_lines_list.append(f"- set `{sk}` to `{sv}` ({vals[sv]}), clearly NOT {others}")
                desc_lines = "\n".join(desc_lines_list)
                user_msg = (
                    f"Pinned part: `{pname}` — {pdef['description']}\n"
                    f"Write 13 brand-new follow-up phrases in the voice of {voice} asking ONLY for these exact changes (and nothing else):\n{desc_lines}\n"
                    "Keep phrases concise and natural (2–10 words, e.g. 'dark background and full width', 'two across with a shadow')."
                )
            elif sub == 1:
                # Explicit revert to default!
                pool = list(pset.keys()) if (pset and rng.random() < 0.65) else list(all_s.keys())
                sk = rng.choice(pool)
                sd = all_s[sk]
                def_v = sd["default"]
                vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                chosen_keys = [sk]
                chosen_vals = {sk: def_v}
                user_msg = (
                    f"Pinned part: `{pname}` — {pdef['description']}\n"
                    f"The writer wants to REVERT `{sk}` back to its default `{def_v}` ({vals[def_v]}), "
                    f"e.g. undoing one of {[k for k in vals if k != def_v]}.\n"
                    f"Write 13 natural revert phrases in the voice of {voice} (like 'back to normal...', 'drop the...', 'remove the...', 'reset...').\n"
                    "Do NOT ask for any other setting or unsupported effect."
                )
            elif sub == 2:
                # Negation phrasing (e.g. "not centered", "no border", "don't make it dark")
                pool = list(pset.keys()) if (pset and rng.random() < 0.65) else list(all_s.keys())
                sk = rng.choice(pool)
                sd = all_s[sk]
                vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                keys_v = list(vals.keys())
                if len(keys_v) == 2:
                    # Binary choice: negating the non-default clearly means the default!
                    other = [k for k in keys_v if k != sd["default"]][0]
                    target_v = sd["default"]
                    chosen_keys = [sk]
                    chosen_vals = {sk: target_v}
                    user_msg = (
                        f"Pinned part: `{pname}` — {pdef['description']}\n"
                        f"Setting `{sk}` has ONLY two options: `{target_v}` ({vals[target_v]}) vs `{other}` ({vals[other]}).\n"
                        f"Write 13 concise NEGATION phrases meaning NOT `{other}` (so `{sk}` becomes `{target_v}`), "
                        "like 'not centered', 'no border', 'don't make it sticky'."
                    )
                else:
                    # 3+ options: negate one option and explicitly name the desired target
                    non_defs = [k for k in keys_v if k != sd["default"]]
                    avoid = rng.choice(non_defs)
                    target_v = rng.choice([k for k in keys_v if k != avoid])
                    chosen_keys = [sk]
                    chosen_vals = {sk: target_v}
                    user_msg = (
                        f"Pinned part: `{pname}` — {pdef['description']}\n"
                        f"Setting `{sk}` options: {vals}.\n"
                        f"Write 13 natural negation+contrast phrases rejecting `{avoid}` and asking for `{target_v}` ({vals[target_v]}), "
                        "like 'not dark, just a light tint' or 'no deep shadow, keep it flat'."
                    )
            elif sub == 3:
                # Pure beyond=1.0 (bespoke craft / animation / interactive feature)
                beyond = 1.0
                avail_desc = ", ".join(all_s.keys())
                user_msg = (
                    f"Pinned part: `{pname}` — {pdef['description']}\n"
                    f"Supported settings are ONLY: {avail_desc}.\n"
                    "Write 13 short follow-up requests asking for something NONE of those settings can do: "
                    "bespoke physical textures (torn paper, wax seal, stitched leather), custom animations (snowfall, glow, parallax, typewriter reveal), "
                    "or missing interactive behavior (live search filter, print button, zoom lightbox, click sound). "
                    "Do NOT mention changing any of the supported settings."
                )
            else:
                # Mixed: 1 valid setting change + 1 beyond=1.0 request
                beyond = 1.0
                pool = list(pset.keys()) if (pset and rng.random() < 0.7) else list(all_s.keys())
                sk = rng.choice(pool)
                sd = all_s[sk]
                vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                vk, vd = rng.choice([(k, v) for k, v in vals.items() if k != sd["default"]])
                chosen_keys = [sk]
                chosen_vals = {sk: vk}
                user_msg = (
                    f"Pinned part: `{pname}` — {pdef['description']}\n"
                    f"Write 13 follow-up phrases that ask for BOTH:\n"
                    f"1) Supported setting `{sk}` = `{vk}` ({vd}), AND\n"
                    f"2) Something unsupported by any setting (e.g. hand-drawn botanical flourishes, glowing neon pulse, frosted glass, tilt angle, sparkle animation).\n"
                    "Keep each phrase concise (7–18 words)."
                )
            specs.append(((sys_msg, user_msg), {"part": pname, "place": place, "told": chosen_keys, "settings": chosen_vals, "beyond": beyond}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=320)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        for w in parse_lines(text):
            rows.append({
                "task": "refine",
                "stratum": "refine",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": "site" if meta["place"] == "site" else "post",
                "part": meta["part"],
                "words": w,
                "told": meta["told"],
                "settings": meta["settings"],
                "beyond": meta["beyond"],
                "weight": 1.2 if meta["beyond"] > 0.5 else 1.0,
            })
    print(f"  -> Stratum 6 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Stratum 7: Procedurally invented unseen parts, skins & variants (~10%) ──


def gen_unseen_catalogs_and_data(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    rng: random.Random,
    scale: float,
) -> tuple[dict[str, dict[str, Any]], list[dict[str, Any]]]:
    print("\n[Stratum 7] Generating 72 invented unseen parts + 24 variants + directives...", flush=True)
    sys_schema = (
        "You design compact Rubric website component schemas as strict JSON objects. "
        "Output ONLY valid JSON (no markdown fences, no commentary), American English."
    )
    # Exclude any names used in probe/local/unseen-parts.yaml
    banned_names = {"recipe-card", "book-shelf", "changelog", "footnote-box", "before-after", "checklist", "playlist", "speaker-bio"}
    banned_names |= set(univ["parts"].keys())

    schema_prompts: list[tuple[str, str]] = []
    domains = UNSEEN_PART_DOMAINS if scale >= 0.5 else UNSEEN_PART_DOMAINS[:12]
    for i, dom in enumerate(domains):
        stype_hint = ["choice", "level", "flag", "choice+flag", "choice+level"][i % 5]
        u = (
            f"Create 1 original website block part for: {dom}.\n"
            f"Include 1 or 2 settings using types: {stype_hint}.\n"
            "Return JSON with exact keys:\n"
            '{"name":"kebab-case-slug","description":"One clear plain-English sentence describing what the part is.",'
            '"settings":{"setting-name":{"type":"choice","default":"v1","values":{"v1":"desc","v2":"desc"}}}}\n'
            'For type "level" use {"type":"level","default":"mid","levels":{"low":"desc","mid":"desc","high":"desc"}}.\n'
            'For type "flag" use {"type":"flag","default":false,"true":"desc when true","false":"desc when false"}.\n'
            "Use lowercase kebab-case names matching ^[a-z][a-z0-9-]*$. Do not use setting names shadow, border, corners, text, or variant."
        )
        schema_prompts.append((sys_schema, u))

    raw_schemas = teacher.generate_batch(schema_prompts, max_new_tokens=260, temperature=0.8)
    invented_parts: dict[str, dict[str, Any]] = {}
    look_names = set((univ.get("look") or {}).keys()) | {"variant"}

    for text in raw_schemas:
        # Extract first JSON object
        m = re.search(r"\{.*\}", text, re.DOTALL)
        if not m:
            continue
        try:
            obj = json.loads(m.group(0))
        except Exception:
            continue
        name = str(obj.get("name", "")).strip().lower()
        desc = str(obj.get("description", "")).strip()
        if not NAME_RE.match(name) or name in banned_names or name in invented_parts or len(desc) < 12:
            continue
        clean_settings: dict[str, Any] = {}
        for sk, sd in (obj.get("settings") or {}).items():
            sk = str(sk).strip().lower()
            if not NAME_RE.match(sk) or sk in look_names or not isinstance(sd, dict):
                continue
            st = sd.get("type")
            if st in ("choice", "level"):
                kfield = "values" if st == "choice" else "levels"
                vals = sd.get(kfield)
                if not isinstance(vals, dict) or len(vals) < 2:
                    continue
                cvals = {str(vk).strip().lower(): str(vd).strip() for vk, vd in vals.items() if NAME_RE.match(str(vk).strip().lower()) and str(vd).strip()}
                default = str(sd.get("default", "")).strip().lower()
                if len(cvals) < 2 or default not in cvals:
                    continue
                clean_settings[sk] = {"type": st, "default": default, kfield: cvals}
            elif st == "flag":
                default = bool(sd.get("default", False))
                t_desc = str(sd.get("true", "")).strip() or f"the {name} is {sk}"
                f_desc = str(sd.get("false", "")).strip() or f"the {name} is not {sk}"
                clean_settings[sk] = {"type": "flag", "default": default, "true": t_desc, "false": f_desc}
        invented_parts[name] = {
            "description": desc,
            "place": "writing",
            "children": True,
            "script": False,
            "settings": clean_settings,
        }

    print(f"  -> Validated {len(invented_parts)} invented unseen parts", flush=True)

    # Build 24 synthetic mini-catalogs spanning sizes 4 to 55 parts (mixing invented + universal subsets + variants)
    univ_writing = {k: v for k, v in univ["parts"].items() if v.get("place", "writing") == "writing"}
    inv_names = list(invented_parts.keys())
    synth_catalogs: dict[str, dict[str, Any]] = {}
    n_cats = 24 if scale >= 0.5 else 4
    sizes = [4, 6, 8, 10, 12, 15, 18, 22, 28, 35, 45, 55]

    for ci in range(n_cats):
        cid = f"unseen_cat_{ci:02d}"
        target_n = sizes[ci % len(sizes)]
        n_inv = min(len(inv_names), max(3, min(10, target_n // 2 + 2)))
        picked_inv = rng.sample(inv_names, n_inv)
        parts_dict: dict[str, Any] = {n: json.loads(json.dumps(invented_parts[n])) for n in picked_inv}

        # Add 2–4 universal base parts with synthetic custom variants
        picked_vars = rng.sample(UNSEEN_VARIANT_IDEAS, min(3, len(UNSEEN_VARIANT_IDEAS)))
        for base_p, vname, vdesc in picked_vars:
            if base_p not in parts_dict:
                parts_dict[base_p] = json.loads(json.dumps(univ_writing[base_p]))
            vs = parts_dict[base_p].setdefault("settings", {}).get("variant")
            if vs is None:
                vs = {"type": "choice", "default": "plain", "values": {"plain": f"the {base_p} as it is, with no variant"}}
                parts_dict[base_p]["settings"]["variant"] = vs
            vs["values"][vname] = vdesc

        # Fill remaining slots up to target_n from universal writing parts
        rem = [k for k in univ_writing if k not in parts_dict]
        need = max(0, target_n - len(parts_dict))
        for k in rng.sample(rem, min(need, len(rem))):
            parts_dict[k] = json.loads(json.dumps(univ_writing[k]))

        synth_catalogs[cid] = {
            "name": cid,
            "version": 1,
            "groups": list(univ.get("groups") or []),
            "slots": [],
            "look": json.loads(json.dumps(univ["look"])),
            "parts": parts_dict,
        }

    # Generate directives for invented parts, custom variants, and OOD against these mini-catalogs
    sys_dir = (
        "You write short, natural Markdown `:::` directives for custom website parts. "
        "Output ONLY the directives, one per line, no numbering, American English."
    )
    dir_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []

    # 1. Directives for every invented part (plain + with settings)
    for pname, pdef in invented_parts.items():
        # Find a synthetic catalog containing this part
        cids_with = [cid for cid, c in synth_catalogs.items() if pname in c["parts"]]
        if not cids_with:
            continue
        pset = asked_settings(pdef)
        for mode in range(max(1, round(3 * scale))):
            cid = rng.choice(cids_with)
            chosen: dict[str, str] = {}
            s_hint = ""
            if mode >= 1 and pset:
                sn, sd = rng.choice(pset)
                if sd["type"] == "flag":
                    nv = "false" if sd.get("default", False) else "true"
                    chosen[sn] = nv
                    s_hint = f"Clearly ask for `{sn}={nv}` ({sd[nv]}).\n"
                else:
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    vk, vd = rng.choice([(k, v) for k, v in vals.items() if k != sd["default"]])
                    chosen[sn] = vk
                    s_hint = f"Clearly ask for `{sn}={vk}` ({vd}).\n"
            u = (
                f"Custom part `{pname}`: {pdef['description']}\n"
                f"{s_hint}"
                "Write 12 natural writer directives (4–16 words each) that ask for this part."
            )
            dir_specs.append(((sys_dir, u), {"cid": cid, "part": pname, "settings": chosen, "fits": 1.0}))

    # 2. Directives for synthetic variants
    for base_p, vname, vdesc in UNSEEN_VARIANT_IDEAS:
        cids_with = [
            cid for cid, c in synth_catalogs.items()
            if base_p in c["parts"] and vname in (c["parts"][base_p].get("settings", {}).get("variant", {}).get("values", {}))
        ]
        if not cids_with:
            continue
        for _ in range(max(1, round(2 * scale))):
            cid = rng.choice(cids_with)
            u = (
                f"Part `{base_p}` ({univ_writing[base_p]['description']}) with custom variant `{vname}`: {vdesc}.\n"
                "Write 12 natural directives asking specifically for this variant style (so variant="
                f"{vname} fits cleanly!)."
            )
            dir_specs.append(((sys_dir, u), {"cid": cid, "part": base_p, "settings": {"variant": vname}, "fits": 1.0}))

    # 3. OOD & poetic traps against mini-catalogs (including parts absent from that small catalog!)
    for cid, c in synth_catalogs.items():
        present = list(c["parts"].keys())
        absent = [k for k in univ_writing if k not in c["parts"]]
        for mode in range(max(1, round(2 * scale))):
            if mode == 0 and absent:
                miss_p = rng.choice(absent)
                u = (
                    f"Write 12 natural directives asking for `{miss_p}` ({univ_writing[miss_p]['description']}). "
                    "(This part is intentionally missing from the small catalog so the model learns to say nothing fits.)"
                )
                ep = rng.choice(present)
            else:
                trap_p = rng.choice(present)
                u = (
                    f"Write 12 poetic/bespoke trap directives that mention `{trap_p.replace('-', ' ')}` "
                    "but ask for an impossible sensory mood, animation, or handmade craft."
                )
                ep = trap_p
            dir_specs.append(((sys_dir, u), {"cid": cid, "part": ep, "settings": {}, "fits": 0.0, "ood_missing": mode == 0 and bool(absent)}))

    outputs = teacher.generate_batch([s[0] for s in dir_specs], max_new_tokens=300)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(dir_specs, outputs):
        cid = meta["cid"]
        pname = meta["part"]
        c_parts = list(synth_catalogs[cid]["parts"].keys())
        for d in parse_lines(text, allow_single_word=(not meta.get("settings") and not meta.get("look"))):
            other = [p for p in c_parts if p != pname]
            rows.append({
                "task": "ask",
                "stratum": "unseen_parts",
                "catalog_id": cid,
                "place": "writing",
                "page": pick_page("writing", rng),
                "directive": d,
                "part_targets": {} if meta.get("ood_missing") else {pname: 1.0},
                "eval_part": pname,
                "fits": meta["fits"],
                "settings": meta["settings"],
                "look": {},
                "neg_parts": [rng.choice(other)] if other and meta["fits"] > 0.5 else [],
                "weight": 1.2,
            })
    print(f"  -> Stratum 7 produced {len(rows)} raw examples across {len(synth_catalogs)} mini-catalogs", flush=True)
    return synth_catalogs, rows


# ── Task 3: rankThemes (~3,000 examples) ────────────────────────────────────


def gen_rank_themes(
    teacher: LocalTeacher,
    themes_map: dict[str, str],
    rng: random.Random,
    scale: float,
    *,
    base_per_theme: int = 3,
) -> list[dict[str, Any]]:
    print("\n[Task 3] Generating rankThemes examples...", flush=True)
    sys_msg = (
        "You write short natural mood/aesthetic lines a writer types after `::: theme` to describe the look they want "
        "for their whole website. Output ONLY the lines, one per line, no numbering, American English."
    )
    specs: list[tuple[tuple[str, str], str]] = []
    n_per_theme = max(1, round(base_per_theme * scale))
    for tname, tdesc in themes_map.items():
        for _ in range(n_per_theme):
            voice = rng.choice(VOICES)
            u = (
                f"Website theme `{tname}`: {tdesc}\n"
                f"Write 14 distinct short writer lines (3–15 words each, voice of {voice}) describing this overall website look "
                "without simply copying the theme's name verbatim."
            )
            specs.append(((sys_msg, u), tname))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=280)
    rows: list[dict[str, Any]] = []
    for (_, tname), text in zip(specs, outputs):
        for w in parse_lines(text):
            rows.append({
                "task": "theme",
                "stratum": "rank_themes",
                "themes_id": "universal_themes",
                "words": w,
                "theme_targets": {tname: 1.0},
                "weight": 1.0,
            })
    print(f"  -> rankThemes produced {len(rows)} raw examples", flush=True)
    return rows


# ── Round 2 (Data v2): Verification, Contrastive Siblings, Terse OOD & Clean Refine ─


CONTRASTIVE_SPECS: list[tuple[str, str, list[str], dict[str, str], str]] = [
    (
        "section",
        "writing",
        ["quote", "posts", "callout", "stats", "cards", "list"],
        {"tone": "tint"},
        "A soft tinted / pale / light-gray background band wrapping OTHER content (like a list, quote, summary, or paragraphs). "
        "The writer is asking for the shaded wrapper panel behind the content—NOT a standalone quote, card grid, or post list.",
    ),
    (
        "section",
        "writing",
        ["quote", "posts", "callout", "fold", "cards"],
        {"tone": "dark"},
        "A dark / black / inverted background band with light text wrapping content (like a quote, summary, or paragraphs). "
        "The writer is asking for the dark section panel/band itself.",
    ),
    (
        "buttons",
        "writing",
        ["call-to-action", "download", "pdf"],
        {},
        "A simple clickable link button or row of action buttons (e.g. 'a button linking to the docs', 'two action buttons side by side'). "
        "Just the button(s)—NOT a full promotional call-to-action banner box, NOT a downloadable file card, NOT an inline PDF viewer.",
    ),
    (
        "call-to-action",
        "writing",
        ["buttons", "banner", "callout"],
        {},
        "A full highlighted promotional call-to-action block with a headline, persuasive pitch sentence, and action button—NOT just a bare single button.",
    ),
    (
        "columns",
        "writing",
        ["cards", "table", "gallery"],
        {},
        "Plain side-by-side text columns (e.g. 'split the notes across two columns', 'four side-by-side columns'). "
        "Plain column layout—NOT boxed/bordered cards.",
    ),
    (
        "cards",
        "writing",
        ["columns", "gallery", "posts"],
        {},
        "A grid of distinct boxed cards, each with its own heading and short summary—NOT plain unboxed text columns.",
    ),
    (
        "timeline",
        "writing",
        ["steps", "progress"],
        {},
        "A chronological sequence of dated milestones, history events, or project phases along a line—NOT numbered how-to instructions and NOT a completion bar.",
    ),
    (
        "steps",
        "writing",
        ["timeline", "stats", "contents"],
        {},
        "A numbered sequence of ordered procedural steps, instructions, or ranked reasons (1, 2, 3)—NOT dated history milestones and NOT big metric numbers.",
    ),
    (
        "progress",
        "writing",
        ["stats", "chart", "timeline", "reading-progress"],
        {},
        "Labeled static completion/status bars showing how far along items or goals are (percentage or bar fill)—NOT a reading-progress bar on scroll and NOT a bar chart.",
    ),
    (
        "video",
        "writing",
        ["audio", "embed", "figure"],
        {},
        "An embedded playable video clip or watchable talk/conference recording on the page—NOT audio-only and NOT a live video call.",
    ),
    (
        "audio",
        "writing",
        ["video", "embed"],
        {},
        "An embedded listen-only audio player for a podcast episode, voice memo, or music clip—NOT a video recording.",
    ),
    (
        "map",
        "writing",
        ["embed", "figure"],
        {},
        "A location map pinpointing a venue, address, or place—distinct from generic third-party embeds.",
    ),
    (
        "download",
        "writing",
        ["pdf", "buttons"],
        {},
        "A file download card letting readers save a zip, spreadsheet, template, or document file—NOT an embedded inline PDF reader and NOT a plain web link button.",
    ),
    (
        "pdf",
        "writing",
        ["download", "buttons", "embed"],
        {},
        "An inline embedded PDF viewer right on the page so readers read the document without downloading—NOT just a link button.",
    ),
    (
        "hero",
        "writing",
        ["lead", "header", "cover"],
        {},
        "A prominent top-of-page hero banner with big headline, subtitle, and optional action button—NOT a small intro paragraph and NOT a site navigation bar.",
    ),
    (
        "lead",
        "writing",
        ["hero", "quote", "callout"],
        {},
        "A slightly larger opening introduction paragraph at the start of an article—NOT a full hero banner.",
    ),
    (
        "quote",
        "writing",
        ["testimonial", "sidenote", "callout"],
        {},
        "A literary pull quote or cited passage from a book, speech, or essay—NOT a customer review testimonial with headshot/company.",
    ),
    (
        "testimonial",
        "writing",
        ["quote", "people"],
        {},
        "A customer endorsement or client review quoting praise with the person's name/role—NOT a generic literary quote.",
    ),
    (
        "sidenote",
        "writing",
        ["callout", "quote", "sidebar"],
        {},
        "A quiet marginal note or parenthetical aside tucked off to the side of the text—NOT a loud boxed callout alert.",
    ),
    (
        "callout",
        "writing",
        ["sidenote", "section", "banner"],
        {},
        "A highlighted boxed callout for a tip, warning, important note, or TL;DR inside the prose—NOT a quiet margin sidenote.",
    ),
    (
        "subscribe",
        "writing",
        ["contact-form", "call-to-action"],
        {},
        "A newsletter / mailing-list email signup box for updates—NOT a general message/inquiry contact form.",
    ),
    (
        "contact-form",
        "writing",
        ["subscribe", "comments"],
        {},
        "A simple message form with name, email, and message box to get in touch—NOT a newsletter signup and NOT a survey/quiz/booking/login form.",
    ),
    (
        "chart",
        "writing",
        ["diagram", "progress", "stats", "table"],
        {},
        "A static data chart (bar, line, or pie chart) visualizing numeric values or monthly totals—NOT a flowchart diagram and NOT a progress bar.",
    ),
    (
        "diagram",
        "writing",
        ["chart", "steps", "figure"],
        {},
        "A schematic flowchart, architecture diagram, or node-and-arrow graph—NOT a numeric bar/line chart and NOT an interactive drawing canvas.",
    ),
    (
        "divider",
        "writing",
        ["section"],
        {"style": "ornament"},
        "A subtle decorative visual pause or printer's ornament/fleuron between stretches of prose—NOT a full wrapper section.",
    ),
    (
        "page-contents",
        "site",
        ["sidebar", "reading-progress", "breadcrumbs"],
        {},
        "An in-page heading outline or section-jump list for the current article—NOT a generic sidebar and NOT a scroll progress bar.",
    ),
    (
        "sidebar",
        "site",
        ["page-contents", "header", "footer"],
        {},
        "A general side column next to the main page holding site links, bio, or widgets—NOT specifically an on-this-page heading table of contents.",
    ),
    (
        "header",
        "site",
        ["cover", "banner", "hero"],
        {},
        "The site-wide top navigation bar with site title and page links—NOT a full-bleed cover image and NOT an announcement strip.",
    ),
    (
        "reading-progress",
        "site",
        ["page-contents", "progress"],
        {},
        "A live reading-progress indicator (thin bar or side ruler ticks) showing how far the reader has scrolled through the article—NOT a fundraising/project progress bar.",
    ),
]

TERSE_OOD_CATEGORIES_WRITING = [
    ("video or voice call / live meeting / screen share", ["video", "audio", "embed"]),
    ("multiple-choice quiz / graded test / interactive flashcards", ["fold", "tabs", "steps"]),
    ("reader survey / feedback questionnaire / voting poll / upvote widget", ["contact-form", "subscribe", "comments"]),
    ("appointment booking form / calendar scheduler / table reservation widget", ["contact-form", "table", "timeline"]),
    ("password reset form / user login / signup portal / two-factor auth", ["contact-form", "subscribe"]),
    ("members-only area / paywall gate / subscriber-only portal / account dashboard", ["people", "subscribe", "section"]),
    ("shopping cart / checkout page / credit-card payment form / donation checkout", ["call-to-action", "pricing", "buttons"]),
    ("donation progress bar / fundraising thermometer / crowdfunding goal tracker", ["progress", "stats", "chart"]),
    ("live sports score / real-time stock ticker / live weather radar / flight status", ["stats", "embed", "audio", "chart"]),
    ("interactive drawing canvas / sketchpad / collaborative whiteboard", ["diagram", "figure", "code"]),
    ("editable spreadsheet / live formula table / searchable filterable grid", ["table", "chart"]),
    ("interactive calculator (mortgage, tip, pricing estimator, unit converter)", ["math", "pricing", "table"]),
    ("live customer support chat / AI chatbot / comment moderation bot", ["comments", "contact-form", "audio"]),
    ("browser mini-game (wordle, crossword, chess, trivia, sudoku)", ["tabs", "fold", "cards"]),
    ("drag-and-drop file uploader / image cropper / PDF editor", ["download", "pdf", "figure"]),
    ("live code runner / interactive Python or JS playground / sandbox", ["code", "embed"]),
    ("interactive 3D viewer / AR preview / virtual tour", ["video", "figure", "embed"]),
    ("live countdown timer / pomodoro clock / timezone converter", ["timeline", "stats", "progress"]),
]

TERSE_OOD_CATEGORIES_SITE = [
    ("feedback modal / exit-intent dialog / newsletter popup overlay", ["comments", "banner", "subscribe"]),
    ("cookie consent modal / GDPR privacy banner", ["banner", "footer"]),
    ("floating live support chat bubble / customer help widget", ["comments", "sidebar"]),
    ("floating scroll-to-top anchor / return-to-top shortcut", ["pager", "reading-progress", "header"]),
    ("user account menu / login button in header / notifications bell", ["header", "theme-switch", "search"]),
    ("shopping bag drawer / cart badge with item count", ["header", "banner"]),
    ("live visitor counter / online users badge", ["footer", "banner"]),
    ("floating persistent audio/music player bar across pages", ["footer", "banner"]),
]


def verify_ask_settings(
    teacher: LocalTeacher,
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    *,
    thresh: float = 0.55,
) -> list[dict[str, Any]]:
    """Verify every non-default setting/look label in positive ask rows using Qwen3-8B Yes/No logits.

    Strips settings the teacher failed to actually mention in the directive prose so we stop
    teaching false `said=1` labels.
    """
    sys_v = "You are a strict label auditor. Answer with a single word: Yes or No."
    checks: list[tuple[tuple[str, str], tuple[int, str, str]]] = []
    for i, r in enumerate(rows):
        if r.get("task") != "ask" or float(r.get("fits", 0.0)) < 0.7 or r.get("stratum") == "human_seed":
            continue
        cat = catalogs.get(r["catalog_id"])
        if not cat:
            continue
        pdef = cat["parts"].get(r["eval_part"])
        if not pdef:
            continue
        for sk, sv in list((r.get("settings") or {}).items()):
            sd = (pdef.get("settings") or {}).get(sk)
            if not sd:
                continue
            if sd["type"] == "flag":
                vdesc = sd.get(str(sv)) or f"{sk}={sv}"
                defv = str(sd.get("default", False)).lower()
                ddesc = sd.get(defv) or f"{sk}={defv}"
                opts_str = f"true ({sd.get('true', 'yes')}) vs false ({sd.get('false', 'no')})"
            else:
                vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                vdesc = vals.get(str(sv), str(sv))
                defv = str(sd["default"])
                ddesc = vals.get(defv, defv)
                opts_str = "; ".join(f"{k}={v}" for k, v in vals.items())
            u = (
                f"Part: {r['eval_part']} ({pdef['description']})\n"
                f"Directive: \"{r['directive']}\"\n"
                f"Setting `{sk}` options: {opts_str}\n"
                f"Does the directive explicitly ask for `{sk}` = `{sv}` ({vdesc}) rather than the default `{defv}` ({ddesc})?\n"
                "Answer Yes or No."
            )
            checks.append(((sys_v, u), (i, "settings", sk)))
        look_defs = cat.get("look") or {}
        for lk, lv in list((r.get("look") or {}).items()):
            ld = look_defs.get(lk)
            if not ld:
                continue
            vals = ld["values"]
            vdesc = vals.get(str(lv), str(lv))
            defv = str(ld["default"])
            ddesc = vals.get(defv, defv)
            opts_str = "; ".join(f"{k}={v}" for k, v in vals.items())
            u = (
                f"Directive: \"{r['directive']}\"\n"
                f"Visual look `{lk}` options: {opts_str}\n"
                f"Does the directive explicitly ask for `{lk}` = `{lv}` ({vdesc}) rather than default `{defv}` ({ddesc})?\n"
                "Answer Yes or No."
            )
            checks.append(((sys_v, u), (i, "look", lk)))

    print(f"  [Verify ask settings] Checking {len(checks)} non-default setting labels...", flush=True)
    probs = teacher.score_yes_no_batch([c[0] for c in checks])
    stripped = 0
    kept = 0
    for (_, (row_i, field, key)), p in zip(checks, probs):
        if p < thresh:
            rows[row_i][field].pop(key, None)
            stripped += 1
        else:
            kept += 1
    print(f"  -> Verified ask settings: kept {kept}, stripped {stripped} unmentioned labels ({100.0*stripped/max(1,len(checks)):.1f}%).", flush=True)
    return rows


def verify_refine_rows(
    teacher: LocalTeacher,
    rows: list[dict[str, Any]],
    catalogs: dict[str, dict[str, Any]],
    *,
    setting_thresh: float = 0.55,
    beyond_thresh: float = 0.45,
) -> list[dict[str, Any]]:
    """Verify every refine row's setting values & beyond flag using Qwen3-8B Yes/No logits."""
    sys_v = "You are a strict label auditor. Answer with a single word: Yes or No."
    setting_checks: list[tuple[tuple[str, str], tuple[int, str]]] = []
    beyond_checks: list[tuple[tuple[str, str], int]] = []

    for i, r in enumerate(rows):
        if r.get("task") != "refine" or r.get("stratum") == "human_seed":
            continue
        cat = catalogs.get(r["catalog_id"])
        if not cat:
            continue
        pdef = cat["parts"].get(r["part"])
        if not pdef:
            continue
        all_s = dict(asked_settings(pdef))
        if r.get("place", "writing") == "writing":
            all_s.update({k: v for k, v in (cat.get("look") or {}).items() if v.get("type") == "choice"})

        for sk, sv in (r.get("settings") or {}).items():
            sd = all_s.get(sk)
            if not sd:
                continue
            if sd["type"] == "flag":
                opts_str = f"true ({sd.get('true', 'yes')}) vs false ({sd.get('false', 'no')})"
                vdesc = sd.get(str(sv)) or str(sv)
            else:
                vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                opts_str = "; ".join(f"{k}={v}" for k, v in vals.items())
                vdesc = vals.get(str(sv), str(sv))
            u = (
                f"Pinned part: {r['part']} ({pdef['description']})\n"
                f"Follow-up tweak: \"{r['words']}\"\n"
                f"Setting `{sk}` options: {opts_str}\n"
                f"Does this tweak clearly ask to set `{sk}` to `{sv}` ({vdesc})?\n"
                "Answer Yes or No."
            )
            setting_checks.append(((sys_v, u), (i, sk)))

        if float(r.get("beyond", 0.0)) > 0.5:
            avail = "; ".join(
                f"{k}({','.join((s['values'] if s['type']=='choice' else s['levels']).keys()) if s['type']!='flag' else 'flag'})"
                for k, s in all_s.items()
            ) or "none"
            u = (
                f"Pinned part: {r['part']} ({pdef['description']})\n"
                f"Supported settings: {avail}\n"
                f"Follow-up tweak: \"{r['words']}\"\n"
                "Does this tweak ask for custom styling, animation, texture, or interactive behavior BEYOND those supported settings?\n"
                "Answer Yes or No."
            )
            beyond_checks.append(((sys_v, u), i))

    print(f"  [Verify refine] Checking {len(setting_checks)} setting labels + {len(beyond_checks)} beyond labels...", flush=True)
    s_probs = teacher.score_yes_no_batch([c[0] for c in setting_checks])
    b_probs = teacher.score_yes_no_batch([c[0] for c in beyond_checks])

    bad_setting_rows: set[int] = set()
    strip_keys: dict[int, set[str]] = {}
    for (_, (row_i, sk)), p in zip(setting_checks, s_probs):
        if p < setting_thresh:
            if float(rows[row_i].get("beyond", 0.0)) > 0.5:
                strip_keys.setdefault(row_i, set()).add(sk)
            else:
                bad_setting_rows.add(row_i)

    bad_beyond_rows = {row_i for (_, row_i), p in zip(beyond_checks, b_probs) if p < beyond_thresh}

    out: list[dict[str, Any]] = []
    dropped = 0
    for i, r in enumerate(rows):
        if i in bad_setting_rows or i in bad_beyond_rows:
            dropped += 1
            continue
        if i in strip_keys:
            r = dict(r)
            ns = {k: v for k, v in (r.get("settings") or {}).items() if k not in strip_keys[i]}
            r["settings"] = ns
            r["told"] = list(ns.keys())
        if float(r.get("beyond", 0.0)) < 0.5 and not (r.get("settings") or {}):
            dropped += 1
            continue
        out.append(r)
    print(f"  -> Verified refine: kept {len(out)}/{len(rows)} (dropped {dropped} noisy/contradictory rows).", flush=True)
    return out


def gen_contrastive_in_catalog(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Data v2] Generating contrastive sibling in-catalog directives...", flush=True)
    sys_msg = (
        "You write short, natural website directives a writer types after `:::` in Markdown. "
        "Prefer crisp casual noun phrases (3–12 words, lowercase) that clearly point to the target part "
        "rather than its close neighbors. Output ONLY the directives, one per line, no numbering, no quotes, American English."
    )
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_rep = max(1, round(7 * scale))
    for pname, place, siblings, fixed_settings, guidance in CONTRASTIVE_SPECS:
        pdef = univ["parts"][pname]
        sib_str = "; ".join(f"`{s}` ({univ['parts'][s]['description']})" for s in siblings if s in univ["parts"])
        for idx in range(n_rep):
            voice = rng.choice(VOICES)
            chosen_settings = dict(fixed_settings)
            set_note = ""
            if chosen_settings:
                bits = []
                for sk, sv in chosen_settings.items():
                    sd = pdef["settings"][sk]
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    bits.append(f"`{sk}`=`{sv}` ({vals[sv]})")
                set_note = "EVERY directive MUST explicitly ask for: " + ", ".join(bits) + ".\n"
            else:
                set_note = "Default settings ONLY (no dark/tinted colors, shadows, borders, or special sizes unless intrinsic to the part).\n"
            u = (
                f"Target part: `{pname}` ({place}) — {pdef['description']}\n"
                f"Disambiguation focus: {guidance}\n"
                f"Confusable neighbors to stay clearly distinct from: {sib_str}\n"
                f"{set_note}"
                f"Write 14 distinct natural directives (voice: {voice}). Mix short 2–6 word phrases and natural 7–12 word phrases."
            )
            specs.append(((sys_msg, u), {
                "part": pname,
                "place": place,
                "settings": chosen_settings,
                "siblings": [s for s in siblings if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place],
            }))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=300)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pname = meta["part"]
        for d in parse_lines(text, allow_single_word=False):
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},
                "eval_part": pname,
                "fits": 1.0,
                "settings": dict(meta["settings"]),
                "look": {},
                "neg_parts": list(meta["siblings"][:3]),
                "weight": 1.4,
            })
    print(f"  -> Contrastive in-catalog produced {len(rows)} raw examples", flush=True)
    return rows


def gen_terse_functional_ood(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Data v2] Generating terse 2–6 word functional OOD hard negatives...", flush=True)
    sys_msg = (
        "You write VERY SHORT, casual 2-to-6-word website directives a writer types after `:::` asking for interactive "
        "widgets, live feeds, forms, apps, or popups that a static writing catalog does NOT have. "
        "Lowercase noun phrases (like 'a live poll', 'a mortgage calculator', 'a signup box'). "
        "Output ONLY the phrases, one per line, no numbering, no quotes, no periods, American English."
    )
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_w = max(1, round(10 * scale))
    for cat_desc, tempting in TERSE_OOD_CATEGORIES_WRITING:
        for _ in range(n_w):
            voice = rng.choice(VOICES)
            u = (
                f"Missing interactive/app widget category: {cat_desc}.\n"
                f"Write 16 distinct VERY SHORT (2–6 words ONLY) lowercase noun phrases in the voice of {voice}.\n"
                "Sound like quick everyday notes a writer types in a document—natural, plain, and concise (never long full sentences)."
            )
            specs.append(((sys_msg, u), {"place": "writing", "tempting": tempting}))

    n_s = max(1, round(10 * scale))
    for cat_desc, tempting in TERSE_OOD_CATEGORIES_SITE:
        for _ in range(n_s):
            voice = rng.choice(VOICES)
            u = (
                f"Missing site-chrome widget/popup category: {cat_desc}.\n"
                f"Write 16 distinct VERY SHORT (2–6 words ONLY) lowercase noun phrases in the voice of {voice} for a website frame.\n"
                "Keep every line concise (2–6 words), never long explanations."
            )
            specs.append(((sys_msg, u), {"place": "site", "tempting": tempting}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=240)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        tempting = [p for p in meta["tempting"] if p in univ["parts"] and univ["parts"][p].get("place", "writing") == meta["place"]]
        if not tempting:
            tempting = [next(k for k, v in univ["parts"].items() if v.get("place", "writing") == meta["place"])]
        for d in parse_lines(text, min_len=4, max_len=70):
            if len(d.split()) > 9:
                continue
            rows.append({
                "task": "ask",
                "stratum": "functional_ood",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {},
                "eval_part": tempting[0],
                "fits": 0.0,
                "settings": {},
                "look": {},
                "neg_parts": tempting[1:3],
                "weight": 1.6,
            })
    print(f"  -> Terse functional OOD produced {len(rows)} raw examples", flush=True)
    return rows


def gen_clean_refine_v2(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Data v2] Generating clean high-precision refine examples (reverts, negations, terse beyond)...", flush=True)
    sys_msg = (
        "You write short follow-up tweak phrases a writer types after `::: part : words` to adjust a pinned web component. "
        "Output ONLY the follow-up phrases (NOT the part name or colon), one per line, no numbering, no quotes, American English."
    )
    look_defs = {k: v for k, v in (univ.get("look") or {}).items() if v.get("type") == "choice"}
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    # Focus on clean reverts, negations, look tweaks, and short bespoke visual beyond triggers
    writing_parts = [(k, v) for k, v in univ["parts"].items() if v.get("place", "writing") == "writing"]
    site_parts = [(k, v) for k, v in univ["parts"].items() if v.get("place") == "site"]

    # 1) Short bespoke visual/craft beyond triggers (3–12 words) that overlap with look words (corners, shadow, border, motion, tilt)
    beyond_themes = [
        "deckled / scalloped / notched / distressed paper edges or corners (beyond round/square/sharp corners)",
        "ambient animated weather or particles behind the block (drifting mist, falling leaves, gentle rain, floating embers)",
        "tactile physical props pinned to the corner/edge (brass tack, masking tape, paperclip, vintage postage stamp, foil emblem)",
        "rotated / skewed / loosely strewn photo or card layouts (like prints tossed on a corkboard)",
        "hand-drawn ink / watercolor / chalk / stitched-thread border or underline (beyond solid/dashed/plain border)",
        "interactive micro-features the part lacks (copy button, click-to-zoom lightbox, live search filter, hover sound, print button)",
    ]
    n_b = max(1, round(3 * scale))
    for pname, pdef in rng.sample(writing_parts, min(24, len(writing_parts))) + rng.sample(site_parts, min(6, len(site_parts))):
        place = pdef.get("place", "writing")
        for idx in range(n_b):
            theme = beyond_themes[(hash(pname) + idx) % len(beyond_themes)]
            u = (
                f"Pinned part: `{pname}` ({pdef['description']}).\n"
                f"Write 12 concise follow-up phrases (4–12 words, lowercase) asking for: {theme}.\n"
                "Do NOT ask to change standard settings like width, size, alignment, or dark/tint tone."
            )
            specs.append(((sys_msg, u), {"part": pname, "place": place, "told": [], "settings": {}, "beyond": 1.0}))

    # 2) Explicit reverts to default & negations across look + part settings
    for pname, pdef in writing_parts + site_parts:
        place = pdef.get("place", "writing")
        all_s = dict(asked_settings(pdef))
        if place == "writing":
            all_s.update(look_defs)
        if not all_s:
            continue
        for sk, sd in rng.sample(list(all_s.items()), min(2, len(all_s))):
            if sd["type"] == "flag":
                continue
            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
            def_v = sd["default"]
            non_defs = [k for k in vals if k != def_v]
            u = (
                f"Pinned part: `{pname}` ({pdef['description']}).\n"
                f"Setting `{sk}` options: " + "; ".join(f"{k}={v}" for k, v in vals.items()) + ".\n"
                f"Write 10 very concise (2–7 words) revert or negation phrases explicitly setting `{sk}` back to `{def_v}` ({vals[def_v]}), "
                f"undoing {'/'.join(non_defs)} (e.g. 'drop the ...', 'back to normal ...', 'no ...', 'not ...'). "
                "Every phrase MUST clearly name or unambiguously imply `{sk}`—never write vague phrases like 'go back to none' without naming what!"
            )
            specs.append(((sys_msg, u), {"part": pname, "place": place, "told": [sk], "settings": {sk: def_v}, "beyond": 0.0}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=260)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        for w in parse_lines(text, min_len=4, max_len=110):
            rows.append({
                "task": "refine",
                "stratum": "refine",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": "site" if meta["place"] == "site" else "post",
                "part": meta["part"],
                "words": w,
                "told": list(meta["told"]),
                "settings": dict(meta["settings"]),
                "beyond": float(meta["beyond"]),
                "weight": 1.4 if meta["beyond"] > 0.5 else 1.2,
            })
    print(f"  -> Clean refine v2 produced {len(rows)} raw examples", flush=True)
    return rows


# ── Round 3 (Data v3): Minimal-Pair Sibling Contrasts, Split Boundaries, Setting-Rich Ask & Refine v3 ─

MINIMAL_PAIR_CLUSTERS: list[tuple[str, str, str, str, str, list[str]]] = [
    (
        "columns",
        "cards",
        "writing",
        "Plain unboxed side-by-side text columns (splitting paragraphs, two ideas, or notes side by side with no individual card frames).",
        "A grid of distinct titled boxes/cards (features, projects, or items each in its own box with title and short summary).",
        ["section", "table", "gallery"],
    ),
    (
        "buttons",
        "call-to-action",
        "writing",
        "Just one or more clickable link buttons on their own (no surrounding promotional pitch block or headline).",
        "A promotional pitch block with a headline, persuasive line, and a button urging the reader to sign up, buy, or try something.",
        ["download", "pdf", "banner"],
    ),
    (
        "buttons",
        "pdf",
        "writing",
        "A clickable link button (or row of buttons) that takes the reader somewhere or triggers an action—NOT an inline embedded document reader.",
        "An embedded PDF document displayed directly inside the page so readers can scroll through and read it right there.",
        ["download", "call-to-action", "embed"],
    ),
    (
        "download",
        "pdf",
        "writing",
        "A file download block so readers can save/download a file (zip, guide, template, or PDF attachment) to their device.",
        "An inline embedded PDF viewer showing the actual PDF pages right inside the article to scroll through.",
        ["buttons", "embed"],
    ),
    (
        "callout",
        "sidenote",
        "writing",
        "A boxed in-flow note set off inside the main prose for a tip, warning, TL;DR, or important heads-up.",
        "A quiet little margin note tucked off to the side of the text commenting on the sentence right next to it.",
        ["section", "quote"],
    ),
    (
        "section",
        "divider",
        "writing",
        "A container box or shaded/bordered band that wraps a chunk of writing to set it apart from the rest of the page.",
        "An empty visual break (thin line, printer's ornament, or blank breathing space) between two stretches of prose—holds NO content inside.",
        ["callout", "cards"],
    ),
    (
        "timeline",
        "steps",
        "writing",
        "Chronological events or history milestones placed in the order they happened along a line, each with its date/year/time.",
        "Numbered procedural instructions, how-to steps, or ordered lessons to follow in sequence (1, 2, 3)—NOT dated history events.",
        ["progress", "diagram"],
    ),
    (
        "page-contents",
        "sidebar",
        "site",
        "This specific page's headings kept floating beside the writing as the reader scrolls so they can jump between sections of this article.",
        "A general site-wide side column beside the writing on every page holding site navigation links, recent posts, tags, or author bio.",
        ["reading-progress", "breadcrumbs"],
    ),
    (
        "page-contents",
        "reading-progress",
        "site",
        "A floating list of this page's headings beside the writing to jump between sections.",
        "A scroll progress indicator at the edge of the screen (growing top bar or vertical ticks) showing how far down the page the reader has read.",
        ["sidebar", "breadcrumbs"],
    ),
    (
        "quote",
        "testimonial",
        "writing",
        "A quotation of words someone said or wrote (from a book, essay, speech, or person)—not a product endorsement card.",
        "A customer or reader review praising the product or work, shown with their name, role, and photo.",
        ["lead", "sidenote", "people"],
    ),
    (
        "hero",
        "lead",
        "writing",
        "A big opening hero banner at the top of the page with a large title and room around it.",
        "An opening intro paragraph set slightly larger than the rest of the prose to lead into the article.",
        ["quote", "section"],
    ),
    (
        "figure",
        "gallery",
        "writing",
        "A single standalone photo or picture, optionally with a caption underneath.",
        "A collection or set of multiple pictures shown together in a grid or slideshow.",
        ["cards", "video"],
    ),
    (
        "subscribe",
        "contact-form",
        "writing",
        "An email signup box where readers enter their email address to subscribe to a newsletter or new posts.",
        "A message form where readers send an inquiry with their name, email, and message text.",
        ["call-to-action", "buttons"],
    ),
    (
        "chart",
        "diagram",
        "writing",
        "A numeric data chart (bar, line, or pie chart) plotting numbers or measurements.",
        "A schematic flowchart, sequence diagram, or boxes-and-arrows graph showing how systems or steps connect.",
        ["table", "stats", "progress"],
    ),
    (
        "fold",
        "tabs",
        "writing",
        "Collapsible hidden details or Q&A accordion that stays closed until the reader clicks to expand it.",
        "Horizontal tabs letting the reader switch between a few views or panels in the exact same spot.",
        ["section", "cards"],
    ),
    (
        "header",
        "cover",
        "site",
        "The site-wide top navigation bar showing the site's name and links to its main pages.",
        "A single post's own big feature picture stretched across the top of the page above its title.",
        ["banner", "footer"],
    ),
]


def parse_minimal_pairs(text: str) -> list[tuple[str, str]]:
    """Parse `A: ...` / `B: ...` minimal pairs from teacher output."""
    pairs: list[tuple[str, str]] = []
    cur_a: str | None = None
    for raw in text.splitlines():
        line = raw.strip().lstrip("-*• ").strip()
        if not line:
            continue
        m_a = re.match(r"^(?:\d+[\.\)]\s*)?A\s*[:\-]\s*(.+)$", line)
        m_b = re.match(r"^(?:\d+[\.\)]\s*)?B\s*[:\-]\s*(.+)$", line)
        if m_a:
            cand = m_a.group(1).strip().strip('"\'`').rstrip(".")
            if 4 <= len(cand) <= 130 and cand.lower() not in SEED_BANNED:
                cur_a = cand
        elif m_b and cur_a is not None:
            cand = m_b.group(1).strip().strip('"\'`').rstrip(".")
            if 4 <= len(cand) <= 130 and cand.lower() not in SEED_BANNED and cand.lower() != cur_a.lower():
                pairs.append((cur_a, cand))
            cur_a = None
    return pairs


def gen_minimal_pair_contrastive(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Data v3] Generating minimal-pair contrastive sibling examples...", flush=True)
    sys_msg = (
        "You write pairs of short, casual website directives a real writer types after `:::` in Markdown. "
        "Each pair (A and B) shares similar everyday phrasing and topic, differing by ONE clear functional cue "
        "so A clearly asks for Part A and B clearly asks for Part B. "
        "Use natural lowercase human phrasing (3–12 words), NO part-name jargon unless a real writer says it, "
        "and default settings ONLY. Output strictly alternating `A: ...` and `B: ...` lines."
    )
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_rep = max(1, round(12 * scale))
    for pa, pb, place, cue_a, cue_b, extra_sibs in MINIMAL_PAIR_CLUSTERS:
        da = univ["parts"][pa]["description"]
        db = univ["parts"][pb]["description"]
        for _ in range(n_rep):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, rng.choice(["parts", "loose"]), rng, k=4)
            u = (
                f"Part A (`{pa}`): {da}\n"
                f"  Key cue for A: {cue_a}\n"
                f"Part B (`{pb}`): {db}\n"
                f"  Key cue for B: {cue_b}\n"
                f"Style inspiration from real human writers (match this casual voice, never copy verbatim):\n{style_ex}\n"
                f"Write 8 minimal pairs (16 lines alternating `A: ...` then `B: ...`) in the voice of {voice}.\n"
                "Each pair must be realistic, concise (3–12 words), and unambiguous about A vs B. Default settings only."
            )
            valid_extra = [s for s in extra_sibs if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place]
            specs.append(((sys_msg, u), {"pa": pa, "pb": pb, "place": place, "extra": valid_extra}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=360)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pa, pb, place, extra = meta["pa"], meta["pb"], meta["place"], meta["extra"]
        for da_txt, db_txt in parse_minimal_pairs(text):
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": place,
                "page": pick_page(place, rng),
                "directive": da_txt,
                "part_targets": {pa: 1.0},
                "eval_part": pa,
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": [pb] + [s for s in extra if s != pa and s != pb][:2],
                "weight": 1.6,
            })
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": place,
                "page": pick_page(place, rng),
                "directive": db_txt,
                "part_targets": {pb: 1.0},
                "eval_part": pb,
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": [pa] + [s for s in extra if s != pa and s != pb][:2],
                "weight": 1.6,
            })
    print(f"  -> Minimal-pair contrastive produced {len(rows)} raw examples", flush=True)
    return rows


def gen_sibling_ambiguous(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    print("\n[Data v3] Generating borderline sibling split/`unsettled` examples...", flush=True)
    sys_msg = (
        "You write short, casual, genuinely ambiguous website directives (3–10 words) that honestly sit right "
        "on the fence between two closely related components—so a smart editor should pause and offer both rather "
        "than guessing. Output ONLY the directives, one per line, no numbering, no quotes, lowercase, American English."
    )
    target_pairs = [
        ("columns", "cards", "writing"),
        ("buttons", "call-to-action", "writing"),
        ("buttons", "download", "writing"),
        ("download", "pdf", "writing"),
        ("callout", "sidenote", "writing"),
        ("section", "divider", "writing"),
        ("timeline", "steps", "writing"),
        ("page-contents", "sidebar", "site"),
        ("page-contents", "reading-progress", "site"),
        ("quote", "testimonial", "writing"),
        ("hero", "lead", "writing"),
        ("subscribe", "contact-form", "writing"),
        ("chart", "diagram", "writing"),
        ("fold", "tabs", "writing"),
    ]
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_rep = max(1, round(6 * scale))
    for pa, pb, place in target_pairs:
        da = univ["parts"][pa]["description"]
        db = univ["parts"][pb]["description"]
        for _ in range(n_rep):
            style_ex = sample_seed_style(seeds, "loose", rng, k=3)
            u = (
                f"Component 1 (`{pa}`): {da}\n"
                f"Component 2 (`{pb}`): {db}\n"
                f"Casual voice reference:\n{style_ex}\n"
                "Write 12 short, realistic writer phrases (3–10 words) that genuinely straddle BOTH components "
                "without giving away a decisive cue for either one."
            )
            specs.append(((sys_msg, u), {"pa": pa, "pb": pb, "place": place}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=220)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pa, pb, place = meta["pa"], meta["pb"], meta["place"]
        for d in parse_lines(text, allow_single_word=False):
            ep = rng.choice([pa, pb])
            other = pb if ep == pa else pa
            rows.append({
                "task": "ask",
                "stratum": "ambiguous",
                "catalog_id": "universal",
                "place": place,
                "page": pick_page(place, rng),
                "directive": d,
                "part_targets": {pa: 0.5, pb: 0.5},
                "eval_part": ep,
                "fits": 0.55,
                "settings": {},
                "look": {},
                "neg_parts": [other],
                "weight": 1.3,
            })
    print(f"  -> Sibling ambiguous produced {len(rows)} raw examples", flush=True)
    return rows


def gen_setting_rich_ask(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate high-recall 1-setting and 2-setting everyday ask directives (part settings + look)."""
    print("\n[Data v3] Generating setting-rich ask examples (part settings + look)...", flush=True)
    sys_msg = (
        "You write natural, everyday website directives a writer types after `:::` in Markdown. "
        "Every directive MUST naturally and clearly convey the requested part AND EVERY requested setting "
        "in plain English (never use `key=value` syntax). Output ONLY the directives, one per line, no numbering, no quotes."
    )
    look_defs = {k: v for k, v in (univ.get("look") or {}).items() if v.get("type") == "choice"}
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []

    # 1) Every non-default value of every choice/level setting on every part in universal
    for pname, pdef in univ["parts"].items():
        place = pdef.get("place", "writing")
        pset = asked_settings(pdef)
        if not pset:
            continue
        # Single-setting non-default directives (cover EVERY non-default value explicitly!)
        for sk, sd in pset:
            if sd["type"] == "flag":
                continue
            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
            def_v = sd["default"]
            non_defs = [(k, v) for k, v in vals.items() if k != def_v]
            for val_k, val_desc in non_defs:
                n_rep = max(1, round(2 * scale))
                for _ in range(n_rep):
                    voice = rng.choice(VOICES)
                    style_ex = sample_seed_style(seeds, "parts", rng, k=3)
                    u = (
                        f"Part: `{pname}` ({place}) — {pdef['description']}\n"
                        f"REQUIRED non-default setting: `{sk}` = `{val_k}` ({val_desc}).\n"
                        f"Style examples:\n{style_ex}\n"
                        f"Write 8 casual directives (4–12 words, voice: {voice}) that clearly ask for `{pname}` "
                        f"with `{sk}`=`{val_k}` in natural words. Do NOT mention any other non-default styling."
                    )
                    specs.append(((sys_msg, u), {
                        "part": pname,
                        "place": place,
                        "settings": {sk: val_k},
                        "look": {},
                        "sibs": CONFUSABLE_MAP.get(pname, [])[:3],
                    }))

        # Multi-setting combos (2 part settings, or 1 part setting + 1 look setting)
        choice_pset = [(sk, sd) for sk, sd in pset if sd["type"] in ("choice", "level")]
        if len(choice_pset) >= 2:
            n_combos = max(1, round(4 * scale))
            for _ in range(n_combos):
                pair = rng.sample(choice_pset, 2)
                chosen_s: dict[str, str] = {}
                desc_bits: list[str] = []
                for sk, sd in pair:
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    non_d = [k for k in vals if k != sd["default"]]
                    vk = rng.choice(non_d)
                    chosen_s[sk] = vk
                    desc_bits.append(f"`{sk}`=`{vk}` ({vals[vk]})")
                voice = rng.choice(VOICES)
                u = (
                    f"Part: `{pname}` ({place}) — {pdef['description']}\n"
                    f"REQUIRED settings (MUST include BOTH in EVERY line): " + " AND ".join(desc_bits) + ".\n"
                    f"Write 8 casual directives (5–14 words, voice: {voice}) clearly asking for `{pname}` with BOTH settings in natural prose."
                )
                specs.append(((sys_msg, u), {
                    "part": pname,
                    "place": place,
                    "settings": chosen_s,
                    "look": {},
                    "sibs": CONFUSABLE_MAP.get(pname, [])[:3],
                }))

    # 2) Writing parts + non-default `look` settings (shadow, border, corners, text)
    writing_parts = [(k, v) for k, v in univ["parts"].items() if v.get("place", "writing") == "writing"]
    for lk, ld in look_defs.items():
        non_defs = [(k, v) for k, v in ld["values"].items() if k != ld["default"]]
        for lv, ldesc in non_defs:
            chosen_parts = rng.sample(writing_parts, min(10, len(writing_parts)))
            for pname, pdef in chosen_parts:
                # Skip look values already implied by the part itself (`already`)
                if (pdef.get("already") or {}).get(lk) == lv:
                    continue
                voice = rng.choice(VOICES)
                u = (
                    f"Part: `{pname}` (writing) — {pdef['description']}\n"
                    f"REQUIRED visual look: `{lk}` = `{lv}` ({ldesc}).\n"
                    f"Write 6 casual directives (4–12 words, voice: {voice}) asking for `{pname}` with that `{lk}` look in plain English. "
                    "Do NOT add extra settings."
                )
                specs.append(((sys_msg, u), {
                    "part": pname,
                    "place": "writing",
                    "settings": {},
                    "look": {lk: lv},
                    "sibs": CONFUSABLE_MAP.get(pname, [])[:3],
                }))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=220)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        pname = meta["part"]
        for d in parse_lines(text, allow_single_word=False):
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},
                "eval_part": pname,
                "fits": 1.0,
                "settings": dict(meta["settings"]),
                "look": dict(meta["look"]),
                "neg_parts": [s for s in meta["sibs"] if s in univ["parts"] and univ["parts"][s].get("place", "writing") == meta["place"]][:3],
                "weight": 1.4,
                "_expected_settings": dict(meta["settings"]),
                "_expected_look": dict(meta["look"]),
            })
    print(f"  -> Setting-rich ask produced {len(rows)} raw examples (pre-verification)", flush=True)
    return rows


def gen_clean_refine_v3(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate high-precision refine v3 examples: multi-setting, single non-default, reverts/negations, and mixed+beyond."""
    print("\n[Data v3] Generating high-precision refine v3 examples...", flush=True)
    sys_msg = (
        "You write short, natural follow-up tweak phrases a writer types after `::: part : words` to adjust a pinned web component. "
        "Output ONLY the follow-up phrases (NEVER include the part name or a colon), one per line, no numbering, no quotes, lowercase, American English."
    )
    look_defs = {k: v for k, v in (univ.get("look") or {}).items() if v.get("type") == "choice"}
    all_parts = list(univ["parts"].items())
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []

    # 1) Non-default single-setting & 2-setting updates (part settings + look combos)
    for pname, pdef in all_parts:
        place = pdef.get("place", "writing")
        pset = [(sk, sd) for sk, sd in asked_settings(pdef) if sd["type"] in ("choice", "level")]
        all_s = dict(pset)
        if place == "writing":
            all_s.update(look_defs)
        if not all_s:
            continue

        # Every non-default value of part's own settings
        for sk, sd in pset:
            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
            for vk, vdesc in vals.items():
                if vk == sd["default"]:
                    continue
                style_ex = sample_seed_style(seeds, "refine", rng, k=3)
                u = (
                    f"Pinned part: `{pname}` ({pdef['description']}).\n"
                    f"Target change: set `{sk}` to `{vk}` ({vdesc}).\n"
                    f"Style inspiration:\n{style_ex}\n"
                    "Write 8 concise follow-up phrases (2–8 words) clearly asking for ONLY this change."
                )
                specs.append(((sys_msg, u), {"part": pname, "place": place, "told": [sk], "settings": {sk: vk}, "beyond": 0.0}))

        # 2-setting combos (part setting + another part setting OR look setting)
        keys_list = list(all_s.keys())
        if len(keys_list) >= 2:
            n_multi = max(1, round(3 * scale))
            for _ in range(n_multi):
                # Prefer at least 1 part setting when available
                if pset:
                    k1 = rng.choice([k for k, _ in pset])
                    k2 = rng.choice([k for k in keys_list if k != k1])
                    pair_keys = [k1, k2]
                else:
                    pair_keys = rng.sample(keys_list, 2)
                chosen: dict[str, str] = {}
                desc_bits: list[str] = []
                for k in pair_keys:
                    sd = all_s[k]
                    vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                    # Mix non-default and occasional explicit revert to default in combos!
                    if rng.random() < 0.25:
                        vk = sd["default"]
                        desc_bits.append(f"revert `{k}` to default `{vk}` ({vals[vk]})")
                    else:
                        vk = rng.choice([v for v in vals if v != sd["default"]])
                        desc_bits.append(f"set `{k}` to `{vk}` ({vals[vk]})")
                    chosen[k] = vk
                # Avoid already-implied look collisions
                skip_combo = False
                for k_c, v_c in chosen.items():
                    if k_c in dict(pset):
                        already_map = (dict(pset)[k_c].get("already") or {}).get(v_c) or {}
                        for ak, av in already_map.items():
                            if chosen.get(ak) == av:
                                skip_combo = True
                if skip_combo:
                    continue
                style_ex = sample_seed_style(seeds, "refine", rng, k=3)
                u = (
                    f"Pinned part: `{pname}` ({pdef['description']}).\n"
                    f"Target changes (MUST clearly express BOTH in EVERY line): " + " AND ".join(desc_bits) + ".\n"
                    f"Style inspiration:\n{style_ex}\n"
                    "Write 8 natural follow-up phrases (4–12 words) expressing BOTH changes clearly and nothing else."
                )
                specs.append(((sys_msg, u), {"part": pname, "place": place, "told": list(chosen.keys()), "settings": chosen, "beyond": 0.0}))

    # 2) Explicit negation & revert phrases on look & part settings
    for pname, pdef in rng.sample(all_parts, min(35, len(all_parts))):
        place = pdef.get("place", "writing")
        all_s = dict([(sk, sd) for sk, sd in asked_settings(pdef) if sd["type"] in ("choice", "level")])
        if place == "writing":
            all_s.update(look_defs)
        if not all_s:
            continue
        for sk, sd in rng.sample(list(all_s.items()), min(2, len(all_s))):
            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
            def_v = sd["default"]
            non_defs = [k for k in vals if k != def_v]
            u = (
                f"Pinned part: `{pname}` ({pdef['description']}).\n"
                f"Setting `{sk}` options: " + "; ".join(f"{k}={v}" for k, v in vals.items()) + ".\n"
                f"Write 8 crisp revert or negation phrases (2–7 words) that explicitly negate {'/'.join(non_defs)} "
                f"or restore default `{def_v}` ({vals[def_v]}) — e.g. 'not centered', 'no shadow', 'drop the border', 'back to normal width'.\n"
                "Every line MUST explicitly name or clearly refer to `{sk}`."
            )
            specs.append(((sys_msg, u), {"part": pname, "place": place, "told": [sk], "settings": {sk: def_v}, "beyond": 0.0}))

    # 3) Combined `setting + beyond=1` phrases (so beyond is NEVER silently dropped when a supported setting is also named!)
    beyond_cues = [
        "give it hand-drawn wobbly ink edges",
        "put subtle drifting snowfall behind it",
        "make the paper look aged with coffee stains",
        "add a hover tilt animation when you mouse over it",
        "pin a little brass thumbtack to the top corner",
        "add a copy-to-clipboard button in the corner",
        "make the text fade in word by word on scroll",
        "give it torn notebook paper corners",
    ]
    for pname, pdef in rng.sample(all_parts, min(28, len(all_parts))):
        place = pdef.get("place", "writing")
        all_s = dict([(sk, sd) for sk, sd in asked_settings(pdef) if sd["type"] in ("choice", "level")])
        if place == "writing":
            all_s.update(look_defs)
        if not all_s:
            continue
        sk = rng.choice(list(all_s.keys()))
        sd = all_s[sk]
        vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
        vk = rng.choice([v for v in vals if v != sd["default"]])
        bcue = rng.choice(beyond_cues)
        u = (
            f"Pinned part: `{pname}` ({pdef['description']}).\n"
            f"Supported setting change: `{sk}` = `{vk}` ({vals[vk]}).\n"
            f"Extra bespoke/unsupported craft request (beyond settings): {bcue}.\n"
            "Write 6 natural follow-up phrases (6–15 words) that ask for BOTH the supported setting change AND the bespoke craft effect."
        )
        specs.append(((sys_msg, u), {"part": pname, "place": place, "told": [sk], "settings": {sk: vk}, "beyond": 1.0}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=220)
    rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs, outputs):
        for w in parse_lines(text, min_len=4, max_len=120):
            rows.append({
                "task": "refine",
                "stratum": "refine",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": "site" if meta["place"] == "site" else "post",
                "part": meta["part"],
                "words": w,
                "told": list(meta["told"]),
                "settings": dict(meta["settings"]),
                "beyond": float(meta["beyond"]),
                "weight": 1.5 if meta["beyond"] > 0.5 else 1.3,
            })
    print(f"  -> Clean refine v3 produced {len(rows)} raw examples (pre-verification)", flush=True)
    return rows


# ── Data v4 generators (10-trait router, last-2 wrong-placement contrasts, concise everyday recall) ─

TRAIT_RUBRIC_HINTS: dict[str, str] = {
    "moves": "Yes ONLY if the request asks for motion, animation, drifting, pulsing, sliding, flickering, spinning, scrolling effects, or live movement.",
    "surface": "Yes ONLY if the request asks for a tangible physical object/material holding writing (card, sheet of paper, index card, ticket, boarding pass, Polaroid, receipt, sticky note, sign, plaque, envelope, notebook, frame).",
    "list": "Yes ONLY if the writer would populate it with multiple items, entries, steps, cards, tabs, rows, or labeled sections (not a single block of prose or a lone mark).",
    "amount": "Yes ONLY if the request displays numbers, metrics, stats, quantities, prices, scores, data charts, gauges, counters, timers, or progress bars.",
    "picture": "Yes ONLY if the request is a container/display meant to hold photos, images, snapshots, film stills, or pictures supplied by the writer.",
    "abstract": "Yes ONLY if the request describes a feeling, mood, emotion, memory, or intangible atmosphere rather than strictly naming a literal functional UI widget.",
    "interactive": "Yes ONLY if the reader clicks, toggles, switches tabs, flips cards, filters, expands, slides, votes, calculates, or interacts in place.",
    "typographic": "Yes ONLY if the request emphasizes pure typography, lettering, a pull quote, drop cap, marginal note, or hairline editorial styling rather than a heavy box or card.",
    "ornament": "Yes ONLY if the request is a self-contained decorative divider, chapter break, fleuron, rule, or mark with NO writing/body text inside.",
    "band": "Yes ONLY if the request asks for a dramatic dark, full-width, edge-to-edge, or framed atmospheric banner, header plate, or showcase band.",
}

TRAIT_GEN_SPECS: list[tuple[list[str], str, str, int]] = [
    # Single-trait clear & diverse requests (all 10 traits)
    (["moves"], "straightforward/casual", "subtle CSS motion or animation (gentle floating, slow breathing glow, drifting dust, subtle hover ripple, animated marquee) on a simple text block without naming a physical paper card or dark banner", 10),
    (["moves"], "poetic", "gentle kinetic motion or atmospheric movement (drifting embers, swaying grass, soft rain ripples, breathing lantern light) without asking for a physical card or list", 8),
    (["surface"], "straightforward/casual", "a tangible physical object holding a short block of writing (a lined index card, clipped memo sheet, stamped luggage tag, brass museum plaque, pinned corkboard note, parchment scroll, hotel keycard)", 10),
    (["surface"], "poetic", "a bespoke physical paper/material artifact holding prose (a crumpled diner receipt with a coffee ring, a dog-eared paperback page, a wax-sealed letter, a folded field-guide slip)", 8),
    (["list"], "straightforward/casual", "a multi-item structured block the writer fills with several labeled entries or items (glossary entries, multi-step guide, feature roster, changelog items, FAQ list, itinerary stops) with plain styling", 10),
    (["list"], "casual", "a structured set of several labeled pieces or ordered sections in plain writing (recipe ingredients and steps, reading notes per chapter, pros and cons entries, project milestones)", 8),
    (["amount"], "straightforward/casual", "showing numbers, metrics, progress, quantities, ratings, scores, or data visually (a reading-time gauge, nutrient bar breakdown, elevation gain readout, savings progress meter, temperature range display)", 10),
    (["amount"], "poetic", "a bespoke visual meter or numeric readout with subtle craft (a tide-height watermark, a sundial progress arc, a vintage thermometer gauge, an odometer milestone counter)", 8),
    (["picture"], "straightforward/casual", "a dedicated place to display one or more writer-supplied photos or images (a wide gallery strip, captioned photo spread, before-and-after photo showcase, clean contact sheet for photographs)", 10),
    (["picture"], "casual", "a bespoke layout for displaying photographs or artwork from a trip, studio, or portfolio", 8),
    (["abstract"], "poetic", "a purely atmospheric, emotional, or sensory mood without naming a literal physical object like a card or ticket (e.g., 'the quiet relief of an early Sunday morning', 'the hush after fresh snow', 'standing alone on a misty harbor dock', 'warm nostalgia of late August')", 12),
    (["abstract"], "poetic", "a surreal emotional vibe or memory for a heading or passage without naming a physical card, animation, or dark full-width band", 8),
    (["interactive"], "straightforward/casual", "something the reader clicks, switches, flips, reveals, or toggles in place (a spoiler reveal button, clickable before/after toggle, interactive decision tree, filterable glossary chips, flippable study card)", 10),
    (["interactive"], "casual", "an interactive in-page control where visitors switch views, expand hidden answers, click to compare options, or step through choices", 8),
    (["typographic"], "straightforward/casual", "pure typographic emphasis, pull quote, oversized initial, or quiet marginal note with fine hairline rules and NO heavy card or box chrome", 10),
    (["typographic"], "poetic", "editorial literary typography, quiet marginalia gloss, or delicate pull quote with subtle hairlines and zero heavy container box", 8),
    (["ornament"], "straightforward/casual", "a self-contained decorative divider, chapter break, printer's fleuron, asterism, botanical sprig, or geometric rule with NO writing or text inside", 12),
    (["ornament"], "poetic", "a small poetic decorative break or divider mark between sections with NO text inside (chalk line, tiny row of stars, ink flourish, pressed leaf mark, stitched thread rule)", 10),
    (["band"], "straightforward/casual", "a dramatic dark, full-width, or framed atmospheric banner, showcase plate, or wide hero strip across the page", 10),
    (["band"], "poetic", "a dramatic dark full-width nocturnal band or framed cinema plate stretching edge-to-edge across the page", 8),
    # Rich multi-trait combinations (matching real `::: new:` & EXAMPLE_LIBRARY patterns)
    (["moves", "abstract"], "poetic", "an atmospheric mood block with subtle drifting motion behind a heading or passage (rain streaks on glass at dusk, drifting fog over a title, slow falling snow, soft flickering twilight)", 10),
    (["surface", "picture"], "casual/poetic", "physical photo frames holding writer pictures (taped Polaroid snapshots, 35mm filmstrip frames, linen album mounts, pinned postcard photos with captions)", 10),
    (["surface", "list"], "casual/poetic", "multiple labeled items styled as physical objects (stacked recipe index cards, vintage boarding passes for each stop, pinned field notes, library checkout slips for each item)", 10),
    (["interactive", "list"], "straightforward/casual", "several labeled items the reader clicks to switch between or expand (clickable tab folio, interactive accordion steps, filterable checklist items, flippable vocabulary deck)", 10),
    (["interactive", "amount"], "straightforward/casual", "an interactive widget displaying live numbers or calculations (tip calculator, mortgage slider, interactive budget breakdown, clickable quiz score tally, live unit converter)", 10),
    (["amount", "list", "moves"], "casual/poetic", "an animated multi-item data or progress display (animated tide chart rising for each hour, growing bar milestones, pulsing multi-metric dashboard strip)", 8),
    (["amount", "list"], "straightforward/casual", "a multi-item breakdown of numbers, metrics, or progress bars (skill proficiency bars, nutrition facts rows, quarterly metric cards, split cost breakdown)", 8),
    (["typographic", "abstract"], "poetic", "a quiet, mood-driven typographic pull quote or marginal note with no box chrome (whispered library marginalia, melancholic editorial epigraph, serene hairline pull quote)", 10),
    (["band", "abstract", "surface"], "poetic", "a dramatic dark full-width framed plate or collector's banner carrying a deep nocturnal mood and physical frame", 8),
    (["band", "moves"], "poetic", "a dramatic full-width dark atmospheric banner with subtle slow-moving stars, aurora, or mist across it", 8),
    (["band", "picture"], "casual", "a dramatic full-width dark showcase banner framing a featured photograph edge to edge", 6),
    (["ornament", "moves"], "poetic", "a self-contained animated decorative chapter break with NO text inside (gently twinkling constellation divider, breathing hairline wave, tiny spinning compass rose mark)", 8),
    (["interactive", "surface"], "casual/poetic", "a physical card or ticket the reader can click to flip over or peel back to reveal a note underneath", 8),
    (["interactive", "picture"], "straightforward/casual", "an interactive photo comparison slider, clickable lightbox gallery, or image hotspot viewer where readers inspect photos", 8),
    (["typographic", "list"], "straightforward/casual", "a clean typographic index, hairline-ruled marginal notes list, or literary cast-of-characters list with no heavy boxes", 6),
    (["surface", "amount"], "casual/poetic", "a single physical ticket, ledger slip, or brass instrument plaque displaying key numbers or measurements", 6),
    (["picture", "list"], "straightforward/casual", "a multi-item photo grid or visual roster where each entry pairs a photograph with a short label", 6),
    (["band", "typographic"], "casual", "a dramatic full-width dark typographic statement banner with oversized display lettering and thin framing rules", 6),
    # Zero-trait (`none`) clean requests so base rates stay calibrated and nothing over-triggers
    ([], "straightforward", "a plain, static, non-interactive custom prose block or simple page element with NO animation, NO physical object/card metaphor, NO list of items, NO numbers/data, NO photos, NO abstract mood/emotion, NO clicking/interactivity, NO pull-quote/marginalia focus, NO empty ornament, and NO dark/full-width band (e.g., a plain author colophon paragraph, a simple legal disclaimer note, a clean dedication line, a minimal translation footnote block, a plain citation block)", 16),
]


def gen_traits_v4(
    teacher: LocalTeacher,
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Synthesize and strictly 10-trait-verify ~3,000–3,500 balanced `traits` examples."""
    print("\n[Data v4] Generating 10-trait `TRAITS` routing examples...", flush=True)
    sys_msg = (
        "You write natural custom-component requests that a writer types after `::: new:` in a Markdown editor when "
        "asking an AI designer to draft a bespoke web component. "
        "Output ONLY the plain-English request phrases (NEVER include `:::` or `new:`), one per line, no numbering, no bullets, no quotes, American English (5–22 words)."
    )
    specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    for target_traits, style, desc, base_reps in TRAIT_GEN_SPECS:
        n_rep = max(1, round(base_reps * scale))
        for _ in range(n_rep):
            voice = rng.choice(VOICES)
            poetic_ref = sample_seed_style(seeds, "poetic_traps", rng, k=2) if "poetic" in style else ""
            ref_block = f"Poetic voice reference (match mood quality, never copy):\n{poetic_ref}\n" if poetic_ref else ""
            u = (
                f"Style: {style} (voice: {voice}).\n"
                f"Request pattern: {desc}.\n"
                f"{ref_block}"
                "Write 12 distinct, natural plain-English component requests (NEVER write `:::` or `new:`) matching this exact pattern. "
                "Keep each request vivid, concrete to the pattern, and 5–22 words long."
            )
            specs.append(((sys_msg, u), {"intended": list(target_traits)}))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=360)
    raw_candidates: list[tuple[str, list[str]]] = []
    seen_low: set[str] = set()
    for (_, meta), text in zip(specs, outputs):
        cleaned = "\n".join(re.sub(r"^(?::::\s*)?(?:new\s*:\s*)", "", ln.strip(), flags=re.IGNORECASE) for ln in text.splitlines())
        for line in parse_lines(cleaned, min_len=8, max_len=180, allow_single_word=False):
            low = line.lower()
            if low in seen_low:
                continue
            seen_low.add(low)
            raw_candidates.append((line, meta["intended"]))
    print(f"  -> Generated {len(raw_candidates)} unique raw `traits` requests. Running full 10-trait Qwen3-8B verification...", flush=True)

    # Verify ALL 10 traits on EVERY candidate using Qwen3-8B single-token Yes/No probabilities
    trait_ids = list(P.TRAITS.keys())
    sys_v = (
        "You are a precise component-trait classifier for a web page drafter. "
        "Read the writer's request and the trait question carefully, then answer strictly with one word: Yes or No."
    )
    checks: list[tuple[str, str]] = []
    for req_txt, _ in raw_candidates:
        for tid in trait_ids:
            q = P.TRAITS[tid]
            hint = TRAIT_RUBRIC_HINTS[tid]
            u = (
                f"Request: \"{req_txt}\"\n"
                f"Trait `{tid}`: {q}\n"
                f"Guidance: {hint}\n"
                "Answer Yes or No."
            )
            checks.append((sys_v, u))

    probs = teacher.score_yes_no_batch(checks)
    n_traits = len(trait_ids)
    kept_rows: list[dict[str, Any]] = []
    dropped_intended = 0
    dropped_ambig = 0

    for idx, (req_txt, intended) in enumerate(raw_candidates):
        p_map = {trait_ids[j]: float(probs[idx * n_traits + j]) for j in range(n_traits)}
        # 1) Check intended traits actually verified
        if intended:
            if any(p_map[t] < 0.58 for t in intended):
                dropped_intended += 1
                continue
        else:
            # Zero-trait row: reject if any trait strongly fired
            if max(p_map.values()) > 0.42:
                dropped_intended += 1
                continue
        # 2) Drop overly ambiguous rows (more than 1 trait stuck in 0.35..0.65)
        n_border = sum(1 for v in p_map.values() if 0.35 < v < 0.65)
        if n_border > 1:
            dropped_ambig += 1
            continue
        labels = {tid: (1 if p_map[tid] >= 0.5 else 0) for tid in trait_ids}
        kept_rows.append({
            "task": "traits",
            "stratum": "traits",
            "words": req_txt,
            "traits": labels,
            "weight": 1.25,
        })

    # Print verified per-trait balance
    counts = {tid: sum(r["traits"][tid] for r in kept_rows) for tid in trait_ids}
    zero_cnt = sum(1 for r in kept_rows if sum(r["traits"].values()) == 0)
    print(
        f"  -> Verified `traits`: kept {len(kept_rows)}/{len(raw_candidates)} "
        f"(dropped {dropped_intended} intent-mismatch, {dropped_ambig} ambiguous; zero-trait={zero_cnt}).",
        flush=True,
    )
    print("  -> Trait positive counts:", counts, flush=True)
    return kept_rows


def gen_targeted_contrasts_v4(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Targeted minimal pairs for the last 2 locked wrong-placement distinctions:
    (a) `page-contents` (sticky on-page headings TOC beside an article) vs `sidebar` (site-wide nav/links column).
    (b) `posts` (list of articles/essays from THIS site) vs `nothing` (personal/hobby/reading/bucket/todo lists).
    """
    print("\n[Data v4] Generating targeted minimal pairs (page-contents vs sidebar, posts vs personal lists)...", flush=True)
    rows: list[dict[str, Any]] = []

    # (a) page-contents vs sidebar (place: site)
    sys_ab = (
        "You write pairs of short, natural website directives a real writer types after `:::` in Markdown. "
        "Each pair (A and B) shares similar everyday phrasing (e.g. 'beside the article', 'on the side', 'menu', 'column'), "
        "differing cleanly by ONE functional cue so A clearly asks for Part A and B clearly asks for Part B. "
        "Output strictly alternating `A: ...` and `B: ...` lines (3–12 words each, lowercase, no quotes, default settings only)."
    )
    pc_desc = univ["parts"]["page-contents"]["description"]
    sb_desc = univ["parts"]["sidebar"]["description"]
    pc_angles = [
        "using words like 'menu', 'nav', 'jump links', or 'links' beside the article/post (A = headings/sections of THIS page; B = site-wide links/pages/tags across the whole site)",
        "using words like 'beside the writing', 'on the side', 'rail', or 'column' (A = sticky outline/TOC for the current piece as you scroll; B = persistent site sidebar with sections, recent posts, or tags)",
        "using terse 3–7 word shorthand phrases (A = floating page TOC / current-article headings; B = site navigation column / global side links)",
        "describing scroll behavior and layout placement (A = headings of this post staying visible while scrolling; B = side panel of site links and categories on every page)",
    ]
    specs_pc: list[tuple[str, str]] = []
    n_pc = max(2, round(10 * scale))
    for angle in pc_angles:
        for _ in range(n_pc):
            voice = rng.choice(VOICES)
            u = (
                f"Part A (`page-contents`, site): {pc_desc}\n"
                f"  Key rule for A: ALWAYS about THIS page's / current article's own headings or sections (even if called a menu, list, nav, or rail beside the article).\n"
                f"Part B (`sidebar`, site): {sb_desc}\n"
                f"  Key rule for B: ALWAYS a site-wide column on every page holding site navigation, site sections, recent posts, tags, or links to other pages.\n"
                f"Angle: {angle}.\n"
                f"Write 10 sharp minimal pairs (20 alternating `A: ...` / `B: ...` lines) in the voice of {voice}. Default settings only."
            )
            specs_pc.append((sys_ab, u))

    out_pc = teacher.generate_batch(specs_pc, max_new_tokens=420)
    pc_count = 0
    for text in out_pc:
        for da_txt, db_txt in parse_minimal_pairs(text):
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": "site",
                "page": "site",
                "directive": da_txt,
                "part_targets": {"page-contents": 1.0},
                "eval_part": "page-contents",
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": ["sidebar", "reading-progress", "header"],
                "weight": 1.9,
            })
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": "site",
                "page": "site",
                "directive": db_txt,
                "part_targets": {"sidebar": 1.0},
                "eval_part": "sidebar",
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": ["page-contents", "header", "footer"],
                "weight": 1.9,
            })
            pc_count += 2

    # (b) posts (articles/essays FROM THIS SITE) vs nothing (personal/hobby/reading/bucket/todo lists)
    posts_desc = univ["parts"]["posts"]["description"]
    personal_list_themes = [
        "reading & books lists (books read this year, recommended novels, bookshelf picks, audiobooks to finish, textbooks, comic series)",
        "movies, TV, music & media lists (films watched, favorite albums, comfort shows, podcasts I listen to, video games finished, concert setlists)",
        "travel, packing & bucket lists (packing list for camping, cities to visit, weekend trip essentials, road trip stops, lifetime bucket list, hiking trails to do)",
        "everyday personal, shopping & gift lists (gift ideas for family, grocery shopping list, holiday wishlist, birthday ideas, things to buy for the apartment, chores checklist)",
        "food, restaurants & recipes lists (favorite coffee shops, restaurants to try in town, recipes to cook, pantry staples, favorite wines or teas)",
        "gear, tools, apps & hobbies lists (everyday carry backpack gear, Mac apps I use, desk setup items, gardening supplies, woodworking tools, bookmarks and links to save)",
    ]
    specs_posts: list[tuple[str, str]] = []
    n_po = max(2, round(8 * scale))
    for theme in personal_list_themes:
        for _ in range(n_po):
            voice = rng.choice(VOICES)
            u = (
                f"Part A (`posts`, writing): {posts_desc}\n"
                "  Key rule for A: A list of blog posts, essays, articles, dispatches, or entries published ON THIS SITE.\n"
                f"Part B (`nothing` — NOT a site posts component): A personal, hobby, curation, or everyday list ({theme}) that is NOT a feed of articles from this website.\n"
                f"Write 10 sharp minimal pairs (20 alternating `A: ...` / `B: ...` lines, 3–10 words each, lowercase) in the voice of {voice}.\n"
                "Both A and B should naturally use everyday 'list' phrasing (e.g. 'a list of ...', 'my recent ...', 'favorite ...') so the contrast is crystal clear."
            )
            specs_posts.append((sys_ab, u))

    out_posts = teacher.generate_batch(specs_posts, max_new_tokens=420)
    po_pos = 0
    po_neg = 0
    for text in out_posts:
        for da_txt, db_txt in parse_minimal_pairs(text):
            rows.append({
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": "writing",
                "page": pick_page("writing", rng),
                "directive": da_txt,
                "part_targets": {"posts": 1.0},
                "eval_part": "posts",
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": ["cards", "contents", "timeline"],
                "weight": 1.6,
            })
            rows.append({
                "task": "ask",
                "stratum": "functional_ood",
                "catalog_id": "universal",
                "place": "writing",
                "page": pick_page("writing", rng),
                "directive": db_txt,
                "part_targets": {},
                "eval_part": "posts",
                "pin_eval_part": True,
                "fits": 0.0,
                "settings": {},
                "look": {},
                "neg_parts": ["cards", "glossary", "timeline"],
                "weight": 2.0,
            })
            po_pos += 1
            po_neg += 1

    print(
        f"  -> Targeted contrasts produced {len(rows)} raw examples "
        f"(page-contents/sidebar={pc_count}, posts_pos={po_pos}, personal_list_ood={po_neg}).",
        flush=True,
    )
    return rows


def gen_concise_everyday_v4(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate ~2,200–2,800 concise, terse 3–7 word everyday directives across ALL 59 universal parts
    (both direct `in_catalog` shorthand and zero-part-name `loose_functional` phrases), styled from
    `ml/seeds/human-phrases.yaml`.
    """
    print("\n[Data v4] Generating concise 3–7 word everyday directives across all 59 parts...", flush=True)
    sys_direct = (
        "You write ultra-concise, natural everyday directives (STRICTLY 3 to 7 words) that a writer quickly "
        "types after `:::` in Markdown. Plain lowercase English, no punctuation at the end, no key=value syntax. "
        "Output ONLY the directives, one per line, no numbering, no quotes."
    )
    sys_loose = (
        "You write ultra-concise, natural everyday directives (STRICTLY 3 to 7 words) describing what the writer "
        "wants for the reader WITHOUT using the component's own name or technical UI jargon. "
        "Plain lowercase English, no quotes, no numbering. Output ONLY the directives, one per line."
    )

    specs_direct: list[tuple[tuple[str, str], dict[str, Any]]] = []
    specs_loose: list[tuple[tuple[str, str], dict[str, Any]]] = []

    for pname, pdef in univ["parts"].items():
        place = pdef.get("place", "writing")
        desc = pdef["description"]
        sibs = [s for s in CONFUSABLE_MAP.get(pname, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place][:3]

        # 1) Concise default-setting direct phrases (all 59 parts)
        n_rep = max(1, round(3 * scale))
        for _ in range(n_rep):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, "parts", rng, k=4)
            u = (
                f"Part: `{pname}` ({place}) — {desc}\n"
                f"Style examples from real writers (match this crisp, casual brevity; never copy):\n{style_ex}\n"
                f"Write 10 distinct terse directives (STRICTLY 3–7 words each, voice: {voice}) for `{pname}` "
                "using default settings only (no extra shadows, borders, colors, or special sizes unless intrinsic to the part)."
            )
            specs_direct.append(((sys_direct, u), {"part": pname, "place": place, "settings": {}, "look": {}, "sibs": sibs}))

        # 2) Concise 1-setting phrases (for parts with choice/level settings, to be verified by Qwen3-8B)
        pset = [(sk, sd) for sk, sd in asked_settings(pdef) if sd["type"] in ("choice", "level")]
        if pset:
            sk, sd = rng.choice(pset)
            vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
            non_defs = [(k, v) for k, v in vals.items() if k != sd["default"]]
            if non_defs:
                vk, vdesc = rng.choice(non_defs)
                style_ex = sample_seed_style(seeds, "parts", rng, k=3)
                u = (
                    f"Part: `{pname}` ({place}) — {desc}\n"
                    f"REQUIRED setting: `{sk}` = `{vk}` ({vdesc}).\n"
                    f"Style examples:\n{style_ex}\n"
                    f"Write 8 terse directives (STRICTLY 3–7 words each) clearly asking for `{pname}` with `{sk}`=`{vk}` in plain words."
                )
                specs_direct.append(((sys_direct, u), {"part": pname, "place": place, "settings": {sk: vk}, "look": {}, "sibs": sibs, "check_set": True}))

        # 3) Concise 3–7 word loose-functional phrases (zero part-name words, all 59 parts)
        banned_words = [w for w in pname.split("-") if len(w) >= 3]
        n_lrep = max(1, round(2 * scale))
        for _ in range(n_lrep):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, "loose", rng, k=4)
            u = (
                f"Target component: `{pname}` ({place}) — {desc}\n"
                f"FORBIDDEN words (do NOT use any of these): {', '.join(banned_words) or pname}.\n"
                f"Style examples of terse human loose phrasing (never copy):\n{style_ex}\n"
                f"Write 10 short, natural everyday directives (STRICTLY 3–7 words each, voice: {voice}) "
                f"that clearly mean `{pname}` using everyday reader-goal language and ZERO forbidden words. Default settings only."
            )
            specs_loose.append(((sys_loose, u), {"part": pname, "place": place, "sibs": sibs, "banned": banned_words}))

    out_direct = teacher.generate_batch([s[0] for s in specs_direct], max_new_tokens=200)
    out_loose = teacher.generate_batch([s[0] for s in specs_loose], max_new_tokens=200)

    rows_no_set: list[dict[str, Any]] = []
    rows_with_set: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs_direct, out_direct):
        pname = meta["part"]
        for d in parse_lines(text, min_len=6, max_len=65, allow_single_word=False):
            wc = len(d.split())
            if not (2 <= wc <= 8):
                continue
            rec = {
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},
                "eval_part": pname,
                "fits": 1.0,
                "settings": dict(meta["settings"]),
                "look": dict(meta["look"]),
                "neg_parts": list(meta["sibs"]),
                "weight": 1.5,
            }
            if meta.get("check_set"):
                rec["_expected_settings"] = dict(meta["settings"])
                rows_with_set.append(rec)
            else:
                rows_no_set.append(rec)

    loose_rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(specs_loose, out_loose):
        pname = meta["part"]
        banned = [b.lower() for b in meta["banned"]]
        for d in parse_lines(text, min_len=6, max_len=65, allow_single_word=False):
            wc = len(d.split())
            if not (2 <= wc <= 8):
                continue
            low = d.lower()
            if any(re.search(rf"\b{re.escape(b)}s?\b", low) for b in banned):
                continue
            loose_rows.append({
                "task": "ask",
                "stratum": "loose_functional",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {pname: 1.0},
                "eval_part": pname,
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": list(meta["sibs"]),
                "weight": 1.6,
            })

    # Verify setting-bearing concise rows so only genuinely mentioned settings survive
    if rows_with_set:
        rows_with_set = verify_ask_settings(teacher, rows_with_set, {"universal": univ}, thresh=0.60)
        kept_set: list[dict[str, Any]] = []
        for r in rows_with_set:
            exp_s = r.pop("_expected_settings", {})
            if r["settings"] == exp_s:
                kept_set.append(r)
        rows_with_set = kept_set

    all_rows = rows_no_set + rows_with_set + loose_rows
    print(
        f"  -> Concise everyday v4 produced {len(all_rows)} rows "
        f"(direct_default={len(rows_no_set)}, direct_verified_1set={len(rows_with_set)}, loose_short={len(loose_rows)}).",
        flush=True,
    )
    return all_rows


def verify_and_polish_v4(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    out_dir: Path,
    rng: random.Random,
) -> None:
    """Verify concise_everyday_v4 part-alignment, clean targeted_contrasts_v4, and top up ornament traits."""
    sys_v = "You are a strict label auditor. Answer with a single word: Yes or No."

    # 1. Clean & verify concise_everyday_v4.jsonl so zero off-topic / wrong-part rows slip into Data v4
    ce_path = out_dir / "concise_everyday_v4.jsonl"
    if ce_path.exists():
        ce_rows = [json.loads(l) for l in ce_path.read_text(encoding="utf-8").splitlines() if l.strip()]
        checks: list[tuple[str, str]] = []
        for r in ce_rows:
            pn = r["eval_part"]
            pdef = univ["parts"][pn]
            u = (
                f"Component: `{pn}` ({r['place']}) — {pdef['description']}\n"
                f"Directive: \"{r['directive']}\"\n"
                f"Does this short directive clearly ask for `{pn}` (rather than a different component or generic styling)?\n"
                "Answer Yes or No."
            )
            checks.append((sys_v, u))
        print(f"\n[Data v4] Verifying {len(checks)} concise_everyday_v4 part labels...", flush=True)
        probs = teacher.score_yes_no_batch(checks)
        kept_ce = [r for r, p in zip(ce_rows, probs) if p >= 0.65]
        write_jsonl(ce_path, kept_ce)
        print(f"  -> concise_everyday_v4 kept {len(kept_ce)}/{len(ce_rows)} verified rows.", flush=True)

    # 2. Clean targeted_contrasts_v4.jsonl (drop personal_list_ood rows that accidentally mention blog/post/essay/article)
    tc_path = out_dir / "targeted_contrasts_v4.jsonl"
    if tc_path.exists():
        tc_rows = [json.loads(l) for l in tc_path.read_text(encoding="utf-8").splitlines() if l.strip()]
        kept_tc: list[dict[str, Any]] = []
        for r in tc_rows:
            if r.get("stratum") == "functional_ood" and r.get("eval_part") == "posts":
                if re.search(r"\b(?:posts?|blogs?|essays?|articles?|entries)\b", r["directive"].lower()):
                    continue
            kept_tc.append(r)
        write_jsonl(tc_path, kept_tc)
        print(f"  -> targeted_contrasts_v4 kept {len(kept_tc)}/{len(tc_rows)} clean contrast rows.", flush=True)

    # 3. Top up `ornament` (and `ornament + moves`) in traits_v4.jsonl so all 10 traits are well-balanced
    tr_path = out_dir / "traits_v4.jsonl"
    if tr_path.exists():
        tr_rows = [json.loads(l) for l in tr_path.read_text(encoding="utf-8").splitlines() if l.strip()]
        seen_low = {r["words"].strip().lower() for r in tr_rows}
        sys_gen = (
            "You write short natural custom-component requests typed after `::: new:` in a Markdown editor. "
            "Output ONLY plain-English phrases (NEVER write `:::` or `new:`), one per line, no numbering, no bullets, no quotes (4–18 words)."
        )
        orn_prompts = [
            "a self-contained decorative horizontal divider or section break with NO text or words inside (e.g., tapered hairline with a small fleuron, three printer stars, tiny botanical sprig, stitched thread line, small diamond rule)",
            "a purely ornamental chapter break or empty mark between paragraphs with NO writing inside (e.g., vintage woodcut ornament, chalk line, pressed leaf glyph, dotted brass rule, compass star divider)",
            "a poetic empty decorative break between thoughts with NO text inside (e.g., tiny trail of ink birds, faint watercolor brushstroke line, small constellation dots, delicate moon phase divider)",
            "a gently animated empty decorative divider or chapter mark with NO text inside (e.g., softly twinkling star break, slowly rippling water line, subtle breathing hairline ornament)",
        ]
        specs: list[tuple[tuple[str, str], list[str]]] = []
        for idx_p, desc in enumerate(orn_prompts):
            intended = ["ornament", "moves"] if idx_p == 3 else ["ornament"]
            for _ in range(12):
                voice = rng.choice(VOICES)
                u = (
                    f"Pattern: {desc}.\n"
                    f"Voice: {voice}. Write 12 distinct, crisp requests (4–16 words) that explicitly describe a divider, break, rule, or ornament with NO writing inside."
                )
                specs.append(((sys_gen, u), intended))
        outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=300)
        cands: list[tuple[str, list[str]]] = []
        for (_, intended), text in zip(specs, outputs):
            cleaned = "\n".join(re.sub(r"^(?::::\s*)?(?:new\s*:\s*)", "", ln.strip(), flags=re.IGNORECASE) for ln in text.splitlines())
            for ln in parse_lines(cleaned, min_len=8, max_len=160, allow_single_word=False):
                low = ln.lower()
                if low not in seen_low:
                    seen_low.add(low)
                    cands.append((ln, intended))
        trait_ids = list(P.TRAITS.keys())
        sys_tv = (
            "You are a precise component-trait classifier for a web page drafter. "
            "Read the writer's request and the trait question carefully, then answer strictly with one word: Yes or No."
        )
        t_checks: list[tuple[str, str]] = []
        for req_txt, _ in cands:
            for tid in trait_ids:
                u = (
                    f"Request: \"{req_txt}\"\n"
                    f"Trait `{tid}`: {P.TRAITS[tid]}\n"
                    f"Guidance: {TRAIT_RUBRIC_HINTS[tid]}\n"
                    "Answer Yes or No."
                )
                t_checks.append((sys_tv, u))
        print(f"  -> Verifying {len(cands)} ornament top-up candidates ({len(t_checks)} checks)...", flush=True)
        t_probs = teacher.score_yes_no_batch(t_checks)
        added = 0
        n_tr = len(trait_ids)
        for i, (req_txt, intended) in enumerate(cands):
            pm = {trait_ids[j]: float(t_probs[i * n_tr + j]) for j in range(n_tr)}
            if any(pm[t] < 0.58 for t in intended):
                continue
            if sum(1 for v in pm.values() if 0.35 < v < 0.65) > 1:
                continue
            tr_rows.append({
                "task": "traits",
                "stratum": "traits",
                "words": req_txt,
                "traits": {tid: (1 if pm[tid] >= 0.5 else 0) for tid in trait_ids},
                "weight": 1.25,
            })
            added += 1
        write_jsonl(tr_path, tr_rows)
        counts = {tid: sum(r["traits"][tid] for r in tr_rows) for tid in trait_ids}
        print(f"  -> Added {added} verified ornament rows (traits_v4 total={len(tr_rows)}). Counts: {counts}", flush=True)


def migrate_and_scrub_v4_raw(
    src_dir: Path,
    out_dir: Path,
    univ: dict[str, Any],
    themes_map: dict[str, str],
    teacher: LocalTeacher,
) -> dict[str, dict[str, Any]]:
    """Copy Data v4 raw files into Data v5, updating catalog to v17 + themes to 29,
    stripping now-default `section tone=tint` from reused `ask` rows, and scrubbing
    any reused v14 `nothing` rows now covered by v16/v17 parts."""
    print("\n[Data v5] Migrating Data v4 raw files to catalog v17 + 29 themes...", flush=True)
    catalogs_reg: dict[str, dict[str, Any]] = json.loads((src_dir / "catalogs.json").read_text(encoding="utf-8"))
    catalogs_reg["universal"] = univ
    (out_dir / "catalogs.json").write_text(json.dumps(catalogs_reg, indent=2) + "\n", encoding="utf-8")
    (out_dir / "themes.json").write_text(json.dumps({"universal_themes": themes_map}, indent=2) + "\n", encoding="utf-8")

    # Regexes for reused functional_ood rows that may now be covered by a v16/v17 part or setting
    v17_ood_checks: list[tuple[str, str, re.Pattern[str]]] = [
        ("to-top", "site", re.compile(r"\b(?:back[- ]to[- ]top|scroll[- ](?:back[- ])?to[- ]top|return[- ]to[- ]top|jump[- ]to[- ]top|scroll[- ]back[- ]up|top[- ]of[- ](?:the[- ])?page)\b", re.I)),
        ("series", "site", re.compile(r"\b(?:post[- ]series|multi[- ]part|same[- ]series|series[- ]nav)\b", re.I)),
        ("verse", "writing", re.compile(r"\b(?:poem|poetry|verse|stanza|haiku|song[- ]lyrics)\b", re.I)),
        ("dialogue", "writing", re.compile(r"\b(?:dialogue|written[- ]interview|conversation[- ]between|chat[- ]transcript|text[- ]messages)\b", re.I)),
        ("profile", "writing", re.compile(r"\b(?:about[- ]me|author[- ]bio|bio[- ]with[- ]photo|headshot)\b", re.I)),
        ("review", "writing", re.compile(r"\b(?:pros[- ]and[- ]cons|verdict|book[- ]review|product[- ]review)\b", re.I)),
        ("compare", "writing", re.compile(r"\b(?:before[- ]and[- ]after|before/after|comparison[- ]slider|image[- ]slider)\b", re.I)),
        ("code", "writing", re.compile(r"\b(?:terminal[- ]commands?|shell[- ]session|command[- ]line[- ]block)\b", re.I)),
    ]
    plain_totop_re = re.compile(r"\b(?:back[- ]to[- ]top|scroll[- ](?:back[- ])?to[- ]top|return[- ]to[- ]top|jump[- ]to[- ]top|scroll[- ]back[- ]up)\b", re.I)
    bespoke_totop_re = re.compile(r"\b(?:confetti|rocket|fireworks|sparkle|animate|animation|particle|spring|bounce|3d)\b", re.I)

    skip_files = {"human_seed.jsonl", "rank_themes.jsonl", "catalogs.json", "themes.json"}
    stripped_section_tint = 0
    dropped_ood_direct = 0
    ood_verify_queue: list[tuple[str, int, str, dict[str, Any]]] = []
    file_rows_map: dict[str, list[dict[str, Any]]] = {}

    for src_f in sorted(src_dir.glob("*.jsonl")):
        if src_f.name in skip_files:
            continue
        rows = [json.loads(l) for l in src_f.read_text(encoding="utf-8").splitlines() if l.strip()]
        migrated: list[dict[str, Any]] = []
        for r in rows:
            # 1) Strip now-default `tone=tint` from universal `ask` rows on `section`
            if (
                r.get("task") == "ask"
                and r.get("catalog_id") == "universal"
                and r.get("eval_part") == "section"
                and (r.get("settings") or {}).get("tone") == "tint"
            ):
                r["settings"] = {k: v for k, v in r["settings"].items() if k != "tone"}
                stripped_section_tint += 1

            # 2) Check reused functional_ood rows against new v16/v17 parts
            if (
                r.get("task") == "ask"
                and r.get("catalog_id") == "universal"
                and r.get("stratum") == "functional_ood"
                and float(r.get("fits", 0.0)) < 0.3
            ):
                d_txt = str(r.get("directive", ""))
                place = r.get("place", "writing")
                # Drop plain back-to-top site OOD rows immediately
                if place == "site" and plain_totop_re.search(d_txt) and not bespoke_totop_re.search(d_txt):
                    dropped_ood_direct += 1
                    continue
                matched_part = None
                for pn, p_place, pat in v17_ood_checks:
                    if place == p_place and pat.search(d_txt):
                        matched_part = pn
                        break
                if matched_part is not None:
                    ood_verify_queue.append((src_f.name, len(migrated), matched_part, r))

            migrated.append(r)
        file_rows_map[src_f.name] = migrated

    # Verify borderline regex-matched functional_ood rows with Qwen3-8B against v17 parts
    dropped_ood_verified = 0
    if ood_verify_queue:
        sys_v = "You are a strict catalog coverage auditor. Answer strictly with one word: Yes or No."
        checks: list[tuple[str, str]] = []
        for _, _, pn, r in ood_verify_queue:
            pdef = univ["parts"][pn]
            u = (
                f"Catalog component `{pn}` ({r['place']}): {pdef['description']}\n"
                f"Writer directive: \"{r['directive']}\"\n"
                f"Does catalog component `{pn}` genuinely fulfill this writer directive without needing bespoke animations, live widgets, or backend apps?\n"
                "Answer Yes or No."
            )
            checks.append((sys_v, u))
        probs = teacher.score_yes_no_batch(checks)
        drop_indices: dict[str, set[int]] = {}
        for (fname, idx, _, _), p in zip(ood_verify_queue, probs):
            if p >= 0.45:
                drop_indices.setdefault(fname, set()).add(idx)
                dropped_ood_verified += 1
        for fname, idxs in drop_indices.items():
            file_rows_map[fname] = [r for i, r in enumerate(file_rows_map[fname]) if i not in idxs]

    for fname, rows in file_rows_map.items():
        write_jsonl(out_dir / fname, rows)

    print(
        f"  -> Migrated {len(file_rows_map)} raw files: stripped {stripped_section_tint} default `section tone=tint` ask labels, "
        f"scrubbed {dropped_ood_direct + dropped_ood_verified} v14 OOD rows now covered by v17 "
        f"(direct={dropped_ood_direct}, teacher_verified={dropped_ood_verified}/{len(ood_verify_queue)}).",
        flush=True,
    )
    return catalogs_reg


def gen_new_parts_v5(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate comprehensive training coverage for the 7 catalog v16/v17 new parts:
    `verse`, `dialogue`, `profile`, `review`, `compare` (writing) and `series`, `to-top` (site).
    Includes direct, loose-functional, concise, sibling minimal pairs, poetic traps, and refine rows."""
    print("\n[Data v5] Generating coverage for the 7 new parts (verse, dialogue, profile, review, compare, series, to-top)...", flush=True)
    new_parts = ["verse", "dialogue", "profile", "review", "compare", "series", "to-top"]
    rows: list[dict[str, Any]] = []

    sys_direct = (
        "You write natural, varied directives a real writer types after `:::` in Markdown. "
        "Plain English, lowercase or natural casing, NO key=value syntax, NO quotes, NO numbering. "
        "Output ONLY the directives, one per line."
    )
    sys_loose = (
        "You write natural writer directives describing what the reader should experience WITHOUT using the component's name "
        "or technical UI jargon. Plain English, NO quotes, NO numbering. Output ONLY the directives, one per line."
    )
    sys_ab = (
        "You write pairs of natural website directives a writer types after `:::` in Markdown. "
        "Each pair (A and B) uses realistic overlapping vocabulary, differing by ONE clear functional distinction so A unambiguously asks for Part A and B for Part B. "
        "Output strictly alternating `A: ...` and `B: ...` lines (3–14 words each, no quotes, default settings unless specified)."
    )

    # 1. Direct & concise & loose-functional rows for all 7 new parts
    direct_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    loose_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []

    part_angles: dict[str, list[str]] = {
        "verse": [
            "poems, stanzas, sonnets, haikus, or free verse keeping exact line breaks and indentation",
            "song lyrics, chorus lines, ballad verses, or hymns preserving line breaks",
            "short terse 2–6 word ways to ask for a poem or lyrics block",
        ],
        "dialogue": [
            "written interviews, Q&A exchanges, or spoken conversations with speaker names beside lines (default script style)",
            "play scripts, dramatic scenes, podcast transcripts, or back-and-forth exchanges between two people (default script style)",
            "text message exchanges, SMS screenshots, or message threads shown as two-sided chat bubbles (REQUIRED setting style=bubbles)",
        ],
        "profile": [
            "an author bio or about-me block with the writer's photo and short introduction",
            "a personal intro card at the top of a home page with headshot, name, and a few lines",
            "short terse 3–7 word ways to introduce the writer with their picture",
        ],
        "review": [
            "product, book, movie, album, restaurant, or gadget reviews with a score/rating and pros & cons",
            "a verdict box summarizing what worked, what didn't, and an overall score out of 5 or 10",
            "short terse 3–7 word ways to ask for a review verdict with good/bad points and rating",
        ],
        "compare": [
            "before-and-after photo comparisons with a draggable divider/slider between two images",
            "comparing two versions of a room, garden, photo edit, or redesign using an interactive image slider",
            "short terse 3–7 word ways to ask for a before-and-after picture slider",
        ],
        "series": [
            "ordered links to the other posts in a multi-part article series",
            "part 1 / part 2 / part 3 navigation showing all installments of a running series in order",
            "short terse 3–7 word ways to show the posts belonging to this series",
        ],
        "to-top": [
            "a back-to-top button or arrow that scrolls the reader back to the top of the page",
            "a return-to-top control at the bottom or corner of long pages",
            "short terse 2–6 word ways to ask for a scroll-back-up button",
        ],
    }

    for pname in new_parts:
        pdef = univ["parts"][pname]
        place = pdef.get("place", "writing")
        desc = pdef["description"]
        sibs = [s for s in CONFUSABLE_MAP.get(pname, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place][:3]

        for angle_idx, angle in enumerate(part_angles[pname]):
            is_bubbles = pname == "dialogue" and angle_idx == 2
            n_rep = max(2, round(6 * scale))
            for _ in range(n_rep):
                voice = rng.choice(VOICES)
                style_ex = sample_seed_style(seeds, "parts", rng, k=3)
                setting_note = (
                    "Every line MUST clearly ask for chat bubbles / text-message bubbles style (not plain play script)."
                    if is_bubbles
                    else "Use default settings only (no extra shadows, borders, colors, or non-default styles)."
                )
                u = (
                    f"Part: `{pname}` ({place}) — {desc}\n"
                    f"Focus: {angle}\n"
                    f"Style examples (match natural human tone, never copy):\n{style_ex}\n"
                    f"Write 12 distinct natural directives (voice: {voice}) for `{pname}`. {setting_note}"
                )
                direct_specs.append((
                    (sys_direct, u),
                    {
                        "part": pname,
                        "place": place,
                        "settings": {"style": "bubbles"} if is_bubbles else {},
                        "sibs": sibs,
                        "check_set": is_bubbles,
                    },
                ))

        # Loose-functional (zero part-name words)
        banned = [w for w in pname.split("-") if len(w) >= 3]
        n_lrep = max(2, round(6 * scale))
        for _ in range(n_lrep):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, "loose", rng, k=4)
            u = (
                f"Target part: `{pname}` ({place}) — {desc}\n"
                f"FORBIDDEN words (never use): {', '.join(banned) or pname}.\n"
                f"Style examples:\n{style_ex}\n"
                f"Write 12 distinct natural everyday directives (3–12 words, voice: {voice}) that clearly mean `{pname}` "
                "using zero forbidden words. Default settings only."
            )
            loose_specs.append(((sys_loose, u), {"part": pname, "place": place, "sibs": sibs, "banned": banned}))

    out_direct = teacher.generate_batch([s[0] for s in direct_specs], max_new_tokens=320)
    out_loose = teacher.generate_batch([s[0] for s in loose_specs], max_new_tokens=300)

    bubbles_rows: list[dict[str, Any]] = []
    for (_, meta), text in zip(direct_specs, out_direct):
        for d in parse_lines(text, min_len=5, max_len=140, allow_single_word=False):
            rec = {
                "task": "ask",
                "stratum": "in_catalog",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {meta["part"]: 1.0},
                "eval_part": meta["part"],
                "fits": 1.0,
                "settings": dict(meta["settings"]),
                "look": {},
                "neg_parts": list(meta["sibs"]),
                "weight": 1.6,
            }
            if meta["check_set"]:
                bubbles_rows.append(rec)
            else:
                rows.append(rec)

    if bubbles_rows:
        bubbles_rows = verify_ask_settings(teacher, bubbles_rows, {"universal": univ}, thresh=0.60)
        bubbles_rows = [r for r in bubbles_rows if r["settings"].get("style") == "bubbles"]
        rows.extend(bubbles_rows)

    for (_, meta), text in zip(loose_specs, out_loose):
        banned = [b.lower() for b in meta["banned"]]
        for d in parse_lines(text, min_len=6, max_len=140, allow_single_word=False):
            low = d.lower()
            if any(re.search(rf"\b{re.escape(b)}s?\b", low) for b in banned):
                continue
            rows.append({
                "task": "ask",
                "stratum": "loose_functional",
                "catalog_id": "universal",
                "place": meta["place"],
                "page": pick_page(meta["place"], rng),
                "directive": d,
                "part_targets": {meta["part"]: 1.0},
                "eval_part": meta["part"],
                "fits": 1.0,
                "settings": {},
                "look": {},
                "neg_parts": list(meta["sibs"]),
                "weight": 1.6,
            })

    # 2. Sibling minimal-pair contrasts (exact pairs from docs/catalog-deep-dive.md)
    sibling_pair_specs: list[tuple[str, str, str, str]] = [
        ("verse", "quote", "writing", "A = poem, haiku, or song lyrics preserving line breaks & indents; B = a prose quotation of what someone said or wrote in a letter/book/speech"),
        ("dialogue", "quote", "writing", "A = a multi-speaker conversation, interview Q&A, or back-and-forth exchange with speaker names; B = a single quoted remark or sentence someone said"),
        ("profile", "hero", "writing", "A = the writer's own personal bio/intro with their headshot photo and a few lines; B = a big landing-page hero banner/headline opening the page"),
        ("profile", "people", "writing", "A = ONE person's (the writer's) intro with photo and bio; B = a grid of SEVERAL team members/speakers with their photos and roles"),
        ("profile", "testimonial", "writing", "A = the writer introducing themselves with their photo and short bio; B = a customer/reader praising the product or newsletter with their photo"),
        ("review", "stats", "writing", "A = a verdict/review with a rating/score AND pros & cons of a book/product/place; B = a row of big headline metrics/numbers showing counts or totals"),
        ("review", "testimonial", "writing", "A = the writer's own critical verdict/review with rating and pros/cons; B = an outside customer's praise or endorsement quote"),
        ("review", "pricing", "writing", "A = reviewing one item with score, good points, and bad points; B = pricing tiers/plans side by side with costs and choose buttons"),
        ("compare", "gallery", "writing", "A = exactly TWO before-and-after images of the same subject with a slider between them; B = a multi-photo gallery grid or slideshow of trip/project photos"),
        ("compare", "columns", "writing", "A = TWO before-and-after photos with an interactive slider; B = two side-by-side columns of text comparing two written plans or ideas"),
        ("series", "related", "site", "A = the ordered installments (Part 1, Part 2, Part 3) of the SAME multi-part series; B = a list of loosely similar/related posts to read next"),
        ("series", "pager", "site", "A = full list/navigation of all posts in the same multi-part series in order; B = simple previous-post and next-post links at the bottom"),
        ("to-top", "footer", "site", "A = a small button/arrow that jumps/scrolls back to the top of the page; B = the site footer strip at the bottom with copyright and links"),
        ("to-top", "reading-progress", "site", "A = a clickable button/arrow to jump back to the top of the page; B = a thin progress bar showing how far down the page you have read"),
    ]
    pair_prompts: list[tuple[tuple[str, str], tuple[str, str, str]]] = []
    n_pair = max(2, round(5 * scale))
    for pa, pb, place, rule in sibling_pair_specs:
        da = univ["parts"][pa]["description"]
        db = univ["parts"][pb]["description"]
        for _ in range(n_pair):
            voice = rng.choice(VOICES)
            u = (
                f"Part A (`{pa}`, {place}): {da}\n"
                f"Part B (`{pb}`, {place}): {db}\n"
                f"Distinction: {rule}\n"
                f"Write 10 sharp minimal pairs (20 alternating `A: ...` / `B: ...` lines, voice: {voice}). Default settings only."
            )
            pair_prompts.append(((sys_ab, u), (pa, pb, place)))

    out_pairs = teacher.generate_batch([p[0] for p in pair_prompts], max_new_tokens=420)
    pair_cnt = 0
    for (_, (pa, pb, place)), text in zip(pair_prompts, out_pairs):
        for txt_a, txt_b in parse_minimal_pairs(text):
            rows.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": place, "page": pick_page(place, rng), "directive": txt_a,
                "part_targets": {pa: 1.0}, "eval_part": pa, "fits": 1.0,
                "settings": {}, "look": {}, "neg_parts": [pb] + [s for s in CONFUSABLE_MAP.get(pa, []) if s != pb][:2],
                "weight": 1.8,
            })
            rows.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": place, "page": pick_page(place, rng), "directive": txt_b,
                "part_targets": {pb: 1.0}, "eval_part": pb, "fits": 1.0,
                "settings": {}, "look": {}, "neg_parts": [pa] + [s for s in CONFUSABLE_MAP.get(pb, []) if s != pa][:2],
                "weight": 1.8,
            })
            pair_cnt += 2

    # 3. `dialogue` (static written transcript) vs `nothing` (live support chat / AI chat / real-time messaging app)
    chat_ood_prompts: list[tuple[str, str]] = []
    for _ in range(max(2, round(6 * scale))):
        voice = rng.choice(VOICES)
        u = (
            f"Part A (`dialogue`, writing): {univ['parts']['dialogue']['description']}\n"
            "  Rule for A: A STATIC written conversation, interview transcript, or scripted text exchange authored by the writer.\n"
            "Part B (`nothing` — live interactive chat app): A LIVE customer support chat, AI assistant chat, real-time helpdesk chat, or group chatroom where visitors type live messages.\n"
            f"Write 10 sharp minimal pairs (20 alternating `A: ...` / `B: ...` lines, voice: {voice}). Default settings only."
        )
        chat_ood_prompts.append((sys_ab, u))
    out_chat_ood = teacher.generate_batch(chat_ood_prompts, max_new_tokens=420)
    chat_ood_cnt = 0
    for text in out_chat_ood:
        for txt_a, txt_b in parse_minimal_pairs(text):
            rows.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": "writing", "page": pick_page("writing", rng), "directive": txt_a,
                "part_targets": {"dialogue": 1.0}, "eval_part": "dialogue", "fits": 1.0,
                "settings": {}, "look": {}, "neg_parts": ["quote", "fold", "comments"],
                "weight": 1.7,
            })
            rows.append({
                "task": "ask", "stratum": "functional_ood", "catalog_id": "universal",
                "place": "writing", "page": pick_page("writing", rng), "directive": txt_b,
                "part_targets": {}, "eval_part": "dialogue", "pin_eval_part": True, "fits": 0.0,
                "settings": {}, "look": {}, "neg_parts": ["contact-form", "comments", "embed"],
                "weight": 2.0,
            })
            chat_ood_cnt += 2

    # 4. Poetic traps using the 7 new part nouns (so poetic traps stay 0 placed!)
    sys_poetic = (
        "You write vivid, bespoke, poetic/impossible custom-design directives a writer types after `:::` when they want "
        "a one-of-a-kind hand-crafted or surreal component NO standard template can render. "
        "Output ONLY the directives, one per line, no numbering, no quotes."
    )
    poetic_specs: list[tuple[tuple[str, str], tuple[str, str]]] = []
    for pname in new_parts:
        place = univ["parts"][pname].get("place", "writing")
        for s_name, s_desc in POETIC_STYLES[:4]:
            u = (
                f"Reference noun: `{pname}` ({place})\n"
                f"Style: {s_name} — {s_desc}\n"
                f"Write 8 poetic/bespoke custom-design directives (8–22 words) that mention `{pname}` (or its everyday noun) "
                "but ask for an impossible surreal mood, physical texture, hand-drawn illustration, or custom animation."
            )
            poetic_specs.append(((sys_poetic, u), (pname, place)))
    out_poetic = teacher.generate_batch([p[0] for p in poetic_specs], max_new_tokens=280)
    poetic_cnt = 0
    for (_, (pname, place)), text in zip(poetic_specs, out_poetic):
        for d in parse_lines(text, min_len=12, max_len=180, allow_single_word=False):
            rows.append({
                "task": "ask", "stratum": "poetic_trap", "catalog_id": "universal",
                "place": place, "page": pick_page(place, rng), "directive": d,
                "part_targets": {pname: 1.0}, "eval_part": pname, "fits": 0.0,
                "settings": {}, "look": {}, "neg_parts": CONFUSABLE_MAP.get(pname, [])[:2],
                "weight": 1.6,
            })
            poetic_cnt += 1

    # 5. Refine rows for the 7 new parts (dialogue style toggle + look tweaks + beyond=true)
    sys_ref = (
        "You write short natural refinement instructions a writer types after `::: part : ` to tweak an existing component. "
        "Output ONLY the words after the colon (NEVER include the part name or colon), one per line, no numbering, no quotes."
    )
    ref_specs: list[tuple[tuple[str, str], dict[str, Any]]] = [
        ((sys_ref, "Part: `dialogue`. Setting `style`: `script` (names beside lines, default) | `bubbles` (chat bubbles on two sides).\nWrite 14 short refinement instructions asking to switch to chat bubbles style (e.g. 'show as chat bubbles', 'turn into text message bubbles')."),
         {"part": "dialogue", "place": "writing", "told": ["style"], "settings": {"style": "bubbles"}, "beyond": 0.0}),
        ((sys_ref, "Part: `dialogue`. Setting `style`: `script` (names beside lines, default) | `bubbles` (chat bubbles on two sides).\nWrite 14 short refinement instructions reverting back to plain script style with speaker names beside lines (e.g. 'back to script style', 'plain play script, no bubbles')."),
         {"part": "dialogue", "place": "writing", "told": ["style"], "settings": {"style": "script"}, "beyond": 0.0}),
        ((sys_ref, "Part: `verse`. Look settings: `shadow` (none/soft/deep), `border` (none/outlined), `corners` (theme/square/round), `text` (normal/smaller/bigger).\nWrite 12 short refinement instructions asking ONLY for bigger text and a thin border."),
         {"part": "verse", "place": "writing", "told": ["text", "border"], "settings": {"text": "bigger", "border": "outlined"}, "beyond": 0.0}),
        ((sys_ref, "Part: `review`. Look settings: `shadow` (none/soft/deep), `border` (none/outlined), `corners` (theme/square/round).\nWrite 12 short refinement instructions asking ONLY for rounded corners and a soft shadow."),
         {"part": "review", "place": "writing", "told": ["corners", "shadow"], "settings": {"corners": "round", "shadow": "soft"}, "beyond": 0.0}),
        ((sys_ref, "Part: `profile`. Look settings: `shadow`, `border`, `corners`, `text`.\nWrite 12 short refinement instructions asking for bespoke impossible styling BEYOND look settings (e.g., Polaroid frame with tape, hand-drawn portrait border, animated shimmer)."),
         {"part": "profile", "place": "writing", "told": [], "settings": {}, "beyond": 1.0}),
        ((sys_ref, "Part: `compare`. Write 12 short refinement instructions asking for impossible features beyond simple look settings (e.g., vertical top-to-bottom wipe, auto-oscillating slider animation, zoom magnifier loupe)."),
         {"part": "compare", "place": "writing", "told": [], "settings": {}, "beyond": 1.0}),
        ((sys_ref, "Part: `to-top` (site). No settings.\nWrite 10 short refinement instructions asking for bespoke custom styling beyond what the part has (e.g., launch like a little rocket with confetti, circular scroll progress ring around the arrow)."),
         {"part": "to-top", "place": "site", "told": [], "settings": {}, "beyond": 1.0}),
    ]
    out_ref = teacher.generate_batch([s[0] for s in ref_specs], max_new_tokens=260)
    ref_raw: list[dict[str, Any]] = []
    for (_, meta), text in zip(ref_specs, out_ref):
        for w in parse_lines(text, min_len=4, max_len=140, allow_single_word=False):
            ref_raw.append({
                "task": "refine", "stratum": "refine", "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "part": meta["part"], "words": w,
                "told": list(meta["told"]), "settings": dict(meta["settings"]),
                "beyond": meta["beyond"], "weight": 1.5,
            })
    ref_clean = verify_refine_rows(teacher, ref_raw, {"universal": univ}, setting_thresh=0.60, beyond_thresh=0.50)
    rows.extend(ref_clean)

    print(
        f"  -> New parts v5 produced {len(rows)} rows "
        f"(bubbles={len(bubbles_rows)}, pairs={pair_cnt}, chat_ood={chat_ood_cnt}, poetic={poetic_cnt}, refine={len(ref_clean)}).",
        flush=True,
    )
    return rows


def gen_new_settings_v5(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate verified ask + refine rows for new v15–v17 setting values & defaults:
    code.style=terminal, table.sort=none, posts.style=by-year, post-meta.shows=updated,
    section default tone=tint vs explicit tone=theme, and stats already={text:bigger}."""
    print("\n[Data v5] Generating verified ask + refine rows for v15–v17 new settings...", flush=True)
    sys_ask = (
        "You write natural writer directives typed after `:::` in Markdown. "
        "Plain English, NO key=value syntax, NO quotes, NO numbering. Output ONLY the directives, one per line."
    )
    sys_ref = (
        "You write short natural refinement instructions typed after `::: part : ` to change a component's setting. "
        "Output ONLY the words after the colon (NEVER include part name or colon), one per line, no numbering, no quotes."
    )

    ask_targets: list[tuple[str, str, dict[str, str], str, bool]] = [
        ("code", "writing", {"style": "terminal"}, "a code/command block styled as a dark terminal / shell session with command prompts (e.g. CLI commands, bash terminal snippet, shell commands)", True),
        ("table", "writing", {"sort": "none"}, "a static table where column sorting is turned OFF / not sortable (explicitly saying no sorting, static rows, fixed order, not sortable)", True),
        ("table", "writing", {}, "a regular sortable table or plain data table (default sort=any-column, so NO non-default settings)", False),
        ("posts", "writing", {"style": "by-year"}, "an archive or list of posts from this site grouped by year (yearly archive, posts organized by year)", True),
        ("post-meta", "site", {"shows": "updated"}, "post metadata under the title that explicitly includes when the post was last updated / last changed / modified date", True),
        ("section", "writing", {"tone": "theme"}, "a section/box explicitly keeping the plain page background with NO tint or shading (e.g. 'plain white section matching the page', 'unshaded section with normal page colors', 'no tint')", True),
        ("section", "writing", {}, "a lightly tinted / pale gray shaded box or band setting writing apart (default tone=tint in v17, so settings MUST be empty!)", False),
        ("stats", "writing", {}, "key figures / headline metrics explicitly described as 'big', 'bold', or 'large numbers' (since `stats` has `already: { text: bigger }`, `look` MUST stay empty!)", False),
    ]

    ask_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    n_rep = max(2, round(5 * scale))
    for pname, place, s_dict, desc_hint, check_set in ask_targets:
        pdef = univ["parts"][pname]
        sibs = [s for s in CONFUSABLE_MAP.get(pname, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place][:3]
        for _ in range(n_rep):
            voice = rng.choice(VOICES)
            u = (
                f"Part: `{pname}` ({place}) — {pdef['description']}\n"
                f"Requirement: {desc_hint}\n"
                f"Write 12 distinct natural directives (4–12 words, voice: {voice}) satisfying this exact requirement."
            )
            ask_specs.append(((sys_ask, u), {"part": pname, "place": place, "settings": s_dict, "sibs": sibs, "check_set": check_set}))

    out_ask = teacher.generate_batch([s[0] for s in ask_specs], max_new_tokens=280)
    ask_to_verify: list[dict[str, Any]] = []
    ask_default: list[dict[str, Any]] = []
    for (_, meta), text in zip(ask_specs, out_ask):
        for d in parse_lines(text, min_len=6, max_len=130, allow_single_word=False):
            rec = {
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "directive": d, "part_targets": {meta["part"]: 1.0}, "eval_part": meta["part"],
                "fits": 1.0, "settings": dict(meta["settings"]), "look": {},
                "neg_parts": list(meta["sibs"]), "weight": 1.6,
            }
            if meta["check_set"]:
                rec["_exp"] = dict(meta["settings"])
                ask_to_verify.append(rec)
            else:
                ask_default.append(rec)

    verified_ask: list[dict[str, Any]] = []
    if ask_to_verify:
        ask_to_verify = verify_ask_settings(teacher, ask_to_verify, {"universal": univ}, thresh=0.60)
        for r in ask_to_verify:
            exp = r.pop("_exp", {})
            if r["settings"] == exp:
                verified_ask.append(r)

    # Refine rows for new settings
    ref_targets: list[tuple[str, str, str, str, str]] = [
        ("code", "writing", "style", "terminal", "switch to terminal style with command prompts (e.g. 'make it look like a terminal', 'terminal prompt style')"),
        ("code", "writing", "style", "plain", "revert back to plain code block with no terminal prompt (e.g. 'back to plain code', 'drop the terminal style')"),
        ("table", "writing", "sort", "none", "turn off column sorting / make the table not sortable (e.g. 'disable sorting', 'no sort arrows', 'don't let people sort it')"),
        ("table", "writing", "sort", "any-column", "turn column sorting back on (e.g. 'make the columns sortable again', 'let readers sort by any column')"),
        ("posts", "writing", "style", "by-year", "group the post list by year as an archive (e.g. 'group them by year', 'yearly archive style')"),
        ("post-meta", "site", "shows", "updated", "also show the last updated / last modified date (e.g. 'include the last updated date', 'show when it was last changed')"),
        ("section", "writing", "tone", "theme", "remove the tint and use plain page colors (e.g. 'no tint, plain page background', 'back to normal page colors')"),
        ("section", "writing", "tone", "tint", "give it a light shaded tint (e.g. 'not dark, light tint', 'soft gray background')"),
    ]
    ref_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    for pname, place, sk, sv, hint in ref_targets:
        for _ in range(max(1, round(2 * scale))):
            u = f"Part: `{pname}` ({place}). Setting `{sk}` -> `{sv}`: {hint}.\nWrite 12 crisp short refinement instructions (2–10 words)."
            ref_specs.append(((sys_ref, u), {"part": pname, "place": place, "told": [sk], "settings": {sk: sv}, "beyond": 0.0}))

    out_ref = teacher.generate_batch([s[0] for s in ref_specs], max_new_tokens=240)
    ref_raw: list[dict[str, Any]] = []
    for (_, meta), text in zip(ref_specs, out_ref):
        for w in parse_lines(text, min_len=4, max_len=120, allow_single_word=False):
            ref_raw.append({
                "task": "refine", "stratum": "refine", "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "part": meta["part"], "words": w,
                "told": list(meta["told"]), "settings": dict(meta["settings"]),
                "beyond": 0.0, "weight": 1.6,
            })
    ref_clean = verify_refine_rows(teacher, ref_raw, {"universal": univ}, setting_thresh=0.60, beyond_thresh=0.50)

    all_rows = verified_ask + ask_default + ref_clean
    print(
        f"  -> New settings v5 produced {len(all_rows)} rows "
        f"(verified_ask={len(verified_ask)}, default_ask={len(ask_default)}, verified_refine={len(ref_clean)}).",
        flush=True,
    )
    return all_rows


def gen_r5_contrasts_and_short_v5(
    teacher: LocalTeacher,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Close Round 4's two remaining locked gaps without hurting poetic-traps or refine-eval:
    1) Sharp `columns` vs `cards` minimal pairs (including terse 2–6 word phrases like 'two columns' / 'four columns' vs 'three cards').
    2) Verified ultra-concise 2–5 word functional directives across all 66 parts (sharpening short-directive `fits` calibration)."""
    print("\n[Data v5] Generating columns-vs-cards contrasts and verified ultra-concise 2–5 word directives...", flush=True)
    rows: list[dict[str, Any]] = []

    # 1. Sharp `columns` vs `cards` minimal pairs
    sys_ab = (
        "You write pairs of short, natural website directives (2 to 8 words each) a writer types after `:::` in Markdown. "
        "Output strictly alternating `A: ...` and `B: ...` lines, plain lowercase English, no quotes, default settings only."
    )
    col_desc = univ["parts"]["columns"]["description"]
    card_desc = univ["parts"]["cards"]["description"]
    cc_angles = [
        "terse 2–5 word count phrases (A = plain columns of writing/text like 'two columns', 'four equal columns', 'side by side text columns'; B = boxes/tiles/cards like 'two cards', 'four feature boxes', 'card grid')",
        "layout phrasing (A = putting prose or lists side by side in columns without card boxes; B = a grid of self-contained cards for features, projects, or links)",
        "everyday writer shorthand (A = split text into columns; B = boxes/tiles across the row for items)",
    ]
    cc_prompts: list[tuple[str, str]] = []
    for angle in cc_angles:
        for _ in range(max(2, round(8 * scale))):
            voice = rng.choice(VOICES)
            u = (
                f"Part A (`columns`, writing): {col_desc}\n"
                "  Rule for A: Plain side-by-side columns of writing/text/lists (no individual card boxes).\n"
                f"Part B (`cards`, writing): {card_desc}\n"
                "  Rule for B: A grid of self-contained cards/boxes (e.g. features, projects, links, each with title/picture).\n"
                f"Angle: {angle}.\n"
                f"Write 10 sharp minimal pairs (20 alternating `A: ...` / `B: ...` lines, voice: {voice}). Default settings only."
            )
            cc_prompts.append((sys_ab, u))

    out_cc = teacher.generate_batch(cc_prompts, max_new_tokens=360)
    cc_cnt = 0
    for text in out_cc:
        for da_txt, db_txt in parse_minimal_pairs(text):
            rows.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": "writing", "page": pick_page("writing", rng), "directive": da_txt,
                "part_targets": {"columns": 1.0}, "eval_part": "columns", "fits": 1.0,
                "settings": {}, "look": {}, "neg_parts": ["cards", "section", "table"],
                "weight": 2.0,
            })
            rows.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": "writing", "page": pick_page("writing", rng), "directive": db_txt,
                "part_targets": {"cards": 1.0}, "eval_part": "cards", "fits": 1.0,
                "settings": {}, "look": {}, "neg_parts": ["columns", "section", "gallery"],
                "weight": 2.0,
            })
            cc_cnt += 2

    # 2. Ultra-concise 2–5 word everyday functional directives across ALL 66 universal parts (verified by Qwen3-8B!)
    sys_short = (
        "You write ultra-short, natural everyday website directives (STRICTLY 2 to 5 words) that a writer types quickly after `:::` in Markdown. "
        "Plain lowercase English, no trailing punctuation, no key=value syntax, no quotes, no numbering. Output ONLY the directives, one per line."
    )
    short_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    for pname, pdef in univ["parts"].items():
        place = pdef.get("place", "writing")
        desc = pdef["description"]
        sibs = [s for s in CONFUSABLE_MAP.get(pname, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place][:3]
        for _ in range(max(1, round(2 * scale))):
            voice = rng.choice(VOICES)
            u = (
                f"Part: `{pname}` ({place}) — {desc}\n"
                f"Write 10 distinct ultra-short directives (STRICTLY 2 to 5 words, voice: {voice}) that clearly ask for `{pname}` with default settings only."
            )
            short_specs.append(((sys_short, u), {"part": pname, "place": place, "sibs": sibs}))

    out_short = teacher.generate_batch([s[0] for s in short_specs], max_new_tokens=160)
    short_cands: list[dict[str, Any]] = []
    seen_short: set[tuple[str, str]] = set()
    for (_, meta), text in zip(short_specs, out_short):
        pname = meta["part"]
        for d in parse_lines(text, min_len=5, max_len=52, allow_single_word=False):
            wc = len(d.split())
            if not (2 <= wc <= 6):
                continue
            key = (pname, d.lower())
            if key in seen_short:
                continue
            seen_short.add(key)
            short_cands.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "directive": d, "part_targets": {pname: 1.0}, "eval_part": pname,
                "fits": 1.0, "settings": {}, "look": {}, "neg_parts": list(meta["sibs"]),
                "weight": 1.6,
            })

    # Verify short candidates with Qwen3-8B so zero off-topic / wrong-part rows slip in
    sys_v = "You are a strict label auditor. Answer with a single word: Yes or No."
    v_checks: list[tuple[str, str]] = []
    for r in short_cands:
        pn = r["eval_part"]
        pdef = univ["parts"][pn]
        u = (
            f"Component: `{pn}` ({r['place']}) — {pdef['description']}\n"
            f"Directive: \"{r['directive']}\"\n"
            f"Does this short directive clearly ask for `{pn}` with default settings (rather than a different component or non-default setting)?\n"
            "Answer Yes or No."
        )
        v_checks.append((sys_v, u))
    print(f"  -> Verifying {len(v_checks)} ultra-concise 2–5 word directives...", flush=True)
    v_probs = teacher.score_yes_no_batch(v_checks)
    kept_short = [r for r, p in zip(short_cands, v_probs) if p >= 0.65]
    rows.extend(kept_short)

    print(
        f"  -> Round 5 contrasts & short directives produced {len(rows)} rows "
        f"(columns_vs_cards={cc_cnt}, verified_short={len(kept_short)}/{len(short_cands)}).",
        flush=True,
    )
    return rows


# ── Round 6 (Data v6): Qwen4-35B-A3B Contrasts, Short 2–6 Word Recall, Rich 29-Theme & 10-Trait ─


def verify_ask_part_vs_siblings(
    teacher: Any,
    rows: list[dict[str, Any]],
    univ: dict[str, Any],
    *,
    thresh: float = 0.68,
    check_default_clean: bool = False,
) -> list[dict[str, Any]]:
    """Discriminative Yes/No part verification showing BOTH target part and its closest competing siblings.

    Optionally also rejects default-only rows whose prose asks for non-default styling.
    """
    if not rows:
        return []
    sys_v = "You are a strict catalog label auditor. Answer strictly with one word: Yes or No."
    checks: list[tuple[str, str]] = []
    for r in rows:
        pn = r["eval_part"]
        pdef = univ["parts"][pn]
        place = r.get("place", "writing")
        sibs = [
            s for s in (list(r.get("neg_parts") or []) + list(CONFUSABLE_MAP.get(pn, [])))
            if s in univ["parts"] and s != pn and univ["parts"][s].get("place", "writing") == place
        ]
        seen_s: list[str] = []
        for s in sibs:
            if s not in seen_s:
                seen_s.append(s)
        comp_lines = "\n".join(
            f"- Competing `{s}`: {univ['parts'][s]['description']}" for s in seen_s[:3]
        )
        default_clause = ""
        if check_default_clean and not (r.get("settings") or {}) and not (r.get("look") or {}):
            default_clause = " AND without asking for non-default colors, shadows, borders, sizes, or alternate styles"
        u = (
            f"Target `{pn}` ({place}): {pdef['description']}\n"
            f"{comp_lines}\n"
            f"Directive: \"{r['directive']}\"\n"
            f"Is `{pn}` clearly the single best-matching component for this directive (rather than any competing component above or a bespoke custom design{default_clause})?\n"
            "Answer Yes or No."
        )
        checks.append((sys_v, u))
    probs = teacher.score_yes_no_batch(checks)
    kept = [r for r, p in zip(rows, probs) if p >= thresh]
    print(f"  -> Discriminative part check kept {len(kept)}/{len(rows)} rows (thresh={thresh:.2f}).", flush=True)
    return kept


def migrate_and_scrub_v5_raw(
    src_dir: Path,
    out_dir: Path,
    univ: dict[str, Any],
    themes_map: dict[str, str],
    teacher: Any,
) -> dict[str, dict[str, Any]]:
    """Copy Data v5 raw files into Data v6 (replacing rank_themes and traits fresh with Qwen4-35B-A3B)
    and scrub borderline/mislabeled legacy rows on Round 5's 4 conflict pairs using Qwen4-35B-A3B."""
    print("\n[Data v6] Migrating Data v5 raw files and auditing borderline conflict-pair rows...", flush=True)
    catalogs_reg: dict[str, dict[str, Any]] = json.loads((src_dir / "catalogs.json").read_text(encoding="utf-8"))
    catalogs_reg["universal"] = univ
    (out_dir / "catalogs.json").write_text(json.dumps(catalogs_reg, indent=2) + "\n", encoding="utf-8")
    (out_dir / "themes.json").write_text(json.dumps({"universal_themes": themes_map}, indent=2) + "\n", encoding="utf-8")

    # Replace human_seed (already written), rank_themes (regenerated richer), and traits_v4 (regenerated unified Qwen4)
    skip_files = {"human_seed.jsonl", "rank_themes.jsonl", "traits_v4.jsonl", "catalogs.json", "themes.json"}

    # Borderline cross-pair triggers to re-audit with Qwen4-35B-A3B
    wrapper_cue_re = re.compile(r"\b(?:background|backdrop|band|box|panel|wrapper|wrap|behind|around|shaded|tinted|pale|dark|black)\b", re.I)
    col_cue_re = re.compile(r"\b(?:column|columns|left|right|side by side|two-column|equal width|pros|cons)\b", re.I)
    rev_cue_re = re.compile(r"\b(?:review|verdict|rating|score|stars|pros|cons|out of)\b", re.I)
    chart_cue_re = re.compile(r"\b(?:bar|bars|line|pie|chart|graph|plot|plotted|series|trend|axis|vertical|horizontal)\b", re.I)
    btn_cue_re = re.compile(r"\b(?:button|buttons|cta|call to action|pitch|banner|sign up|get started|buy|join|try)\b", re.I)

    audit_queue: list[tuple[str, int, dict[str, Any], list[str]]] = []
    file_rows_map: dict[str, list[dict[str, Any]]] = {}

    for src_f in sorted(src_dir.glob("*.jsonl")):
        if src_f.name in skip_files:
            continue
        rows = [json.loads(l) for l in src_f.read_text(encoding="utf-8").splitlines() if l.strip()]
        file_rows_map[src_f.name] = rows
        for idx, r in enumerate(rows):
            if (
                r.get("task") != "ask"
                or r.get("catalog_id") != "universal"
                or float(r.get("fits", 0.0)) < 0.7
                or r.get("stratum") in ("human_seed", "ambiguous")
            ):
                continue
            ep = r.get("eval_part", "")
            d = str(r.get("directive", ""))
            comp: list[str] = []
            if ep in ("posts", "quote", "table", "contact-form", "figure", "callout", "cards", "steps") and wrapper_cue_re.search(d):
                comp = ["section"]
            elif ep == "section":
                comp = ["quote", "posts", "callout"]
            elif ep == "review" and col_cue_re.search(d):
                comp = ["columns"]
            elif ep == "columns" and rev_cue_re.search(d):
                comp = ["review"]
            elif ep == "stats" and chart_cue_re.search(d):
                comp = ["chart"]
            elif ep == "chart":
                comp = ["stats", "diagram"]
            elif ep in ("buttons", "call-to-action") and btn_cue_re.search(d):
                comp = ["call-to-action"] if ep == "buttons" else ["buttons"]
            if comp:
                audit_queue.append((src_f.name, idx, r, comp))

    print(f"  -> Auditing {len(audit_queue)} borderline conflict-pair rows from Data v5 with Qwen4-35B-A3B...", flush=True)
    dropped = 0
    if audit_queue:
        sys_v = "You are a strict catalog label auditor. Answer strictly with one word: Yes or No."
        checks: list[tuple[str, str]] = []
        for _, _, r, comp in audit_queue:
            ep = r["eval_part"]
            pdef = univ["parts"][ep]
            comp_str = "\n".join(f"- Competing `{c}`: {univ['parts'][c]['description']}" for c in comp if c in univ["parts"])
            u = (
                f"Labeled `{ep}`: {pdef['description']}\n"
                f"{comp_str}\n"
                f"Directive: \"{r['directive']}\"\n"
                f"Is `{ep}` clearly the RIGHT component for this directive rather than the competing component(s) above?\n"
                "Answer Yes or No."
            )
            checks.append((sys_v, u))
        probs = teacher.score_yes_no_batch(checks)
        drop_map: dict[str, set[int]] = {}
        for (fname, idx, _, _), p in zip(audit_queue, probs):
            if p < 0.55:
                drop_map.setdefault(fname, set()).add(idx)
                dropped += 1
        for fname, idxs in drop_map.items():
            file_rows_map[fname] = [r for i, r in enumerate(file_rows_map[fname]) if i not in idxs]

    for fname, rows in file_rows_map.items():
        write_jsonl(out_dir / fname, rows)

    print(
        f"  -> Migrated {len(file_rows_map)} Data v5 raw files; scrubbed {dropped}/{len(audit_queue)} noisy conflict-pair rows.",
        flush=True,
    )
    return catalogs_reg


def gen_r6_contrasts_v6(
    teacher: Any,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate & Qwen4-35B-A3B-verify sharp minimal-pair contrasts for ALL 4 Round 5 non-stale wrong-placement clusters:
      1. `section` wrapper (box/band/background wrapping or behind a list, quote, table, form, photo, or heading) vs standalone inner part
      2. `columns` (side-by-side pros/cons or two-column layout without a score/verdict) vs `review` (scored verdict with good/bad)
      3. `chart` (plotted bars/lines/pie/series/trends) vs `stats` (big headline KPI numbers)
      4. `buttons` (standalone button or row of buttons, even with action/signup text) vs `call-to-action` (pitch + heading + button)
    """
    print("\n[Data v6] Generating & verifying Round 6 minimal-pair contrasts (4 conflict clusters)...", flush=True)
    sys_ab = (
        "You write pairs of natural, realistic website directives a writer types after `:::` in Markdown. "
        "Each pair (A and B) uses overlapping everyday vocabulary, differing by ONE clear functional cue so A unambiguously asks for Part A and B unambiguously asks for Part B. "
        "Output strictly alternating `A: ...` and `B: ...` lines (3–15 words each, natural lowercase English, no quotes, no key=value syntax)."
    )

    # Specs: (pa, pb, place, settings_a, settings_b, negs_a, negs_b, rule, angles, reps_per_angle)
    cluster_specs: list[tuple[str, str, str, dict[str, str], dict[str, str], list[str], list[str], str, list[str], int]] = [
        # ── Cluster 1: section wrapper vs inner-content noun ──
        (
            "section", "posts", "writing", {}, {},
            ["posts", "cards", "callout"], ["section", "cards", "timeline"],
            "A = a light/pale/tinted/gray background, shaded box, or band WRAPPING or BEHIND a list, bullets, or notes (default section tone=tint -> empty settings); "
            "B = a standalone list of blog posts or articles from this site (NO background box/band requested).",
            [
                "phrases mentioning 'list', 'bullets', 'items', or 'notes' (A = pale/tinted/light-gray background or shaded box behind/wrapping this list; B = standalone list of recent posts/articles from this site)",
                "short 4–9 word everyday phrasing (A = soft background/band behind a list or bullet points; B = list of latest essays or blog posts)",
                "wrapping existing prose/lists in a container panel (A = tinted box/section holding this list apart from the page; B = feed of recent site articles)",
            ],
            7,
        ),
        (
            "section", "quote", "writing", {"tone": "dark"}, {},
            ["quote", "callout", "testimonial"], ["section", "testimonial", "lead"],
            "A = a DARK/BLACK/charcoal/inverted band, box, or backdrop WRAPPING or HOLDING a quote/passage inside it (section tone=dark); "
            "B = a standalone quotation of words someone said or wrote (NO dark band/box wrapper requested).",
            [
                "phrases explicitly containing the word 'quote' (A = a black/dark band or dark box with a quote inside it; B = a standalone quotation from a speaker/book)",
                "short 4–9 word phrasing (A = dark backdrop/strip holding this quote; B = plain quote or cited remark)",
                "inverted high-contrast wrapper vs plain quote (A = dark section band wrapping a quotation; B = standard quotation block)",
            ],
            7,
        ),
        (
            "section", "quote", "writing", {}, {},
            ["quote", "callout", "lead"], ["section", "testimonial", "lead"],
            "A = a light/pale/tinted/gray background band or shaded box WRAPPING or BEHIND a quote or passage (default section tone=tint -> empty settings); "
            "B = a standalone quotation of words someone said or wrote (NO shaded background box/band).",
            [
                "phrases mentioning 'quote' or 'passage' (A = pale/tinted/shaded box or light background behind this quote; B = plain standalone quote)",
                "short 4–9 word phrasing (A = soft gray band around the quote; B = quotation from an author or interview)",
            ],
            5,
        ),
        (
            "section", "table", "writing", {}, {},
            ["table", "cards", "callout"], ["section", "cards", "pricing"],
            "A = a tinted/shaded/light-gray box or band WRAPPING or BEHIND a table or schedule (default section tone=tint -> empty settings); "
            "B = a standalone data table of rows and columns (NO wrapper box/band).",
            [
                "phrases mentioning 'table', 'schedule', or 'rows' (A = pale/shaded section band behind this table; B = plain data table)",
                "short 4–9 word phrasing (A = light background panel wrapping the table; B = table of specs or numbers)",
            ],
            4,
        ),
        (
            "section", "table", "writing", {"tone": "dark"}, {},
            ["table", "cards", "callout"], ["section", "cards", "pricing"],
            "A = a DARK/BLACK band or panel WRAPPING a table or comparison grid (section tone=dark); "
            "B = a standalone data table (NO dark wrapper band).",
            [
                "phrases mentioning 'table' or 'chart/data' (A = dark band with the table inside; B = standalone table of rows and columns)",
            ],
            4,
        ),
        (
            "section", "contact-form", "writing", {}, {},
            ["contact-form", "subscribe", "callout"], ["section", "subscribe", "comments"],
            "A = a tinted/shaded box or background band WRAPPING or BEHIND a form or inquiry section (default section tone=tint -> empty settings); "
            "B = a standalone contact form for readers to send a message (NO wrapper section/background).",
            [
                "phrases mentioning 'form' (A = pale/tinted background band behind this form; B = plain contact form with name, email, and message)",
                "short 4–9 word phrasing (A = shaded box around the contact form; B = message form to reach out)",
            ],
            4,
        ),
        (
            "section", "figure", "writing", {}, {},
            ["figure", "gallery", "cards"], ["section", "gallery", "compare"],
            "A = a tinted/shaded/pale background band or box BEHIND or WRAPPING a photo/image and text (default section tone=tint -> empty settings); "
            "B = a standalone single photo/picture with optional caption (NO wrapper background band).",
            [
                "phrases mentioning 'photo', 'picture', or 'image' (A = soft shaded band behind this photo and notes; B = standalone photo with caption)",
                "short 4–9 word phrasing (A = pale gray panel wrapping the picture; B = a photo with a short caption)",
            ],
            4,
        ),
        (
            "section", "figure", "writing", {"tone": "dark"}, {},
            ["figure", "gallery", "hero"], ["section", "gallery", "compare"],
            "A = a DARK/BLACK band or panel WRAPPING a photo or heading (section tone=dark); "
            "B = a standalone photo/picture with caption (NO dark background band).",
            [
                "phrases mentioning 'photo', 'picture', or 'heading' (A = black band holding this photo / dark strip around the heading; B = standalone captioned photo)",
            ],
            4,
        ),
        (
            "section", "lead", "writing", {}, {},
            ["lead", "callout", "hero"], ["section", "hero", "quote"],
            "A = a shaded/tinted/pale band or box WRAPPING a heading, intro, or paragraphs to set them apart (default section tone=tint -> empty settings); "
            "B = a standalone larger opening intro paragraph (NO background box/band).",
            [
                "phrases mentioning 'heading', 'intro', or 'paragraphs' (A = pale background box wrapping this heading and intro; B = larger opening paragraph leading into the post)",
                "short 4–9 word phrasing (A = light tinted band behind the intro; B = big lead-in paragraph at the top)",
            ],
            4,
        ),
        (
            "section", "callout", "writing", {}, {},
            ["callout", "cards", "divider"], ["section", "sidenote", "quote"],
            "A = a shaded/tinted background band or container box WRAPPING a larger chunk of writing, a list, or multiple paragraphs (default section tone=tint); "
            "B = a compact inline tip, note, or warning callout box for the reader.",
            [
                "wrapper band for a section of writing vs short tip/warning callout (A = tinted band behind these paragraphs / pale container box for this part; B = quick tip or warning note for the reader)",
            ],
            4,
        ),

        # ── Cluster 2: columns vs review ──
        (
            "columns", "review", "writing", {}, {},
            ["review", "cards", "table"], ["columns", "stats", "testimonial"],
            "A = plain side-by-side COLUMNS laying out pros on the left and cons on the right (or two sides/options/ideas side by side in equal columns, NO rating, NO score, NO overall verdict); "
            "B = a REVIEW verdict block with a numeric score/rating AND what is good and what is bad about a book, product, film, or place.",
            [
                "phrases explicitly using 'pros' and 'cons' or 'good' and 'bad' (A = lay out pros on the left and cons on the right in two plain equal columns, NO score/rating; B = a review verdict box with a score/rating plus pros and cons)",
                "side-by-side comparison text vs scored review (A = put advantages on one side and drawbacks on the other, side by side, equal width; B = book/gadget/restaurant review with a rating out of 5 or 10 and good/bad points)",
                "short 4–10 word casual phrasing (A = two equal columns for pros and cons / for and against side by side; B = product review with score and verdict)",
                "for/against, trade-offs, and left/right layouts (A = split the trade-offs into two side-by-side columns; B = final review scorecard with rating, highlights, and downsides)",
            ],
            8,
        ),
        (
            "columns", "review", "writing", {"split": "wide-first"}, {},
            ["review", "cards", "table"], ["columns", "stats", "testimonial"],
            "A = two side-by-side columns where the LEFT/FIRST column is wider than the right column (columns split=wide-first); "
            "B = a scored review verdict with rating, pros, and cons (review, default settings).",
            [
                "asymmetric columns vs review verdict (A = two columns with pros/main text in the wider left column and notes on the right; B = scored review of an app or book with good and bad points)",
            ],
            4,
        ),

        # ── Cluster 3: chart vs stats ──
        (
            "chart", "stats", "writing", {}, {},
            ["stats", "progress", "table"], ["chart", "progress", "review"],
            "A = a visual DATA CHART plotting numbers as vertical/horizontal BARS or columns (default chart kind=bar -> empty settings; e.g. monthly revenue as vertical bars, bar graph of sales by quarter); "
            "B = a row of a few big headline KPI NUMBERS/FIGURES side by side with short labels (stats; NO bars, NO axes, NO plotted graph).",
            [
                "monthly/quarterly revenue, sales, users, or metrics WITH vs WITHOUT bars/graph (A = compare monthly revenue/traffic/sales as vertical bars or a bar chart; B = show three or four big headline revenue/user KPI numbers side by side)",
                "zero-part-name loose functional phrasing (A = plot our monthly totals as vertical bars / show yearly growth as bars; B = highlight our three biggest headline numbers with short labels)",
                "short 3–9 word everyday directives (A = vertical bar plot of monthly revenue / bar graph of signups; B = key metrics row / big headline numbers)",
                "comparisons across time periods or categories (A = compare quarterly figures as bars side by side; B = four big summary figures across the top)",
            ],
            8,
        ),
        (
            "chart", "stats", "writing", {"kind": "line"}, {},
            ["stats", "diagram", "progress"], ["chart", "progress", "timeline"],
            "A = a LINE CHART / trend line plotting numbers over time (chart kind=line); "
            "B = big headline summary KPI numbers side by side (stats, default settings).",
            [
                "trend over months/years vs static headline numbers (A = line graph showing monthly revenue trend over the year; B = big headline numbers for total users, uptime, and countries)",
                "short 3–8 word directives (A = line chart of daily visits; B = three big numbers showing growth)",
            ],
            5,
        ),
        (
            "chart", "stats", "writing", {"kind": "pie"}, {},
            ["stats", "progress", "table"], ["chart", "progress", "pricing"],
            "A = a PIE CHART showing percentage slices/shares of a whole (chart kind=pie); "
            "B = big headline numbers side by side (stats, default settings).",
            [
                "budget/share slices vs headline numbers (A = pie chart breaking down budget shares; B = four big headline metrics across the page)",
            ],
            4,
        ),

        # ── Cluster 4: buttons vs call-to-action ──
        (
            "buttons", "call-to-action", "writing", {}, {},
            ["call-to-action", "download", "pdf"], ["buttons", "callout", "hero"],
            "A = JUST one standalone link BUTTON or a simple row of buttons with NOTHING else around them — EVEN when the button label is action text like 'get started', 'sign up', 'buy now', 'join', 'try it', or 'learn more' (buttons, default align=left); "
            "B = a full promotional CALL-TO-ACTION PITCH BLOCK with a heading, persuasive pitch sentence, and a button urging the reader to sign up or buy (call-to-action, default tone=tint).",
            [
                "single button with action/signup text vs full pitch block (A = a button that says get started / a button labeled sign up / a single start-free-trial button; B = a full pitch box with a heading, persuasive pitch, and signup button)",
                "short 3–8 word directives with CTA verbs (A = a button saying join now / a buy now button / two buttons for demo and pricing; B = highlighted signup pitch block with headline and button)",
                "button linking to a page/action vs promotional banner box (A = just a button linking to the signup page / a lone button to book a call; B = promotional call-to-action box pitching the product with a heading and button)",
                "row of buttons vs call-to-action box (A = two link buttons side by side with nothing around them; B = tinted call-to-action block urging readers to subscribe with heading and button)",
            ],
            8,
        ),
        (
            "buttons", "call-to-action", "writing", {"align": "center"}, {"tone": "accent"},
            ["call-to-action", "download", "pdf"], ["buttons", "hero", "callout"],
            "A = a CENTERED standalone button or row of buttons with nothing else around them (buttons align=center); "
            "B = an ACCENT-COLORED promotional pitch block with heading, pitch, and button (call-to-action tone=accent).",
            [
                "centered action button vs accent-colored pitch box (A = a centered button saying get started / centered row of two buttons; B = accent-colored promotional pitch box with heading and signup button)",
            ],
            5,
        ),
    ]

    gen_prompts: list[tuple[tuple[str, str], dict[str, Any]]] = []
    for pa, pb, place, sa, sb, na, nb, rule, angles, reps in cluster_specs:
        da = univ["parts"][pa]["description"]
        db = univ["parts"][pb]["description"]
        for angle in angles:
            n_r = max(2, round(reps * scale))
            for _ in range(n_r):
                voice = rng.choice(VOICES)
                u = (
                    f"Part A (`{pa}`, {place}): {da}\n"
                    f"Part B (`{pb}`, {place}): {db}\n"
                    f"Distinction: {rule}\n"
                    f"Focus angle: {angle}\n"
                    f"Write 10 sharp, diverse minimal pairs (20 alternating `A: ...` / `B: ...` lines, voice: {voice}). "
                    "Never repeat the exact same sentence structure across pairs. Keep them sounding like real human writer notes."
                )
                gen_prompts.append((
                    (sys_ab, u),
                    {"pa": pa, "pb": pb, "place": place, "sa": sa, "sb": sb, "na": na, "nb": nb},
                ))

    outputs = teacher.generate_batch([p[0] for p in gen_prompts], max_new_tokens=440)
    cand_rows: list[dict[str, Any]] = []
    seen_pairs: set[tuple[str, str]] = set()
    for (_, meta), text in zip(gen_prompts, outputs):
        for txt_a, txt_b in parse_minimal_pairs(text):
            ka = (meta["pa"], txt_a.lower())
            if ka not in seen_pairs:
                seen_pairs.add(ka)
                cand_rows.append({
                    "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                    "place": meta["place"], "page": pick_page(meta["place"], rng),
                    "directive": txt_a, "part_targets": {meta["pa"]: 1.0}, "eval_part": meta["pa"],
                    "fits": 1.0, "settings": dict(meta["sa"]), "look": {},
                    "neg_parts": list(meta["na"]), "weight": 1.9,
                    "_exp_set": dict(meta["sa"]),
                })
            kb = (meta["pb"], txt_b.lower())
            if kb not in seen_pairs:
                seen_pairs.add(kb)
                cand_rows.append({
                    "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                    "place": meta["place"], "page": pick_page(meta["place"], rng),
                    "directive": txt_b, "part_targets": {meta["pb"]: 1.0}, "eval_part": meta["pb"],
                    "fits": 1.0, "settings": dict(meta["sb"]), "look": {},
                    "neg_parts": list(meta["nb"]), "weight": 1.9,
                    "_exp_set": dict(meta["sb"]),
                })

    print(f"  -> Generated {len(cand_rows)} raw contrast candidates. Verifying part + settings with Qwen4-35B-A3B...", flush=True)
    # 1. Verify discriminative part fit against competing siblings
    verified = verify_ask_part_vs_siblings(teacher, cand_rows, univ, thresh=0.65)
    # 2. Verify non-default settings (drop rows where an expected non-default setting failed to appear!)
    with_set = [r for r in verified if r.get("_exp_set")]
    no_set = [r for r in verified if not r.get("_exp_set")]
    if with_set:
        with_set = verify_ask_settings(teacher, with_set, {"universal": univ}, thresh=0.60)
        with_set = [r for r in with_set if r["settings"] == r.get("_exp_set")]
    out_rows = no_set + with_set
    for r in out_rows:
        r.pop("_exp_set", None)

    by_part: dict[str, int] = {}
    for r in out_rows:
        by_part[r["eval_part"]] = by_part.get(r["eval_part"], 0) + 1
    print(f"  -> Round 6 contrasts kept {len(out_rows)}/{len(cand_rows)} verified rows: {by_part}", flush=True)
    return out_rows


def gen_r6_short_directives_v6(
    teacher: Any,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate & Qwen4-35B-A3B-verify crisp 2–6 word everyday directives across ALL 66 universal parts:
      1. Default-setting direct shorthand (all 66 parts)
      2. Zero-part-name concise loose-functional phrases (all 66 parts)
      3. Concise 1-setting directives covering EVERY non-default choice/level/flag value across all parts
      4. Concise writing `look` directives (`shadow`, `border`, `corners`, `text`) respecting `already`
    """
    print("\n[Data v6] Generating & verifying short 2–6 word everyday directives across all 66 parts...", flush=True)
    sys_short = (
        "You write short, natural everyday website directives (STRICTLY 2 to 6 words) that a writer quickly types after `:::` in Markdown. "
        "Plain lowercase English, no trailing period, no key=value syntax, no quotes, no numbering. Output ONLY the directives, one per line."
    )
    sys_loose = (
        "You write short, natural everyday website directives (STRICTLY 2 to 6 words) describing what the writer wants for the reader "
        "WITHOUT using the component's name or technical UI jargon. Plain lowercase English, no quotes, no numbering. Output ONLY the directives, one per line."
    )

    look_defs = {k: v for k, v in (univ.get("look") or {}).items() if v.get("type") == "choice"}
    specs_direct: list[tuple[tuple[str, str], dict[str, Any]]] = []
    specs_loose: list[tuple[tuple[str, str], dict[str, Any]]] = []

    for pname, pdef in univ["parts"].items():
        place = pdef.get("place", "writing")
        desc = pdef["description"]
        sibs = [s for s in CONFUSABLE_MAP.get(pname, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place][:3]

        # 1) Default-only short directives (2–6 words) across ALL 66 parts
        n_def = max(1, round(3 * scale))
        for _ in range(n_def):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, "parts", rng, k=3)
            u = (
                f"Part: `{pname}` ({place}) — {desc}\n"
                f"Tone reference (never copy): \n{style_ex}\n"
                f"Write 10 distinct ultra-short everyday directives (STRICTLY 2–6 words, voice: {voice}) clearly asking for `{pname}` "
                "with DEFAULT settings ONLY (no dark/tinted colors, no shadows, no borders, no special widths or alignment unless intrinsic to the part)."
            )
            specs_direct.append(((sys_short, u), {"part": pname, "place": place, "settings": {}, "look": {}, "sibs": sibs, "stratum": "in_catalog"}))

        # 2) Zero-part-name concise loose-functional directives (2–6 words) across ALL 66 parts
        banned = [w for w in pname.split("-") if len(w) >= 3]
        n_loo = max(1, round(2 * scale))
        for _ in range(n_loo):
            voice = rng.choice(VOICES)
            style_ex = sample_seed_style(seeds, "loose", rng, k=3)
            u = (
                f"Target part: `{pname}` ({place}) — {desc}\n"
                f"FORBIDDEN words (never use): {', '.join(banned) or pname}.\n"
                f"Tone reference (never copy):\n{style_ex}\n"
                f"Write 10 distinct short everyday phrases (STRICTLY 2–6 words, voice: {voice}) clearly asking for `{pname}` "
                "using plain reader-goal language and ZERO forbidden words. Default settings only."
            )
            specs_loose.append(((sys_loose, u), {"part": pname, "place": place, "sibs": sibs, "banned": banned}))

        # 3) Concise 1-setting directives covering EVERY non-default choice/level/flag value
        for sk, sd in asked_settings(pdef):
            if sd["type"] == "flag":
                nv = "false" if sd.get("default", False) else "true"
                vdesc = sd.get(nv) or f"{sk}={nv}"
                non_defs = [(nv, vdesc)]
            else:
                vals = sd["values"] if sd["type"] == "choice" else sd["levels"]
                non_defs = [(vk, vd) for vk, vd in vals.items() if vk != sd["default"]]
            for vk, vdesc in non_defs:
                voice = rng.choice(VOICES)
                u = (
                    f"Part: `{pname}` ({place}) — {desc}\n"
                    f"REQUIRED non-default setting: `{sk}` = `{vk}` ({vdesc}).\n"
                    f"Write 8 crisp short directives (STRICTLY 2–7 words, voice: {voice}) clearly asking for `{pname}` with `{sk}`=`{vk}` in natural plain English. "
                    "Do NOT add any other styling or settings."
                )
                specs_direct.append(((sys_short, u), {
                    "part": pname, "place": place, "settings": {sk: vk}, "look": {}, "sibs": sibs,
                    "stratum": "in_catalog", "check_set": True,
                }))

    # 4) Concise writing `look` directives respecting `already`
    writing_parts = [(k, v) for k, v in univ["parts"].items() if v.get("place", "writing") == "writing"]
    for lk, ld in look_defs.items():
        for lv, ldesc in ld["values"].items():
            if lv == ld["default"]:
                continue
            sampled_p = rng.sample(writing_parts, min(12, len(writing_parts)))
            for pname, pdef in sampled_p:
                if (pdef.get("already") or {}).get(lk) == lv:
                    continue
                sibs = [s for s in CONFUSABLE_MAP.get(pname, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == "writing"][:3]
                voice = rng.choice(VOICES)
                u = (
                    f"Part: `{pname}` (writing) — {pdef['description']}\n"
                    f"REQUIRED visual look: `{lk}` = `{lv}` ({ldesc}).\n"
                    f"Write 6 crisp short directives (STRICTLY 3–7 words, voice: {voice}) asking for `{pname}` with that `{lk}` look in plain English."
                )
                specs_direct.append(((sys_short, u), {
                    "part": pname, "place": "writing", "settings": {}, "look": {lk: lv}, "sibs": sibs,
                    "stratum": "in_catalog", "check_set": True,
                }))

    out_direct = teacher.generate_batch([s[0] for s in specs_direct], max_new_tokens=180)
    out_loose = teacher.generate_batch([s[0] for s in specs_loose], max_new_tokens=180)

    cands_default: list[dict[str, Any]] = []
    cands_setting: list[dict[str, Any]] = []
    seen_d: set[tuple[str, str]] = set()

    for (_, meta), text in zip(specs_direct, out_direct):
        pname = meta["part"]
        for d in parse_lines(text, min_len=5, max_len=65, allow_single_word=False):
            wc = len(d.split())
            if not (2 <= wc <= 7):
                continue
            k = (pname, d.lower())
            if k in seen_d:
                continue
            seen_d.add(k)
            rec = {
                "task": "ask", "stratum": meta["stratum"], "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "directive": d, "part_targets": {pname: 1.0}, "eval_part": pname,
                "fits": 1.0, "settings": dict(meta["settings"]), "look": dict(meta["look"]),
                "neg_parts": list(meta["sibs"]), "weight": 1.6,
            }
            if meta.get("check_set"):
                rec["_exp_s"] = dict(meta["settings"])
                rec["_exp_l"] = dict(meta["look"])
                cands_setting.append(rec)
            else:
                cands_default.append(rec)

    for (_, meta), text in zip(specs_loose, out_loose):
        pname = meta["part"]
        banned = [b.lower() for b in meta["banned"]]
        for d in parse_lines(text, min_len=5, max_len=65, allow_single_word=False):
            wc = len(d.split())
            if not (2 <= wc <= 7):
                continue
            low = d.lower()
            if any(re.search(rf"\b{re.escape(b)}s?\b", low) for b in banned):
                continue
            k = (pname, low)
            if k in seen_d:
                continue
            seen_d.add(k)
            cands_default.append({
                "task": "ask", "stratum": "loose_functional", "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "directive": d, "part_targets": {pname: 1.0}, "eval_part": pname,
                "fits": 1.0, "settings": {}, "look": {},
                "neg_parts": list(meta["sibs"]), "weight": 1.7,
            })

    print(
        f"  -> Generated {len(cands_default)} default/loose + {len(cands_setting)} setting short candidates. "
        "Verifying with Qwen4-35B-A3B...",
        flush=True,
    )
    kept_default = verify_ask_part_vs_siblings(teacher, cands_default, univ, thresh=0.68, check_default_clean=True)
    kept_setting_part = verify_ask_part_vs_siblings(teacher, cands_setting, univ, thresh=0.65, check_default_clean=False)
    kept_setting_final: list[dict[str, Any]] = []
    if kept_setting_part:
        verified_s = verify_ask_settings(teacher, kept_setting_part, {"universal": univ}, thresh=0.65)
        for r in verified_s:
            es = r.pop("_exp_s", {})
            el = r.pop("_exp_l", {})
            if r["settings"] == es and r["look"] == el:
                kept_setting_final.append(r)

    all_rows = kept_default + kept_setting_final
    print(
        f"  -> Short directives v6 kept {len(all_rows)} rows "
        f"(default/loose={len(kept_default)}/{len(cands_default)}, setting/look={len(kept_setting_final)}/{len(cands_setting)}).",
        flush=True,
    )
    return all_rows


def gen_rank_themes_v6(
    teacher: Any,
    themes_map: dict[str, str],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate rich, diverse 29-theme queries across 6 real-writer dimensions using Qwen4-35B-A3B."""
    print("\n[Data v6] Generating rich 6-angle 29-theme rankThemes dataset...", flush=True)
    sys_msg = (
        "You write natural, realistic theme descriptions a writer types after `::: theme` to pick a visual design "
        "for their website. Plain lowercase or natural English, NO theme slug names copied verbatim, NO numbering, NO quotes. "
        "Output ONLY the lines, one per line, American English."
    )
    theme_angles = [
        ("mood & aesthetic feel", "Focus on the overall vibe, mood, personality, and visual atmosphere (5–14 words)."),
        ("site type & industry", "Focus on what kind of site or publication it fits — e.g. tech docs, daily newspaper, photo portfolio, literary essays, SaaS product launch, developer blog, personal journal (4–14 words)."),
        ("typography & font feel", "Focus on the type style, serif vs sans vs monospace, heading weight, margins, or reading rhythm (4–14 words)."),
        ("color palette & contrast", "Focus on background color, ink color, dark vs light mode, and accent hues described in everyday words (4–14 words)."),
        ("layout & structure", "Focus on visual structure — sidebars, top bars, ruled columns, lifted cards, hairline borders, flat plain-text look, or edge-to-edge photos (4–14 words)."),
        ("ultra-short casual prompt", "Write very short, quick 2–5 word casual vibes a writer would type fast (STRICTLY 2–5 words)."),
    ]
    specs: list[tuple[tuple[str, str], str]] = []
    n_rep = max(1, round(2 * scale))
    for tname, tdesc in themes_map.items():
        for angle_name, angle_instr in theme_angles:
            for _ in range(n_rep):
                voice = rng.choice(VOICES)
                u = (
                    f"Target theme `{tname}`: {tdesc}\n"
                    f"Query dimension: {angle_name} — {angle_instr}\n"
                    f"Write 14 distinct natural writer queries (voice: {voice}) that uniquely match this theme's look "
                    f"without literally writing `{tname}`. Stay strictly faithful to every visual detail in the description."
                )
                specs.append(((sys_msg, u), tname))

    outputs = teacher.generate_batch([s[0] for s in specs], max_new_tokens=280)
    rows: list[dict[str, Any]] = []
    seen: set[tuple[str, str]] = set()
    for (_, tname), text in zip(specs, outputs):
        for w in parse_lines(text, min_len=5, max_len=140, allow_single_word=False):
            k = (tname, w.lower())
            if k in seen:
                continue
            seen.add(k)
            rows.append({
                "task": "theme",
                "stratum": "rank_themes",
                "themes_id": "universal_themes",
                "words": w,
                "theme_targets": {tname: 1.0},
                "weight": 1.15,
            })
    per_t: dict[str, int] = {}
    for r in rows:
        tn = next(iter(r["theme_targets"]))
        per_t[tn] = per_t.get(tn, 0) + 1
    print(
        f"  -> rankThemes v6 produced {len(rows)} unique rows across {len(per_t)}/{len(themes_map)} themes "
        f"(min={min(per_t.values()) if per_t else 0}, max={max(per_t.values()) if per_t else 0}).",
        flush=True,
    )
    return rows


def gen_traits_v6(
    teacher: Any,
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> list[dict[str, Any]]:
    """Generate & 10-trait Qwen4-35B-A3B-verify a unified, crisp `traits` dataset (~3,000+ rows).

    Boosts weaker Round 5 traits (`typographic`, `moves`, `interactive`, `ornament`, `surface`)
    and labels EVERY candidate consistently with Qwen4-35B-A3B's single-token Yes/No probabilities.
    """
    print("\n[Data v6] Generating & 10-trait-verifying unified Qwen4-35B-A3B `traits` dataset...", flush=True)
    sys_msg = (
        "You write natural custom-component requests that a writer types after `::: new:` in a Markdown editor when "
        "asking an AI designer to draft a bespoke web component. "
        "Output ONLY the plain-English request phrases (NEVER include `:::` or `new:`), one per line, no numbering, no bullets, no quotes, American English (4–22 words)."
    )
    extra_specs: list[tuple[list[str], str, str, int]] = [
        (["typographic"], "straightforward/casual", "pure editorial typography with zero heavy box or card chrome (oversized drop cap opening, hairline-ruled pull quote, quiet italic marginalia gloss, crisp small-caps epigraph, numbered literary footnote in the margin)", 6),
        (["typographic"], "poetic", "delicate typographic emphasis or literary marginalia with fine rules and NO boxed container (quiet book-margin note, whisper-thin italic pull quote, classical chapter drop cap)", 5),
        (["moves"], "straightforward/casual", "explicit CSS motion, smooth transition, or subtle animation (slowly floating badge, gentle hover shimmer, continuous scrolling ticker strip, softly pulsing status dot, smooth marquee ribbon)", 5),
        (["interactive"], "straightforward/casual", "an interactive widget where the reader clicks, toggles, flips, switches, filters, or reveals content in place (clickable spoiler box, flip-card definition, interactive toggle comparison, expandable clue panel)", 5),
        (["ornament"], "straightforward/casual", "a purely decorative empty horizontal divider, printer's fleuron, asterism, or section break mark with NO words or body text inside", 5),
    ]
    all_specs = list(TRAIT_GEN_SPECS) + extra_specs

    gen_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    for target_traits, style, desc, base_reps in all_specs:
        # Target ~3,400 unique candidates -> ~34,000 checks (~10-12 min at ~50 checks/s)
        n_rep = max(1, round(base_reps * 0.72 * scale))
        for _ in range(n_rep):
            voice = rng.choice(VOICES)
            poetic_ref = sample_seed_style(seeds, "poetic_traps", rng, k=2) if "poetic" in style else ""
            ref_block = f"Poetic voice reference (match mood quality, never copy):\n{poetic_ref}\n" if poetic_ref else ""
            u = (
                f"Style: {style} (voice: {voice}).\n"
                f"Request pattern: {desc}.\n"
                f"{ref_block}"
                "Write 12 distinct, natural plain-English component requests (NEVER write `:::` or `new:`) matching this exact pattern. "
                "Keep each request vivid, concrete to the pattern, and 4–22 words long."
            )
            gen_specs.append(((sys_msg, u), {"intended": list(target_traits)}))

    outputs = teacher.generate_batch([s[0] for s in gen_specs], max_new_tokens=340)
    raw_candidates: list[tuple[str, list[str]]] = []
    seen_low: set[str] = set()
    for (_, meta), text in zip(gen_specs, outputs):
        cleaned = "\n".join(re.sub(r"^(?::::\s*)?(?:new\s*:\s*)", "", ln.strip(), flags=re.IGNORECASE) for ln in text.splitlines())
        for line in parse_lines(cleaned, min_len=8, max_len=180, allow_single_word=False):
            low = line.lower()
            if low in seen_low:
                continue
            seen_low.add(low)
            raw_candidates.append((line, meta["intended"]))

    # Cap at 3,600 stratified candidates if generation over-produced so verification stays snappy
    if len(raw_candidates) > 3600:
        rng.shuffle(raw_candidates)
        raw_candidates = raw_candidates[:3600]

    print(
        f"  -> Generated {len(raw_candidates)} unique raw `traits` candidates. "
        f"Running full 10-trait Qwen4-35B-A3B verification ({len(raw_candidates)*10} checks)...",
        flush=True,
    )
    trait_ids = list(P.TRAITS.keys())
    sys_v = (
        "You are a precise component-trait classifier for a web page drafter. "
        "Read the writer's request and the trait question carefully, then answer strictly with one word: Yes or No."
    )
    checks: list[tuple[str, str]] = []
    for req_txt, _ in raw_candidates:
        for tid in trait_ids:
            u = (
                f"Request: \"{req_txt}\"\n"
                f"Trait `{tid}`: {P.TRAITS[tid]}\n"
                f"Guidance: {TRAIT_RUBRIC_HINTS[tid]}\n"
                "Answer Yes or No."
            )
            checks.append((sys_v, u))

    probs = teacher.score_yes_no_batch(checks)
    n_traits = len(trait_ids)
    kept_rows: list[dict[str, Any]] = []
    dropped_intended = 0
    dropped_ambig = 0

    for idx, (req_txt, intended) in enumerate(raw_candidates):
        p_map = {trait_ids[j]: float(probs[idx * n_traits + j]) for j in range(n_traits)}
        if intended:
            if any(p_map[t] < 0.58 for t in intended):
                dropped_intended += 1
                continue
        else:
            if max(p_map.values()) > 0.42:
                dropped_intended += 1
                continue
        n_border = sum(1 for v in p_map.values() if 0.35 < v < 0.65)
        if n_border > 1:
            dropped_ambig += 1
            continue
        labels = {tid: (1 if p_map[tid] >= 0.5 else 0) for tid in trait_ids}
        kept_rows.append({
            "task": "traits",
            "stratum": "traits",
            "words": req_txt,
            "traits": labels,
            "weight": 1.35,
        })

    counts = {tid: sum(r["traits"][tid] for r in kept_rows) for tid in trait_ids}
    zero_cnt = sum(1 for r in kept_rows if sum(r["traits"].values()) == 0)
    print(
        f"  -> Verified `traits` v6: kept {len(kept_rows)}/{len(raw_candidates)} "
        f"(dropped {dropped_intended} intent-mismatch, {dropped_ambig} ambiguous; zero-trait={zero_cnt}).",
        flush=True,
    )
    print("  -> Trait positive counts:", counts, flush=True)
    return kept_rows


def gen_r6_wrapper_and_polish_v6(
    teacher: Any,
    univ: dict[str, Any],
    seeds: dict[str, list[dict[str, Any]]],
    rng: random.Random,
    scale: float,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Rubric-rule-aware top-up for:
      1) `section` wrapper directives (pale/tinted/light/dark/black box/band/background wrapping a list, quote, table, form, photo, or heading)
      2) standalone `buttons` directives (including action/CTA button text without a pitch block)
      3) short 2–7 word single-setting everyday directives across key catalog parts
      4) clean zero-trait `traits` rows for calibrated base rates
    """
    print("\n[Data v6] Running Rubric-rule-aware polish (section wrappers, standalone buttons, short 1-setting, zero-trait)...", flush=True)
    sys_dir = (
        "You write natural, concise everyday website directives (3 to 12 words) a writer types after `:::` in Markdown. "
        "Lowercase plain English, NO key=value syntax, NO quotes, NO numbering, NO trailing periods. Output ONLY the directives, one per line."
    )

    # 1. `section` wrapper directives (default tone=tint AND tone=dark)
    sec_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    wrapper_targets = [
        ("list / bullet items / notes", ["posts", "cards", "callout"]),
        ("a quote / passage / remark", ["quote", "callout", "testimonial"]),
        ("a table / schedule / comparison grid", ["table", "cards", "pricing"]),
        ("a form / signup / inquiry block", ["contact-form", "subscribe", "callout"]),
        ("a photo / picture / image with notes", ["figure", "gallery", "cards"]),
        ("a heading / intro / group of paragraphs", ["lead", "hero", "callout"]),
    ]
    for inner_desc, negs in wrapper_targets:
        # Default tone=tint (pale, tinted, light gray, soft shaded background/box/band)
        for _ in range(max(2, round(6 * scale))):
            voice = rng.choice(VOICES)
            u = (
                f"Target: `section` (default `tone=tint`: pale/light/tinted/soft gray background box or band wrapping content).\n"
                f"Inner content being wrapped: {inner_desc}.\n"
                f"Write 12 natural casual directives (4–11 words, voice: {voice}) asking for a pale, tinted, shaded, or light-gray background/band/box "
                f"BEHIND or WRAPPING {inner_desc} (e.g. 'a pale background behind this ...', 'a soft gray box around ...', 'a tinted band holding ...'). "
                "Do NOT ask for dark/black backgrounds, shadows, borders, or full-width."
            )
            sec_specs.append(((sys_dir, u), {"settings": {}, "negs": negs, "tone": "tint"}))
        # Explicit tone=dark (black/dark/charcoal band/box/backdrop)
        for _ in range(max(2, round(5 * scale))):
            voice = rng.choice(VOICES)
            u = (
                f"Target: `section` with `tone=dark` (a black/dark/charcoal/inverted background band or box with light text wrapping content).\n"
                f"Inner content being wrapped: {inner_desc}.\n"
                f"Write 12 natural casual directives (4–11 words, voice: {voice}) asking for a dark or black band/box/backdrop "
                f"WRAPPING or HOLDING {inner_desc} inside it (e.g. 'a black band with the ... in it', 'a dark box around ...', 'a charcoal panel behind ...'). "
                "Do NOT ask for shadows, borders, or full-width unless omitted."
            )
            sec_specs.append(((sys_dir, u), {"settings": {"tone": "dark"}, "negs": negs, "tone": "dark"}))

    # 2. Standalone `buttons` (including CTA-like labels, default left + center)
    btn_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    btn_angles = [
        ("default", {}, "a SINGLE standalone link button with action/signup/start/buy/join/learn-more text and NOTHING else around it (e.g. 'a button saying sign up', 'a button to start a trial', 'one button labeled buy now', 'a button linking to pricing')"),
        ("default", {}, "a plain row of TWO or THREE clickable link buttons side by side with NOTHING else around them (e.g. 'two buttons for docs and download', 'a row of buttons for demo and pricing')"),
        ("center", {"align": "center"}, "a CENTERED single button or centered row of buttons with action labels and nothing else around them (e.g. 'a centered button saying join now', 'two centered buttons for sign up and learn more')"),
    ]
    for kind, sdict, angle_desc in btn_angles:
        for _ in range(max(3, round(10 * scale))):
            voice = rng.choice(VOICES)
            u = (
                f"Target: `buttons` — One or more links shown as buttons, with nothing else around them.\n"
                f"Focus: {angle_desc}.\n"
                f"Write 12 short, natural everyday directives (3–9 words, voice: {voice}). "
                "CRITICAL: Do NOT mention a heading, pitch, banner, card, or promotional box — ONLY the button(s) themselves."
            )
            btn_specs.append(((sys_dir, u), {"settings": sdict, "kind": kind}))

    # 3. High-signal short 2–7 word single-setting everyday directives across key catalog parts
    short_set_specs: list[tuple[tuple[str, str], dict[str, Any]]] = []
    key_settings: list[tuple[str, str, str, str, str]] = [
        ("quote", "writing", "size", "large", "big / oversized pull quote"),
        ("quote", "writing", "align", "center", "centered quote"),
        ("figure", "writing", "width", "wide", "wide photo / picture wider than the prose"),
        ("figure", "writing", "width", "full", "full-width edge-to-edge photo"),
        ("section", "writing", "width", "full", "full-width tinted section band across the screen"),
        ("section", "writing", "edge", "outlined", "outlined section box with a thin border"),
        ("section", "writing", "edge", "raised", "raised section box lifted with a shadow"),
        ("cards", "writing", "columns", "two", "two cards across / 2-column card grid"),
        ("cards", "writing", "columns", "four", "four cards across / 4-column card grid"),
        ("cards", "writing", "edge", "raised", "lifted/raised cards with soft shadows"),
        ("gallery", "writing", "layout", "slideshow", "photo slideshow / carousel"),
        ("gallery", "writing", "layout", "strip", "horizontal scrolling strip of photos"),
        ("callout", "writing", "kind", "tip", "tip callout box / helpful tip"),
        ("callout", "writing", "kind", "warning", "warning callout box / heads-up warning"),
        ("callout", "writing", "kind", "danger", "danger / critical alert box"),
        ("table", "writing", "lines", "striped", "striped / zebra-shaded data table"),
        ("hero", "writing", "size", "tall", "tall full-height hero at the top"),
        ("hero", "writing", "align", "center", "centered hero headline at the top"),
        ("divider", "writing", "style", "ornament", "ornamental / decorative divider mark"),
        ("divider", "writing", "style", "space", "blank space divider between paragraphs"),
        ("chart", "writing", "kind", "line", "line chart / line graph of numbers"),
        ("chart", "writing", "kind", "pie", "pie chart of shares / percentages"),
        ("columns", "writing", "split", "wide-first", "two columns with the left column wider"),
        ("columns", "writing", "split", "wide-last", "two columns with the right column wider"),
        ("call-to-action", "writing", "tone", "dark", "dark call-to-action pitch box"),
        ("call-to-action", "writing", "tone", "accent", "accent-colored call-to-action pitch box"),
        ("posts", "writing", "style", "cards", "recent posts shown as cards"),
        ("posts", "writing", "style", "titles", "just the titles of recent posts"),
        ("posts", "writing", "style", "by-year", "posts archive grouped by year"),
        ("code", "writing", "style", "terminal", "dark terminal command snippet"),
        ("header", "site", "sticky", "stays", "sticky top header that stays visible while scrolling"),
        ("sidebar", "site", "side", "left", "left-side site sidebar"),
        ("reading-progress", "site", "style", "ruler", "vertical ruler ticks showing reading progress"),
    ]
    for pn, place, sk, sv, hint in key_settings:
        sibs = [s for s in CONFUSABLE_MAP.get(pn, []) if s in univ["parts"] and univ["parts"][s].get("place", "writing") == place][:3]
        for _ in range(max(1, round(2 * scale))):
            voice = rng.choice(VOICES)
            u = (
                f"Part: `{pn}` ({place}) — {univ['parts'][pn]['description']}\n"
                f"REQUIRED single setting: `{sk}`=`{sv}` ({hint}).\n"
                f"Write 10 very short, natural everyday directives (STRICTLY 2–6 words, voice: {voice}) clearly asking for `{pn}` with `{sk}`=`{sv}` and NO other extra settings."
            )
            short_set_specs.append(((sys_dir, u), {"part": pn, "place": place, "settings": {sk: sv}, "sibs": sibs}))

    # 4. Clean zero-trait `traits` top-up
    sys_tr = (
        "You write short plain-English custom-component requests typed after `::: new:` in Markdown. "
        "Output ONLY plain-English phrases (NEVER write `:::` or `new:`), one per line, no numbering, no quotes (5–16 words)."
    )
    zero_prompts = [
        (sys_tr, "Write 14 plain, static, non-interactive custom prose block requests with NO animation, NO physical object/card/paper metaphor, NO list of multiple items, NO numbers/data/progress, NO photos/images, NO poetic emotion/mood, NO clicking/interactivity, NO pull-quote/marginalia focus, NO empty divider/ornament, and NO dark/full-width banner (e.g. a plain author colophon paragraph, a static legal copyright notice, a simple dedication block, a plain translation note, a minimal sponsor acknowledgement paragraph, a plain book edition note)."),
        (sys_tr, "Write 14 simple static single-paragraph editorial utility blocks for an article with NO motion, NO card/ticket/paper surface, NO multi-item list, NO counts/metrics, NO photos, NO emotional vibe, NO interactive clicks, NO pull quote or margin note, NO empty rule/ornament, and NO dark full-bleed band (e.g. a plain errata notice paragraph, a static content advisory note, a plain archival provenance statement, a simple licensing paragraph, a plain acknowledgements paragraph)."),
    ] * max(4, round(6 * scale))

    out_sec = teacher.generate_batch([s[0] for s in sec_specs], max_new_tokens=280)
    out_btn = teacher.generate_batch([s[0] for s in btn_specs], max_new_tokens=260)
    out_ss = teacher.generate_batch([s[0] for s in short_set_specs], max_new_tokens=180)
    out_zero = teacher.generate_batch(zero_prompts, max_new_tokens=300)

    # Collect & verify `section` wrapper rows with Rubric's explicit wrapper-precedence rule
    sec_cands: list[dict[str, Any]] = []
    seen_s: set[str] = set()
    for (_, meta), text in zip(sec_specs, out_sec):
        for d in parse_lines(text, min_len=8, max_len=130, allow_single_word=False):
            low = d.lower()
            if low in seen_s:
                continue
            seen_s.add(low)
            sec_cands.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": "writing", "page": pick_page("writing", rng),
                "directive": d, "part_targets": {"section": 1.0}, "eval_part": "section",
                "fits": 1.0, "settings": dict(meta["settings"]), "look": {},
                "neg_parts": list(meta["negs"]), "weight": 2.0,
                "_tone": meta["tone"],
            })

    sys_v = "You are a strict Rubric catalog auditor. Answer strictly with one word: Yes or No."
    sec_checks: list[tuple[str, str]] = []
    for r in sec_cands:
        tone_rule = (
            "AND explicitly asks for a dark/black/charcoal background (NOT light/pale/gray)"
            if r["_tone"] == "dark"
            else "AND asks for a pale/light/tinted/gray/soft background (NOT dark/black, NOT shadow, NOT full-width)"
        )
        u = (
            "Rubric rule: Whenever a writer asks for a box, band, panel, backdrop, or background WRAPPING or BEHIND "
            "another element (like a list, quote, table, form, photo, or heading), Rubric ALWAYS uses `section` as the wrapper.\n"
            f"Directive: \"{r['directive']}\"\n"
            f"Does this directive clearly ask for a `section` wrapper box/band/background {tone_rule}?\n"
            "Answer Yes or No."
        )
        sec_checks.append((sys_v, u))
    sec_probs = teacher.score_yes_no_batch(sec_checks)
    kept_sec: list[dict[str, Any]] = []
    for r, p in zip(sec_cands, sec_probs):
        r.pop("_tone", None)
        if p >= 0.65:
            kept_sec.append(r)

    # Collect & verify standalone `buttons` with Rubric's explicit buttons-vs-CTA rule
    btn_cands: list[dict[str, Any]] = []
    seen_b: set[str] = set()
    for (_, meta), text in zip(btn_specs, out_btn):
        for d in parse_lines(text, min_len=6, max_len=110, allow_single_word=False):
            low = d.lower()
            if low in seen_b:
                continue
            seen_b.add(low)
            btn_cands.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": "writing", "page": pick_page("writing", rng),
                "directive": d, "part_targets": {"buttons": 1.0}, "eval_part": "buttons",
                "fits": 1.0, "settings": dict(meta["settings"]), "look": {},
                "neg_parts": ["call-to-action", "download", "pdf"], "weight": 2.0,
                "_kind": meta["kind"],
            })
    btn_checks: list[tuple[str, str]] = []
    for r in btn_cands:
        extra = " AND explicitly asks for the button(s) to be centered" if r["_kind"] == "center" else " AND does NOT ask for centering"
        u = (
            "Rubric rule: A single standalone button or row of buttons — even with action copy like 'get started', 'sign up', "
            "'buy now', 'join', or 'learn more' — uses `buttons` (NOT `call-to-action`) whenever there is NO heading, pitch paragraph, or promotional box around it.\n"
            f"Directive: \"{r['directive']}\"\n"
            f"Does this directive clearly ask for standalone `buttons` (with no pitch/heading/banner box){extra}?\n"
            "Answer Yes or No."
        )
        btn_checks.append((sys_v, u))
    btn_probs = teacher.score_yes_no_batch(btn_checks)
    kept_btn: list[dict[str, Any]] = []
    for r, p in zip(btn_cands, btn_probs):
        r.pop("_kind", None)
        if p >= 0.65:
            kept_btn.append(r)

    # Collect & verify short 1-setting directives strictly on setting presence
    ss_cands: list[dict[str, Any]] = []
    seen_ss: set[tuple[str, str]] = set()
    for (_, meta), text in zip(short_set_specs, out_ss):
        pn = meta["part"]
        for d in parse_lines(text, min_len=5, max_len=65, allow_single_word=False):
            if not (2 <= len(d.split()) <= 7):
                continue
            k = (pn, d.lower())
            if k in seen_ss:
                continue
            seen_ss.add(k)
            ss_cands.append({
                "task": "ask", "stratum": "in_catalog", "catalog_id": "universal",
                "place": meta["place"], "page": pick_page(meta["place"], rng),
                "directive": d, "part_targets": {pn: 1.0}, "eval_part": pn,
                "fits": 1.0, "settings": dict(meta["settings"]), "look": {},
                "neg_parts": list(meta["sibs"]), "weight": 1.7,
                "_exp": dict(meta["settings"]),
            })
    ss_verified = verify_ask_settings(teacher, ss_cands, {"universal": univ}, thresh=0.65)
    kept_ss: list[dict[str, Any]] = []
    for r in ss_verified:
        exp = r.pop("_exp", {})
        if r["settings"] == exp:
            kept_ss.append(r)

    # Verify zero-trait candidates across all 10 traits
    zero_cands: list[str] = []
    seen_z: set[str] = set()
    for text in out_zero:
        cleaned = "\n".join(re.sub(r"^(?::::\s*)?(?:new\s*:\s*)", "", ln.strip(), flags=re.IGNORECASE) for ln in text.splitlines())
        for ln in parse_lines(cleaned, min_len=10, max_len=150, allow_single_word=False):
            low = ln.lower()
            if low not in seen_z:
                seen_z.add(low)
                zero_cands.append(ln)
    trait_ids = list(P.TRAITS.keys())
    sys_tv = (
        "You are a precise component-trait classifier for a web page drafter. "
        "Read the writer's request and the trait question carefully, then answer strictly with one word: Yes or No."
    )
    z_checks: list[tuple[str, str]] = []
    for req_txt in zero_cands:
        for tid in trait_ids:
            z_checks.append((sys_tv, f"Request: \"{req_txt}\"\nTrait `{tid}`: {P.TRAITS[tid]}\nGuidance: {TRAIT_RUBRIC_HINTS[tid]}\nAnswer Yes or No."))
    z_probs = teacher.score_yes_no_batch(z_checks)
    kept_zero: list[dict[str, Any]] = []
    n_tr = len(trait_ids)
    for idx, req_txt in enumerate(zero_cands):
        pm = {trait_ids[j]: float(z_probs[idx * n_tr + j]) for j in range(n_tr)}
        if max(pm.values()) <= 0.45:
            kept_zero.append({
                "task": "traits", "stratum": "traits", "words": req_txt,
                "traits": {tid: 0 for tid in trait_ids}, "weight": 1.35,
            })

    ask_rows = kept_sec + kept_btn + kept_ss
    print(
        f"  -> Polish v6 kept {len(ask_rows)} ask rows "
        f"(section_wrapper={len(kept_sec)}/{len(sec_cands)}, buttons={len(kept_btn)}/{len(btn_cands)}, short_1set={len(kept_ss)}/{len(ss_cands)}) "
        f"+ {len(kept_zero)}/{len(zero_cands)} zero-trait rows.",
        flush=True,
    )
    return ask_rows, kept_zero


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate Sitting 2 / Round 2–6 synthetic dataset on RTX 5090")
    ap.add_argument("--teacher", default=str(DEFAULT_TEACHER))
    ap.add_argument("--teacher-url", help="OpenAI-compatible local llama-server URL (e.g. http://127.0.0.1:18089)")
    ap.add_argument("--workers", type=int, default=12, help="Concurrent request workers for --teacher-url generation (Yes/No uses max(16, workers))")
    ap.add_argument("--out-dir", default=str(DEFAULT_OUT_DIR))
    ap.add_argument("--batch-size", type=int, default=32)
    ap.add_argument("--scale", type=float, default=1.0, help="Scale factor on prompt counts (e.g. 0.05 for quick smoke test)")
    ap.add_argument("--seed", type=int, default=20261202)
    ap.add_argument("--only", nargs="+", help="Run only named strata (for resuming)")
    ap.add_argument("--reuse-raw", help="Build Data v2 by reusing + verifying existing raw dir and adding v2 contrastive/terse-OOD/clean-refine strata")
    ap.add_argument("--reuse-v2", help="Build Data v3 by copying verified Data v2 raw dir + rebuilding 82 human seeds + adding v3 minimal-pair/ambiguous/setting-rich/refine strata")
    ap.add_argument("--reuse-v3", help="Build Data v4 by copying verified Data v3 raw dir + adding verified 10-trait `traits`, targeted `page-contents`/`sidebar` & `posts`/personal-list contrasts, and concise 3–7 word everyday directives")
    ap.add_argument("--reuse-v4", help="Build Data v5 on catalog v17 (66 parts) + 29 themes by migrating/scrubbing Data v4 raw dir + adding 7 new parts, v15–v17 new settings, 29-theme rank_themes, and Round 5 contrasts")
    ap.add_argument("--reuse-v5", help="Build Data v6 on catalog v17 (66 parts) + 29 themes by migrating/auditing Data v5 raw dir + adding Qwen4-35B-A3B verified Round 6 contrasts, short 2–6 word directives, 6-angle 29-theme rank_themes, and unified 10-trait `traits`")
    args = ap.parse_args()

    rng = random.Random(args.seed)
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    univ = yaml.safe_load(UNIVERSAL_CATALOG.read_text(encoding="utf-8"))
    blog = yaml.safe_load(BLOG_CATALOG.read_text(encoding="utf-8"))
    themes_raw = yaml.safe_load(THEMES_YAML.read_text(encoding="utf-8"))
    themes_map = {k: v["description"] for k, v in themes_raw.items() if isinstance(v, dict) and "description" in v}
    seeds = load_seeds()
    SEED_BANNED.clear()
    SEED_BANNED.update(item["words"].strip().lower() for grp in seeds.values() for item in grp)

    only = set(args.only) if args.only else None
    def want(name: str) -> bool:
        return only is None or name in only

    t_start = time.perf_counter()

    # Always write human seeds + base catalogs
    seed_rows = build_human_seed_records(seeds, univ)
    write_jsonl(out_dir / "human_seed.jsonl", seed_rows)
    print(f"Wrote {len(seed_rows)} human seed records.", flush=True)

    if args.teacher_url:
        teacher: Any = LlamaServerTeacher(
            args.teacher_url,
            gen_workers=args.workers,
            yn_workers=max(16, args.workers),
        )
    else:
        teacher = LocalTeacher(Path(args.teacher), batch_size=args.batch_size)

    if args.reuse_v5:
        src_dir = Path(args.reuse_v5)
        if want("migrate_v5"):
            migrate_and_scrub_v5_raw(src_dir, out_dir, univ, themes_map, teacher)
        if want("r6_contrasts"):
            c6_rows = gen_r6_contrasts_v6(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "r6_contrasts_v6.jsonl", c6_rows)
        if want("r6_short"):
            s6_rows = gen_r6_short_directives_v6(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "r6_short_v6.jsonl", s6_rows)
        if want("rank_themes_v6"):
            t6_rows = gen_rank_themes_v6(teacher, themes_map, rng, args.scale)
            write_jsonl(out_dir / "rank_themes.jsonl", t6_rows)
        if want("traits_v6"):
            tr6_rows = gen_traits_v6(teacher, seeds, rng, args.scale)
            write_jsonl(out_dir / "traits_v6.jsonl", tr6_rows)
        if want("r6_polish"):
            pol_ask, pol_zero = gen_r6_wrapper_and_polish_v6(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "r6_polish_v6.jsonl", pol_ask)
            if pol_zero:
                write_jsonl(out_dir / "traits_v6_zero.jsonl", pol_zero)
        if isinstance(teacher, LlamaServerTeacher):
            st = teacher.stats
            gen_tps = st["gen_tokens"] / max(st["gen_sec"], 1e-6)
            yn_cps = st["yn_checks"] / max(st["yn_sec"], 1e-6)
            print(
                f"\n[LlamaServerTeacher telemetry] gen={st['gen_prompts']} prompts / {st['gen_tokens']} toks in {st['gen_sec']:.1f}s ({gen_tps:.1f} tok/s) | "
                f"verify={st['yn_checks']} checks in {st['yn_sec']:.1f}s ({yn_cps:.1f} checks/s)",
                flush=True,
            )
            (out_dir / "teacher_stats.json").write_text(json.dumps(st, indent=2) + "\n", encoding="utf-8")
        print(f"\nData v6 raw build complete in {(time.perf_counter() - t_start)/60.0:.2f} min.", flush=True)
        return 0

    if args.reuse_v4:
        src_dir = Path(args.reuse_v4)
        if want("migrate_v4"):
            migrate_and_scrub_v4_raw(src_dir, out_dir, univ, themes_map, teacher)
        if want("rank_themes_v5"):
            th_rows = gen_rank_themes(teacher, themes_map, rng, args.scale, base_per_theme=8)
            write_jsonl(out_dir / "rank_themes.jsonl", th_rows)
        if want("new_parts_v5"):
            np_rows = gen_new_parts_v5(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "new_parts_v5.jsonl", np_rows)
        if want("new_settings_v5"):
            ns_rows = gen_new_settings_v5(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "new_settings_v5.jsonl", ns_rows)
        if want("r5_contrasts"):
            rc_rows = gen_r5_contrasts_and_short_v5(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "r5_contrasts_v5.jsonl", rc_rows)
        print(f"\nData v5 raw build complete in {(time.perf_counter() - t_start)/60.0:.2f} min.", flush=True)
        return 0

    if args.reuse_v3:
        import shutil
        src_dir = Path(args.reuse_v3)
        for src_f in sorted(src_dir.iterdir()):
            if src_f.is_file() and src_f.name != "human_seed.jsonl":
                shutil.copy2(src_f, out_dir / src_f.name)

        # 1. Verified 10-trait `TRAITS` routing examples (~3,000–3,500)
        if want("traits_v4"):
            tr_rows = gen_traits_v4(teacher, seeds, rng, args.scale)
            write_jsonl(out_dir / "traits_v4.jsonl", tr_rows)

        # 2. Targeted contrasts: page-contents vs sidebar, posts vs personal/hobby lists
        if want("targeted_contrasts_v4"):
            tc_rows = gen_targeted_contrasts_v4(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "targeted_contrasts_v4.jsonl", tc_rows)

        # 3. Concise 3–7 word everyday directives across all 59 parts (in_catalog + loose_functional)
        if want("concise_everyday_v4"):
            ce_rows = gen_concise_everyday_v4(teacher, univ, seeds, rng, args.scale)
            write_jsonl(out_dir / "concise_everyday_v4.jsonl", ce_rows)

        # 4. Strict part-alignment verification of concise_everyday_v4, contrast cleanup & ornament balance top-up
        if want("polish_v4"):
            verify_and_polish_v4(teacher, univ, out_dir, rng)

        print(f"\nData v4 raw build complete in {(time.perf_counter() - t_start)/60.0:.2f} min.", flush=True)
        return 0

    if args.reuse_v2:
        import shutil
        src_dir = Path(args.reuse_v2)
        catalogs_reg: dict[str, dict[str, Any]] = json.loads((src_dir / "catalogs.json").read_text(encoding="utf-8"))
        # Copy all already-verified Data v2 raw files (except human_seed.jsonl, which was just rebuilt from 82 seeds!)
        for src_f in sorted(src_dir.iterdir()):
            if src_f.is_file() and src_f.name != "human_seed.jsonl":
                shutil.copy2(src_f, out_dir / src_f.name)

        # 1. Minimal-pair contrastive sibling examples (using expanded 82 human seeds)
        mp_rows = gen_minimal_pair_contrastive(teacher, univ, seeds, rng, args.scale)
        write_jsonl(out_dir / "in_catalog_minimal_pairs_v3.jsonl", mp_rows)

        # 2. Genuine split / unsettled sibling boundary pairs
        amb_rows = gen_sibling_ambiguous(teacher, univ, seeds, rng, args.scale)
        write_jsonl(out_dir / "ambiguous_siblings_v3.jsonl", amb_rows)

        # 3. High-recall setting-rich ask examples (keep ONLY rows where all targeted settings verified!)
        sr_rows = gen_setting_rich_ask(teacher, univ, seeds, rng, args.scale)
        sr_rows = verify_ask_settings(teacher, sr_rows, catalogs_reg, thresh=0.60)
        kept_sr: list[dict[str, Any]] = []
        for r in sr_rows:
            exp_s = r.pop("_expected_settings", {})
            exp_l = r.pop("_expected_look", {})
            if r["settings"] == exp_s and r["look"] == exp_l:
                kept_sr.append(r)
        print(f"  -> Setting-rich ask kept {len(kept_sr)}/{len(sr_rows)} fully-verified setting rows.", flush=True)
        write_jsonl(out_dir / "in_catalog_settings_v3.jsonl", kept_sr)

        # 4. Clean high-precision refine v3 (multi-setting, reverts, negations, setting+beyond)
        r3_rows = gen_clean_refine_v3(teacher, univ, seeds, rng, args.scale)
        r3_rows = verify_refine_rows(teacher, r3_rows, catalogs_reg, setting_thresh=0.60, beyond_thresh=0.50)
        write_jsonl(out_dir / "refine_v3.jsonl", r3_rows)

        print(f"\nData v3 raw build complete in {(time.perf_counter() - t_start)/60.0:.2f} min.", flush=True)
        return 0

    if args.reuse_raw:
        import shutil
        src_dir = Path(args.reuse_raw)
        catalogs_reg: dict[str, dict[str, Any]] = json.loads((src_dir / "catalogs.json").read_text(encoding="utf-8"))
        # Copy already-clean strata verbatim
        for fname in ("catalogs.json", "themes.json", "poetic_trap.jsonl", "ambiguous.jsonl", "rank_themes.jsonl", "functional_ood.jsonl"):
            if (src_dir / fname).exists():
                shutil.copy2(src_dir / fname, out_dir / fname)
        # Verify existing ask strata (strip unmentioned settings!)
        for fname in ("in_catalog.jsonl", "loose_functional.jsonl", "unseen_parts.jsonl"):
            src_p = src_dir / fname
            if src_p.exists():
                print(f"\n[Data v2] Verifying existing {fname}...", flush=True)
                rows = [json.loads(l) for l in src_p.read_text(encoding="utf-8").splitlines() if l.strip()]
                rows = verify_ask_settings(teacher, rows, catalogs_reg)
                write_jsonl(out_dir / fname, rows)
        # Verify existing refine stratum (drop contradictory/omitted rows!)
        ref_p = src_dir / "refine.jsonl"
        if ref_p.exists():
            print("\n[Data v2] Verifying existing refine.jsonl...", flush=True)
            rrows = [json.loads(l) for l in ref_p.read_text(encoding="utf-8").splitlines() if l.strip()]
            rrows = verify_refine_rows(teacher, rrows, catalogs_reg)
            write_jsonl(out_dir / "refine.jsonl", rrows)
        # Generate & verify fresh Round 2 strata
        c_rows = gen_contrastive_in_catalog(teacher, univ, rng, args.scale)
        c_rows = verify_ask_settings(teacher, c_rows, catalogs_reg)
        write_jsonl(out_dir / "in_catalog_contrastive.jsonl", c_rows)

        t_rows = gen_terse_functional_ood(teacher, univ, rng, args.scale)
        write_jsonl(out_dir / "functional_ood_terse.jsonl", t_rows)

        r2_rows = gen_clean_refine_v2(teacher, univ, rng, args.scale)
        r2_rows = verify_refine_rows(teacher, r2_rows, catalogs_reg)
        write_jsonl(out_dir / "refine_v2.jsonl", r2_rows)

        print(f"\nData v2 raw build complete in {(time.perf_counter() - t_start)/60.0:.2f} min.", flush=True)
        return 0

    catalogs_reg = {"universal": univ, "blog": blog}
    cat_reg_path = out_dir / "catalogs.json"
    if cat_reg_path.exists():
        catalogs_reg.update(json.loads(cat_reg_path.read_text(encoding="utf-8")))

    if want("in_catalog"):
        write_jsonl(out_dir / "in_catalog.jsonl", gen_in_catalog(teacher, univ, blog, seeds, rng, args.scale))
    if want("loose_functional"):
        write_jsonl(out_dir / "loose_functional.jsonl", gen_loose_functional(teacher, univ, seeds, rng, args.scale))
    if want("poetic_trap"):
        write_jsonl(out_dir / "poetic_trap.jsonl", gen_poetic_traps(teacher, univ, seeds, rng, args.scale))
    if want("functional_ood"):
        write_jsonl(out_dir / "functional_ood.jsonl", gen_functional_ood(teacher, univ, rng, args.scale))
    if want("ambiguous"):
        write_jsonl(out_dir / "ambiguous.jsonl", gen_ambiguous(teacher, univ, rng, args.scale))
    if want("refine"):
        write_jsonl(out_dir / "refine.jsonl", gen_refine(teacher, univ, seeds, rng, args.scale))
    if want("unseen_parts"):
        synth_cats, unseen_rows = gen_unseen_catalogs_and_data(teacher, univ, rng, args.scale)
        catalogs_reg.update(synth_cats)
        write_jsonl(out_dir / "unseen_parts.jsonl", unseen_rows)
    if want("rank_themes"):
        write_jsonl(out_dir / "rank_themes.jsonl", gen_rank_themes(teacher, themes_map, rng, args.scale))

    cat_reg_path.write_text(json.dumps(catalogs_reg, indent=2) + "\n", encoding="utf-8")
    (out_dir / "themes.json").write_text(json.dumps({"universal_themes": themes_map}, indent=2) + "\n", encoding="utf-8")

    print(f"\nAll done in {(time.perf_counter() - t_start)/60.0:.2f} min.", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

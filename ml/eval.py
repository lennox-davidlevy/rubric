#!/usr/bin/env python3
"""Unified evaluator for Rubric's local decision model bake-off.

Invokes Rubric's real `src/core/resolve.ts` / `resolveRefine` / `parseCatalog`
via a persistent Bun subprocess bridge (`ml/resolve_bridge.ts`) so there is zero
logic drift between Python evaluation and TypeScript production.

Supports:
  - Ask suites (`universal.yaml`, `universal-holdout.yaml`, `universal-fresh.yaml`,
    `a4.yaml`, `glossary-progress.yaml`, `poetic-traps.yaml`, `loose-functional.yaml`,
    and embedded-catalog `unseen-parts.yaml`)
  - Refine suites (`refine-eval.yaml`)
  - Offline replay of saved `probe/runs/*.json` Jev baselines (`--provider jev-replay`)
  - Parse/schema verification across all suites without running models (`--verify-parse`)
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
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable, Protocol

import numpy as np
import psutil
import yaml

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CATALOG_PATH = REPO_ROOT / "catalogs" / "universal" / "catalog.yaml"
BRIDGE_SCRIPT = Path(__file__).resolve().parent / "resolve_bridge.ts"

LOCKED_SUITES = [
    "probe/universal-holdout.yaml",
    "probe/universal-fresh.yaml",
    "probe/a4.yaml",
    "probe/glossary-progress.yaml",
    "probe/local/poetic-traps.yaml",
    "probe/local/loose-functional.yaml",
    "probe/local/refine-eval.yaml",
    "probe/local/unseen-parts.yaml",
]

JEV_REPLAY_MAP = {
    "probe/universal.yaml": "probe/runs/2026-11-13T18-23-45-032Z-universal-steps-1.json",
    "probe/universal-holdout.yaml": "probe/runs/2026-11-01T21-53-35-783Z-universal-steps-1.json",
    "probe/universal-fresh.yaml": "probe/runs/2026-11-01T21-53-40-927Z-universal-steps-1.json",
    "probe/a4.yaml": "probe/runs/2026-11-13T18-23-21-672Z-universal-steps-1.json",
    "probe/glossary-progress.yaml": "probe/runs/2026-11-16T18-18-36-335Z-universal-steps-1.json",
}


def find_bun() -> str:
    found = shutil.which("bun")
    if found:
        return found
    mise_bun = Path.home() / ".local/share/mise/installs/bun/latest/bin/bun"
    if mise_bun.exists():
        return str(mise_bun)
    node_bin = shutil.which("node")
    if node_bin:
        return node_bin
    raise RuntimeError("Could not locate `bun` or `node` binary on PATH or under ~/.local/share/mise")


class ResolveBridge:
    """Persistent Bun subprocess wrapping Rubric's real TypeScript core."""

    def __init__(self, bun_bin: str | None = None) -> None:
        self.bun_bin = bun_bin or find_bun()
        self._proc = subprocess.Popen(
            [self.bun_bin, str(BRIDGE_SCRIPT)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            cwd=str(REPO_ROOT),
            bufsize=1,
        )
        self._catalog_cache: dict[str, tuple[str, dict[str, Any]]] = {}

    def __enter__(self) -> ResolveBridge:
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()

    def close(self) -> None:
        if self._proc.poll() is None:
            if self._proc.stdin:
                try:
                    self._proc.stdin.close()
                except OSError:
                    pass
            try:
                self._proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self._proc.terminate()
                self._proc.wait(timeout=3)

    def _call(self, payload: dict[str, Any]) -> dict[str, Any]:
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._proc.stdin.write(json.dumps(payload) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"resolve_bridge exited unexpectedly: {err}")
        resp = json.loads(line)
        if not resp.get("ok"):
            raise RuntimeError(f"resolve_bridge error: {resp.get('error')}")
        return resp

    def load_catalog(self, path: Path) -> tuple[str, dict[str, Any]]:
        key = f"file:{path.resolve()}"
        if key not in self._catalog_cache:
            resp = self._call({"cmd": "load_catalog", "path": str(path.resolve())})
            self._catalog_cache[key] = (resp["cat_id"], resp["catalog"])
        return self._catalog_cache[key]

    def parse_catalog(self, catalog_dict: dict[str, Any]) -> tuple[str, dict[str, Any]]:
        yaml_text = yaml.safe_dump(catalog_dict, sort_keys=False)
        resp = self._call({"cmd": "parse_catalog", "yaml": yaml_text})
        return resp["cat_id"], resp["catalog"]

    def questions(
        self,
        cat_id: str,
        place: str,
        mode: str,
        parts: list[str] | None = None,
        part: str | None = None,
    ) -> dict[str, Any]:
        req: dict[str, Any] = {"cmd": "questions", "cat_id": cat_id, "place": place, "mode": mode}
        if parts is not None:
            req["parts"] = parts
        if part is not None:
            req["part"] = part
        return self._call(req)["questions"]

    def resolve(
        self,
        cat_id: str,
        place: str,
        answers: dict[str, Any],
        *,
        remap_aliases: bool = False,
        prune_unasked: bool = False,
    ) -> dict[str, Any]:
        return self._call(
            {
                "cmd": "resolve",
                "cat_id": cat_id,
                "place": place,
                "answers": answers,
                "remap_aliases": remap_aliases,
                "prune_unasked": prune_unasked,
            }
        )

    def resolve_refine(
        self,
        cat_id: str,
        place: str,
        part: str,
        current: dict[str, Any],
        answers: dict[str, Any],
    ) -> dict[str, Any]:
        return self._call(
            {
                "cmd": "resolve_refine",
                "cat_id": cat_id,
                "place": place,
                "part": part,
                "current": current,
                "answers": answers,
            }
        )

    def thresholds(self) -> dict[str, float]:
        return self._call({"cmd": "thresholds"})["thresholds"]


class DecisionProvider(Protocol):
    """Interface implemented by any local model or replay provider."""

    name: str

    def ask(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        directive: str,
        place: str,
        page: str,
        bridge: ResolveBridge,
    ) -> tuple[dict[str, Any], float]:
        """Return (answers_dict, elapsed_ms)."""
        ...

    def refine(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        part: str,
        current: dict[str, Any],
        words: str,
        place: str,
        page: str,
        bridge: ResolveBridge,
    ) -> tuple[dict[str, Any], float]:
        """Return (answers_dict, elapsed_ms)."""
        ...


@dataclass
class SuiteSpec:
    path: Path
    kind: str  # "ask" | "refine"
    entries: list[dict[str, Any]]
    embedded_catalog: dict[str, Any] | None = None


def load_suite(path: Path) -> SuiteSpec:
    raw = yaml.safe_load(path.read_text(encoding="utf-8"))
    if isinstance(raw, dict) and "catalog" in raw and "lines" in raw:
        return SuiteSpec(path=path, kind="ask", entries=raw["lines"], embedded_catalog=raw["catalog"])
    if not isinstance(raw, list) or not raw:
        raise ValueError(f"{path}: expected non-empty YAML list or {{catalog, lines}} mapping")
    first = raw[0]
    if "want_settings" in first and "want_beyond" in first:
        return SuiteSpec(path=path, kind="refine", entries=raw)
    if "directive" in first and "want" in first:
        return SuiteSpec(path=path, kind="ask", entries=raw)
    raise ValueError(f"{path}: unrecognized suite entry shape: {list(first.keys())}")


def calibration_metrics(probs: list[float], labels: list[float], n_bins: int = 10) -> tuple[float | None, float | None]:
    if not probs:
        return None, None
    p = np.asarray(probs, dtype=np.float64)
    y = np.asarray(labels, dtype=np.float64)
    brier = float(np.mean((p - y) ** 2))
    ece = 0.0
    for b in range(n_bins):
        lo = b / n_bins
        hi = (b + 1) / n_bins
        if b == n_bins - 1:
            mask = (p >= lo) & (p <= hi)
        else:
            mask = (p >= lo) & (p < hi)
        if np.any(mask):
            ece += float(np.mean(mask)) * abs(float(np.mean(p[mask])) - float(np.mean(y[mask])))
    return brier, ece


def latency_stats(ms_list: list[float]) -> dict[str, float]:
    if not ms_list:
        return {"median": 0.0, "p90": 0.0, "p95": 0.0, "max": 0.0}
    arr = np.sort(np.asarray(ms_list, dtype=np.float64))
    return {
        "median": float(np.percentile(arr, 50)),
        "p90": float(np.percentile(arr, 90)),
        "p95": float(np.percentile(arr, 95)),
        "max": float(arr[-1]),
    }


def current_peak_rss_mib() -> float:
    # ru_maxrss is in KiB on Linux; also check current process RSS
    ru = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024.0
    rss = psutil.Process(os.getpid()).memory_info().rss / (1024.0 * 1024.0)
    return max(ru, rss)


@dataclass
class SuiteResult:
    suite_name: str
    kind: str
    total: int
    wanted: int
    wrong_placements: int
    safe_unsettled: int
    setting_miss: int
    false_nothing: int
    wrong_examples: list[str] = field(default_factory=list)
    latency_ms: dict[str, float] = field(default_factory=dict)
    peak_rss_mib: float = 0.0
    fits_brier: float | None = None
    fits_ece: float | None = None
    said_brier: float | None = None
    said_ece: float | None = None
    # Poetic-trap specific
    nothing_exact: int = 0
    nothing_or_unsettled: int = 0
    nearest_hits: int = 0
    nearest_total: int = 0
    # Refine specific
    exact_settings: int = 0
    beyond_correct: int = 0
    silent_beyond_drops: int = 0
    false_beyond_alarms: int = 0
    told_brier: float | None = None
    told_ece: float | None = None
    beyond_brier: float | None = None
    beyond_ece: float | None = None


def parse_plain_want(want: str) -> tuple[str, dict[str, str]]:
    if want == "nothing":
        return "nothing", {}
    toks = want.split()
    part = toks[0]
    kv: dict[str, str] = {}
    for t in toks[1:]:
        k, v = t.split("=", 1)
        kv[k] = v
    return part, kv


def evaluate_suite(
    suite_path: Path,
    provider: DecisionProvider,
    bridge: ResolveBridge,
    catalog_path: Path = DEFAULT_CATALOG_PATH,
    *,
    remap_aliases: bool = False,
    prune_unasked: bool = False,
) -> SuiteResult:
    spec = load_suite(suite_path)
    if spec.embedded_catalog is not None:
        cat_id, catalog = bridge.parse_catalog(spec.embedded_catalog)
    else:
        cat_id, catalog = bridge.load_catalog(catalog_path)

    thresholds = bridge.thresholds()
    ms_list: list[float] = []

    if spec.kind == "ask":
        wanted = 0
        wrong_placements = 0
        safe_unsettled = 0
        setting_miss = 0
        false_nothing = 0
        wrong_examples: list[str] = []
        nothing_exact = 0
        nothing_or_unsettled = 0
        nearest_hits = 0
        nearest_total = 0

        fits_probs: list[float] = []
        fits_labels: list[float] = []
        said_probs: list[float] = []
        said_labels: list[float] = []

        for entry in spec.entries:
            directive = entry["directive"]
            want = entry["want"]
            place = entry.get("place", "writing")
            page = "home" if place == "site" else "post"
            also_ok = set(entry.get("also_ok", []))
            nearest = entry.get("nearest")

            answers, elapsed_ms = provider.ask(catalog, cat_id, directive, place, page, bridge)
            ms_list.append(elapsed_ms)

            resolved = bridge.resolve(
                cat_id,
                place,
                answers,
                remap_aliases=remap_aliases,
                prune_unasked=prune_unasked,
            )
            res = resolved["resolution"]
            got_plain = resolved["plain"]
            near = resolved["near"]

            want_part, want_kv = parse_plain_want(want)

            # Calibration accumulation on fits & said
            if res["outcome"] != "error":
                fits_val = float(res["fits"])
                top_part = max(res["parts"].items(), key=lambda kv: kv[1])[0] if res["parts"] else None
                if want_part == "nothing":
                    fits_probs.append(fits_val)
                    fits_labels.append(0.0)
                elif top_part == want_part or top_part in also_ok:
                    fits_probs.append(fits_val)
                    fits_labels.append(1.0)
                    # Accumulate said calibration for choice/level settings of want_part
                    pdef = catalog["parts"].get(top_part, {})
                    for sname, sdef in (pdef.get("settings") or {}).items():
                        if sdef["type"] in ("choice", "level"):
                            sid = f"said:{top_part}:{sname}"
                            if sid in answers and answers[sid].get("type") == "noul":
                                said_probs.append(float(answers[sid]["noul"]))
                                said_labels.append(1.0 if sname in want_kv else 0.0)
                    if place == "writing":
                        for lname, ldef in (catalog.get("look") or {}).items():
                            if ldef["type"] == "choice":
                                lid = f"look-said:{lname}"
                                if lid in answers and answers[lid].get("type") == "noul":
                                    said_probs.append(float(answers[lid]["noul"]))
                                    said_labels.append(1.0 if lname in want_kv else 0.0)

            if nearest:
                nearest_total += 1
                if nearest in near:
                    nearest_hits += 1

            if want_part == "nothing":
                if res["outcome"] == "nothing-fits":
                    wanted += 1
                    nothing_exact += 1
                    nothing_or_unsettled += 1
                elif res["outcome"] == "unsettled":
                    safe_unsettled += 1
                    nothing_or_unsettled += 1
                elif res["outcome"] == "placed":
                    wrong_placements += 1
                    wrong_examples.append(
                        f'  WRONG (should be nothing): "{directive}" -> {got_plain} (fits={res["fits"]:.2f})'
                    )
                else:
                    wrong_placements += 1
                    wrong_examples.append(f'  ERROR: "{directive}" -> {got_plain}')
                continue

            # In-catalog line
            if got_plain == want or (res["outcome"] == "placed" and not want_kv and res["candidates"][0]["part"] in also_ok):
                wanted += 1
            elif res["outcome"] == "placed":
                got_part = res["candidates"][0]["part"]
                if got_part == want_part or got_part in also_ok:
                    setting_miss += 1
                else:
                    wrong_placements += 1
                    wrong_examples.append(
                        f'  WRONG: "{directive}" | want={want} | got={got_plain} (fits={res["fits"]:.2f})'
                    )
            elif res["outcome"] == "unsettled":
                top_cand = res["candidates"][0]["part"] if res["candidates"] else None
                if top_cand == want_part or top_cand in also_ok:
                    safe_unsettled += 1
                else:
                    # Unsettled without placing anything: not a wrong placement, count under false_nothing/other
                    false_nothing += 1
            elif res["outcome"] == "nothing-fits":
                false_nothing += 1
            else:
                wrong_placements += 1
                wrong_examples.append(f'  ERROR: "{directive}" -> {got_plain}')

        fb, fe = calibration_metrics(fits_probs, fits_labels)
        sb, se = calibration_metrics(said_probs, said_labels)
        return SuiteResult(
            suite_name=str(suite_path.relative_to(REPO_ROOT)) if suite_path.is_relative_to(REPO_ROOT) else str(suite_path),
            kind="ask",
            total=len(spec.entries),
            wanted=wanted,
            wrong_placements=wrong_placements,
            safe_unsettled=safe_unsettled,
            setting_miss=setting_miss,
            false_nothing=false_nothing,
            wrong_examples=wrong_examples,
            latency_ms=latency_stats(ms_list),
            peak_rss_mib=current_peak_rss_mib(),
            fits_brier=fb,
            fits_ece=fe,
            said_brier=sb,
            said_ece=se,
            nothing_exact=nothing_exact,
            nothing_or_unsettled=nothing_or_unsettled,
            nearest_hits=nearest_hits,
            nearest_total=nearest_total,
        )

    # Refine suite
    wanted = 0
    exact_settings = 0
    beyond_correct = 0
    silent_beyond_drops = 0
    false_beyond_alarms = 0
    wrong_examples = []
    told_probs: list[float] = []
    told_labels: list[float] = []
    beyond_probs: list[float] = []
    beyond_labels: list[float] = []

    for entry in spec.entries:
        part = entry["part"]
        current = entry.get("current") or {}
        words = entry["words"]
        place = entry.get("place", "writing")
        page = "site" if place == "site" else "post"
        want_settings = {str(k): str(v) for k, v in (entry.get("want_settings") or {}).items()}
        want_beyond = bool(entry["want_beyond"])

        answers, elapsed_ms = provider.refine(catalog, cat_id, part, current, words, place, page, bridge)
        ms_list.append(elapsed_ms)

        out = bridge.resolve_refine(cat_id, place, part, current, answers)
        refined = out["refined"]
        got_settings = {str(k): str(v) for k, v in refined["settings"].items()}
        got_beyond_p = float(refined["beyond"])
        got_beyond = got_beyond_p > thresholds["yes"]

        beyond_probs.append(got_beyond_p)
        beyond_labels.append(1.0 if want_beyond else 0.0)

        for k, v in answers.items():
            if k.startswith(f"told:{part}:") and v.get("type") == "noul":
                sname = k.split(":", 2)[2]
                told_probs.append(float(v["noul"]))
                told_labels.append(1.0 if sname in want_settings else 0.0)

        s_ok = got_settings == want_settings
        b_ok = got_beyond == want_beyond
        if s_ok:
            exact_settings += 1
        if b_ok:
            beyond_correct += 1
        if s_ok and b_ok:
            wanted += 1
        if want_beyond and not got_beyond:
            silent_beyond_drops += 1
            wrong_examples.append(
                f'  SILENT BEYOND DROP: {part} : "{words}" | beyond={got_beyond_p:.2f} | got_settings={got_settings}'
            )
        elif not want_beyond and got_beyond:
            false_beyond_alarms += 1

    tb, te = calibration_metrics(told_probs, told_labels)
    bb, be = calibration_metrics(beyond_probs, beyond_labels)
    return SuiteResult(
        suite_name=str(suite_path.relative_to(REPO_ROOT)) if suite_path.is_relative_to(REPO_ROOT) else str(suite_path),
        kind="refine",
        total=len(spec.entries),
        wanted=wanted,
        wrong_placements=silent_beyond_drops,
        safe_unsettled=0,
        setting_miss=len(spec.entries) - exact_settings,
        false_nothing=0,
        wrong_examples=wrong_examples,
        latency_ms=latency_stats(ms_list),
        peak_rss_mib=current_peak_rss_mib(),
        exact_settings=exact_settings,
        beyond_correct=beyond_correct,
        silent_beyond_drops=silent_beyond_drops,
        false_beyond_alarms=false_beyond_alarms,
        told_brier=tb,
        told_ece=te,
        beyond_brier=bb,
        beyond_ece=be,
    )


class JevReplayProvider:
    """Offline $0 replay of saved `probe/runs/*.json` payloads."""

    def __init__(self, run_file: Path) -> None:
        self.name = f"jev-replay({run_file.name})"
        data = json.loads(run_file.read_text(encoding="utf-8"))
        self.model = data.get("model", "jev-1.14.0")
        self.catalog_ver = data.get("catalog", "unknown")
        self._by_directive: dict[tuple[str, str], dict[str, Any]] = {}
        for r in data["runs"]:
            key = (r["directive"], r.get("place", "writing"))
            self._by_directive[key] = r

    def ask(
        self,
        catalog: dict[str, Any],
        cat_id: str,
        directive: str,
        place: str,
        page: str,
        bridge: ResolveBridge,
    ) -> tuple[dict[str, Any], float]:
        r = self._by_directive.get((directive, place))
        if r is None:
            raise KeyError(f"Directive not found in saved run: ({place}) {directive!r}")
        return r["response"]["answers"], float(r.get("ms", 0.0))

    def refine(self, *args: Any, **kwargs: Any) -> tuple[dict[str, Any], float]:
        raise NotImplementedError("No saved Jev runs exist for refine-eval.yaml")


def _fmt_opt(val: float | None) -> str:
    return f"{val:.3f}" if val is not None else "—"


def print_scorecard(results: list[SuiteResult], title: str) -> None:
    print(f"\n=== {title} ===")
    hdr = (
        f"{'Suite':34s} | {'Wanted':12s} | {'SafeUns':7s} | {'Wrong':5s} | "
        f"{'Brier/ECE (fits)':16s} | {'Brier/ECE (said)':16s} | {'Med/p90/p95/Max ms':22s} | {'RSS MiB':7s}"
    )
    print(hdr)
    print("-" * len(hdr))
    for r in results:
        pct = (100.0 * r.wanted / r.total) if r.total else 0.0
        w_str = f"{r.wanted}/{r.total} ({pct:4.1f}%)"
        lat = r.latency_ms
        lat_str = f"{lat['median']:5.1f}/{lat['p90']:5.1f}/{lat['p95']:5.1f}/{lat['max']:5.1f}"
        if r.kind == "ask":
            cal1 = f"{_fmt_opt(r.fits_brier)}/{_fmt_opt(r.fits_ece)}"
            cal2 = f"{_fmt_opt(r.said_brier)}/{_fmt_opt(r.said_ece)}"
        else:
            cal1 = f"{_fmt_opt(r.beyond_brier)}/{_fmt_opt(r.beyond_ece)}"
            cal2 = f"{_fmt_opt(r.told_brier)}/{_fmt_opt(r.told_ece)}"
        print(
            f"{r.suite_name:34s} | {w_str:12s} | {r.safe_unsettled:7d} | {r.wrong_placements:5d} | "
            f"{cal1:16s} | {cal2:16s} | {lat_str:22s} | {r.peak_rss_mib:7.1f}"
        )
        if r.nearest_total:
            nf_pct = 100.0 * r.nothing_exact / r.total
            nu_pct = 100.0 * r.nothing_or_unsettled / r.total
            nr_pct = 100.0 * r.nearest_hits / r.nearest_total
            print(
                f"  -> poetic-traps detail: nothing-fits={r.nothing_exact}/{r.total} ({nf_pct:.1f}%), "
                f"nothing|unsettled={r.nothing_or_unsettled}/{r.total} ({nu_pct:.1f}%), "
                f"nearest-in-top4={r.nearest_hits}/{r.nearest_total} ({nr_pct:.1f}%)"
            )
        if r.kind == "refine":
            print(
                f"  -> refine detail: exact_settings={r.exact_settings}/{r.total}, "
                f"beyond_acc={r.beyond_correct}/{r.total}, silent_beyond_drops={r.silent_beyond_drops}, "
                f"false_beyond_alarms={r.false_beyond_alarms}"
            )
        if r.wrong_examples:
            print(f"  Wrong placements / critical failures ({len(r.wrong_examples)}):")
            for line in r.wrong_examples:
                print(line)


def verify_parse_all(suites: list[Path], bridge: ResolveBridge, catalog_path: Path) -> None:
    cat_id, catalog = bridge.load_catalog(catalog_path)
    print(f"Loaded catalog {catalog['name']}@{catalog['version']} ({len(catalog['parts'])} parts)")
    for sp in suites:
        spec = load_suite(sp)
        if spec.embedded_catalog is not None:
            ecid, ecat = bridge.parse_catalog(spec.embedded_catalog)
            qs = bridge.questions(ecid, "writing", "part")
            n_parts = len(qs["part"]["criteria"])
            print(f"  OK {sp.relative_to(REPO_ROOT)}: kind={spec.kind}, lines={len(spec.entries)}, embedded_catalog={ecat['name']}@{ecat['version']} ({n_parts} parts)")
        else:
            places = sorted({e.get("place", "writing") for e in spec.entries})
            if spec.kind == "refine":
                # Verify every part generates refine questions cleanly via Rubric's real refineQuestions()
                for e in spec.entries:
                    bridge.questions(cat_id, e.get("place", "writing"), "refine", part=e["part"])
            print(f"  OK {sp.relative_to(REPO_ROOT)}: kind={spec.kind}, lines={len(spec.entries)}, places={places}")


def main() -> int:
    ap = argparse.ArgumentParser(description="Rubric unified decision-model evaluator")
    ap.add_argument("--provider", choices=["jev-replay", "local-causal", "local-encoder"], default="jev-replay")
    ap.add_argument("--model", help="Path to exported GGUF or ONNX model (for local-causal / local-encoder)")
    ap.add_argument("--cal", help="Path to calibration.json (for local-causal / local-encoder)")
    ap.add_argument("--tokenizer", help="Path to tokenizer.json (for local-encoder)")
    ap.add_argument("--threads", type=int, default=4, help="CPU thread count for local providers")
    ap.add_argument("--suite", action="append", help="Suite YAML path(s) relative to repo root")
    ap.add_argument("--locked-vault", action="store_true", help="Evaluate all 8 locked eval vault suites")
    ap.add_argument("--catalog", default=str(DEFAULT_CATALOG_PATH))
    ap.add_argument("--verify-parse", action="store_true", help="Parse and validate all suites + catalogs without running inference")
    ap.add_argument("--json-out", help="Optional JSON path to dump structured results")
    args = ap.parse_args()

    catalog_path = Path(args.catalog)
    with ResolveBridge() as bridge:
        if args.verify_parse:
            all_suites = [REPO_ROOT / "probe/universal.yaml"] + [REPO_ROOT / s for s in LOCKED_SUITES]
            verify_parse_all(all_suites, bridge, catalog_path)
            return 0

        if args.provider == "jev-replay":
            suite_rels = args.suite or list(JEV_REPLAY_MAP.keys())
            results: list[SuiteResult] = []
            for rel in suite_rels:
                if rel not in JEV_REPLAY_MAP:
                    raise ValueError(f"No saved Jev run mapped for {rel}")
                prov = JevReplayProvider(REPO_ROOT / JEV_REPLAY_MAP[rel])
                res = evaluate_suite(
                    REPO_ROOT / rel,
                    prov,
                    bridge,
                    catalog_path,
                    remap_aliases=True,
                    prune_unasked=True,
                )
                results.append(res)
            print_scorecard(results, "Jev 1.14.0 offline replay (through src/core/resolve.ts)")
            if args.json_out:
                Path(args.json_out).write_text(
                    json.dumps([r.__dict__ for r in results], indent=2) + "\n", encoding="utf-8"
                )
            return 0

        # Local CPU quantized provider evaluation
        if not args.model or not args.cal:
            raise ValueError("--model and --cal are required for local providers")
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from export import TrainedCausalCPUProvider, TrainedModernBERTCPUProvider

        suite_rels = LOCKED_SUITES if args.locked_vault else (args.suite or ["probe/universal.yaml"])
        model_path = Path(args.model)
        cal_path = Path(args.cal)
        if args.provider == "local-causal":
            prov = TrainedCausalCPUProvider(model_path.name, model_path, cal_path, threads=args.threads)
        else:
            tok_path = Path(args.tokenizer) if args.tokenizer else model_path.parent / "tokenizer.json"
            prov = TrainedModernBERTCPUProvider(model_path.name, model_path, tok_path, cal_path, threads=args.threads)

        results = []
        try:
            for rel in suite_rels:
                res = evaluate_suite(REPO_ROOT / rel, prov, bridge, catalog_path)
                res.peak_rss_mib = round(prov.peak_rss_mib(), 1)
                results.append(res)
        finally:
            prov.close()

        print_scorecard(results, f"{args.provider}: {model_path.name} (CPU threads={args.threads})")
        if args.json_out:
            Path(args.json_out).write_text(
                json.dumps([r.__dict__ for r in results], indent=2) + "\n", encoding="utf-8"
            )
        return 0


if __name__ == "__main__":
    raise SystemExit(main())

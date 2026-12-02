// Tiny NDJSON bridge exposing Rubric's real catalog loader, question generators,
// and resolver (`resolve`, `resolveRefine`, `applyRefine`) to Python evaluation
// scripts (`ml/eval.py`, `ml/bench_physics.py`) so there is zero logic drift.
//
// Reads one JSON object per line from stdin, writes one JSON response per line.

import { createInterface } from "node:readline";
import {
  applyRefine,
  atPlace,
  detailQuestions,
  loadCatalog,
  lookQuestions,
  parseCatalog,
  partQuestion,
  refineQuestions,
  resolve,
  resolveRefine,
  THRESHOLDS,
  type Answers,
  type Catalog,
  type Place,
} from "../src/core/index.ts";

interface Loaded {
  full: Catalog;
  writing: Catalog;
  site: Catalog;
}

const catalogs = new Map<string, Loaded>();
let nextId = 1;

function registerCatalog(full: Catalog): string {
  const id = `cat_${nextId++}`;
  catalogs.set(id, {
    full,
    writing: atPlace(full, "writing"),
    site: atPlace(full, "site"),
  });
  return id;
}

function getPlaceCatalog(catId: string, place: Place): Catalog {
  const entry = catalogs.get(catId);
  if (!entry) throw new Error(`unknown catalog id: ${catId}`);
  return place === "site" ? entry.site : entry.writing;
}

function remapAnswers(raw: Record<string, any>, aliases: Record<string, string>): Answers {
  const out: Record<string, any> = {};
  for (const [k, v] of Object.entries(raw)) {
    if (k === "part" && v?.probabilities) {
      const probs: Record<string, number> = {};
      for (const [pk, pv] of Object.entries(v.probabilities)) {
        const mapped = aliases[pk] ?? pk;
        probs[mapped] = (probs[mapped] ?? 0) + (pv as number);
      }
      out[k] = { ...v, choice: aliases[v.choice] ?? v.choice, probabilities: probs };
      continue;
    }
    const segs = k.split(":");
    if (segs.length >= 2 && aliases[segs[1]!]) {
      segs[1] = aliases[segs[1]!]!;
      out[segs.join(":")] = v;
    } else {
      out[k] = v;
    }
  }
  return out as Answers;
}

// Used ONLY when replaying historical probe/runs/ snapshots captured on an
// older catalog version before newer settings (e.g. callout.icon, gallery.motion)
// were added. Never enabled for live/local model evaluation.
function pruneUnaskedSettings(cat: Catalog, answers: Answers): { aligned: Catalog; pruned: string[] } {
  const pruned: string[] = [];
  const parts: Catalog["parts"] = {};
  for (const [pname, p] of Object.entries(cat.parts)) {
    const settings: typeof p.settings = {};
    for (const [sname, s] of Object.entries(p.settings)) {
      if ((s.type === "choice" || s.type === "level") && !answers[`said:${pname}:${sname}`] && answers[`fits:${pname}`]) {
        pruned.push(`${pname}.${sname}`);
        continue;
      }
      if (s.type === "flag" && !answers[`setting:${pname}:${sname}`] && answers[`fits:${pname}`]) {
        pruned.push(`${pname}.${sname}`);
        continue;
      }
      settings[sname] = s;
    }
    parts[pname] = { ...p, settings };
  }
  return { aligned: { ...cat, parts }, pruned };
}

function nearParts(parts: Record<string, number>, cat: Catalog): string[] {
  return Object.entries(parts)
    .filter(([name, p]) => Object.hasOwn(cat.parts, name) && p >= THRESHOLDS.near)
    .sort((a, b) => b[1] - a[1])
    .slice(0, THRESHOLDS.nearMost)
    .map(([name]) => name);
}

async function handle(req: any): Promise<any> {
  switch (req.cmd) {
    case "load_catalog": {
      const full = await loadCatalog(req.path);
      const cat_id = registerCatalog(full);
      return { ok: true, cat_id, catalog: full };
    }
    case "parse_catalog": {
      const full = parseCatalog(req.yaml);
      const cat_id = registerCatalog(full);
      return { ok: true, cat_id, catalog: full };
    }
    case "questions": {
      const cat = getPlaceCatalog(req.cat_id, req.place ?? "writing");
      if (req.mode === "part") {
        return { ok: true, questions: partQuestion(cat) };
      }
      if (req.mode === "detail") {
        return { ok: true, questions: { ...detailQuestions(cat, req.parts ?? []), ...lookQuestions(cat) } };
      }
      if (req.mode === "refine") {
        return { ok: true, questions: refineQuestions(cat, req.part) };
      }
      throw new Error(`unknown questions mode: ${req.mode}`);
    }
    case "resolve": {
      const entry = catalogs.get(req.cat_id);
      if (!entry) throw new Error(`unknown catalog id: ${req.cat_id}`);
      const baseCat = getPlaceCatalog(req.cat_id, req.place ?? "writing");
      const answers = req.remap_aliases ? remapAnswers(req.answers, entry.full.aliases) : (req.answers as Answers);
      let cat = baseCat;
      let pruned: string[] = [];
      if (req.prune_unasked) {
        const out = pruneUnaskedSettings(baseCat, answers);
        cat = out.aligned;
        pruned = out.pruned;
      }
      const resolution = resolve(answers, cat);
      const plain =
        resolution.outcome === "placed"
          ? resolution.candidates[0]!.plain
          : resolution.outcome === "nothing-fits"
            ? "nothing"
            : resolution.outcome === "unsettled"
              ? `unsettled: ${resolution.candidates.map((c) => c.plain).join(" | ")}`
              : `ERROR ${resolution.message}`;
      const near = resolution.outcome === "error" ? [] : nearParts(resolution.parts, cat);
      return { ok: true, resolution, plain, near, pruned };
    }
    case "resolve_refine": {
      const cat = getPlaceCatalog(req.cat_id, req.place ?? "writing");
      const refined = resolveRefine(req.answers as Answers, cat, req.part);
      const currentSettings = Object.entries((req.current ?? {}) as Record<string, string>).map(([key, value]) => ({
        key,
        value: String(value),
      }));
      const applied = applyRefine({ part: req.part, settings: currentSettings }, refined, cat);
      return {
        ok: true,
        refined,
        applied: Object.fromEntries(applied.settings.map((s) => [s.key, s.value])),
      };
    }
    case "thresholds": {
      return { ok: true, thresholds: THRESHOLDS };
    }
    default:
      throw new Error(`unknown cmd: ${req.cmd}`);
  }
}

const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of rl) {
  const trimmed = line.trim();
  if (!trimmed) continue;
  try {
    const req = JSON.parse(trimmed);
    const res = await handle(req);
    process.stdout.write(JSON.stringify(res) + "\n");
  } catch (err) {
    process.stdout.write(JSON.stringify({ ok: false, error: (err as Error).message }) + "\n");
  }
}

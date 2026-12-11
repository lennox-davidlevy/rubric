// Zero-Python, CPU-only local decision engine for Rubric.
//
// Runs the quantized Qwen3-0.6B GGUF through Rubric's native C++ `llama_worker`
// (libllama.so, n_gpu_layers=0) using single-pass logit readout and copy-on-write
// prefix pinning (`llama_memory_seq_cp`), returning the exact Jev `Answers`
// contract so `src/core/questions.ts` and `src/core/resolve.ts` stay untouched.

import { existsSync, readFileSync } from "node:fs";
import { cpus } from "node:os";
import { dirname, join } from "node:path";
import {
  BEYOND, Cache, fitsId, MEDIA, lookId, lookSaidId, PART, saidId, settingId, THEME_CHOICE, THRESHOLDS, toldId, TRAITS,
  type Answer, type Answers, type Catalog, type PageKind, type Part, type Place, type Setting,
} from "./core/index.ts";

export const LOCAL_MODEL_ID = "rubric-local-qwen3-0.6b-v6";

// 62 alphanumeric ASCII symbols verified as single tokens in Qwen3's tokenizer (matches ml/prompts.py).
const OPTION_KEYS: readonly string[] = [
  ...Array.from({ length: 26 }, (_, i) => String.fromCharCode(65 + i)),
  ...Array.from({ length: 26 }, (_, i) => String.fromCharCode(97 + i)),
  ...Array.from({ length: 10 }, (_, i) => String(i)),
];

const YES_TOKEN = "Yes";
const NO_TOKEN = "No";

const REPO_ROOT = join(import.meta.dir, "..");
const DEFAULT_MODEL_PATH = join(
  REPO_ROOT, "ml", "artifacts", "exported", "qwen3-lora-v6", "qwen3-0.6b-lora-v6-Q5_K_M.gguf",
);
const DEFAULT_WORKER_PATH = join(REPO_ROOT, "ml", "artifacts", "llama_worker");

export interface LocalDeciderConfig {
  modelPath: string;
  calPath: string;
  workerPath: string;
  threads: number;
  url?: string;
  modelId: string;
}

export function isLocalDeciderEnabled(env: NodeJS.ProcessEnv = process.env): boolean {
  return (env.RUBRIC_DECIDER ?? "").trim().toLowerCase() === "local";
}

export type Decider = "jev" | "local";

// Switches this process between Jev and the local model, as RUBRIC_DECIDER
// does at start: what the app's Settings choose. Local stays off when its
// model, calibration or worker is missing. Gives what is in use.
export function setDecider(want: Decider, env: NodeJS.ProcessEnv = process.env): { decider: Decider; missing?: true } {
  if (want === "local" && !localDeciderAvailable(env)) {
    env.RUBRIC_DECIDER = "jev";
    Cache.useModel(undefined);
    return { decider: "jev", missing: true };
  }
  env.RUBRIC_DECIDER = want;
  Cache.useModel(want === "local" ? localDeciderConfig(env).modelId : undefined);
  return { decider: want };
}

// A process started with RUBRIC_DECIDER=local keeps the local model's
// answers apart from the start.
if (isLocalDeciderEnabled()) Cache.useModel(localDeciderConfig().modelId);

export function localDeciderConfig(env: NodeJS.ProcessEnv = process.env): LocalDeciderConfig {
  const modelPath = env.RUBRIC_LOCAL_MODEL?.trim() || DEFAULT_MODEL_PATH;
  const calPath = env.RUBRIC_LOCAL_CAL?.trim() || join(dirname(modelPath), "calibration.json");
  const workerPath = env.RUBRIC_LOCAL_WORKER?.trim() || DEFAULT_WORKER_PATH;
  const rawThreads = Number.parseInt(env.RUBRIC_LOCAL_THREADS ?? "", 10);
  const autoThreads = Math.min(8, Math.max(4, Math.floor(cpus().length / 2)));
  const threads = Number.isFinite(rawThreads) && rawThreads > 0 ? rawThreads : autoThreads;
  const url = env.RUBRIC_LOCAL_URL?.trim() || undefined;
  const modelId = env.RUBRIC_LOCAL_MODEL_ID?.trim() || LOCAL_MODEL_ID;
  return { modelPath, calPath, workerPath, threads, ...(url ? { url } : {}), modelId };
}

export function localDeciderAvailable(env: NodeJS.ProcessEnv = process.env): boolean {
  const cfg = localDeciderConfig(env);
  if (cfg.url) return true;
  return existsSync(cfg.modelPath) && existsSync(cfg.calPath) && existsSync(cfg.workerPath);
}

interface Calibration {
  temperatures: Record<string, number>;
  biases: Record<string, number>;
}

interface ReadoutSpec {
  qid: string;
  head: string;
  qtype: "noul" | "choice" | "score";
  optionNames: string[];
  optionKeys: string[];
}

interface CausalPrompt {
  prefixText: string;
  segments: { text: string; spec?: ReadoutSpec }[];
}

// ── Exact Round 5 prompt serialization (1:1 with ml/prompts.py) ─────────────

function trimDesc(s: string, maxChars: number): string {
  const clean = s.replace(/\s+/g, " ").trim();
  if (clean.length <= maxChars) return clean;
  const sub = clean.slice(0, maxChars);
  const sp = sub.lastIndexOf(" ");
  const cut = sp > 0 ? sub.slice(0, sp) : sub;
  return cut.replace(/[,;:-]+$/, "");
}

function askedSettings(partDef: Part): [string, Setting][] {
  return Object.entries(partDef.settings).filter(
    ([name, s]) => name !== MEDIA && (s.type === "choice" || s.type === "level" || s.type === "flag"),
  );
}

function askedLook(catalog: Catalog, place: Place): [string, Extract<Setting, { type: "choice" }>][] {
  if (place !== "writing") return [];
  return Object.entries(catalog.look).filter(
    (kv): kv is [string, Extract<Setting, { type: "choice" }>] => kv[1].type === "choice",
  );
}

function inferPlace(catalog: Catalog, page: PageKind): Place {
  if (page === "site") return "site";
  const nonDraft = Object.values(catalog.parts).filter((p) => p.origin !== "draft");
  if (nonDraft.length > 0 && nonDraft.every((p) => p.place === "site")) return "site";
  return "writing";
}

function compactSettingLine(
  sname: string,
  sdef: Setting,
  descChars = 36,
): { line: string; optionNames: string[]; optionKeys: string[] } {
  if (sdef.type === "flag") {
    const tDesc = trimDesc(sdef.true ?? `is ${sname}`, descChars);
    const fDesc = trimDesc(sdef.false ?? `not ${sname}`, descChars);
    return {
      line: `${sname}:Y=${tDesc}|N=${fDesc}\n`,
      optionNames: [YES_TOKEN, NO_TOKEN],
      optionKeys: [YES_TOKEN, NO_TOKEN],
    };
  }
  if (sdef.type !== "choice" && sdef.type !== "level") {
    throw new Error(`Unsupported setting type for prompt: ${sdef.type}`);
  }
  const vals = sdef.type === "choice" ? sdef.values : sdef.levels;
  const items = Object.entries(vals);
  const keys = OPTION_KEYS.slice(0, items.length);
  const partsStr = items
    .map(([v, desc], i) => `${keys[i]}:${v}${v === sdef.default ? "*" : ""}=${trimDesc(desc, descChars)}`)
    .join("|");
  return {
    line: `${sname}:${partsStr}\n`,
    optionNames: items.map(([v]) => v),
    optionKeys: [...keys],
  };
}

function buildPartPrefix(catalog: Catalog, place: Place): { prefixText: string; optionNames: string[]; optionKeys: string[]; fingerprint: string } {
  const placeParts = Object.entries(catalog.parts).filter(
    ([, p]) => p.place === place && p.origin !== "draft",
  );
  if (placeParts.length === 0) throw new Error(`Catalog ${catalog.name} has no ${place} parts`);
  if (placeParts.length > OPTION_KEYS.length) {
    throw new Error(`Catalog has ${placeParts.length} ${place} parts (> ${OPTION_KEYS.length} option keys)`);
  }
  const keys = OPTION_KEYS.slice(0, placeParts.length);
  const descChars = placeParts.length <= 24 ? 128 : 72;
  const lines = ["Parts:\n"];
  const fpBits = [
    "part",
    `${catalog.name}@${catalog.version}`,
    catalog.skin ? `${catalog.skin.name}@${catalog.skin.version}` : "",
    catalog.own ?? "",
    place,
  ];
  for (let i = 0; i < placeParts.length; i++) {
    const [pname, pdef] = placeParts[i]!;
    lines.push(`${keys[i]}:${pname}=${trimDesc(pdef.description, descChars)}\n`);
    fpBits.push(`${pname}:${pdef.description}`);
  }
  return {
    prefixText: lines.join(""),
    optionNames: placeParts.map(([n]) => n),
    optionKeys: [...keys],
    fingerprint: fpBits.join("|"),
  };
}

function buildLookPrefix(catalog: Catalog): {
  prefixText: string;
  lookMeta: [string, { optionNames: string[]; optionKeys: string[] }][];
  fingerprint: string;
} {
  const items = askedLook(catalog, "writing");
  const lines = ["Look(*=def):\n"];
  const lookMeta: [string, { optionNames: string[]; optionKeys: string[] }][] = [];
  const fpBits = ["look", `${catalog.name}@${catalog.version}`];
  for (const [lname, ldef] of items) {
    const fmt = compactSettingLine(lname, ldef, 36);
    lines.push(fmt.line);
    lookMeta.push([lname, { optionNames: fmt.optionNames, optionKeys: fmt.optionKeys }]);
    fpBits.push(fmt.line);
  }
  return { prefixText: lines.join(""), lookMeta, fingerprint: fpBits.join("|") };
}

function buildStep2Prompt(
  catalog: Catalog,
  partName: string,
  directive: string,
  place: Place,
  page: PageKind,
  includeLook: boolean,
): CausalPrompt {
  const partDef = catalog.parts[partName]!;
  const lookItems = includeLook ? askedLook(catalog, place) : [];
  const useLook = includeLook && lookItems.length > 0;
  let prefixText = "";
  let lookMeta: [string, { optionNames: string[]; optionKeys: string[] }][] = [];
  if (useLook) {
    const lp = buildLookPrefix(catalog);
    prefixText = lp.prefixText;
    lookMeta = lp.lookMeta;
  }

  const headerLines = [`\n${partName}:${trimDesc(partDef.description, 90)}\n`];
  const settingMeta: { sname: string; sdef: Setting; optionNames: string[]; optionKeys: string[] }[] = [];
  for (const [sname, sdef] of askedSettings(partDef)) {
    const fmt = compactSettingLine(sname, sdef, 36);
    headerLines.push(fmt.line);
    settingMeta.push({ sname, sdef, optionNames: fmt.optionNames, optionKeys: fmt.optionKeys });
  }
  headerLines.push(`${page}|${directive}\n|f?`);

  const segments: { text: string; spec?: ReadoutSpec }[] = [
    {
      text: headerLines.join(""),
      spec: {
        qid: fitsId(partName),
        head: "fits",
        qtype: "noul",
        optionNames: [YES_TOKEN, NO_TOKEN],
        optionKeys: [YES_TOKEN, NO_TOKEN],
      },
    },
  ];

  for (const { sname, sdef, optionNames, optionKeys } of settingMeta) {
    if (sdef.type === "flag") {
      segments.push({
        text: `|${sname}?`,
        spec: {
          qid: settingId(partName, sname),
          head: "flag",
          qtype: "noul",
          optionNames: [YES_TOKEN, NO_TOKEN],
          optionKeys: [YES_TOKEN, NO_TOKEN],
        },
      });
    } else {
      segments.push({
        text: `|${sname}?`,
        spec: {
          qid: saidId(partName, sname),
          head: "said",
          qtype: "noul",
          optionNames: [YES_TOKEN, NO_TOKEN],
          optionKeys: [YES_TOKEN, NO_TOKEN],
        },
      });
      segments.push({
        text: "=?",
        spec: {
          qid: settingId(partName, sname),
          head: "setting",
          qtype: sdef.type === "choice" ? "choice" : "score",
          optionNames,
          optionKeys,
        },
      });
    }
  }

  if (useLook) {
    for (const [lname, meta] of lookMeta) {
      segments.push({
        text: `|${lname}?`,
        spec: {
          qid: lookSaidId(lname),
          head: "said",
          qtype: "noul",
          optionNames: [YES_TOKEN, NO_TOKEN],
          optionKeys: [YES_TOKEN, NO_TOKEN],
        },
      });
      segments.push({
        text: "=?",
        spec: {
          qid: lookId(lname),
          head: "setting",
          qtype: "choice",
          optionNames: meta.optionNames,
          optionKeys: meta.optionKeys,
        },
      });
    }
  }

  return { prefixText, segments };
}

function buildRefinePrompt(
  catalog: Catalog,
  partName: string,
  words: string,
  place: Place,
  page: PageKind,
): CausalPrompt {
  const partDef = catalog.parts[partName]!;
  const lookItems = askedLook(catalog, place);
  const useLook = lookItems.length > 0;
  let prefixText = "";
  let lookMeta: [string, { optionNames: string[]; optionKeys: string[] }][] = [];
  if (useLook) {
    const lp = buildLookPrefix(catalog);
    prefixText = lp.prefixText;
    lookMeta = lp.lookMeta;
  }

  const lines = [`\nRef|${partName}:${trimDesc(partDef.description, 90)}\n`];
  const meta: { sname: string; sdef: Setting; optionNames: string[]; optionKeys: string[] }[] = [];
  for (const [sname, sdef] of askedSettings(partDef)) {
    const fmt = compactSettingLine(sname, sdef, 36);
    lines.push(fmt.line);
    meta.push({ sname, sdef, optionNames: fmt.optionNames, optionKeys: fmt.optionKeys });
  }
  lines.push(`${page}|${words}\n`);
  const prefixChunk = lines.join("");
  const segments: { text: string; spec?: ReadoutSpec }[] = [];

  for (let i = 0; i < meta.length; i++) {
    const { sname, sdef, optionNames, optionKeys } = meta[i]!;
    const lead = i === 0 ? prefixChunk : "";
    segments.push({
      text: `${lead}|${sname}?`,
      spec: {
        qid: toldId(partName, sname),
        head: "told",
        qtype: "noul",
        optionNames: [YES_TOKEN, NO_TOKEN],
        optionKeys: [YES_TOKEN, NO_TOKEN],
      },
    });
    if (sdef.type === "flag") {
      segments.push({
        text: "=?",
        spec: {
          qid: settingId(partName, sname),
          head: "flag",
          qtype: "noul",
          optionNames: [YES_TOKEN, NO_TOKEN],
          optionKeys: [YES_TOKEN, NO_TOKEN],
        },
      });
    } else {
      segments.push({
        text: "=?",
        spec: {
          qid: settingId(partName, sname),
          head: "setting",
          qtype: sdef.type === "choice" ? "choice" : "score",
          optionNames,
          optionKeys,
        },
      });
    }
  }

  if (useLook) {
    for (const [lname, lmeta] of lookMeta) {
      const lead = segments.length === 0 ? prefixChunk : "";
      segments.push({
        text: `${lead}|${lname}?`,
        spec: {
          qid: toldId(partName, lname),
          head: "told",
          qtype: "noul",
          optionNames: [YES_TOKEN, NO_TOKEN],
          optionKeys: [YES_TOKEN, NO_TOKEN],
        },
      });
      segments.push({
        text: "=?",
        spec: {
          qid: settingId(partName, lname),
          head: "setting",
          qtype: "choice",
          optionNames: lmeta.optionNames,
          optionKeys: lmeta.optionKeys,
        },
      });
    }
  }

  const lead = segments.length === 0 ? prefixChunk : "";
  segments.push({
    text: `${lead}|b?`,
    spec: {
      qid: BEYOND,
      head: "beyond",
      qtype: "noul",
      optionNames: [YES_TOKEN, NO_TOKEN],
      optionKeys: [YES_TOKEN, NO_TOKEN],
    },
  });
  return { prefixText, segments };
}

function buildThemePrefix(themes: { name: string; description: string }[]): {
  prefixText: string;
  optionNames: string[];
  optionKeys: string[];
  fingerprint: string;
} {
  if (themes.length === 0) throw new Error("No themes to rank");
  if (themes.length > OPTION_KEYS.length) {
    throw new Error(`Too many themes (${themes.length} > ${OPTION_KEYS.length})`);
  }
  const keys = OPTION_KEYS.slice(0, themes.length);
  const lines = ["Themes:\n"];
  const fpBits = ["theme"];
  for (let i = 0; i < themes.length; i++) {
    const t = themes[i]!;
    lines.push(`${keys[i]}:${t.name}=${trimDesc(t.description, 68)}\n`);
    fpBits.push(`${t.name}:${t.description}`);
  }
  return {
    prefixText: lines.join(""),
    optionNames: themes.map((t) => t.name),
    optionKeys: [...keys],
    fingerprint: fpBits.join("|"),
  };
}

// ── Math helpers matching ml/export.py bit-for-bit ──────────────────────────

function softmaxT(logits: readonly number[], temp = 1.0): number[] {
  const t = Math.max(temp, 1e-6);
  const scaled = logits.map((x) => x / t);
  let mx = -Infinity;
  for (const x of scaled) if (x > mx) mx = x;
  const ex = scaled.map((x) => Math.exp(x - mx));
  let sum = 0;
  for (const x of ex) sum += x;
  return ex.map((x) => x / sum);
}

function sigmoidTB(diff: number, temp = 1.0, bias = 0.0): number {
  const z = Math.max(-35, Math.min(35, (diff + bias) / Math.max(temp, 1e-6)));
  return 1 / (1 + Math.exp(-z));
}

// ── Native llama_worker process wrapper ─────────────────────────────────────

interface WorkerResponse {
  ok: boolean;
  error?: string;
  [k: string]: unknown;
}

class WorkerCrashError extends Error {}

export class LocalDecider {
  readonly config: LocalDeciderConfig;
  private cal: Calibration | undefined;
  private proc: ReturnType<typeof Bun.spawn> | undefined;
  private reader: { read(): Promise<{ done: boolean; value?: Uint8Array }> } | undefined;
  private decoder = new TextDecoder();
  private readBuf = "";
  private readyPromise: Promise<void> | undefined;
  private closing = false;
  private queue: Promise<unknown> = Promise.resolve();
  private tokCache = new Map<string, number[]>();
  private keyToId = new Map<string, number>();
  private yesId = -1;
  private noId = -1;

  // Pinned KV-cache prefix slots: slot 0 = active (catalog, place), slot 1 = active look, slot 2 = work, slot 3 = active themes
  private slot0Fp: string | undefined;
  private slot0Meta: { nTokens: number; optionNames: string[]; candIds: number[] } | undefined;
  private slot1Fp: string | undefined;
  private slot1Len = 0;
  private slot3Fp: string | undefined;
  private slot3Meta: { nTokens: number; optionNames: string[]; candIds: number[] } | undefined;

  constructor(config: LocalDeciderConfig = localDeciderConfig()) {
    this.config = config;
  }

  workerPid(): number | undefined {
    return this.proc?.pid;
  }

  private enqueue<T>(fn: () => Promise<T>): Promise<T> {
    const next = this.queue.then(fn, fn);
    this.queue = next.then(() => {}, () => {});
    return next;
  }

  private runQueued<T>(fn: () => Promise<T>): Promise<T> {
    return this.enqueue(async () => {
      try {
        return await fn();
      } catch (err) {
        if (err instanceof WorkerCrashError && !this.closing) {
          await this.forceKill();
          return await fn();
        }
        throw err;
      }
    });
  }

  private clearState(): void {
    this.proc = undefined;
    this.reader = undefined;
    this.readBuf = "";
    this.readyPromise = undefined;
    this.tokCache.clear();
    this.keyToId.clear();
    this.yesId = -1;
    this.noId = -1;
    this.slot0Fp = undefined;
    this.slot0Meta = undefined;
    this.slot1Fp = undefined;
    this.slot1Len = 0;
    this.slot3Fp = undefined;
    this.slot3Meta = undefined;
  }

  private async readLine(): Promise<string> {
    if (!this.reader) throw new WorkerCrashError("local decider worker stdout is not open");
    while (true) {
      const nl = this.readBuf.indexOf("\n");
      if (nl >= 0) {
        const line = this.readBuf.slice(0, nl).trim();
        this.readBuf = this.readBuf.slice(nl + 1);
        if (line.length > 0) return line;
        continue;
      }
      let chunk: { done: boolean; value?: Uint8Array };
      try {
        chunk = await this.reader.read();
      } catch (err) {
        throw new WorkerCrashError(`local decider worker stdout read failed: ${(err as Error).message}`);
      }
      if (chunk.done) throw new WorkerCrashError("local decider worker exited unexpectedly");
      this.readBuf += this.decoder.decode(chunk.value, { stream: true });
    }
  }

  private async send(payload: Record<string, unknown>): Promise<WorkerResponse> {
    if (!this.proc?.stdin || typeof this.proc.stdin === "number") {
      await this.forceKill();
      throw new WorkerCrashError("local decider worker stdin is not open");
    }
    let raw: string;
    try {
      this.proc.stdin.write(JSON.stringify(payload) + "\n");
      await this.proc.stdin.flush();
      raw = await this.readLine();
    } catch (err) {
      await this.forceKill();
      if (err instanceof WorkerCrashError) throw err;
      throw new WorkerCrashError(`local decider worker I/O failed: ${(err as Error).message}`);
    }
    const parsed = JSON.parse(raw) as WorkerResponse;
    if (!parsed.ok) {
      throw new Error(`local decider worker error: ${parsed.error ?? raw}`);
    }
    return parsed;
  }

  private async encode(text: string, addSpecial: boolean): Promise<number[]> {
    if (text.length <= 48) {
      const k = `${addSpecial ? "1" : "0"}:${text}`;
      const hit = this.tokCache.get(k);
      if (hit) return hit;
      const r = await this.send({ cmd: "tokenize", text, add_special: addSpecial });
      const toks = r.tokens as number[];
      this.tokCache.set(k, toks);
      return toks;
    }
    const r = await this.send({ cmd: "tokenize", text, add_special: addSpecial });
    return r.tokens as number[];
  }

  private async tok1(s: string): Promise<number> {
    const toks = await this.encode(s, false);
    if (toks.length !== 1) throw new Error(`Expected 1 token for ${JSON.stringify(s)}, got ${JSON.stringify(toks)}`);
    return toks[0]!;
  }

  private async ensureStarted(): Promise<void> {
    if (this.proc && this.proc.exitCode !== null) {
      this.clearState();
    }
    if (this.readyPromise) return this.readyPromise;
    this.readyPromise = (async () => {
      if (!existsSync(this.config.workerPath)) {
        throw new Error(`local decider worker not found at ${this.config.workerPath}`);
      }
      if (!existsSync(this.config.modelPath)) {
        throw new Error(`local decider model not found at ${this.config.modelPath}`);
      }
      if (!existsSync(this.config.calPath)) {
        throw new Error(`local decider calibration not found at ${this.config.calPath}`);
      }
      this.cal = JSON.parse(readFileSync(this.config.calPath, "utf8")) as Calibration;

      const env: Record<string, string> = {};
      for (const [k, v] of Object.entries(process.env)) {
        if (v !== undefined) env[k] = v;
      }
      env.CUDA_VISIBLE_DEVICES = "";
      env.OMP_NUM_THREADS = String(this.config.threads);
      env.OPENBLAS_NUM_THREADS = String(this.config.threads);
      env.MKL_NUM_THREADS = String(this.config.threads);
      env.NUMEXPR_NUM_THREADS = String(this.config.threads);

      // n_ctx=3072, n_seq_max=4 keeps peak RSS ~858 MiB (<= 900 MiB) while pinning writing (~800t), look (~132t), and themes (~1472t) simultaneously without eviction.
      const proc = Bun.spawn(
        [this.config.workerPath, this.config.modelPath, String(this.config.threads), "3072", "4"],
        { stdin: "pipe", stdout: "pipe", stderr: "ignore", env },
      );
      this.proc = proc;
      this.reader = proc.stdout.getReader();
      this.readBuf = "";
      void proc.exited.then(() => {
        if (this.proc === proc) this.clearState();
      });

      const readyRaw = await this.readLine();
      const ready = JSON.parse(readyRaw) as WorkerResponse;
      if (!ready.ok) throw new Error(`local decider failed to initialize: ${ready.error ?? readyRaw}`);

      for (const k of OPTION_KEYS) {
        this.keyToId.set(k, await this.tok1(k));
      }
      this.yesId = await this.tok1(YES_TOKEN);
      this.noId = await this.tok1(NO_TOKEN);
    })().catch(async (err) => {
      await this.forceKill();
      throw err;
    });
    return this.readyPromise;
  }

  private async ensurePartPrefix(catalog: Catalog, place: Place): Promise<{ nTokens: number; optionNames: string[]; candIds: number[] }> {
    const info = buildPartPrefix(catalog, place);
    if (this.slot0Fp === info.fingerprint && this.slot0Meta) return this.slot0Meta;
    const toks = await this.encode(info.prefixText, true);
    await this.send({ cmd: "pin_prefix", slot: 0, tokens: toks });
    const candIds = info.optionKeys.map((k) => this.keyToId.get(k)!);
    this.slot0Fp = info.fingerprint;
    this.slot0Meta = { nTokens: toks.length, optionNames: info.optionNames, candIds };
    return this.slot0Meta;
  }

  private async ensureLookPrefix(catalog: Catalog): Promise<number> {
    const info = buildLookPrefix(catalog);
    if (this.slot1Fp === info.fingerprint && this.slot1Len > 0) return this.slot1Len;
    const toks = await this.encode(info.prefixText, true);
    await this.send({ cmd: "pin_prefix", slot: 1, tokens: toks });
    this.slot1Fp = info.fingerprint;
    this.slot1Len = toks.length;
    return this.slot1Len;
  }

  private async ensureThemePrefix(themes: { name: string; description: string }[]): Promise<{ nTokens: number; optionNames: string[]; candIds: number[] }> {
    const info = buildThemePrefix(themes);
    if (this.slot3Fp === info.fingerprint && this.slot3Meta) return this.slot3Meta;
    const toks = await this.encode(info.prefixText, true);
    await this.send({ cmd: "pin_prefix", slot: 3, tokens: toks });
    const candIds = info.optionKeys.map((k) => this.keyToId.get(k)!);
    this.slot3Fp = info.fingerprint;
    this.slot3Meta = { nTokens: toks.length, optionNames: info.optionNames, candIds };
    return this.slot3Meta;
  }

  private async runMulti(
    prompt: CausalPrompt,
    prefixSlot: number,
    prefixLen: number,
  ): Promise<{ logitsList: number[][]; specs: ReadoutSpec[]; ms: number }> {
    const suffixIds: number[] = [];
    const readoutPositions: number[] = [];
    const specs: ReadoutSpec[] = [];
    let firstSeg = prefixSlot < 0;

    for (const seg of prompt.segments) {
      if (!seg.text) continue;
      const toks = await this.encode(seg.text, firstSeg);
      firstSeg = false;
      for (const id of toks) suffixIds.push(id);
      if (seg.spec) {
        readoutPositions.push(suffixIds.length - 1);
        specs.push(seg.spec);
      }
    }

    const candUnion: number[] = [];
    const candIdx = new Map<number, number>();
    for (const sp of specs) {
      const ids = sp.qtype === "noul" ? [this.yesId, this.noId] : sp.optionKeys.map((k) => this.keyToId.get(k)!);
      for (const tid of ids) {
        if (!candIdx.has(tid)) {
          candIdx.set(tid, candUnion.length);
          candUnion.push(tid);
        }
      }
    }

    const r = await this.send({
      cmd: "score_single_pass_multi",
      work_slot: 2,
      prefix_slot: prefixSlot,
      prefix_len: prefixLen,
      tokens: suffixIds,
      readout_positions: readoutPositions,
      candidate_ids: candUnion,
    });
    const rawRows = r.logits_list as number[][];
    const logitsList: number[][] = specs.map((sp, i) => {
      const row = rawRows[i]!;
      const ids = sp.qtype === "noul" ? [this.yesId, this.noId] : sp.optionKeys.map((k) => this.keyToId.get(k)!);
      return ids.map((tid) => row[candIdx.get(tid)!]!);
    });
    return { logitsList, specs, ms: Number(r.ms) };
  }

  private decodeReadouts(logitsList: number[][], specs: ReadoutSpec[]): Record<string, Answer> {
    const temps = this.cal?.temperatures ?? {};
    const biases = this.cal?.biases ?? {};
    const answers: Record<string, Answer> = {};
    for (let i = 0; i < specs.length; i++) {
      const sp = specs[i]!;
      const ls = logitsList[i]!;
      const t = temps[sp.head] ?? 1.0;
      const b = biases[sp.head] ?? 0.0;
      if (sp.qtype === "noul") {
        answers[sp.qid] = { type: "noul", noul: sigmoidTB(ls[0]! - ls[1]!, t, b) };
      } else if (sp.qtype === "choice") {
        const ps = softmaxT(ls, t);
        let bi = 0;
        for (let j = 1; j < ps.length; j++) if (ps[j]! > ps[bi]!) bi = j;
        const probs: Record<string, number> = {};
        for (let j = 0; j < sp.optionNames.length; j++) probs[sp.optionNames[j]!] = ps[j]!;
        answers[sp.qid] = {
          type: "choice",
          choice: sp.optionNames[bi]!,
          confidence: ps[bi]!,
          probabilities: probs,
        };
      } else {
        const ps = softmaxT(ls, t);
        let score = 0;
        let maxP = 0;
        const probs: Record<string, number> = {};
        const legend: Record<string, string> = {};
        for (let j = 0; j < ps.length; j++) {
          score += j * ps[j]!;
          if (ps[j]! > maxP) maxP = ps[j]!;
          probs[String(j)] = ps[j]!;
          legend[String(j)] = sp.optionNames[j]!;
        }
        answers[sp.qid] = { type: "score", score, confidence: maxP, probabilities: probs, legend } as unknown as Answer;
      }
    }
    return answers;
  }

  async warm(catalog?: Catalog): Promise<void> {
    return this.runQueued(async () => {
      await this.ensureStarted();
      if (catalog) {
        const place = inferPlace(catalog, "post");
        await this.ensurePartPrefix(catalog, place);
        if (place === "writing" && askedLook(catalog, "writing").length > 0) {
          await this.ensureLookPrefix(catalog);
        }
      }
    });
  }

  async ask(
    catalog: Catalog,
    directive: string,
    page: PageKind,
  ): Promise<{
    answers: Answers;
    step1Answers: Answers;
    step2Answers: Answers;
    model: string;
    ms: number;
    step1Ms: number;
    step2Ms: number;
  }> {
    return this.runQueued(async () => {
      const started = performance.now();
      await this.ensureStarted();
      const place = inferPlace(catalog, page);
      const pin = await this.ensurePartPrefix(catalog, place);

      const t1 = performance.now();
      const sufToks = await this.encode(`\n${page}|${directive}\nPart?`, false);
      const r1 = await this.send({
        cmd: "score_suffix",
        prefix_slot: 0,
        prefix_len: pin.nTokens,
        work_slot: 2,
        tokens: sufToks,
        candidate_ids: pin.candIds,
      });
      const step1Ms = performance.now() - t1;

      const ps = softmaxT(r1.logits as number[], this.cal?.temperatures.part ?? 1.0);
      const partProbs: Record<string, number> = {};
      for (let i = 0; i < pin.optionNames.length; i++) partProbs[pin.optionNames[i]!] = ps[i]!;
      const ranked = Object.entries(partProbs).sort((a, b) => b[1] - a[1]);
      const [top1, top1P] = ranked[0]!;
      const top2 = ranked[1]?.[0];
      const top2P = ranked[1]?.[1] ?? 0;

      const step1Answers: Record<string, Answer> = {
        [PART]: { type: "choice", choice: top1, confidence: top1P, probabilities: partProbs },
      };

      const useLook = place === "writing" && askedLook(catalog, place).length > 0;
      const lookLen = useLook ? await this.ensureLookPrefix(catalog) : 0;

      const t2 = performance.now();
      const pr2 = buildStep2Prompt(catalog, top1, directive, place, page, useLook);
      const res2 = await this.runMulti(pr2, useLook ? 1 : -1, useLook ? lookLen : 0);
      const step2Answers: Record<string, Answer> = this.decodeReadouts(res2.logitsList, res2.specs);

      // Exact resolve.ts runner-up skip: only run Step 2 for runnerUp if resolve() will expose candidates[1]
      const fits1 = (step2Answers[fitsId(top1)] as { noul: number }).noul;
      const sure = top1P >= THRESHOLDS.sure && Object.keys(catalog.parts).length >= THRESHOLDS.sureFrom;
      const placed = (fits1 > THRESHOLDS.yes && top1P >= THRESHOLDS.majority) || (sure && fits1 >= THRESHOLDS.fitsWhenSure);
      const needRunner = top2 !== undefined && fits1 >= THRESHOLDS.no && (top2P >= THRESHOLDS.close || !placed);

      if (needRunner && top2 !== undefined) {
        // Reuse already-pinned Look prefix (slot 1) without duplicating look readouts so writing fits stays in-distribution
        const pr2b = buildStep2Prompt(catalog, top2, directive, place, page, false);
        const res2b = await this.runMulti(pr2b, useLook ? 1 : -1, useLook ? lookLen : 0);
        Object.assign(step2Answers, this.decodeReadouts(res2b.logitsList, res2b.specs));
      } else if (top2 !== undefined) {
        // Minimal default stubs so resolve.ts candidate(runnerUp) does not throw when discarded
        step2Answers[fitsId(top2)] = { type: "noul", noul: 0.0 };
        for (const [sn, sd] of askedSettings(catalog.parts[top2]!)) {
          if (sd.type === "flag") {
            step2Answers[settingId(top2, sn)] = { type: "noul", noul: sd.default ? 1.0 : 0.0 };
          } else if (sd.type === "choice") {
            step2Answers[saidId(top2, sn)] = { type: "noul", noul: 0.0 };
            const probs: Record<string, number> = {};
            for (const k of Object.keys(sd.values)) probs[k] = k === sd.default ? 1.0 : 0.0;
            step2Answers[settingId(top2, sn)] = { type: "choice", choice: sd.default, confidence: 1.0, probabilities: probs };
          } else if (sd.type === "level") {
            step2Answers[saidId(top2, sn)] = { type: "noul", noul: 0.0 };
            const keys = Object.keys(sd.levels);
            const di = keys.indexOf(sd.default);
            const probs: Record<string, number> = {};
            const legend: Record<string, string> = {};
            for (let j = 0; j < keys.length; j++) {
              probs[String(j)] = j === di ? 1.0 : 0.0;
              legend[String(j)] = keys[j]!;
            }
            step2Answers[settingId(top2, sn)] = { type: "score", score: di, confidence: 1.0, probabilities: probs, legend } as unknown as Answer;
          }
        }
      }
      const step2Ms = performance.now() - t2;

      return {
        answers: { ...step1Answers, ...step2Answers },
        step1Answers,
        step2Answers,
        model: this.config.modelId,
        ms: performance.now() - started,
        step1Ms,
        step2Ms,
      };
    });
  }

  async refine(
    catalog: Catalog,
    part: string,
    words: string,
    page: PageKind,
  ): Promise<{ answers: Answers; model: string; ms: number }> {
    return this.runQueued(async () => {
      const started = performance.now();
      await this.ensureStarted();
      const partDef = catalog.parts[part];
      if (!partDef) throw new Error(`Unknown part ${part} in catalog ${catalog.name}`);
      const place = partDef.place;
      const useLook = place === "writing" && askedLook(catalog, place).length > 0;
      const lookLen = useLook ? await this.ensureLookPrefix(catalog) : 0;

      const pr = buildRefinePrompt(catalog, part, words, place, page);
      const res = await this.runMulti(pr, useLook ? 1 : -1, useLook ? lookLen : 0);
      const answers = this.decodeReadouts(res.logitsList, res.specs);
      return { answers, model: this.config.modelId, ms: performance.now() - started };
    });
  }

  async rankThemes(
    themes: { name: string; description: string }[],
    words: string,
  ): Promise<{ order: Record<string, number>; answers: Answers; model: string; ms: number }> {
    return this.runQueued(async () => {
      const started = performance.now();
      await this.ensureStarted();
      const pin = await this.ensureThemePrefix(themes);
      const sufToks = await this.encode(`\n${words}\nTheme?`, false);
      const r = await this.send({
        cmd: "score_suffix",
        prefix_slot: 3,
        prefix_len: pin.nTokens,
        work_slot: 2,
        tokens: sufToks,
        candidate_ids: pin.candIds,
      });
      const ps = softmaxT(r.logits as number[], this.cal?.temperatures.theme ?? 1.0);
      const order: Record<string, number> = {};
      let bi = 0;
      for (let i = 0; i < pin.optionNames.length; i++) {
        order[pin.optionNames[i]!] = ps[i]!;
        if (ps[i]! > ps[bi]!) bi = i;
      }
      const answers: Answers = {
        [THEME_CHOICE]: {
          type: "choice",
          choice: pin.optionNames[bi]!,
          confidence: ps[bi]!,
          probabilities: order,
        },
      };
      return { order, answers, model: this.config.modelId, ms: performance.now() - started };
    });
  }

  async traits(words: string): Promise<{ traits: Record<string, number>; answers: Answers; model: string; ms: number }> {
    return this.runQueued(async () => {
      const started = performance.now();
      await this.ensureStarted();
      const entries = Object.entries(TRAITS);
      const lines = [`Request:${words}\n`];
      const segments: { text: string; spec?: ReadoutSpec }[] = [];
      for (let i = 0; i < entries.length; i++) {
        const [id, desc] = entries[i]!;
        const lead = i === 0 ? lines.join("") : "";
        const cleanDesc = trimDesc(desc, 128).replace(/\?+$/, "");
        segments.push({
          text: `${lead}|${id}:${cleanDesc}?`,
          spec: {
            qid: id,
            head: "traits",
            qtype: "noul",
            optionNames: [YES_TOKEN, NO_TOKEN],
            optionKeys: [YES_TOKEN, NO_TOKEN],
          },
        });
      }
      const res = await this.runMulti({ prefixText: "", segments }, -1, 0);
      const answers = this.decodeReadouts(res.logitsList, res.specs);
      const out: Record<string, number> = {};
      for (const [id] of entries) {
        const v = (answers[id] as { noul: number }).noul;
        out[id] = Math.round(v * 100) / 100;
      }
      return { traits: out, answers, model: this.config.modelId, ms: performance.now() - started };
    });
  }

  async peakRssMib(): Promise<number> {
    return this.runQueued(async () => {
      await this.ensureStarted();
      const r = await this.send({ cmd: "rss" });
      return Number(r.peak_rss_mib ?? 0);
    });
  }

  private async forceKill(): Promise<void> {
    const p = this.proc;
    this.clearState();
    if (p) {
      try { p.kill(); } catch {}
      try { await p.exited; } catch {}
    }
  }

  killSync(): void {
    const p = this.proc;
    this.clearState();
    if (p) {
      try { p.kill(); } catch {}
    }
  }

  async close(): Promise<void> {
    if (!this.proc) return;
    this.closing = true;
    try {
      let finishedGracefully = false;
      const queuedQuit = this.enqueue(async () => {
        const p = this.proc;
        if (!p) {
          finishedGracefully = true;
          return;
        }
        try {
          await this.send({ cmd: "quit" });
          await Promise.race([p.exited, new Promise((r) => setTimeout(r, 1500))]);
        } catch {}
        await this.forceKill();
        finishedGracefully = true;
      });
      await Promise.race([queuedQuit, new Promise((r) => setTimeout(r, 2000))]);
      if (!finishedGracefully) {
        // Active request was wedged past the shutdown budget; kill directly to unblock it.
        await this.forceKill();
      }
    } finally {
      this.closing = false;
    }
  }
}

// ── Shared process-wide singleton for src/jev.ts ────────────────────────────

let active: { key: string; decider: LocalDecider } | undefined;
let hooksRegistered = false;

function registerExitHooks(): void {
  if (hooksRegistered) return;
  hooksRegistered = true;
  // Match src/server/site-process.ts: let the host process own SIGINT/SIGTERM
  // (e.g. src/cli.ts async site.stop()), and only kill the child synchronously on exit.
  process.on("exit", () => {
    if (active) {
      active.decider.killSync();
      active = undefined;
    }
  });
}

export function getLocalDecider(env: NodeJS.ProcessEnv = process.env): LocalDecider {
  const cfg = localDeciderConfig(env);
  const key = `${cfg.workerPath}|${cfg.modelPath}|${cfg.calPath}|${cfg.threads}|${cfg.modelId}`;
  if (active && active.key === key) return active.decider;
  if (active) {
    void active.decider.close();
    active = undefined;
  }
  registerExitHooks();
  const decider = new LocalDecider(cfg);
  active = { key, decider };
  return decider;
}

export async function closeLocalDecider(): Promise<void> {
  if (!active) return;
  const d = active.decider;
  active = undefined;
  await d.close();
}

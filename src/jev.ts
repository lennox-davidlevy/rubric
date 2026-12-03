// The one place Rubric talks to Jev. A failed call, or answers the resolver
// cannot read, is an "error" resolution, never "no" or "nothing fits".
//
// This is a plain fetch to the HTTP API rather than the TypeSafe SDK: the
// SDK 0.7.0 reads response bodies in a way Bun does not support ("Body already
// used"), and the writing path wants one fast attempt, not retries. The SDK's
// types are still used for the questions and answers.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import {
  buildQuestions, buildState, detailQuestions, SHOWN, shownQuestion, THEME_CHOICE, themeQuestion, traitQuestions, TRAITS, lookQuestions, MODEL, PART, partQuestion, refineQuestions, refineState, resolve, resolveRefine,
  type Answers, type Catalog, type JevErrorKind, type PageKind, type Question, type Refined, type Resolution,
} from "./core/index.ts";
import { getLocalDecider, isLocalDeciderEnabled, localDeciderConfig } from "./local-decider.ts";

const ENDPOINT = "https://api.typesafe.ai/v1/systemone";
const MODELS_ENDPOINT = "https://api.typesafe.ai/v1/models";
const TIMEOUT_MS = 10_000;

export type KeyCheck =
  | { status: "ok" }
  | { status: "refused" }
  | { status: "unreachable"; message: string };

// Checks a Jev key against GET /v1/models: proves the key against the same auth layer
// without running inference (HTTP 200 -> ok, 401/403 -> refused, anything else -> unreachable).
export async function checkKey(key: string): Promise<KeyCheck> {
  const trimmed = key.trim();
  if (!trimmed) return { status: "refused" };
  let res: Response;
  try {
    res = await fetch(MODELS_ENDPOINT, {
      method: "GET",
      headers: { authorization: `Bearer ${trimmed}` },
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (err) {
    return { status: "unreachable", message: (err as Error).message };
  }
  // Drain the body so Bun can reuse the connection cleanly.
  const text = await res.text().catch(() => "");
  if (res.ok) return { status: "ok" };
  if (res.status === 401 || res.status === 403) return { status: "refused" };
  return { status: "unreachable", message: `HTTP ${res.status}${text ? ` ${text.slice(0, 120)}` : ""}` };
}

// Where the app keeps a Jev key written in Settings: `$XDG_CONFIG_HOME/rubric/jev.key`
// (or `~/.config/rubric/jev.key`).
export function jevKeyPath(env: NodeJS.ProcessEnv = process.env): string | undefined {
  const xdg = env.XDG_CONFIG_HOME?.trim();
  const base = xdg || (env.HOME ? join(env.HOME, ".config") : undefined);
  return base ? join(base, "rubric", "jev.key") : undefined;
}

// The Jev key for a request: `TYPESAFE_API_KEY` from the environment first, as before,
// otherwise the app's key file, read fresh so a change in Settings takes effect at once.
export function resolveJevKey(env: NodeJS.ProcessEnv = process.env): string | undefined {
  const fromEnv = env.TYPESAFE_API_KEY?.trim();
  if (fromEnv) return fromEnv;
  const path = jevKeyPath(env);
  if (!path) return undefined;
  try {
    const fromFile = readFileSync(path, "utf8").trim();
    return fromFile || undefined;
  } catch {
    return undefined;
  }
}

// Where the key a request would use comes from, never the key: the environment (which for a
// server run from the repo includes .env) before the app's file. Settings shows this.
export function jevKeySource(env: NodeJS.ProcessEnv = process.env): "environment" | "file" | "none" {
  if (env.TYPESAFE_API_KEY?.trim()) return "environment";
  return resolveJevKey(env) ? "file" : "none";
}

type Request = { model: string; state: unknown; questions: Record<string, Question>; assets?: Record<string, { type: "image"; format: "png"; data_base64: string }> };

export interface Asked {
  resolution: Resolution;
  // Kept so any result can be rerun and inspected. In two steps, the second
  // request and response are `then`.
  request: Request;
  response?: unknown;
  then?: { request: Request; response?: unknown; ms: number };
  model?: string;
  ms: number;
}

type Called =
  | { ok: true; answers: Answers; model: string; body: unknown; ms: number }
  | { ok: false; message: string; kind: JevErrorKind; body?: unknown; ms: number };

// When Rubric last spoke to Jev's host. A connection left idle is closed,
// and opening one again costs about 130 ms on the next call.
let lastUsed = 0;

// Opens the connection to Jev's host ahead of a call, so the first call after
// a while isn't the slow one: about 230 ms for a fresh connection, 100 ms for
// one already open. It sends no key and asks no question, so it is never a
// call to Jev, and it is skipped while the connection is likely still open.
export function warm(): void {
  if (isLocalDeciderEnabled()) {
    const cfg = localDeciderConfig();
    if (!cfg.url) void getLocalDecider().warm().catch(() => {});
    return;
  }
  if (Date.now() - lastUsed < 20_000) return;
  lastUsed = Date.now();
  void fetch(new URL("/", ENDPOINT), { method: "HEAD", signal: AbortSignal.timeout(TIMEOUT_MS) })
    .then((r) => r.arrayBuffer())
    .catch(() => {});
}

async function call(request: Request, key: string, endpoint = ENDPOINT): Promise<Called> {
  lastUsed = Date.now();
  const started = performance.now();
  let res: Response;
  try {
    const headers: Record<string, string> = {
      "content-type": "application/json",
      ...(key ? { authorization: `Bearer ${key}` } : {}),
      ...(request.assets ? { "TypeSafe-Danger-Zone-Images": "true" } : {}),
    };
    res = await fetch(endpoint, {
      method: "POST",
      // Images are off unless a request says it carries them.
      headers,
      body: JSON.stringify(request),
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (err) {
    return { ok: false, kind: "unreachable", message: `could not reach Jev: ${(err as Error).message}`, ms: performance.now() - started };
  }
  const text = await res.text();
  let body: unknown = text;
  try {
    body = JSON.parse(text);
  } catch {}
  const ms = performance.now() - started;
  if (!res.ok) {
    // Errors come as {"detail": "..."} or {"detail": {"message": "...", ...}}.
    const d = (typeof body === "object" && body !== null ? (body as { detail?: unknown }).detail : undefined) as unknown;
    const detail =
      typeof d === "string" ? d
      : typeof d === "object" && d !== null && typeof (d as { message?: unknown }).message === "string" ? (d as { message: string }).message
      : d !== undefined ? JSON.stringify(d)
      : text.slice(0, 200);
    if (res.status === 401 || res.status === 403) {
      return { ok: false, kind: "refused", message: "Jev refused the key", body, ms };
    }
    return { ok: false, kind: "unreachable", message: `could not reach Jev: HTTP ${res.status} ${detail}`, body, ms };
  }
  const { answers, model } = body as { answers: Answers; model: string };
  return { ok: true, answers, model, body, ms };
}

// One step: every question in one request, whose size grows with the
// catalog. Two steps: which part, then whether the top two fit and their
// settings, so both requests stay small whatever the catalog's size. The
// resolver reads the same answers either way.
export async function ask(
  catalog: Catalog, directive: string, page: PageKind, key = resolveJevKey(), steps: 1 | 2 = 1,
): Promise<Asked> {
  const state = buildState(directive, page);
  if (isLocalDeciderEnabled()) {
    const cfg = localDeciderConfig();
    const request: Request = { model: cfg.modelId, state, questions: partQuestion(catalog) };
    const error = (message: string, ms: number, extra: Partial<Asked> = {}, kind: JevErrorKind = "unreachable"): Asked => ({
      resolution: { outcome: "error", message, kind }, request, ms, ...extra,
    });
    if (cfg.url) {
      const first = await call(request, "", cfg.url);
      if (!first.ok) return error(first.message, first.ms, first.body === undefined ? {} : { response: first.body }, first.kind);
      const ranked = Object.entries(((first.answers[PART] as { probabilities?: Record<string, number> } | undefined)?.probabilities ?? {}))
        .filter(([name]) => Object.hasOwn(catalog.parts, name))
        .sort((a, b) => b[1] - a[1])
        .slice(0, 2)
        .map(([name]) => name);
      const second: Request = { model: cfg.modelId, state, questions: { ...detailQuestions(catalog, ranked), ...lookQuestions(catalog) } };
      const next = await call(second, "", cfg.url);
      const ms = first.ms + next.ms;
      const then: Asked["then"] = { request: second, ...(next.body === undefined ? {} : { response: next.body }), ms: next.ms };
      if (!next.ok) return error(next.message, ms, { response: first.body, then }, next.kind);
      try {
        return { resolution: resolve({ ...first.answers, ...next.answers }, catalog), request, response: first.body, then, model: first.model, ms };
      } catch (err) {
        return error(`could not read local decider answers: ${(err as Error).message}`, ms, { response: first.body, then });
      }
    }
    try {
      const local = await getLocalDecider().ask(catalog, directive, page);
      const ranked = Object.entries(((local.step1Answers[PART] as { probabilities?: Record<string, number> } | undefined)?.probabilities ?? {}))
        .filter(([name]) => Object.hasOwn(catalog.parts, name))
        .sort((a, b) => b[1] - a[1])
        .slice(0, 2)
        .map(([name]) => name);
      const second: Request = { model: local.model, state, questions: { ...detailQuestions(catalog, ranked), ...lookQuestions(catalog) } };
      const then: Asked["then"] = { request: second, response: { answers: local.step2Answers, model: local.model }, ms: local.step2Ms };
      return {
        resolution: resolve(local.answers, catalog),
        request,
        response: { answers: local.step1Answers, model: local.model },
        then,
        model: local.model,
        ms: local.ms,
      };
    } catch (err) {
      return error(`local decider failed: ${(err as Error).message}`, 0);
    }
  }

  const request: Request = { model: MODEL, state, questions: steps === 1 ? buildQuestions(catalog) : partQuestion(catalog) };
  const error = (message: string, ms: number, extra: Partial<Asked> = {}, kind: JevErrorKind = "unreachable"): Asked => ({
    resolution: { outcome: "error", message, kind }, request, ms, ...extra,
  });
  if (!key) return error("could not reach Jev: TYPESAFE_API_KEY is not set", 0, {}, "missing");

  const first = await call(request, key);
  if (!first.ok) return error(first.message, first.ms, first.body === undefined ? {} : { response: first.body }, first.kind);
  let answers = first.answers;
  let ms = first.ms;
  let then: Asked["then"];

  if (steps === 2) {
    const ranked = Object.entries(((answers[PART] as { probabilities?: Record<string, number> } | undefined)?.probabilities ?? {}))
      .filter(([name]) => Object.hasOwn(catalog.parts, name))
      .sort((a, b) => b[1] - a[1])
      .slice(0, 2)
      .map(([name]) => name);
    const second: Request = { model: MODEL, state, questions: { ...detailQuestions(catalog, ranked), ...lookQuestions(catalog) } };
    const next = await call(second, key);
    ms += next.ms;
    then = { request: second, ...(next.body === undefined ? {} : { response: next.body }), ms: next.ms };
    if (!next.ok) return error(next.message, ms, { response: first.body, then }, next.kind);
    answers = { ...answers, ...next.answers };
  }

  try {
    return { resolution: resolve(answers, catalog), request, response: first.body, ...(then ? { then } : {}), model: first.model, ms };
  } catch (err) {
    return error(`could not read Jev's answers: ${(err as Error).message}`, ms, { response: first.body, ...(then ? { then } : {}) });
  }
}

export interface Refining {
  refined?: Refined;
  error?: string;
  errorKind?: JevErrorKind;
  request: Request;
  response?: unknown;
  model?: string;
  ms: number;
}

// The second pass: words after a pinned part's ":", asked only about that
// part's settings, in one small request.
export async function refine(
  catalog: Catalog, part: string, words: string, page: PageKind, key = resolveJevKey(),
): Promise<Refining> {
  if (isLocalDeciderEnabled()) {
    const cfg = localDeciderConfig();
    const request: Request = {
      model: cfg.modelId,
      state: refineState(words, page, part, catalog.parts[part]!.description),
      questions: refineQuestions(catalog, part),
    };
    if (cfg.url) {
      const res = await call(request, "", cfg.url);
      if (!res.ok) return { error: res.message, errorKind: res.kind, request, ...(res.body === undefined ? {} : { response: res.body }), ms: res.ms };
      try {
        return { refined: resolveRefine(res.answers, catalog, part), request, response: res.body, model: res.model, ms: res.ms };
      } catch (err) {
        return { error: `could not read local decider answers: ${(err as Error).message}`, errorKind: "unreachable", request, response: res.body, ms: res.ms };
      }
    }
    try {
      const local = await getLocalDecider().refine(catalog, part, words, page);
      return {
        refined: resolveRefine(local.answers, catalog, part),
        request,
        response: { answers: local.answers, model: local.model },
        model: local.model,
        ms: local.ms,
      };
    } catch (err) {
      return { error: `local decider failed: ${(err as Error).message}`, errorKind: "unreachable", request, ms: 0 };
    }
  }

  const request: Request = {
    model: MODEL,
    state: refineState(words, page, part, catalog.parts[part]!.description),
    questions: refineQuestions(catalog, part),
  };
  if (!key) return { error: "could not reach Jev: TYPESAFE_API_KEY is not set", errorKind: "missing", request, ms: 0 };
  const res = await call(request, key);
  if (!res.ok) return { error: res.message, errorKind: res.kind, request, ...(res.body === undefined ? {} : { response: res.body }), ms: res.ms };
  try {
    return { refined: resolveRefine(res.answers, catalog, part), request, response: res.body, model: res.model, ms: res.ms };
  } catch (err) {
    return { error: `could not read Jev's answers: ${(err as Error).message}`, errorKind: "unreachable", request, response: res.body, ms: res.ms };
  }
}

// How likely each theme is for the words on rubric.md's theme line, to put
// the editor's list in order. One small request; a failure is thrown, and
// the list is shown in its own order.
export async function rankThemes(
  themes: { name: string; description: string }[], words: string, key = resolveJevKey(),
): Promise<{ order: Record<string, number>; request: Request; response?: unknown; model?: string; ms: number }> {
  if (isLocalDeciderEnabled()) {
    const cfg = localDeciderConfig();
    const request: Request = { model: cfg.modelId, state: buildState(words, "site"), questions: themeQuestion(themes) };
    if (cfg.url) {
      const res = await call(request, "", cfg.url);
      if (!res.ok) throw new Error(res.message);
      const order = (res.answers[THEME_CHOICE] as { probabilities?: Record<string, number> } | undefined)?.probabilities;
      if (!order) throw new Error("could not read local decider answer: no probabilities for the theme");
      return { order, request, response: res.body, model: res.model, ms: res.ms };
    }
    const local = await getLocalDecider().rankThemes(themes, words);
    return { order: local.order, request, response: { answers: local.answers, model: local.model }, model: local.model, ms: local.ms };
  }

  const request: Request = { model: MODEL, state: buildState(words, "site"), questions: themeQuestion(themes) };
  if (!key) throw new Error("could not reach Jev: TYPESAFE_API_KEY is not set");
  const res = await call(request, key);
  if (!res.ok) throw new Error(res.message);
  const order = (res.answers[THEME_CHOICE] as { probabilities?: Record<string, number> } | undefined)?.probabilities;
  if (!order) throw new Error("could not read Jev's answer: no probabilities for the theme");
  return { order, request, response: res.body, model: res.model, ms: res.ms };
}

// What a request for a new part needs (`TRAITS`), each as how likely, to
// two places. One small request beside the draft; a failure is thrown, and
// the draft's record goes without.
export async function traits(
  words: string, key = resolveJevKey(),
): Promise<{ traits: Record<string, number>; request: Request; response?: unknown; model?: string; ms: number }> {
  if (isLocalDeciderEnabled()) {
    const cfg = localDeciderConfig();
    const request: Request = { model: cfg.modelId, state: { request: words }, questions: traitQuestions() };
    if (cfg.url) {
      const res = await call(request, "", cfg.url);
      if (!res.ok) throw new Error(res.message);
      const got: Record<string, number> = {};
      for (const id of Object.keys(TRAITS)) {
        const noul = (res.answers[id] as { noul?: number } | undefined)?.noul;
        if (typeof noul !== "number") throw new Error(`could not read local decider answer: no noul for ${id}`);
        got[id] = Math.round(noul * 100) / 100;
      }
      return { traits: got, request, response: res.body, model: res.model, ms: res.ms };
    }
    const local = await getLocalDecider().traits(words);
    return { traits: local.traits, request, response: { answers: local.answers, model: local.model }, model: local.model, ms: local.ms };
  }

  const request: Request = { model: MODEL, state: { request: words }, questions: traitQuestions() };
  if (!key) throw new Error("could not reach Jev: TYPESAFE_API_KEY is not set");
  const res = await call(request, key);
  if (!res.ok) throw new Error(res.message);
  const got: Record<string, number> = {};
  for (const id of Object.keys(TRAITS)) {
    const noul = (res.answers[id] as { noul?: number } | undefined)?.noul;
    if (typeof noul !== "number") throw new Error(`could not read Jev's answer: no noul for ${id}`);
    got[id] = Math.round(noul * 100) / 100;
  }
  return { traits: got, request, response: res.body, model: res.model, ms: res.ms };
}

// How likely a PNG of a drafted part shows the thing named, for the bench.
// Jev takes pictures 280 to 1568 pixels a side. A failure is thrown.
export async function shown(png: Uint8Array, thing: string, key = resolveJevKey()): Promise<number> {
  const request: Request = {
    model: MODEL, state: { picture: "part-picture" }, questions: shownQuestion(thing),
    assets: { "part-picture": { type: "image", format: "png", data_base64: Buffer.from(png).toString("base64") } },
  };
  if (!key) throw new Error("could not reach Jev: TYPESAFE_API_KEY is not set");
  const res = await call(request, key);
  if (!res.ok) throw new Error(res.message);
  const noul = (res.answers[SHOWN] as { noul?: number } | undefined)?.noul;
  if (typeof noul !== "number") throw new Error("could not read Jev's answer: no noul for the picture");
  return Math.round(noul * 100) / 100;
}

// Any questions about any state, answered as they come: for probes trying
// questions before they join questions.ts. A failure is thrown.
export async function askRaw(
  state: unknown, questions: Record<string, Question>, key = resolveJevKey(),
): Promise<{ answers: Answers; request: Request; response: unknown; model: string; ms: number }> {
  const request: Request = { model: MODEL, state, questions };
  if (!key) throw new Error("could not reach Jev: TYPESAFE_API_KEY is not set");
  const res = await call(request, key);
  if (!res.ok) throw new Error(res.message);
  return { answers: res.answers, request, response: res.body, model: res.model, ms: res.ms };
}

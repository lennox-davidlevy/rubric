// Zero-Python CPU local decider tests. Unit tests always run; native GGUF
// integration tests skip cleanly on CI when local weights are not installed.

import { afterAll, describe, expect, test } from "bun:test";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { parse } from "yaml";
import { atPlace, Cache, loadCatalog, type Catalog, type Resolution } from "../src/core/index.ts";
import { ask, rankThemes, refine, traits } from "../src/jev.ts";
import {
  closeLocalDecider,
  getLocalDecider,
  isLocalDeciderEnabled,
  LOCAL_MODEL_ID,
  localDeciderAvailable,
  localDeciderConfig,
  setDecider,
} from "../src/local-decider.ts";

const root = join(import.meta.dir, "..");
const universal = await loadCatalog(join(root, "catalogs/universal/catalog.yaml"));
const writing = atPlace(universal, "writing");
const themesRaw = parse(await readFile(join(root, "catalogs/universal/themes.yaml"), "utf8")) as Record<string, { description?: string }>;
const themes = Object.entries(themesRaw)
  .filter(([, v]) => typeof v?.description === "string")
  .map(([name, v]) => ({ name, description: v.description! }));

async function withLocalEnv<T>(extra: Record<string, string | undefined>, fn: () => Promise<T>): Promise<T> {
  const prev: Record<string, string | undefined> = {};
  for (const [k, v] of Object.entries(extra)) {
    prev[k] = process.env[k];
    if (v === undefined) delete process.env[k];
    else process.env[k] = v;
  }
  try {
    return await fn();
  } finally {
    for (const [k, v] of Object.entries(prev)) {
      if (v === undefined) delete process.env[k];
      else process.env[k] = v;
    }
  }
}

describe("local-decider config & HTTP routing", () => {
  test("opt-in RUBRIC_DECIDER=local flag and versioned model id", () => {
    expect(isLocalDeciderEnabled({})).toBe(false);
    expect(isLocalDeciderEnabled({ RUBRIC_DECIDER: "jev" })).toBe(false);
    expect(isLocalDeciderEnabled({ RUBRIC_DECIDER: "local" })).toBe(true);
    expect(isLocalDeciderEnabled({ RUBRIC_DECIDER: " LOCAL " })).toBe(true);
    const cfg = localDeciderConfig({ RUBRIC_LOCAL_THREADS: "4" });
    expect(cfg.threads).toBe(4);
    expect(cfg.modelId).toBe(LOCAL_MODEL_ID);
    expect(cfg.modelId).not.toBe("jev-1.14.0");
  });

  test("Settings switch the decider, and Local stays off when its model is missing", () => {
    const missing: NodeJS.ProcessEnv = { RUBRIC_DECIDER: "local", RUBRIC_LOCAL_MODEL: "/nowhere/model.gguf", RUBRIC_LOCAL_WORKER: "/nowhere/worker" };
    expect(setDecider("local", missing)).toEqual({ decider: "jev", missing: true });
    expect(isLocalDeciderEnabled(missing)).toBe(false);
    const served: NodeJS.ProcessEnv = { RUBRIC_LOCAL_URL: "http://127.0.0.1:9/v1/systemone" };
    expect(setDecider("local", served)).toEqual({ decider: "local" });
    expect(isLocalDeciderEnabled(served)).toBe(true);
    expect(setDecider("jev", served)).toEqual({ decider: "jev" });
    expect(isLocalDeciderEnabled(served)).toBe(false);
  });

  test("Jev's and the local model's answers are kept apart, and Jev's are kept as they were", () => {
    const served: NodeJS.ProcessEnv = { RUBRIC_LOCAL_URL: "http://127.0.0.1:9/v1/systemone" };
    const cache = new Cache();
    const placed = (part: string) => ({ outcome: "placed", part, fits: 0.9, parts: { [part]: 0.9 } }) as unknown as Resolution;
    try {
      setDecider("jev", served);
      const jevKey = Cache.key(universal, "post", "a large pull quote");
      cache.set(universal, "post", "a large pull quote", placed("quote"), "jev-1.14.0");
      setDecider("local", served);
      expect(cache.get(universal, "post", "a large pull quote")).toBeUndefined();
      cache.set(universal, "post", "a large pull quote", placed("callout"), LOCAL_MODEL_ID);
      expect(cache.get(universal, "post", "a large pull quote")).toMatchObject({ part: "callout" });
      setDecider("jev", served);
      expect(Cache.key(universal, "post", "a large pull quote")).toBe(jevKey);
      expect(cache.get(universal, "post", "a large pull quote")).toMatchObject({ part: "quote" });
    } finally {
      setDecider("jev", served);
    }
  });

  test("RUBRIC_LOCAL_URL routes ask/refine/rankThemes over /v1/systemone with no Jev key", async () => {
    const server = Bun.serve({
      port: 0,
      async fetch(req) {
        const body = (await req.json()) as { questions: Record<string, { type: string; criteria?: Record<string, string> | string[] }> };
        const answers: Record<string, unknown> = {};
        for (const [qid, q] of Object.entries(body.questions)) {
          if (q.type === "noul") {
            answers[qid] = { type: "noul", noul: qid.startsWith("fits:quote") ? 0.95 : 0.05 };
          } else if (q.type === "choice") {
            const keys = Object.keys(q.criteria as Record<string, string>);
            const pick = keys.includes("quote") ? "quote" : keys[0]!;
            const probs = Object.fromEntries(keys.map((k) => [k, k === pick ? 0.95 : 0.05 / Math.max(1, keys.length - 1)]));
            answers[qid] = { type: "choice", choice: pick, confidence: 0.95, probabilities: probs };
          } else {
            const n = (q.criteria as string[]).length;
            const probs = Object.fromEntries(Array.from({ length: n }, (_, i) => [String(i), i === 0 ? 0.95 : 0.05 / Math.max(1, n - 1)]));
            answers[qid] = { type: "score", score: 0, probabilities: probs };
          }
        }
        return Response.json({ model: "rubric-local-mock", answers });
      },
    });
    try {
      const slice = await loadCatalog(join(root, "catalogs/slice/catalog.yaml"));
      await withLocalEnv(
        { RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: `http://127.0.0.1:${server.port}/v1/systemone`, TYPESAFE_API_KEY: undefined },
        async () => {
          const asked = await ask(slice, "a pull quote", "post", undefined, 2);
          expect(asked.model).toBe("rubric-local-mock");
          expect(asked.resolution.outcome).toBe("placed");
          if (asked.resolution.outcome === "placed") {
            expect(asked.resolution.candidates[0]!.part).toBe("quote");
          }
          const ref = await refine(slice, "quote", "make it large", "post", undefined);
          expect(ref.error).toBeUndefined();
          expect(ref.model).toBe("rubric-local-mock");
          const ranked = await rankThemes([{ name: "paper", description: "warm paper" }, { name: "terminal", description: "dark amber" }], "paper", undefined);
          expect(ranked.model).toBe("rubric-local-mock");
          expect(ranked.order.paper).toBeGreaterThan(0.5);
        },
      );
    } finally {
      server.stop(true);
    }
  });
});

describe.skipIf(!localDeciderAvailable())("local-decider native CPU integration", () => {
  afterAll(async () => {
    await closeLocalDecider();
  });

  test("ask places a clear directive with settings and versioned model id (zero API key)", async () => {
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const asked = await ask(writing, "a large pull quote", "post", undefined, 2);
      expect(asked.model).toBe(LOCAL_MODEL_ID);
      expect(asked.resolution.outcome).toBe("placed");
      if (asked.resolution.outcome === "placed") {
        expect(asked.resolution.candidates[0]!.part).toBe("quote");
        expect(asked.resolution.candidates[0]!.plain).toContain("size=large");
      }
    });
  }, 30_000);

  test("poetic noun-trap rejects to nothing-fits while surfacing nearest part", async () => {
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const asked = await ask(
        writing,
        "a header that gives me the feeling I cooked steak this afternoon and didn't get to eat it",
        "post",
        undefined,
        2,
      );
      expect(asked.resolution.outcome).toBe("nothing-fits");
      if (asked.resolution.outcome === "nothing-fits") {
        expect(asked.resolution.fits).toBeLessThan(0.3);
      }
    });
  }, 30_000);

  test("refine updates settings and catches bespoke beyond requests", async () => {
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const r1 = await refine(universal, "quote", "make it large with a soft shadow", "post", undefined);
      expect(r1.error).toBeUndefined();
      expect(r1.refined?.settings.size).toBe("large");
      expect(r1.refined?.settings.shadow).toBe("soft");
      expect(r1.refined!.beyond).toBeLessThan(0.7);

      const r2 = await refine(universal, "quote", "make the corners look hand-torn", "post", undefined);
      expect(r2.error).toBeUndefined();
      expect(r2.refined!.beyond).toBeGreaterThan(0.7);
    });
  }, 30_000);

  test("rankThemes orders universal themes offline", async () => {
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const ranked = await rankThemes(themes, "dark warm near-black programmer monospace with amber links", undefined);
      expect(ranked.model).toBe(LOCAL_MODEL_ID);
      const top5 = Object.entries(ranked.order).sort((a, b) => b[1] - a[1]).slice(0, 5).map(([k]) => k);
      expect(top5).toContain("terminal");
    });
  }, 30_000);

  test("traits scores all 10 TRAITS for draft requests offline", async () => {
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const res = await traits("an interactive mortgage calculator with live monthly payment", undefined);
      expect(res.model).toBe(LOCAL_MODEL_ID);
      expect(Object.keys(res.traits).length).toBe(10);
      for (const v of Object.values(res.traits)) {
        expect(v).toBeGreaterThanOrEqual(0);
        expect(v).toBeLessThanOrEqual(1);
      }
      expect(res.traits.interactive).toBeGreaterThan(0.7);
      expect(res.traits.amount).toBeGreaterThan(0.7);
    });
  }, 30_000);

  test("custom unseen part merged into catalog invalidates pinned prefix and resolves zero-shot", async () => {
    const withCustom: Catalog = {
      ...writing,
      own: "custom-v1",
      parts: {
        ...writing.parts,
        "recipe-card": {
          description: "A structured cooking recipe block with prep time, ingredients list, and instructions.",
          place: "writing",
          children: true,
          script: false,
          origin: "site",
          settings: {
            servings: {
              type: "choice",
              default: "standard",
              values: {
                standard: "normal batch size for four people",
                party: "scaled-up party batch for twelve people",
              },
            },
          },
        },
      },
    };
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const asked = await ask(withCustom, "a recipe card with prep time and ingredients for banana bread", "post", undefined, 2);
      expect(asked.resolution.outcome).toBe("placed");
      if (asked.resolution.outcome === "placed") {
        expect(asked.resolution.candidates[0]!.part).toBe("recipe-card");
      }
    });
  }, 30_000);

  test("100% byte-identical answers across repeated runs", async () => {
    const lines = [
      "a large pull quote",
      "a warning callout",
      "two columns side by side",
      "a header that feels like a rain-streaked train window at dusk",
      "a mortgage calculator",
    ];
    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const run1 = [];
      for (const d of lines) {
        const a = await ask(writing, d, "post", undefined, 2);
        run1.push({ res: a.resolution, s1: a.response, s2: a.then?.response });
      }
      const run2 = [];
      for (const d of lines) {
        const a = await ask(writing, d, "post", undefined, 2);
        run2.push({ res: a.resolution, s1: a.response, s2: a.then?.response });
      }
      expect(JSON.stringify(run2)).toBe(JSON.stringify(run1));
    });
  }, 60_000);

  test("recovers transparently after SIGKILL mid-session, never hijacks SIGINT/SIGTERM, and closes cleanly with in-flight ask", async () => {
    const isAlive = (pid: number): boolean => {
      try {
        process.kill(pid, 0);
        return true;
      } catch {
        return false;
      }
    };

    await withLocalEnv({ RUBRIC_DECIDER: "local", RUBRIC_LOCAL_URL: undefined, TYPESAFE_API_KEY: undefined }, async () => {
      const sigintBefore = process.listenerCount("SIGINT");
      const sigtermBefore = process.listenerCount("SIGTERM");

      const first = await ask(writing, "a large pull quote", "post", undefined, 2);
      expect(first.resolution.outcome).toBe("placed");
      expect(process.listenerCount("SIGINT")).toBe(sigintBefore);
      expect(process.listenerCount("SIGTERM")).toBe(sigtermBefore);

      const pid1 = getLocalDecider().workerPid();
      expect(pid1).toBeDefined();
      expect(isAlive(pid1!)).toBe(true);

      // Kill the live OS worker process directly (without calling killSync() or close())
      process.kill(pid1!, "SIGKILL");
      await new Promise((r) => setTimeout(r, 100));
      expect(isAlive(pid1!)).toBe(false);

      // Next call must transparently respawn llama_worker, re-pin prefixes, and return a valid ask result
      const recovered = await ask(writing, "a warning callout", "post", undefined, 2);
      expect(recovered.resolution.outcome).toBe("placed");
      if (recovered.resolution.outcome === "placed") {
        expect(recovered.resolution.candidates[0]!.part).toBe("callout");
      }
      const pid2 = getLocalDecider().workerPid();
      expect(pid2).toBeDefined();
      expect(pid2).not.toBe(pid1);
      expect(isAlive(pid2!)).toBe(true);

      // Concurrent close() while an ask is in flight must serialize cleanly without interleaving
      const inFlight = ask(writing, "a large pull quote", "post", undefined, 2);
      const closing = closeLocalDecider();
      const [afterCloseAsk] = await Promise.all([inFlight, closing]);
      expect(afterCloseAsk.resolution.outcome).toBe("placed");
      if (afterCloseAsk.resolution.outcome === "placed") {
        expect(afterCloseAsk.resolution.candidates[0]!.part).toBe("quote");
      }
      expect(isAlive(pid2!)).toBe(false);
    });
  }, 60_000);
});

// Vercel: the token and project the site deploys with, the files it uploads,
// and the deploy against a mocked API. Nothing here reaches the network.

import { afterAll, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { MARKER, MARKER_LINE } from "../src/build.ts";
import { collectFiles, deployToVercel, resolveVercelToken, vercelProjectName, vercelTeamId } from "../src/vercel.ts";

const tmp = mkdtempSync(join(tmpdir(), "rubric-vercel-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const sha1 = (s: string) => new Bun.CryptoHasher("sha1").update(s).digest("hex");

// A built folder: two pages, a stylesheet, Rubric's marker and the Mac's litter.
function site(name: string, extra: Record<string, string> = {}): string {
  const dir = join(tmp, name);
  mkdirSync(join(dir, "posts/walk"), { recursive: true });
  mkdirSync(join(dir, "css"), { recursive: true });
  const files: Record<string, string> = {
    "index.html": "<p>Home</p>",
    "posts/walk/index.html": "<p>Walk</p>",
    "css/site.css": "p{}",
    [MARKER]: MARKER_LINE,
    ".DS_Store": "junk",
    ...extra,
  };
  for (const [f, text] of Object.entries(files)) writeFileSync(join(dir, f), text);
  return dir;
}

test("the token comes from VERCEL_TOKEN, else the token file, else none", () => {
  const config = join(tmp, "config");
  mkdirSync(join(config, "rubric"), { recursive: true });
  expect(resolveVercelToken({ XDG_CONFIG_HOME: config })).toBeUndefined();
  writeFileSync(join(config, "rubric/vercel.token"), "  from-file\n");
  expect(resolveVercelToken({ XDG_CONFIG_HOME: config })).toBe("from-file");
  expect(resolveVercelToken({ XDG_CONFIG_HOME: config, VERCEL_TOKEN: " from-env " })).toBe("from-env");
  expect(resolveVercelToken({ HOME: join(tmp, "nobody") })).toBeUndefined();
  expect(vercelTeamId({ VERCEL_TEAM_ID: " team_1 " })).toBe("team_1");
  expect(vercelTeamId({ VERCEL_TEAM_ID: " " })).toBeUndefined();
});

test("the project is named for the site's title, else its folder, as a slug Vercel takes", () => {
  expect(vercelProjectName("/x/folder", 'title = "First Kitchen!"\n')).toBe("first-kitchen");
  expect(vercelProjectName("/x/My Café Notes", "")).toBe("my-caf-notes");
  expect(vercelProjectName("/x/folder", 'title = "  "\n')).toBe("folder");
  expect(vercelProjectName("/x/folder", "not toml = = =")).toBe("folder");
  expect(vercelProjectName("/x/---", 'title = "!!!"\n')).toBe("rubric-site");
  const long = vercelProjectName("/x", `title = "${"a".repeat(99)} b"\n`);
  expect(long.length).toBeLessThanOrEqual(100);
  expect(long.endsWith("-")).toBe(false);
});

test("the files uploaded leave out the marker and .DS_Store and add a vercel.json only when the site has none", async () => {
  const files = await collectFiles(site("collect"));
  expect(files.map((f) => f.file)).toEqual(["css/site.css", "index.html", "posts/walk/index.html", "vercel.json"]);
  const walk = files.find((f) => f.file === "posts/walk/index.html")!;
  expect(walk.sha).toBe(sha1("<p>Walk</p>"));
  expect(walk.size).toBe(11);
  const config = files.find((f) => f.file === "vercel.json")!;
  expect(JSON.parse(new TextDecoder().decode(config.data))).toEqual({ trailingSlash: true });

  const own = await collectFiles(site("own-config", { "vercel.json": "{}" }));
  expect(own.filter((f) => f.file === "vercel.json").map((f) => f.sha)).toEqual([sha1("{}")]);
});

type Call = { method: string; path: string; headers: Headers; body?: unknown };

// A Vercel API: uploads answered `upload` (200 or 201 by turn), the deployment
// created `created`, then each poll the next of `polls`.
function mockApi(opts: { patch?: number | "throw"; upload?: number; create?: number; created?: object; polls?: (object | number)[]; throws?: boolean } = {}) {
  const calls: Call[] = [];
  let turn = 0;
  const polls = [...(opts.polls ?? [])];
  const fetchImpl = (async (input: string | URL | Request, init?: RequestInit) => {
    if (opts.throws) throw new TypeError("fetch failed");
    const url = new URL(String(input));
    const headers = new Headers(init?.headers);
    const method = init?.method ?? "GET";
    const body = typeof init?.body === "string" ? JSON.parse(init.body) : init?.body;
    calls.push({ method, path: url.pathname + url.search, headers, body });
    if (method === "PATCH") {
      if (opts.patch === "throw") throw new TypeError("fetch failed");
      return Response.json({}, { status: opts.patch ?? 200 });
    }
    if (url.pathname === "/v2/files") return new Response(null, { status: opts.upload ?? (turn++ % 2 ? 201 : 200) });
    if (method === "POST" && url.pathname === "/v13/deployments") {
      return Response.json(opts.created ?? { id: "dpl_1", readyState: "QUEUED", url: "first-kitchen-abc.vercel.app" }, { status: opts.create ?? 200 });
    }
    const next = polls.shift() ?? { readyState: "BUILDING" };
    return typeof next === "number" ? new Response(null, { status: next }) : Response.json({ id: "dpl_1", ...next });
  }) as typeof fetch;
  return { calls, fetchImpl };
}

const deploy = (dir: string, api: ReturnType<typeof mockApi>, more: object = {}) =>
  deployToVercel(dir, { token: "tok", project: "first-kitchen", apiBase: "https://api.test", fetchImpl: api.fetchImpl, pollMs: 1, timeoutMs: 200, ...more });

test("a deploy uploads every file, creates a production deployment and waits for its alias", async () => {
  const dir = site("deploy");
  const api = mockApi({ polls: [{ readyState: "BUILDING" }, { readyState: "READY", alias: [] , url: "first-kitchen-abc.vercel.app" }, { readyState: "READY", alias: ["first-kitchen-dave.vercel.app", "first-kitchen.vercel.app"] }] });
  const got = await deploy(dir, api, { teamId: "team_1" });
  expect(got).toEqual({ url: "https://first-kitchen.vercel.app", project: "first-kitchen", id: "dpl_1" });

  const uploads = api.calls.filter((c) => c.path.startsWith("/v2/files"));
  const files = await collectFiles(dir);
  expect(uploads.map((c) => c.headers.get("x-vercel-digest")).sort()).toEqual(files.map((f) => f.sha).sort());
  expect(uploads.every((c) => c.path === "/v2/files?teamId=team_1" && c.headers.get("authorization") === "Bearer tok")).toBe(true);

  const created = api.calls.find((c) => c.method === "POST" && c.path.startsWith("/v13/deployments"))!;
  expect(created.path).toBe("/v13/deployments?skipAutoDetectionConfirmation=1&teamId=team_1");
  const body = created.body as { name: string; target: string; files: { file: string; sha: string; size: number }[]; projectSettings: { framework: unknown } };
  expect(body.name).toBe("first-kitchen");
  expect(body.target).toBe("production");
  expect(body.projectSettings.framework).toBeNull();
  expect(body.files).toEqual(files.map(({ file, sha, size }) => ({ file, sha, size })));
  // Polled past READY with no alias, until the alias came.
  expect(api.calls.filter((c) => c.method === "GET").length).toBe(3);
});

test("a deploy turns Vercel Authentication off for its project, and a refusal or failure there does not stop it", async () => {
  const dir = site("sso");
  const api = mockApi({ created: { id: "dpl_3", readyState: "READY", alias: ["first-kitchen.vercel.app"] } });
  await deploy(dir, api, { teamId: "team_1" });
  const patches = api.calls.filter((c) => c.method === "PATCH");
  expect(patches.map((c) => c.path)).toEqual(["/v9/projects/first-kitchen?teamId=team_1"]);
  expect(patches[0]!.body).toEqual({ ssoProtection: null });
  expect(patches[0]!.headers.get("authorization")).toBe("Bearer tok");
  // After the deployment made the project.
  expect(api.calls.findIndex((c) => c.method === "PATCH")).toBeGreaterThan(api.calls.findIndex((c) => c.path.startsWith("/v13/deployments")));

  for (const patch of [403, 500, "throw"] as const) {
    const failing = mockApi({ patch, created: { id: "dpl_3", readyState: "READY", alias: ["first-kitchen.vercel.app"] } });
    expect(await deploy(dir, failing)).toMatchObject({ url: "https://first-kitchen.vercel.app" });
  }
});

test("a deployment ready on creation with an alias needs no poll", async () => {
  const api = mockApi({ created: { id: "dpl_2", readyState: "READY", alias: ["first-kitchen.vercel.app"] } });
  expect(await deploy(site("ready"), api)).toMatchObject({ url: "https://first-kitchen.vercel.app", id: "dpl_2" });
  expect(api.calls.some((c) => c.method === "GET")).toBe(false);
});

test("a ready deployment whose alias never comes gives its own address after aliasWaitMs without waiting for timeoutMs", async () => {
  const api = mockApi({ polls: Array(1000).fill({ readyState: "READY", url: "first-kitchen-abc.vercel.app" }) });
  const t0 = Date.now();
  expect(await deploy(site("no-alias"), api, { timeoutMs: 5_000, aliasWaitMs: 20 })).toMatchObject({ url: "https://first-kitchen-abc.vercel.app" });
  expect(Date.now() - t0).toBeLessThan(1_000);
});

test("a refused token, a failed or stuck deployment and no network each fail plainly", async () => {
  const dir = site("fail");
  expect(await deploy(dir, mockApi({ upload: 401 }))).toEqual({ error: "Vercel token refused" });
  expect(await deploy(dir, mockApi({ create: 403 }))).toEqual({ error: "Vercel token refused" });
  expect(await deploy(dir, mockApi({ polls: [{ readyState: "ERROR", errorMessage: "Too many files" }] }))).toEqual({ error: "Deploy failed: Too many files" });
  expect(await deploy(dir, mockApi({ polls: [{ readyState: "CANCELED" }] }))).toHaveProperty("error");
  expect(await deploy(dir, mockApi({ polls: Array(1000).fill({ readyState: "BUILDING" }) }), { timeoutMs: 20 })).toEqual({ error: "Deploy timed out" });
  expect(await deploy(dir, mockApi({ throws: true }))).toEqual({ error: "Vercel unreachable" });
  // A passing server error while polling is waited out.
  expect(await deploy(dir, mockApi({ polls: [502, { readyState: "READY", alias: ["first-kitchen.vercel.app"] }] }))).toHaveProperty("url");
});

test("the token is in no answer", async () => {
  const dir = site("secret");
  for (const api of [mockApi({ upload: 500 }), mockApi({ create: 400 }), mockApi({ polls: [{ readyState: "ERROR" }] })]) {
    expect(JSON.stringify(await deployToVercel(dir, { token: "secret-token", project: "p", apiBase: "https://api.test", fetchImpl: api.fetchImpl, pollMs: 1, timeoutMs: 50 }))).not.toContain("secret-token");
  }
});

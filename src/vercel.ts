// A built site's folder, deployed to Vercel as a static production site
// through its REST API: every file uploaded by its SHA-1, then one
// deployment naming them. No Vercel CLI. The token is never logged,
// returned or written anywhere.

import { readFileSync } from "node:fs";
import { readdir, readFile } from "node:fs/promises";
import { basename, join, relative, sep } from "node:path";
import { MARKER } from "./build.ts";

export const VERCEL_API = "https://api.vercel.com";
// Hugo's pretty URLs are folders: /posts/walk/ with links relative to it. A
// visitor at /posts/walk is sent on to /posts/walk/, so those links resolve.
export const VERCEL_JSON = `${JSON.stringify({ trailingSlash: true })}\n`;
// Never uploaded: Rubric's own marker and the Mac's folder litter.
const SKIP = new Set([MARKER, ".DS_Store"]);
// Uploads in flight at once.
const UPLOADS = 8;

export function vercelTokenPath(env: NodeJS.ProcessEnv = process.env): string | undefined {
  const xdg = env.XDG_CONFIG_HOME?.trim();
  const base = xdg || (env.HOME ? join(env.HOME, ".config") : undefined);
  return base ? join(base, "rubric", "vercel.token") : undefined;
}

// `VERCEL_TOKEN` from the environment first, otherwise the token file, read fresh.
export function resolveVercelToken(env: NodeJS.ProcessEnv = process.env): string | undefined {
  const fromEnv = env.VERCEL_TOKEN?.trim();
  if (fromEnv) return fromEnv;
  const path = vercelTokenPath(env);
  if (!path) return undefined;
  try {
    return readFileSync(path, "utf8").trim() || undefined;
  } catch {
    return undefined;
  }
}

export function vercelTeamId(env: NodeJS.ProcessEnv = process.env): string | undefined {
  return env.VERCEL_TEAM_ID?.trim() || undefined;
}

// A Vercel project name for the site: hugo.toml's title, else the folder's
// name, as a slug Vercel takes.
export function vercelProjectName(siteRoot: string, configText: string): string {
  let title: unknown;
  try {
    title = (Bun.TOML.parse(configText) as Record<string, unknown>).title;
  } catch {
    // Hugo says what is wrong with it.
  }
  const from = typeof title === "string" && title.trim() ? title : basename(siteRoot);
  const slug = from.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 100).replace(/-+$/, "");
  return slug || "rubric-site";
}

export interface VercelFile {
  // POSIX path from the folder's root.
  file: string;
  sha: string;
  size: number;
  // Where the bytes are on disk, or the bytes themselves for a file Rubric adds.
  path?: string;
  data?: Uint8Array;
}

function sha1(bytes: Uint8Array): string {
  return new Bun.CryptoHasher("sha1").update(bytes).digest("hex");
}

// Every file under `dir` to upload, with a vercel.json when the site has none.
export async function collectFiles(dir: string): Promise<VercelFile[]> {
  const entries = await readdir(dir, { recursive: true, withFileTypes: true });
  const files: VercelFile[] = [];
  for (const e of entries) {
    if (!e.isFile() || SKIP.has(e.name)) continue;
    const path = join(e.parentPath, e.name);
    const bytes = await readFile(path);
    files.push({ file: relative(dir, path).split(sep).join("/"), sha: sha1(bytes), size: bytes.byteLength, path });
  }
  if (!files.some((f) => f.file === "vercel.json")) {
    const data = new TextEncoder().encode(VERCEL_JSON);
    files.push({ file: "vercel.json", sha: sha1(data), size: data.byteLength, data });
  }
  return files.sort((a, b) => a.file.localeCompare(b.file));
}

export interface DeployOptions {
  token: string;
  project: string;
  teamId?: string;
  apiBase?: string;
  fetchImpl?: typeof fetch;
  pollMs?: number;
  timeoutMs?: number;
  aliasWaitMs?: number;
}

export type Deployed = { url: string; project: string; id: string };
export type DeployFailed = { error: string };

class Refused extends Error {}

// Vercel's own one-line reason, if its answer has one.
async function reason(res: Response): Promise<string> {
  const body = (await res.json().catch(() => undefined)) as { error?: { message?: unknown } } | undefined;
  const message = body?.error?.message;
  return typeof message === "string" && message.trim() ? message.trim().slice(0, 200) : `HTTP ${res.status}`;
}

async function failure(res: Response, what: string): Promise<Error> {
  if (res.status === 401 || res.status === 403) return new Refused();
  return new Error(`${what}: ${await reason(res)}`);
}

type Deployment = { id?: unknown; url?: unknown; alias?: unknown; readyState?: unknown; errorMessage?: unknown };

// The address a visitor reads it at: the production alias, else the deployment's own.
function liveUrl(d: Deployment, project: string): string | undefined {
  const aliases = Array.isArray(d.alias) ? d.alias.filter((a): a is string => typeof a === "string" && a.length > 0) : [];
  const host = aliases.find((a) => a === `${project}.vercel.app`) ?? aliases[0] ?? (typeof d.url === "string" && d.url ? d.url : undefined);
  return host === undefined ? undefined : /^https?:\/\//.test(host) ? host : `https://${host}`;
}

const hasAlias = (d: Deployment) => Array.isArray(d.alias) && d.alias.some((a) => typeof a === "string" && a.length > 0);

// Uploads `dir` and makes it the project's production deployment, waiting
// until it is live.
export async function deployToVercel(dir: string, opts: DeployOptions): Promise<Deployed | DeployFailed> {
  const { token, project } = opts;
  const api = opts.apiBase ?? VERCEL_API;
  const fetchImpl = opts.fetchImpl ?? fetch;
  const pollMs = opts.pollMs ?? 500;
  const timeoutMs = opts.timeoutMs ?? 45_000;
  const aliasWaitMs = opts.aliasWaitMs ?? 4_000;
  const team = opts.teamId ? `teamId=${encodeURIComponent(opts.teamId)}` : "";
  const auth = { Authorization: `Bearer ${token}` };
  try {
    const files = await collectFiles(dir);

    // Every file, a few at a time; one Vercel has already is a 200 too.
    let next = 0;
    const upload = async () => {
      while (next < files.length) {
        const f = files[next++]!;
        const body = f.data ?? (await readFile(f.path!));
        const res = await fetchImpl(`${api}/v2/files${team ? `?${team}` : ""}`, {
          method: "POST",
          headers: { ...auth, "Content-Type": "application/octet-stream", "Content-Length": String(body.byteLength), "x-vercel-digest": f.sha },
          body,
        });
        if (!res.ok) throw await failure(res, "Upload failed");
        await res.text().catch(() => "");
      }
    };
    await Promise.all(Array.from({ length: Math.min(UPLOADS, files.length) }, upload));

    // Production, so the address is public without Vercel's preview login.
    const created = await fetchImpl(`${api}/v13/deployments?skipAutoDetectionConfirmation=1${team ? `&${team}` : ""}`, {
      method: "POST",
      headers: { ...auth, "Content-Type": "application/json" },
      body: JSON.stringify({
        name: project,
        files: files.map(({ file, sha, size }) => ({ file, sha, size })),
        target: "production",
        projectSettings: { framework: null, buildCommand: null, installCommand: null, outputDirectory: null },
      }),
    });
    if (!created.ok) throw await failure(created, "Deploy failed");
    let d = (await created.json()) as Deployment;
    const id = typeof d.id === "string" ? d.id : "";
    if (!id) return { error: "Deploy failed: no deployment id" };

    // A new project starts behind Vercel Authentication; turned off so
    // anyone can read the site. A team policy that refuses is left alone.
    try {
      const opened = await fetchImpl(`${api}/v9/projects/${encodeURIComponent(project)}${team ? `?${team}` : ""}`, {
        method: "PATCH",
        headers: { ...auth, "Content-Type": "application/json" },
        body: JSON.stringify({ ssoProtection: null }),
      });
      await opened.text().catch(() => "");
    } catch {
      // The deploy goes on.
    }

    // Until it is ready and has its production alias; cap the extra wait once
    // READY so a missing alias never stalls for the full deploy timeout.
    const end = Date.now() + timeoutMs;
    let readyAt: number | undefined;
    while (!(d.readyState === "READY" && hasAlias(d))) {
      if (d.readyState === "ERROR" || d.readyState === "CANCELED") {
        const why = typeof d.errorMessage === "string" && d.errorMessage ? d.errorMessage : d.readyState === "ERROR" ? "error" : "canceled";
        return { error: `Deploy failed: ${why}` };
      }
      const now = Date.now();
      if (d.readyState === "READY") {
        readyAt ??= now;
        if (now - readyAt >= aliasWaitMs) break;
      }
      if (now >= end) {
        if (d.readyState === "READY") break;
        return { error: "Deploy timed out" };
      }
      await Bun.sleep(pollMs);
      const res = await fetchImpl(`${api}/v13/deployments/${encodeURIComponent(id)}${team ? `?${team}` : ""}`, { headers: auth });
      if (res.status >= 500) {
        await res.text().catch(() => "");
        continue;
      }
      if (!res.ok) throw await failure(res, "Deploy failed");
      d = (await res.json()) as Deployment;
    }
    const url = liveUrl(d, project);
    return url ? { url, project, id } : { error: "Deploy failed: no address" };
  } catch (err) {
    if (err instanceof Refused) return { error: "Vercel token refused" };
    if (err instanceof Error && /^(Upload|Deploy) failed/.test(err.message)) return { error: err.message };
    return { error: "Vercel unreachable" };
  }
}

// What the server deploys with: whether it can, and the deploy itself.
export interface VercelDeployer {
  ready(): boolean;
  deploy(dir: string, project: string): Promise<Deployed | DeployFailed>;
}

// The real one, with the token and team from the environment or the token file, read fresh.
export const vercelDeployer: VercelDeployer = {
  ready: () => resolveVercelToken() !== undefined,
  deploy: async (dir, project) => {
    const token = resolveVercelToken();
    if (!token) return { error: "VERCEL_TOKEN not set" };
    return deployToVercel(dir, { token, project, teamId: vercelTeamId() });
  },
};

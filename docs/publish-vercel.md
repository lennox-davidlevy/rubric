# Publish to Vercel (one-button static deploy)

Written 2026-12-04 for branch `publish-vercel`. Adds a one-button **Vercel** destination to Rubric's Publish window using Vercel's REST Deploy API directly from Bun — zero external CLI (`vercel` / `npx`) required.

## Scope

- **In scope:** direct HTTP static upload + production deployment to Vercel (`src/vercel.ts`), server RPC extensions (`rubric/publishState`, `rubric/publish`), `Folder | Vercel` destination toggle + live URL display + `Open` in browser in `app/src/publish.rs`, offline unit/headless/server tests, Paper & Ink `--snap` visual verification, release build.
- **Out of scope (post-submission / Vercel X):** OAuth browser login, Settings UI for pasting a Vercel token, custom domains, Cloudflare Pages, deployment history list.

## Find-outs before coding

1. Inspect `app/tests/headless.rs` around lines 10454–10820 (all existing Publish window tests, especially `publish-body` / `publish-scroll` height checks) and `app/tests/server.rs` around lines 93 and 1290 so the new `Folder | Vercel` row preserves every existing invariant.
2. Confirm how `app/src/sites.rs::show_folder` spawns `xdg-open` / `open` via `spawn_reaped` and add a matching `open_url(url: &str)` helper (validating `http://` or `https://` scheme before spawning).
3. Check `src/build.ts` (`buildSite`, `lastPublished`, `PUBLISHED`) and `src/hugo-config.ts` (`PUBLISH_DIR`, `HUGO_RELATIVEURLS`) to confirm how a Vercel build writes into `.rubric/publish/vercel` without colliding with a site's local `public/` folder or custom publish folder.

## 1. Vercel static deployer (`src/vercel.ts`)

Pure Bun TypeScript module using `fetch` and `Bun.CryptoHasher("sha1")`. Zero npm dependencies, zero CLI calls.

### Token & scope resolution
Mirror `src/jev.ts` (`jevKeyPath` / `resolveJevKey`) exactly:
- `vercelTokenPath(env = process.env)`: `$XDG_CONFIG_HOME/rubric/vercel.token` (or `~/.config/rubric/vercel.token`).
- `resolveVercelToken(env = process.env)`: `env.VERCEL_TOKEN?.trim()` first, else trimmed file contents at `vercelTokenPath(env)`, else `undefined`.
- `vercelTeamId(env = process.env)`: `env.VERCEL_TEAM_ID?.trim() || undefined` (appended as `teamId=<id>` query parameter when present).
- Never log, return, or serialize the token anywhere.

### Project name (`vercelProjectName(siteRoot, configText)`)
- Prefer `title` from `hugo.toml` (parsed via `Bun.TOML.parse`), falling back to `basename(siteRoot)`.
- Normalize to Vercel's project slug rules: lowercase, non-`[a-z0-9]` runs collapsed to `-`, strip leading/trailing `-`, cap at 100 chars, fallback `"rubric-site"`.
- Once a site has been deployed to Vercel, reuse the saved `vercel.project` from `.rubric/published.json` so subsequent publishes update the same production project and stable `https://<project>.vercel.app` URL.

### Upload & production deploy (`deployToVercel(dir, opts)`)
Parameters: `{ token, project, teamId?, apiBase = "https://api.vercel.com", fetchImpl = fetch, pollMs = 500, timeoutMs = 45_000 }`.

1. **Collect files** recursively under `dir`:
   - Convert relative paths to POSIX forward slashes (`posts/first/index.html`).
   - Skip Rubric's internal marker `.rubric-built` and `.DS_Store`.
   - Compute `{ file, sha, size, bytes }` for each file (`new Bun.CryptoHasher("sha1").update(bytes).digest("hex")`).
   - Include a synthetic root `vercel.json` (`{"trailingSlash":true}\n`) **only if** the site did not already emit one, so Hugo's relative links (`./css/...`, `../../css/...`) resolve cleanly even if a visitor omits a trailing slash on `/posts/slug`.
2. **Upload files** with bounded concurrency (e.g. 8 in flight):
   - `POST ${apiBase}/v2/files` (with `?teamId=...` if set)
   - Headers: `Authorization: Bearer ${token}`, `Content-Type: application/octet-stream`, `Content-Length: ${bytes.byteLength}`, `x-vercel-digest: ${sha}`
   - Treat any `2xx` (`200` already exists or `201` uploaded) as success.
   - Surface `401`/`403` cleanly as `"Vercel token refused"`.
3. **Create production deployment:**
   - `POST ${apiBase}/v13/deployments?skipAutoDetectionConfirmation=1` (plus `&teamId=...` if set)
   - JSON body:
     ```json
     {
       "name": "<project>",
       "files": [{ "file": "index.html", "sha": "...", "size": 123 }],
       "target": "production",
       "projectSettings": {
         "framework": null,
         "buildCommand": null,
         "installCommand": null,
         "outputDirectory": null
       }
     }
     ```
   - `target: "production"` is required so the live URL is publicly readable without Vercel preview auth.
4. **Poll until ready:**
   - If the create response already has `readyState === "READY"`, finish immediately.
   - Otherwise poll `GET ${apiBase}/v13/deployments/${id}` every `pollMs` until `readyState === "READY"`, `"ERROR"`, `"CANCELED"`, or `timeoutMs` elapses.
   - Pick the live URL: prefer the first non-empty string in `alias` (the stable production alias like `<project>.vercel.app`), falling back to `url`. Normalize with `https://` prefix.
   - Return `{ url, project, id }` or `{ error }` (concise factual one-liner, never dumping raw JSON).

## 2. Build record & server RPCs (`src/build.ts`, `src/server/main.ts`)

### `.rubric/published.json` (`src/build.ts`)
Keep the existing `{ at, out }` fields untouched and add an optional `vercel` field:
```ts
export interface VercelPublished {
  at: string;
  url: string;
  project: string;
}

export interface PublishedRecord {
  at?: string;
  out?: string;
  vercel?: VercelPublished;
}
```
- `lastPublished(root)` reads `.rubric/published.json` and returns `{ at?, out?, vercel? }` (returning `undefined` only when the file is missing/unparseable). Keep existing callers working cleanly (`at` and `out` remain present after folder builds).
- When `buildSite` writes `.rubric/published.json`, preserve any existing `vercel` record instead of wiping it.
- Add a small helper `recordVercelPublish(root, vercel: VercelPublished)` that preserves existing `at`/`out` while updating `vercel`.
- Add an option `record?: boolean` (default `true`) on `buildSite()` so a Vercel build can run `buildSite(site, { out: join(root, PUBLISH_DIR, "vercel"), cache, say: () => {}, record: false })` — building cleanly into `.rubric/publish/vercel` without refusing on a custom folder or clobbering the writer's local `public/` folder or folder `Last` timestamp.

### LSP requests (`src/server/main.ts`)
- **`rubric/publishState`:** keep all existing fields (`address`, `at`, `problems`, `posts`, `pages`, `drafts`) unchanged, and add:
  ```json
  "vercel": {
    "ready": true,
    "project": "my-site",
    "url": "https://my-site.vercel.app",
    "at": "2026-12-04T14:02:00.000Z"
  }
  ```
  - `ready`: `opts.stub ? true : Boolean(resolveVercelToken())` (so `--stub` and Rust server tests exercise the full Vercel UI/RPC path offline; also allow `RUBRIC_STUB_NO_VERCEL=1` if a test needs `ready: false`).
  - `project`: saved `published?.vercel?.project ?? vercelProjectName(site.root, readConfig(site.root))`.
  - `url` / `at`: from `published?.vercel ?? null`.
- **`rubric/publish`:** accept `{ out?: string, target?: "folder" | "vercel" }`:
  - Default (`target` omitted or `"folder"`): exact existing behavior.
  - `target === "vercel"`:
    1. Build static site into `join(workspace.site.root, PUBLISH_DIR, "vercel")` with `record: false`. If Hugo fails, return `{ error }`.
    2. If `opts.stub`: construct deterministic `url = "https://" + project + ".vercel.app"` without network.
    3. Otherwise resolve token via `resolveVercelToken()`. If missing, return `{ error: "VERCEL_TOKEN not set" }`. Call `deployToVercel(outDir, { token, project, teamId: vercelTeamId() })`.
    4. On success, call `recordVercelPublish(root, { at, url, project })` and return `{ at, url, project, problems: built.problems }`.
    5. Serialize through the existing `publishing` guard so only one publish runs at a time.

## 3. Publish window UI (`app/src/publish.rs`, `app/src/sites.rs`)

Follow `CLAUDE.md` and `docs/workflow.md` strictly: American English, shortest factual text, never address the writer, Lucide SVGs only, instant hover/press, no colored borders or pill badges.

### State & protocol (`app/src/publish.rs`)
- Add `Target` enum (`Folder` default, `Vercel`).
- Extend `Publish` and `Snapshot`:
  - `target: Target` (defaults to `Target::Folder` so all existing folder tests stay green; reset to `Target::Folder` on site switch in `publish::reset`).
  - `vercel_ready: bool`
  - `vercel_project: Option<String>`
  - `vercel_url: Option<String>`
  - `vercel_at: Option<String>`
- Extend `Ask`:
  - `Ask::Target(Target)` — switches `s.publish.target`, clears transient `s.publish.outcome` (when not running), and calls `sync(s)`.
  - `Ask::OpenUrl` — opens `s.publish.vercel_url` via `crate::sites::open_url`.
- In `publish::run(s)`:
  - If `s.publish.target == Target::Vercel && !s.publish.vercel_ready`, return early (do nothing).
  - Save the open document (and clear `draft: true` if `include`, identical to folder publish).
  - Send `rubric/publish` with `{ "target": "vercel" }` when `Target::Vercel`, else existing `{ "out": ... }` when `Target::Folder`.
- In `publish::answered`:
  - Parse `vercel.{ready, project, url, at}` on `rubric/publishState`.
  - On `rubric/publish` success: when `url` is present in response, update `s.publish.vercel_url`, `s.publish.vercel_project`, `s.publish.vercel_at`; otherwise update `s.publish.at` as before.
- In `publish::reset(s)`: clear `target` (back to `Folder`), `vercel_ready`, `vercel_project`, `vercel_url`, `vercel_at`.

### Layout (`publish::view`)
- Keep the floating fixed-size window (`WINDOW_WIDTH = 420.0`). Bump `WINDOW_HEIGHT` modestly if needed (e.g. `396.0`) so the `To` section with the destination switcher + `Draft` + `With it` + `Last` fits cleanly without unnecessary scrolling, while verifying `app/tests/headless.rs`'s scroll-overflow test still passes.
- In the `To` section:
  - Top line: `chrome::segmented` with `Folder` | `Vercel` (disabled while `snap.running`).
  - Second line:
    - When `Target::Folder`: exact existing path (`fit_end`), `Open` (when `done`), `Change…`.
    - When `Target::Vercel`:
      - If `!snap.vercel_ready`: caption `VERCEL_TOKEN not set` in `p.ink2`.
      - If `snap.vercel_ready`: display live host (`vercel_url` stripped of `https://`) in `p.ink`, or `<project>.vercel.app` in `p.ink2` before first publish; show `chrome::secondary("publish-open-url", "Open", None, &p)` calling `Ask::OpenUrl` whenever `vercel_url.is_some()`.
- `Last` section: shows `vercel_at` when `Target::Vercel`, else `at` (`Never` when absent).
- Footer:
  - Running text: `Publishing · {} s` for `Target::Vercel`, `Building · {} s` for `Target::Folder`.
  - Done text: `✓ Published` (same check icon).
  - Primary button (`Publish` / `Retry`): disabled when `snap.running || (snap.target == Target::Vercel && !snap.vercel_ready)`. Guard `Key::Enter` with the same check!
- Add `--snap` scenes to `publish::SCENES`:
  - `vercel` (ready, never published)
  - `vercel-published` (ready, `Outcome::Done`, `https://first-kitchen.vercel.app`, `Open` visible)
  - `vercel-no-token` (`vercel_ready: false`, `Publish` disabled)
  - `vercel-publishing` (`running: true`, `secs: 3`)

### URL opener (`app/src/sites.rs`)
- Add `pub fn open_url(url: &str)` accepting only `http://` or `https://` URLs and calling `spawn_reaped(Command::new(cmd).arg(url))` (`open` on macOS, `xdg-open` on Linux).

## 4. Verification & checks

1. **Offline TypeScript tests (`test/vercel.test.ts` + `test/publish.test.ts`):**
   - Token resolution precedence (`VERCEL_TOKEN` env > XDG `vercel.token` file > `undefined`).
   - Project slug normalization (punctuation, uppercase, unicode/spaces, empty fallback, length cap).
   - File collection skips `.rubric-built` and `.DS_Store`, computes accurate SHA-1, injects `vercel.json` with `trailingSlash: true` when absent.
   - Mocked `fetch` deploy happy path: parallel `/v2/files` upload (200 & 201), `/v13/deployments` with `target: "production"` and `framework: null`, polling `BUILDING` → `READY`, preferring `alias[0]`.
   - Error paths: missing token, `401`/`403` token refused, `ERROR` deployment state, timeout, network throw.
   - Server RPC round-trip (`openSiteServer` with stub / mocked deployer): `rubric/publishState` includes `vercel`, `rubric/publish` with `target: "vercel"` writes `.rubric/published.json` without clobbering folder `at`/`out` or `public/`.
2. **Rust tests (`cargo test` and `cargo test -- --ignored` in `app/`):**
   - Unit tests for `open_url` scheme validation and `publish` target switching / `vercel_ready` gating / `Key::Enter` disabled without token / `reset` clearing Vercel fields.
   - Headless UI tests in `app/tests/headless.rs` verifying `Folder | Vercel` switch, `Open` button visibility on live URL, and zero regressions on existing folder publish tests.
   - Server integration test in `app/tests/server.rs` verifying `rubric/publish` with `target: "vercel"` against `--stub` builds and returns a live URL without touching `public/`.
3. **Visual checks (Paper and Ink):**
   - Capture `--snap` screenshots in both Paper and Ink for `vercel`, `vercel-published`, `vercel-no-token`, `vercel-publishing`, and `published` (to verify Folder looks clean too), and inspect every screenshot visually.
4. **Full suite + release build:**
   - `bun run typecheck`
   - `bun test`
   - `cargo test` in `app/`
   - `cargo test -- --ignored` in `app/`
   - `cargo build --release` in `app/`
5. **No live API calls & no `.env` access:**
   - Do not read, print, or commit `.env`, and do not deploy to a live Vercel account during the builder sitting. Stop once all checks pass and give David the exact command to live-test with his `VERCEL_TOKEN`.

# Alter image (`static/media/` and `Alter image…`)

Written 2026-12-09 on branch `animate-media`. Worked per [workflow.md](workflow.md) in two sittings (one commit per sitting, merged to `main` when done).

## Goal

Let a writer alter any picture inside a `::: figure` block—retouching/editing the **Photo** (*"make this woman's hair blond"*, *"add garnishing to this plate"*), turning it into subtle living **Motion** (*"subtle movement, life"*, *"animate the flames on his sword"*), or redrawing it as an animated **Vector** illustration—using the drafter harnesses already installed, with zero new API keys required in Sitting 1, clean site-local storage, and zero unkept drafts leaking into `static/` or Vercel deploys.

## Decisions (settled by David, 2026-12-09)

1. **Reusable CSS framing stays in `Change…` / `::: new:`.** General motion/frame styles around *any* photo (`figure--museum-print`, Ken Burns, sway) stay reusable parts/variants in `parts/`. One-off alterations of *a specific picture* are media assets, never `parts/`.
2. **One folder per kept altered image: `static/media/<name>/`.**
   ```text
   static/media/
     plate-garnished/
       original.jpg     # copy of the source picture (1-click revert)
       media.webp       # Photo mode (edited raster image: .webp / .png / .jpg)
     emperor-flames/
       original.jpg     # copy of the source picture (video poster + reduced-motion fallback)
       media.mp4        # Motion mode (seamless looping web video)
     dog-sketch/
       original.jpg     # copy of the source picture (reduced-motion fallback)
       media.svg        # Vector mode (animated SVG illustration)
   ```
   - Only web assets (`original.<ext>`, `media.<ext>`) live in `static/media/<name>/`. No YAML or logs are published to `public/` or Vercel.
   - The original photo in `static/images/` is never overwritten.
   - Unkept takes and overwritten history live in gitignored `.rubric/media/` (never published).
3. **Markdown syntax: extension-free `media=<name>` on `::: figure`.**
   ```markdown
   ::: figure media=emperor-flames
   ![The emperor](/images/emperor.jpg)

   Caption text.
   :::
   ```
   - Works identically whether the block still holds `![...](/images/emperor.jpg)` or is empty (`::: figure media=emperor-flames` + optional caption), because `original.<ext>` lives inside `static/media/<name>/`.
   - Upgrading `emperor-flames` from `media.webp` or `media.svg` to `media.mp4` updates every post referencing `media=emperor-flames` automatically with zero Markdown edits.
   - Any `media.webp` / `media.png` / `media.svg` is also a normal static file under `/media/<name>/media.<ext>`.
4. **Synthetic `media` setting (like `variant=`) — no `catalog.yaml` bump.**
   - Do **not** add `media` to `figure.settings` in `catalogs/universal/catalog.yaml` (that would break `missingSettings()` on existing kept `figure--*` variants like `figure--museum-print` and require a local-decider retrain).
   - Inject `media` dynamically from `static/media/` (mirroring `withOwn()`'s `variant` pattern), so the **`Media`** menu row appears automatically whenever `static/media/` has kept entries and stays hidden when empty.
5. **Colors inside `static/media/*/media.svg`.** Full literal colors are **allowed** inside animated SVG artwork (unlike UI `parts/`, which are slots-only), so an animated vector version of a picture actually looks like the picture. `<script>`, inline `on*` event handlers, `javascript:` URIs, `<foreignObject>`, external URLs, and embedded `data:image/` rasters remain strictly forbidden.
6. **Site-local V1; Takes & in-place updates.**
   - V1 is site-local (`static/media/`).
   - Iterating reuses Rubric's **Takes / Reroll / Keep / Revert** flow in `.rubric/media/drafts/`. Updating an already-kept media asset preserves the current kept copy as **Original**; clicking **Keep** archives the replaced files into `.rubric/media/history/<name>-<timestamp>/` and updates `static/media/<name>/` in place (**Keep as new** creates a second named folder when the writer wants both).

---

## Three modes in `Alter image…`

Inside `Alter image…`, one clean prompt box with an explicit 3-option mode picker (`Photo` | `Motion` | `Vector`):

| Mode | Example writer prompt | Output | Sitting 1 backend (zero new API keys) | Sitting 2 backend (optional) |
|---|---|---|---|---|
| **Photo** | *"make this woman's hair blond"*, *"add garnishing to this plate"* | `media.webp` / `media.png` | **`agy` (Antigravity) harness** via its built-in `image-generator` subagent | Direct Gemini / OpenAI image-edit API or local RTX 5090 HTTP endpoint (for users without `agy`) |
| **Motion** | *"subtle movement, life"*, *"animate the flames on his sword"* | `media.mp4` | **All 5 harnesses** (`claude`, `codex`, `opencode`, `agy`, `pi`): harness inspects `source.<ext>` and outputs a self-contained `animate.py` script using our tiny `rubric_anim.py` helper (`numpy` + `ffmpeg`), executed by Rubric in an isolated temp folder | Generative image-to-video (Veo / cloud video API or local RTX 5090 LTX-Video / Wan) for full-body character action |
| **Vector** | *"turn this sketch into an animated drawing"* | `media.svg` | **All 5 multimodal harnesses**: inspects `source.<ext>` and returns a validated looping `<svg>` | — |

---

## Architecture & data contracts

### 1. Media registry (`src/media.ts`)

Mirror `src/parts.ts`:

- `MEDIA_DIR = "static/media"`
- `MEDIA_DRAFTS = ".rubric/media/drafts"`
- `MEDIA_HISTORY = ".rubric/media/history"`
- `MEDIA_LOGS = ".rubric/logs/media.jsonl"`
- Valid media names match `NAME` (`^[a-z][a-z0-9-]*$`).
- `readMedia(root)`: scans `static/media/<name>/`. Each valid folder contains one `media.{webp,png,jpg,jpeg,svg,mp4,webm}` (`kind: "image" | "svg" | "video"`) and an optional `original.{jpg,jpeg,png,webp,avif,gif}`. Returns `{ kept: Record<string, MediaEntry>, problems: string[] }`.
- `writeHugoTree()` (in `src/parts.ts` / `src/server/workspace.ts`): writes `.rubric/hugo/data/media.json` mapping each kept media name—plus any active preview take (`__draft_<id>`)—to `{ file, kind, original, mime }`:
  - Kept media resolves to `/media/<name>/media.<ext>` and `/media/<name>/original.<ext>`.
  - Active preview takes are staged into `.rubric/hugo/static/_rubric-media/<id>/` (live preview only; `rubric build` never includes unkept drafts).

### 2. Core & diagnostics (`src/core/`)

- `MEDIA = "media"` alongside `VARIANT = "variant"`.
- `withMedia(catalog, media)` (in `src/core/catalog.ts`, called from `src/site.ts` right after `withOwn()`):
  - When `media` is non-empty, attaches a synthetic choice setting `media` on `figure` (`original`: `"the picture as it is"`, plus each kept media name).
  - Never sent to Jev or the local decider (`questions.ts` and `src/local-decider.ts` skip `media`, leaving `local-decider.ts`'s catalog fingerprint completely unchanged).
- `src/core/diagnostic.ts`: add `"gone-media"` to the `Code` union.
  - If `::: figure media=foo` references a `foo` not in `static/media/` (and not an active draft preview), emit `"gone-media"` (`"No media named foo"`) and strip `media=` in `preprocess.ts` so Hugo still builds cleanly showing the original image.
  - `media=` on non-`figure` parts produces the normal `"unknown-setting"` warning.

### 3. Hugo rendering (`catalogs/universal/layouts/_partials/rubric/`)

Handle `media` **once** before drawing `figure` (and every `figure--*` variant):

- `settings.html`: allow `media` as a pass-through string parameter on `figure` and any `figure--*` variant.
- `shortcode.html`: when the part family is `figure` (`eq .Name "figure"` or `hasPrefix .Name "figure--"`) and `$s.media` resolves to `$m` in `hugo.Data.media`:
  - Determine `$orig` (`$m.original` or fallback to the first `<img>`'s `src` in `$inner`) and preserve `$alt` from the first `<img>` in `$inner`.
  - Build `<span class="part-figure-media" data-media-kind="{{ $m.kind }}">`:
    - `kind == "image"`: `<img class="part-figure-altered" src="{{ $m.file | relURL }}" alt="{{ $alt }}">` (zoomable in lightbox just like a normal figure image!).
    - `kind == "svg"`: `<img class="part-figure-motion" src="{{ $m.file | relURL }}" alt="{{ $alt }}">` + optional `<img class="part-figure-still" src="{{ $orig | relURL }}" alt="{{ $alt }}">` (shown under `prefers-reduced-motion: reduce`).
    - `kind == "video"`: `<video class="part-figure-motion" autoplay loop muted playsinline{{ with $orig }} poster="{{ . | relURL }}"{{ end }}><source src="{{ $m.file | relURL }}" type="{{ $m.mime }}"></video>` + optional `<img class="part-figure-still" src="{{ $orig | relURL }}" alt="{{ $alt }}">` (shown under `prefers-reduced-motion: reduce`).
  - If `$inner` contains an `<img>`, replace that first `<img>` with `.part-figure-media`; if `$inner` has no `<img>`, prepend `.part-figure-media` before any caption.
  - Ensure `figure.html` does not wrap `video` in `<a class="part-figure-zoom">` (which would break lightbox), while keeping lightbox zoom working for `image` (and normal still figures).
- Add minimal CSS in `assets/css/parts/figure.css` (and shared reduced-motion styling so `figure--*` variants inherit it):
  ```css
  .part-figure-media { display: block; }
  .part-figure-media .part-figure-altered,
  .part-figure-media .part-figure-motion { display: block; width: 100%; height: auto; }
  .part-figure-media .part-figure-still { display: none; width: 100%; height: auto; }
  @media (prefers-reduced-motion: reduce) {
    .part-figure-media:has(.part-figure-still) .part-figure-motion { display: none; }
    .part-figure-media:has(.part-figure-still) .part-figure-still { display: block; }
  }
  ```

### 4. Motion runner (`rubric_anim.py` + `ffmpeg`) & validation

Observed environment on this machine: `/usr/bin/ffmpeg`, `/usr/bin/python3` with `numpy` installed (`PIL`, `cv2`, `scipy` are **not** installed in system `python3`).

- **Zero-dependency helper (`rubric_anim.py` copied into isolated `work/`):**
  - `load_rgb(path) -> np.ndarray` (H×W×3 `uint8`, decoded via `ffmpeg` so JPEG/PNG/WebP/AVIF all work without Pillow!)
  - `bilinear_warp(img, dx, dy) -> np.ndarray` (pure `numpy` smooth sub-pixel displacement field helper, so scripts never need `cv2` or `scipy`!)
  - `save_mp4(frames, out_path, fps=24)` (pipes RGB24 frames to `ffmpeg`, forces even width/height, `-c:v libx264 -pix_fmt yuv420p -crf 23 -movflags +faststart -an`, caps duration `<= 8s` and frames `<= 240`).
- **Execution safety (`src/server/alter.ts`):**
  - The drafter harness runs with **no shell** (existing Rubric isolation intact) and returns `animate.py` + `name` (in `fast` or `tools` mode).
  - **Rubric** executes `python3 animate.py` strictly inside the isolated temp `work/` dir with a hard timeout (e.g. `60s`), minimal scrubbed env (no `.env` / API keys), and verifies output `media.mp4` exists, is valid H.264 (`ffprobe`), `> 0` bytes, and `<= 8 MB`.
  - If `animate.py` fails (syntax/runtime error or missing output), Rubric feeds the stderr back to the drafter for **1 automatic retry** (exact same retry contract as part drafting).
- **SVG validation (`validateMediaSvg` in `src/media.ts`):**
  - Valid `<svg ... viewBox="...">...</svg>`, no `<script`, no `on*=` attributes, no `javascript:`, no `<foreignObject`, no external URLs, no `data:image/` embedded rasters, `<= 256 KB`, includes CSS `@keyframes` or SMIL motion and `prefers-reduced-motion: reduce`.
- **Photo validation (`validateMediaImage` in `src/media.ts`):**
  - Valid image file (PNG/JPEG/WebP magic bytes, non-empty, `<= 15 MB`), optionally normalized to `.webp` or kept as `.png`/`.jpg` with clean web sizing.

---

## Sitting 1 — Foundation + `Photo` (`agy`) + `Motion` (all harnesses) + `Vector` (all harnesses)

### Mandatory find-outs before coding

1. **Multimodal image input across all 5 drafter harnesses (`src/server/harness.ts`):**
   Verify via `--help` / non-paid inspection how each installed CLI (`claude`, `codex`, `opencode`, `agy`, `pi`) safely receives a local image inside `work/` without enabling shell/web/external filesystem access (e.g. `claude` stream-json image block or read-only `Read` of `source.<ext>` inside `work`, `codex exec -i <file>`, `opencode run -f <file>`, `agy` reading `source.<ext>` in `work`, `pi` `@<file>`). Return a clear factual error (`"This drafter cannot read images"`) for any harness that lacks safe headless image input.
2. **`agy` `image-generator` subagent in `AGY_GATE` (`src/server/harness.ts`):**
   Verify how `agy --new-project --mode accept-edits` invokes `invoke_subagent` with `TypeName: "image-generator"` and what tool name/parameters `PreToolUse` receives in `AGY_GATE`, so Photo mode can allow **strictly** reading `source.<ext>`, invoking `image-generator`, and copying the generated image to `work/media.<ext>`—and nothing else. (Note: no paid/live calls required to inspect tool schema/CLI flags; if a 1-call sanity check is needed, ask David first or document in "What nobody saw running yet".)
3. **Existing `figure` part menu & draft/take protocol (`src/server/workspace.ts`, `src/server/lsp.ts`, `app/src/part.rs`, `app/src/state.rs`):**
   Inspect how `Change…`, `Takes`, `Keep`, `Reroll`, and `Cancel` flow between `app/` and the server so `Alter image…` and the `Media` picker reuse the exact same UI grammar and minimal new Rust code.

### What to build in Sitting 1

1. **`src/media.ts`:** `readMedia()`, `mediaHugoFiles()`, `stageMediaPreview()`, `validateMediaSvg()`, `validateMediaImage()`, `keepMedia()` (writes `static/media/<name>/{original.<ext>, media.<ext>}`, archives overwritten version to `.rubric/media/history/`), `readMediaTakes()`, `rubric_anim.py` helper source.
2. **Core & Hugo:**
   - `withMedia()` in `src/core/catalog.ts` + wired in `src/site.ts` (never in `catalog.yaml`, never sent to Jev or `local-decider.ts`, never breaks `missingSettings()` on existing `figure--*` variants).
   - `"gone-media"` in `src/core/diagnostic.ts` + graceful fallback in `src/core/preprocess.ts`.
   - `settings.html`, `shortcode.html`, `figure.html`, `figure.css` rendering `image`, `svg`, and `video` across `figure` and all `figure--*` variants (with `prefers-reduced-motion` still fallback and empty-body `::: figure media=<name>` support).
3. **Server alteration pipeline (`src/server/alter.ts`, `src/server/harness.ts`, `src/server/workspace.ts`, `src/server/lsp.ts`):**
   - Multimodal image input support in `src/server/harness.ts` + tightened `Photo` mode `AGY_GATE` allowing `image-generator` on `agy` (auto-selecting `agy` for `Photo` mode if installed when the active drafter is non-`agy`, or returning a clear factual error `"Install Antigravity to edit photos"` if `agy` isn't installed).
   - Briefs + execution + 1 auto-retry for all 3 modes:
     - `Photo`: `agy` + `image-generator` → `media.{webp,png,jpg}`
     - `Motion`: active harness → `animate.py` using `rubric_anim.py` (`numpy` + `ffmpeg`) → sandboxed `python3` execution → validated `media.mp4`
     - `Vector`: active harness → validated `media.svg`
   - `--stub` / `RUBRIC_STUB=1` returns valid deterministic stub outputs for all 3 modes (`Photo` PNG, `Motion` MP4 via `ffmpeg` or tiny valid clip, `Vector` animated SVG) at `$0`.
   - Live preview of unkept takes in `.rubric/media/drafts/`; Keep writes `static/media/<name>/` and sets `media=<name>` on the `::: figure` opener line.
4. **Desktop app UI (`app/`):**
   - On `::: figure` (and `figure--*` variants):
     - **`Media`** choice row (`Original` + kept items from `static/media/`) whenever `static/media/` is non-empty.
     - **`Alter image…`** action beside `Change…` (Lucide icon, regular weight, no pills/ALL CAPS/shortcut caps; disabled with short factual reason when the figure has no local image yet).
     - Inside `Alter image…`: compact **`Photo` / `Motion` / `Vector`** mode selector + inline prompt field (defaults to `Photo` when `agy` is installed, else `Motion`).
     - While running / ready: spinner + elapsed seconds in status bar, dimmed figure during generation, Takes switcher (`Original`, `Take 1`, `Take 2`, …), **Reroll**, **Keep** (and **Keep as new** when updating an existing media entry), and **Cancel** — matching part drafting's exact visual grammar.
   - Follow all `docs/workflow.md` UI rules and visually inspect headless `--snap` screenshots in both **Paper** and **Ink**.

### Verification for Sitting 1

- `bun run typecheck` (0 errors)
- `bun test` (including new unit + Hugo build tests covering: `static/media/` discovery, `image`/`svg`/`video` Hugo rendering, `figure--*` variant compatibility with `media=`, empty-body `::: figure media=...`, `gone-media` fallback, `validateMediaSvg` rejecting `<script>`/`on*`/external URLs/`data:image/`, real `rubric_anim.py` + `ffmpeg` execution test on a tiny test PNG producing a valid `yuv420p` H.264 MP4, and stub end-to-end `Alter image…` → Take → Reroll → Keep → in-place update history archive across `Photo`, `Motion`, and `Vector`)
- `cargo test` in `app/` and `cargo test -- --ignored` in `app/`
- Visual inspection of `--snap` screenshots in both **Paper** and **Ink**
- Zero live paid API calls (`0`), zero leftover processes, do not commit.

---

## Sitting 2 — Optional direct cloud & local RTX 5090 backends

Queued behind Sitting 1 after David tests `Alter image…` live in the app.

1. **Direct `Photo` backends (optional in Settings):** Gemini image-edit API / OpenAI `gpt-image-1` / local RTX 5090 HTTP endpoint (FLUX Kontext / Qwen-Image-Edit) so users without `agy`—or writers wanting faster 5s direct edits—can run `Photo` mode directly.
2. **Generative `Video` backend (optional in Settings):** Pluggable Veo / Kling / Runway cloud API or local RTX 5090 HTTP endpoint (LTX-Video / Wan2.2 / ComfyUI) for full-body action motion (*"make the dog jump over the fence"*), normalized with `ffmpeg` into the exact same `static/media/<name>/media.mp4` slot.

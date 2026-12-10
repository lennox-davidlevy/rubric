# Custom themes: Theme Studio

Written 2026-12-09. A plan in two sittings on one branch (`custom-themes`), worked per [workflow.md](workflow.md). It builds the engine sketched in [theme-studio.md](theme-studio.md) against the Claude Design screens (the "Theme Studio" group in the Rubric design; local copy in `reference/rubric-design/round-studio/`, pictures in `shots-studio/`). Not started.

A writer describes a theme, or points at a website, a PDF, pictures or words, and gets a theme of their own: the same four pieces every catalog theme is made of (palette, pairing, scale, skin), kept in the site, drawn by the same layout, and passing the same checks.

## Decided (David, 2026-12-09)

1. **References:** any mix of website, PDF (chosen pages, or picked for the writer), pictures and words, collapsed into one bundle of downscaled PNGs (plus a compact Style DNA JSON for a website) and given to the existing harness with its picture support.
2. **Fonts:** matching Google Fonts downloaded into `themes/<name>/fonts/` (with `SOURCES.txt` noting family, fetched address, and date) when the theme is made, the built-in pairings, or the writer's own `.woff2`/`.ttf`. A built site makes no request to anyone.
3. **Surface:** CSS and inline SVG ornaments only (`None`, `Subtle`, `Rich`). No generated textures. The writer's own files in `themes/<name>/assets/` are allowed.
4. **Flow:** a Theme Studio view in the left column, from `New theme…` in the picker and `Edit…` on a custom theme, with the page beside it. Brief, Generating, Review and refine.
5. **Names:** chosen by the model, short and descriptive; a filler-stripping fallback; never a cut-off prompt.
6. **One comprehensive Sample view (no separate Specimen):** the Theme picker and Theme Studio share the exact same upgraded **Sample** page — a comprehensive, self-contained showcase of all 9 components (`header`, `prose`, `quote`, `callout`, `figure`, `cards`, `table`, `code`, `footer`) with its own built-in header and footer (independent of whatever is in `rubric.md`). Keep the existing Sample/Post toggle; do not add a 3-way `Post | Sample | Specimen` switch.
7. **Custom themes are always shared across Rubric:** keeping (or editing and keeping) a custom theme writes it both into `<site>/themes/<slug>/` and into the user's shared theme shelf (`$XDG_CONFIG_HOME/rubric/themes/<slug>/`). Every site sees all shelf themes under `Custom` in the picker, can live-preview them, and copies one into its own `themes/<slug>/` when chosen so every site folder stays self-contained for `rubric build` and publishing. No `Add to every site` action is needed.
8. **Per-component refinement is for this custom theme only:** accepting, noting, or rerolling individual components (including `More parts`) only edits CSS slices in that custom theme (`themes/<slug>/slices/<part>.css`). New parts stay in the standard editor/Parts flow.
9. **`Remove…` on a custom theme:** refused while the site's `rubric.md` names it; otherwise `Remove` / `Keep`, moving the site's copy to `.rubric/logs/removed/` and removing it from the shared shelf (other sites that already copied it keep working).
10. **Leaving with unkept takes:** they stay (one unfinished theme a site), and `New theme…` reattaches to it; `Discard` asks nothing.
11. **Not in these two sittings:** `Start` (`From scratch` | `Based on Paper`), and multiple takes per call. A dark theme gets a light twin (`light.yaml`, the reply's or `lightTwin`), so `theme-switch` is drawn for every theme.
12. **The server's writing rule:** `CLAUDE.md` updates to include `themes/<slug>/` (and the shared shelf) when `custom-themes` merges to `main`.

## The design, judged

Read from the 14 cards and their markup. What is kept is built as drawn.

**Keep**

- `New theme…` as a quiet button in the picker's header; `Custom` above `Built-in`; the row's `ellipsis`.
- The studio in the writing pane's place, `‹ Themes` back, the page untouched beside it.
- Brief: one multiline field, reference rows with a kind icon and an `x`, a PDF's `Pages` field, `Fonts` and `Ornaments` as segmented switches, `Create theme` beside the drafter note.
- Generating: one line (spinning `loader-circle` via `LoopSpec::rotation(1.0)` matching `app/src/lib.rs`, phase, clock, `Stop`) with the brief greyed under it. The clock is `draft::drafting`'s.
- Review: the name as a field, takes, `Keep` / `Reroll` / `Discard`, six swatches, the fonts line, a whole-theme note with `Apply`, and (in Sitting 2) components as rows that open in place.

**Trim or change**

| On the screens | Problem | Do instead |
|---|---|---|
| The page dims under a busy overlay with a spinner on it | The page is a native web view above everything the app draws; the app cannot draw on it | No overlay. The left column says it is drafting; the page stays as it was |
| Quote lit on the Specimen by a hairline | Drawn by the page itself, not Rune | Sitting 2, through `rubric-live.js` and SSE `highlight` (`[data-rubric-lit]`, already built for frame parts) |
| `AA contrast` with a check | Always true: the solver makes it so. A fact the writer cannot act on | Cut. How contrast is kept belongs on the one page that says how Rubric works |
| `3 of 9` | A number nobody acts on | Cut |
| `More parts (35)`, `References (3)` | Counts nobody acts on; the first is also wrong (the catalog has 66 parts) | `More parts`. Cut `References` from Review: `‹` to the brief shows them |
| `Light | Dark` | Not in these two sittings | Not built |
| `Start` | Not in these two sittings | Not built |
| `replace` beside the fonts line | Not in the vendored Lucide set, and what it opens is not drawn | Cut. A whole-theme note changes fonts |
| A picture's thumbnail in its row | The app draws no pictures in rows today | The `image` icon, as the other kinds have theirs |
| Dropping files on the window | The app takes no drops | The three icons open the portal's file dialog (`tx.open_file`); a website is typed into a row |
| The Specimen pulled back to fit | A second zoom state to keep right | Drawn at the page's own size, scrolled |
| `Prose and headings` | Not a part | Still a component, named `Prose`; its slice is `prose.css` |
| Bold `2` and bold `Paper` | Allowed: bold marks the one current item | Keep |

**Bugs in the drawing itself, not in the idea.** `Start`, `Fonts`, `Ornaments` and `Post | Sample | Specimen` draw empty: their lists are bound with doubled braces (`{{ {{ st.start }} }}`, `RubricWindow.dc.html` lines 541–563). The reference rows' `x` draws as a slash and the picture icon is not Lucide's `image`. The builder builds from this plan, not from those pixels.

**Linux and the web view.** The `ellipsis` menu is a `Panel` and must land inside the left column (it does at 300 px and wider; check `NARROW`). The file dialog is the portal's own window. The studio counts as covering in `covered()`, so a press on the page does not close it, as for the picker.

## What the audit found

- **A theme is four files Hugo finds by name.** `themes.yaml` is mounted as `data/themes.yaml`; `themes/palettes` and `themes/pairings` as data folders; CSS is `assets/css/{palettes,pairings,scales,skins}/<name>.css`; fonts are `static/fonts/`. `rubric/theme.html` reads `hugo.Data.themes`; `baseof.html` and `rubric/light-side.html` read `hugo.Data.palettes` and `hugo.Data.pairings`; `catalog.html` lists `hugo.Data.themes`.
- **The site already mounts a tree over the catalog:** `.rubric/hugo/{layouts,assets,data,static}` (`src/hugo-config.ts`, `writeHugoTree` in `src/parts.ts`), and a build writes the same tree under `.rubric/publish/hugo`. A custom theme written through `writeHugoTree` reaches the preview and `rubric build` alike with no second path.
- **`pairingCss` assumes woff2 and `../fonts/<file>`.** A file name may hold a folder, so `custom/<slug>/x.woff2` works unchanged; `.ttf` needs `format("truetype")` by extension.
- **`lint` refuses every `url(`** and every literal color in a skin. An SVG ornament is a mask (`mask-image: url("data:image/svg+xml,…")`) filled with a slot, which keeps it contrast-safe and right in a dark band; the lint needs one narrow allowance for it.
- **Names.** `::: theme` takes one word, checked against `catalog.themes` (`src/core/theme-line.ts`), which `skinned()` in `src/site.ts` fills from `themes.yaml`. The app shows `imperial-codex` as `Imperial codex` (`shown_name`).
- **The preview.** `previewTheme` writes the choice into the frame page; Hugo rebuilds; `rubric-live.js` puts new stylesheets in before old ones go. A changed skin gets a new fingerprint, so it swaps the same way.
- **Pictures to the model.** `seesImages` / `imageMode` in `src/server/harness.ts`: Claude Code and OpenCode in both modes, Codex and Pi fast only, Antigravity with tools only. `NO_IMAGES` is the one message when a drafter cannot.
- **This machine:** `pdftoppm`, `pdfinfo`, `gs`, `chromium`, `magick`, `woff2_compress` are installed; `mutool`, `fonttools` are not. `playwright-core` is a dev dependency only, so the server must not import it.
- **The stub** (`src/server/stub.ts`) reads `brief.md` and answers by its words (`slow`, `failing`, `broken`).
- **The theme ranker** orders by Jev or the local model, which was trained on the catalog's names. Custom themes stay out of it: always first, under `Custom`.

## Storage

Kept, in the site, committed with it:

```
themes/<slug>/
  theme.yaml      name: Imperial codex        # as shown; <slug> is the one word rubric.md names
                  description: …              # one sentence, the picker's row
                  fonts: auto | built-in | files
                  ornaments: none | subtle | rich
                  words: …                    # the brief, for Edit…
  palette.yaml    } read by parsePalette / parsePairing / parseScale, unchanged;
  pairing.yaml    } a built-in pairing is copied in whole, so a theme stands alone
  scale.yaml      }
  slices/<part>.css   prose.css, header.css, quote.css, …; base.css first if present
  fonts/*.woff2|*.ttf, SOURCES.txt
  assets/         the writer's own files (Sitting 2)
```

There is no `skin.css` on disk: the skin is the slices joined in a fixed order (base, prose, then parts by name) each time the tree is written.

Unfinished, never committed: `.rubric/themes/draft/` holds `brief.json`, `refs/NN.png`, `dna.json`, `log`, and `takes/<n>/` shaped as a kept theme. One a site.

Written to the Hugo tree for every kept theme, and for the take being looked at as `rubric-draft`:

```
data/sitethemes.json                    { "<slug>": { description, palette, pairing, scale, skin } }
data/palettes/<slug>.yaml               scheme, and twin: <slug>-light for a dark theme with light.yaml
data/pairings/<slug>.yaml               preload
assets/css/{palettes,pairings,scales,skins}/<slug>.css
static/fonts/custom/<slug>/…            copied, as media takes are
```

A slug is refused if it is a catalog theme, alias, palette, pairing, scale or skin, or `rubric-draft`; the server adds `-2`.

## Sitting 1: a theme from a brief, kept

Done when: with the stub, `New theme…` → words and one picture → `Create theme` → the sample post is drawn in the take → `Reroll` gives a second take and stepping between them is instant → `Keep` writes `themes/<slug>/`, puts `::: theme <slug>` in `rubric.md`, and `rubric build` of that site makes a folder whose pages name no outside address.

### Files

| File | Change |
|---|---|
| `src/theme.ts` | `solvePalette(raw)`: nudges the given colors until `checkPalette` has no error, lightness only, hue kept, in a fixed order (ink, muted, accent against paper and tint; then notices; then the dark band). Deterministic, no model. `pairingCss(p, base = "../fonts/")` picks `format()` by extension. `lint(cat, files, also, { masks: true })` lets one thing through: `url("data:image/svg+xml,…")` as the value of `mask` / `mask-image` / `-webkit-mask-image`, under a size cap, with no `<image>`, `<script>`, `href` or `url(` inside; strip validated mask data-URIs before both the `url(` check and the literal-color check (`fill='black'` / `fill='%23000'` inside an SVG mask is required for alpha). Catalog calls pass nothing and behave as before |
| `src/site-themes.ts` (new) | Read and check `themes/*/` (`readSiteThemes(root, cat)` → themes and problems), `siteThemeFiles()` → the tree's text files and font copies, `keepTheme`, `slugFor(name, taken)`, `themeName(words)` (the fallback: fillers and stop words out, two or three content words, sentence case) |
| `src/parts.ts` | `writeHugoTree` takes the site themes' files and copies beside the parts'. Nothing else |
| `src/site.ts` | `Site.themes`; `skinned()` adds the slugs to `catalog.themes.themes` so the theme line and its completion accept them; problems join `ownProblems` |
| `src/server/themes.ts` | `themeList` puts custom themes first with `custom: true`; no picture; kept out of ranking in `#ordered` |
| `src/server/references.ts` (new) | The bundle. Below |
| `src/server/fonts.ts` (new) | The downloader. Below |
| `src/server/studio.ts` (new) | The brief's text, the reply's parsing, the pipeline, the draft's state. `workspace.ts` gets thin methods only |
| `src/server/stub.ts` | `stubStudio`. Below |
| `src/server/main.ts` | `rubric/studio`, `rubric/studioChanged` |
| `src/build.ts` | Nothing if `writeHugoTree` reads the site's themes itself; else pass them. `drafts: false` leaves `rubric-draft` out |
| `catalogs/universal/layouts/` | `_partials/rubric/theme.html`: look in `hugo.Data.sitethemes` when `hugo.Data.themes` has no such name. Nothing else, if the data folders merge (find-out 1). No change to `catalog.yaml`, `themes.yaml` or any description |
| `app/src/studio.rs` (new) | The view and its state. Follows `site_theme.rs`: `open`, `leave`, `in_column`, `view`, `key`, `answered` |
| `app/src/site_theme.rs` | `New theme…`, the `Custom` and `Built-in` labels, `custom` read in `parse_themes`. The `ellipsis` waits for Sitting 2 |
| `app/src/{state,lib,toolbar,main}.rs` | The touch points a column view has: the field and its default, both draw branches, `covered()`, `pressed_outside`, `sync_cover`, the mutual `leave` calls, the scenes |
| `app/src/icons.rs` | Nothing: `globe`, `file-text`, `image`, `x`, `loader-circle`, `check`, `chevron-left` are there |

Not touched: `ml/`, `catalog.yaml`, `themes.yaml`, `scripts/theme.ts` (it must pass unchanged: `bun scripts/theme.ts check`).

### References (`src/server/references.ts`)

`bundle(refs, dir, tools)` → `{ images: string[]; dna?: object; problems: Problem[] }`. At most 4 PNGs, long edge 1024 px, into `dir/refs/`. `tools` is injected (which binaries exist, how to spawn, how to fetch) so tests run without any of them.

| Kind | How | When it cannot |
|---|---|---|
| Picture | PNG, JPEG, WebP read as they are when within the size; larger ones through `magick`, else `ffmpeg` (already used by `alter.ts`) | Too large and neither tool: the row says so; the rest go on |
| PDF | `pdfinfo` for the count, then `pdftoppm -png -scale-to 1024 -f N -l N`; `mutool draw`, then `gs`, when it is missing. No pages given: deduplicated `[1, floor(n/3), floor(2n/3)]` clamped to `1..n` | None installed: `PDF pages need Poppler` and its fix `Install poppler-utils`. A page past the end is named |
| Website | `http` and `https` only. The found Chromium (`RUBRIC_CHROMIUM`, then `chromium`, `chromium-browser`, `google-chrome-stable`, `brave`) run with `--headless=new`, a fresh temp `--user-data-dir` (removed after, so an open browser never hijacks the run), `--hide-scrollbars`, `--virtual-time-budget=5000`, and `--screenshot`, at 1280 wide: the first screen and one tall shot. 20 s limit. Style DNA is find-out 4 | None found: `Website needs Chromium`, `Install Chromium`. A page that does not load is named |
| Words | Into the brief as they are | |

A reference that fails is a problem on its own row; `Create theme` goes on with the rest and refuses only when nothing is left and there are no words. Nothing of the page is kept but the pictures and the measured numbers: no HTML, CSS, fonts or files of the site.

### Fonts (`src/server/fonts.ts`)

`resolveFonts(wanted, dir, fetch)` where `wanted` is what the model's `pairing.yaml` names for body, display, mono and ui.

- **Auto:** the model names font families (`body`, `display`, `mono`, `ui`) and typographic settings in `pairing.yaml` without `faces` (or `faces: []`). Before `parsePairing`, `resolveFonts` asks `fonts.googleapis.com/css2` with a current browser's `User-Agent` (which returns woff2) for each family not already a built-in file, takes the `latin` and `latin-ext` blocks, downloads their files into `fonts/`, and writes `faces` and `preload` from the blocks' own weight and style. A family Google does not have, or any failure, falls back to the nearest built-in pairing by class (serif, sans, mono, display), named in the take's `log`. Each download is capped at 2 MB and a theme at 8 files.
- **Built-in:** the model picks one of the catalog's pairings by name in `theme.yaml` (`pairing: <name>`) from a list in the brief (never duplicating `pairing.yaml` in its reply); its yaml and files are copied in.
- **Files:** the writer's files are copied into `fonts/`; family, weight and style are read from the font's `name` and `OS/2` tables (a small reader; no dependency) and written into `faces` before `parsePairing`. `.ttf` is served as it is.

`checkPairing(p, fontsDir)` is run on the result, unchanged.

### The pipeline (`src/server/studio.ts`)

One call, fast mode, no tools (`imageMode` decides for a drafter that sees pictures only with tools).

1. `bundle()`; phase `Reading reference`.
2. `brief.md`: the words; the ornament level; the font mode and, for built-in, the pairings by name; the slot list from `catalog.yaml`; a fixed cheat sheet (the palette's given keys, a scale's keys, the nine components' class names read from the catalog's parts, the prose scoping rule, the mask rule). Reply as `=== <file>` blocks, parsed by `parseReply`: `theme.yaml` (name, description), `palette.yaml`, `pairing.yaml`, `scale.yaml`, `slices/<part>.css`. Phase `Drafting theme`.
3. Local, in order: `resolveFonts` (populating `faces`/`preload` or copying the chosen built-in pairing) → parse (`parsePalette`, `parsePairing`, `parseScale`) → `solvePalette` → `checkPairing` → `lint` with `masks` → `checkScale`. Errors left: one fix call with `fixPrompt`'s pattern, once. Still wrong: the take fails with the first problem as its message.
4. Name: the reply's, if it is two to four words and not the prompt's opening; else `themeName(words)`; else `Custom theme`.
5. Write `takes/<n>/`, write the tree with it as `rubric-draft`, `previewTheme({ name: "rubric-draft" })`.

### Contract

`rubric/studio` (request), `{ action, … }` → the draft's whole state, or `{ error }`:

| Action | Params | Does |
|---|---|---|
| (none) | | The state as it is, or `null` with no draft |
| `create` | `words`, `refs: [{ kind: "url" \| "pdf" \| "image", value, pages? }]`, `fonts`, `fontFiles?`, `ornaments`, `drafter?` | Starts take 1; answers at once with `status: "drafting"` |
| `reroll` | `note?`, `drafter?` | The same brief (with an optional whole-theme change note against the shown take), a new take |
| `take` | `to` | Shows that take |
| `name` | `name` | Renames the shown take |
| `stop` | | Aborts the run; earlier takes stay |
| `keep` | | `themes/<slug>/` from the shown take, the theme line in `rubric.md`, the draft removed; answers `{ kept: slug }` |
| `discard` | | The draft removed, the preview ended |

State: `{ status: "drafting" | "ready" | "failed", phase?, started?, message?, brief, refs: [{ …, problem? }], takes: [{ n, name, description, colors, fonts }], shown }`. `rubric/studioChanged` (notification, no params) tells the app to ask again; phases and endings arrive that way.

### Stub

`stubStudio`, used whenever the server is started with `--stub`. No network, no model, no Chromium, no Poppler: `bundle` and `resolveFonts` get stand-in tools that write a fixed 2×2 PNG for each reference and copy a built-in font for each family. The reply is made from the words: `slow` waits, `failing` fails the run, `broken` puts a literal color in a slice until the fix call, `dim` gives a palette the solver has to correct, `offline` fails every reference, a word that is a CSS color name becomes the accent. Take `n` shifts the accent by a fixed step, so takes differ. The name is `themeName(words)`.

### Tests

Server, everyday suite, each under 100 ms unless said:

- `solvePalette`: a palette with ink too pale comes back with no `checkPalette` error and its hue unchanged; every catalog palette comes back untouched; the same input twice gives the same bytes.
- `lint` with `masks`: a data-SVG mask with `fill="black"` / `fill="%23000"` passes; a data-SVG `background`, a remote `url(`, an SVG holding `href`, an oversize one, and a literal color outside the mask are refused; without the option the mask is refused (catalog behavior holds).
- `pairingCss`: a `.ttf` face says truetype; an existing pairing's output is byte-identical to the generated file.
- `fonts.ts` with an injected fetch: the latin block is taken and the Cyrillic one is not; a 404 falls back to a built-in pairing; a too-large answer is refused.
- `references.ts` with injected tools: pages `1, 14, 22` ask for exactly those; no pages asks for three spread ones; no PDF tool gives the Poppler problem and still returns the picture references; a `file:` address is refused.
- `themeName`: fillers go, a long prompt is never cut mid-word, an empty prompt gives the default.
- `site-themes.ts`: a kept theme appears in `catalog.themes.themes` and first in `themeList`; a slug equal to a catalog theme is refused; a theme folder with a bad palette is a problem and not a crash.
- One slow test (`test:slow`): a temp site with a kept stub theme builds with the pinned Hugo; the output's CSS has the theme's accent, its `fonts/custom/<slug>/` file exists, and no built file contains `fonts.googleapis.com` or `fonts.gstatic.com`.

App: `cargo test` unit tests for the studio's state (a failed reference keeps its row and its problem; `Create theme` is off with no words and no references; stepping takes changes `shown`). One `--ignored` test in `app/tests/server.rs` drives create, reroll, take, keep against the stub and asserts the theme line in `rubric.md` and `themes/<slug>/palette.yaml` on disk.

### Scenes (`--snap`, each in Paper and Ink)

`studio-empty`, `studio-brief` (words, one row of each kind, a PDF with pages), `studio-brief-problem` (a reference that failed), `studio-drafting`, `studio-review` (take 2 of 2), `studio-failed`, and `site-theme-custom` (the picker with one custom theme). The page area is the scene's usual stand-in.

### Find-outs

1. Does Hugo merge `data/palettes/` and `data/pairings/` across the site tree and the catalog's mounts, file by file? If not, add `palettes` and `pairings` to `sitethemes.json` and read them in `baseof.html` and `light-side.html`.
2. How long from a changed slice to the page redrawn (Hugo rebuild and stylesheet swap)? Report the number. Over 400 ms: say so, do not work around it.
3. Does a data-SVG mask survive `resources.Concat | minify | fingerprint` and draw in WebKitGTK, with and without the `-webkit-` prefix?
4. Style DNA: can the found Chromium give computed colors, sizes, radii and the measure in one run without `playwright-core` (the DevTools pipe, or `--dump-dom` of a page that measured itself)? If not in under a day, ship pictures only and say so.
5. What Google's CSS answer says about a family's license, if anything, and whether its metadata does. Report; build nothing (Open 7).
6. Does the portal's file dialog take a filter and several files (`tx.open_file`)?
7. Does the theme line's completion and its problem tip behave for a slug with a hyphen and a digit?
8. Multi-image passing (`images.length > 1`) across all five harnesses in `src/server/harness.ts`: confirm Claude stdin, Codex `--image`, OpenCode `--file`, Pi `@file`, and Antigravity tools all accept 2–4 reference PNGs cleanly (fix or cap per harness if any takes only one).

## Sitting 2: refine, the shared Sample, and always-shared themes

Done when: on a made theme, a note on Quote and `Reroll` changes only `slices/quote.css` and the page shows it; `Apply notes` runs the queued ones; both the Theme picker and Theme Studio share one comprehensive Sample view showing all 9 components with its own built-in header and footer (independent of `rubric.md`); `Edit…` reopens a kept theme; kept custom themes are automatically shared across all sites via `$XDG_CONFIG_HOME/rubric/themes/<slug>/` (and copied into a site when chosen); `Remove…` refuses an active theme and otherwise removes it cleanly.

### What is built

- **Comprehensive shared Sample view (replaces separate Specimen).** Upgrade `writeSample` in `src/server/sample.ts` to write one rich showcase page into `content/` only (never in `pages/`, `rubric/pages`, or `rubric build`'s output) containing all 9 components (`header`, `prose` with lead/headings/links/inline code/list/rule, `quote`, `callout`, `figure` with `sample.jpg`, `cards`, `table`, `code`, `footer`). Extend `catalogs/universal/layouts/_partials/rubric/frame-list.html` so a page with `rubric.frames` in front matter renders its own built-in `header` and `footer` instead of the site's `rubric.md` frame. Both the Theme picker and Theme Studio use this exact same Sample view with the existing Sample/Post toggle (no 3-way `Post | Sample | Specimen` switch); leave `catalogSampleText` (used by Parts preview) and `catalogs/universal/page/sample.md` untouched.
- **Slices as the unit (this custom theme only).** `rubric/studio` gains `component` (`{ part, action: "reroll" | "accept" | "note" | "clear", note? }`) and `apply` (every queued note, one call a component, run two at a time), and extends `reroll` (`{ note? }`) so it rewrites only the palette, pairing settings, and slices not marked `accepted`. A slice call sends the palette, pairing and scale in short, the part's markup and classes, its slice, the note and the anchor; it returns one file, linted alone.
- **The coherence anchor.** `theme.yaml` gains `anchor`: two or three lines (corners, rules, shadows, labels, alignment) that the first pass writes and each `Accept` may revise. It is worked out by the model in the same reply as the slice, never by a call of its own.
- **Accepted** components are left alone by `whole` and by `Reroll` of the theme. State per component: `accepted`, `note`, `status`.
- **More parts.** Every other catalog part with CSS, listed under one row that opens; a slice is made in this custom theme's `slices/` the first time one is rerolled or noted.
- **The lit component**, if find-out 1 allows (`rubric/highlight` lighting the open component on the Sample page).
- **Always-shared custom themes.** User shelf at `$XDG_CONFIG_HOME/rubric/themes/<slug>/` (default `~/.config/rubric/themes/<slug>/`). `Keep` (and `Edit…` → `Keep`) writes both `<site>/themes/<slug>/` and the shelf copy. `openSite` / `themeList` / `previewTheme` include shelf themes under `Custom` alongside the site's own; choosing a shelf theme in another site copies it into `<site>/themes/<slug>/` so every site stays standalone for `rubric build` and publishing. No `Add to every site` button.
- **`Edit…` and `Remove…` (`ellipsis` menu on custom themes in the picker).** `Edit…` copies the custom theme into `.rubric/themes/draft/` as take 1 with its components as they were and opens Review; `Keep` writes back over it (both site and shelf). `Remove…` is refused while `rubric.md` names it; otherwise `Remove` / `Keep` moves `<site>/themes/<slug>/` into `.rubric/logs/removed/` and removes the shelf copy.
- **The writer's assets.** `themes/<slug>/assets/` copied to `static/theme-assets/<slug>/`; the lint allows `url("/theme-assets/<slug>/…")` only for files inside that theme's `assets/` folder (SVG, PNG, JPEG, WebP, under a size cap; path traversal refused).
- **Ornaments `Rich`** gets its own cheat-sheet lines (corner pieces, dividers, drop capitals) once `Subtle` is seen to hold.
- **Font provenance.** `src/server/fonts.ts` writes `fonts/SOURCES.txt` (family, fetched URL, ISO date) when downloading Google Fonts.

### Files

`src/server/studio.ts`, `src/server/sample.ts`, `catalogs/universal/layouts/_partials/rubric/frame-list.html`, `src/site-themes.ts`, `src/server/themes.ts`, `src/server/workspace.ts`, `src/server/fonts.ts`, `src/theme.ts` (the asset allowance in `lint`), `src/server/stub.ts`, `app/src/studio.rs`, `app/src/site_theme.rs`, `app/src/icons.rs` (`message-square`, `ellipsis` if needed), and for the lit component `catalogs/universal/assets/js/rubric-live.js`.

### Stub

A component's reroll writes a slice whose one rule carries the note's words in a comment and a border style that changes with each run. `whole` shifts the accent. `failing` in a note fails that component alone.

### Tests

- A component reroll changes that slice's file and no other file in the take.
- `whole` leaves an accepted slice byte-identical.
- `apply` with two notes, one `failing`: one slice changes, the other component is `failed` with its note still there.
- The comprehensive Sample page has all 9 components + its own header/footer frame, and is not in `rubric build`'s output or in `rubric/pages`.
- `Edit…` then `Keep` with nothing changed leaves `themes/<slug>/` byte-identical.
- Always-shared shelf (isolated with temp `XDG_CONFIG_HOME`): a theme kept in site A appears under `Custom` in site B, previews in site B, and choosing it copies it into site B's `themes/` so site B builds standalone; `Remove…` refuses an active theme and moves an inactive one to `.rubric/logs/removed/` + removes it from the shelf.
- An asset path outside the theme's folder is refused by the lint.
- `fonts/SOURCES.txt` is written on Google Fonts downloads.
- App: opening a component closes the other; `Apply notes` is absent with no notes; `ellipsis` menu shows `Edit…` and `Remove…` (no `Add to every site`) and stays inside the left column (even at `NARROW`).

### Scenes

`studio-review-components`, `studio-note` (Quote open, Callout with a note, Table rerolling), `studio-more-parts`, `site-theme-menu`, each in Paper and Ink.

### Find-outs

1. Can the page light one component from `rubric/highlight` as it lights a part today, on the Sample page, without a new message?
2. Tokens and seconds for a slice call and for `whole` with the stub's sizes; the real numbers wait for a paid check David allows.
3. Whether two slice calls at once are safe for each of the five harnesses.

## Money

Everything above is built and tested with `--stub`. No sitting makes a real draft, fetches a real font, or loads a real website in a test. A live check of one real theme is David's to allow, after Sitting 1 is reviewed.

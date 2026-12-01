# Publish: the site as a folder

Roadmap step 6 ([roadmap.md](../roadmap.md)). Planned 2026-12-01 with David. Done when the folder opens as the site from any static host. No host is built in. One sitting on branch `publish`, worked per [workflow.md](../workflow.md), reviewed as high-risk (it touches the server).

## What is known, checked 2026-12-01

- `rubric build` (`src/build.ts`, `buildSite`) writes `content/` from the cache and runs the pinned Hugo into `<site>/public` with `--minify --cleanDestinationDir` and `HUGO_RELATIVEURLS=true`. Drafts are left out. The frame page, the sample post, live reload and `rubric-line` markers do not reach the output.
- **Broken: a relative site path.** `rubric build fresh` fails with "template for shortcode not found"; an absolute path or no argument works. `findSiteRoot` (`src/site.ts:96`) returns the path as given and `siteRoot` (`src/cli.ts`) never resolves it.
- **Broken: building beside a running server.** `buildSite` calls `writeContent`, which rewrites `content/` and `.rubric/hugo/`. The running server owns both (`src/server/workspace.ts`: pages from editor text with cursor markers, and the draft being looked at). A build today strips them from the preview.
- **Broken: the 404 page.** Its links are relative (`./css/…`), so it has no stylesheet at any missing address below the root.
- **Broken: future dates.** A post dated after today is left out of the preview and the build, and nothing says so.
- **Unresolved or wrong `:::` lines** are published as text. The CLI prints them; the app shows nothing.
- New sites get `baseURL = "/"`, so without an address the feed's links are not absolute. Site settings already has Address, which writes `baseURL` (`app/src/settings.rs:277`).
- Rubric's Hugo config disables the sitemap (`src/hugo-config.ts`), and the layouts have no canonical link and no `robots.txt`.
- The app has no Publish. The design draws it: a `Publish` button at the toolbar's right, its tip, and a 300-point popover, in both-panes and page-only views (`reference/rubric-design/`, screens `publish`, `publish-page`, `tb-tip-publish`).
- The app already has what the popover needs: the panel pattern and the cover over the web view used by the View popover (`app/src/toolbar.rs`, `app/src/panel.rs`), a folder chooser with its typed fallback (`Tx::open_folder`, `app/src/sites.rs:1059`), `show_folder` (`app/src/sites.rs:838`), and `sites.json` (`SiteRecord`, `app/src/sites.rs:28`).
- Tests reach `buildSite` only to check that it returns `public` (`test/new-site.test.ts`, `test/site-ground.test.ts`, `test/site-themes.test.ts`). Nothing checks the output's links or the CLI.

## Decisions (David, 2026-12-01)

| What | Decision |
|---|---|
| Where Publish lives | The toolbar's right, as designed: a `Publish` button that opens a popover. When the bar is narrow it moves into the View popover, as Open in browser does |
| Output folder | `<site>/public` unless changed. `Change…` in the popover uses the existing chooser. Remembered per site in `sites.json`. The CLI takes `rubric build --out <folder>` |
| Cleaning a folder | Publish refuses a folder that is not empty and that Rubric did not build. A marker file tells |
| The marker file | Holds nothing local: no paths, no names, no times, no secrets. The folder is uploaded as it is |
| No address | Publish still works. The popover shows `No address` as a row that opens Site settings. Pages stay relative with or without an address |
| With an address | A sitemap, `robots.txt` naming it, a canonical link on every page, absolute feed links. Social cards are later |
| Drafts | Left out, nothing said. A draft's mark on the rendered page goes to the interface pass |
| Future dates | Published and previewed whatever the date |
| Problems | Never block. The popover lists the pages that have them, a row each that opens the page. Publish uses the cache only and never asks Jev |
| Unsaved edits | The app saves the open document before Publish starts. A save that fails stops it |
| When it finishes | The popover shows the time and `Open folder`. A failure shows Hugo's error and `Retry`. The time is kept in `.rubric/` |
| Styling | The current rules and the app's existing buttons, not the design's weights: regular weight, the primary button as other primary actions in the app |
| `Unpublished changes` on drawer rows | Not this step |
| Unused fonts in the output | Not this step; recorded in [findings.md](../findings.md) |

No design round: the design's frames plus the existing panel rows cover every state.

## The sitting

### Server and CLI

1. **The site's path.** `rubric build <site>` resolves a relative path before anything uses it. Fix it where every command gets its root, so `stop` and `watch` are right too.
2. **A build touches nothing the preview uses.** `buildSite` writes its pages and the site's own parts under `.rubric/publish/` and points Hugo there (its own content folder and its own mounts), never `content/` or `.rubric/hugo/`. One path for the CLI and the app. Unkept drafts are not in it. `writeContent` takes where it writes; the tests that read `content/` after a build move with it.
3. **Where it goes.** `buildSite(site, { out })`, default `<site>/public`. Refused before anything is written:
   - the site's folder itself or a folder that holds it;
   - a folder that is not empty and has no marker. `<site>/public` is always Rubric's and is never refused.
4. **The marker.** One file at the folder's root, written after each build, with one fixed line and nothing else. Name it once as a constant. Find out what `--cleanDestinationDir` does to a `.git` folder in the output and report it; a writer who pushes the folder as a repository must not lose it.
5. **Future dates.** `buildFuture = true` in Rubric's Hugo config, so the preview and the build agree.
6. **An address.** "Has an address" is one function: `baseURL` parses as `http` or `https` with a host. When it does, the generated config enables the sitemap and `robots.txt`, and the layouts add `<link rel="canonical">` with the page's absolute address. When it does not, none of the three. The frame page and the sample post are in no sitemap. A catalog layout change bumps the catalog version only if a value or description changes; these do not.
7. **The 404 page.** Its stylesheet, fonts and links resolve from the site's root (the address's path when there is one, `/` when not) at any depth. A `<base>` on that page alone is the smallest way if Hugo's relative-link pass leaves it alone; otherwise rewrite the one file after the build. The test below decides.
8. **Problems, as data.** The pass that writes the pages returns what it finds instead of only printing it: for each page that will be published, its path, its title, and whether it has diagnostics or unresolved words lines. Draft pages are not listed. The CLI prints them as it does now.
9. **Two requests** (`src/server/main.ts`), neither asks Jev, both work the same under `--stub`:
   - `rubric/publishState` → `{ address: string | null, at: string | null, problems: [{ uri, title }] }`.
   - `rubric/publish { out?: string }` → `{ out, at, problems }` or `{ error, refused?: true }`. It builds with the workspace's own cache, not a second copy read from disk. One build at a time: a second request while one runs gets the first one's answer.
   The time and folder of the last publish are written whole to `.rubric/published.json` through `src/core/write.ts`.
10. **`rubric build --out <folder>`**, with the same refusals, and the usage line updated.

### App

1. **The button.** `Publish` at the toolbar's right, before Open in browser's group ends and the Linux controls begin, in the design's place. Its tip is `Publish`, no key. Hidden when the layout hides Open in browser; the View popover then gets a `Publish` row that opens the same popover.
2. **The popover**, 300 points, the panel pattern, over the page with the existing cover in page-only view. Top to bottom:
   - the address, or the row `No address`, which opens Site settings;
   - `Published 9 June, 14:02` in the caption style once there is a time; nothing before;
   - the pages with problems, a row each with the page's title; a press opens the page and closes the popover;
   - the folder, shortened with `~`, and `Change…`; after a publish, `Open folder` (Lucide `folder-open`, the icon alone with a tip);
   - the `Publish` button, styled as the app's other primary actions, regular weight.
3. **Pressing Publish.** Save the open document first (`state::save`); if that fails, stop and leave the toolbar's `Not saved` to say so. Then send `rubric/publish` with the site's remembered folder. While it runs the button is disabled and reads `Publishing`. Opening the popover sends `rubric/publishState`.
4. **After.** Success: the time line and `Open folder`. Failure: the title `Not published`, Hugo's error as one sentence, and the button reads `Retry`. A refused folder: the title `Folder not empty` and `Change…`.
5. **The folder.** `SiteRecord` gains an optional publish folder; a `sites.json` written before this still reads. `Change…` uses `Tx::open_folder` with the typed fallback when no portal answers.
6. Every string above is the whole of it: no sentences that explain, no counts, no shortcut caps, no bold, no colored borders. Hover, press and open are instant.

### Not in this sitting

`Unpublished changes` on drawer rows; a draft's mark on the page; social cards; trimming fonts; the `Publishes to` row in Site settings (the popover's folder row replaces it); any host.

## Tests

Behavior and state, never sentences. Share one built site between assertions where a test only reads the output; each Hugo build is about 200 ms and the everyday suite stays under 30 seconds. Report both suites' times.

Bun:
- A relative site path builds.
- A build leaves `content/` and `.rubric/hugo/` byte for byte as they were, with a draft part on show.
- A future-dated post is in the output; a draft is not.
- With an address: the sitemap lists the post at its absolute address and not the frame page; `robots.txt` names the sitemap; a page's canonical link is absolute; the feed's links are absolute. Without one: no sitemap, no canonical link.
- From a missing address two folders deep, the 404 page's stylesheet resolves to the file that exists.
- A non-empty folder without the marker is refused and its files are untouched; a folder with the marker is rebuilt; the site's own folder is refused; the marker holds no part of the site's path.
- A page with an unresolved line is in `problems`; a draft with one is not.
- `rubric/publish` writes `.rubric/published.json`, and two requests at once run one build.

Rust (`cargo test`, and `cargo test -- --ignored` for the wiring):
- A `sites.json` without a publish folder reads, and one with it round-trips.
- Publish saves before it sends; a failed save sends nothing.
- A failed answer puts the button at `Retry`; a refused one offers `Change…`; a problem row opens its page.
- At the narrow width the button is gone and the View popover has the row.
- With the stub server: Publish to a temporary folder leaves an `index.html` there.

## Checks before reporting

`bun run typecheck`, `bun test`, `cargo test`, `cargo test -- --ignored`. Screenshots in Paper and Ink of the popover in both-panes and page-only view: never published, published, with problems, failed, refused, and the narrow bar. Serve the built folder from a temporary static server at the root and under a path, load the home page, a post and a missing address, then stop the server and check it is gone. No live Jev check: Publish makes no calls.

## Review

Full: the diff against this plan, all suites, and the typing measure (`cargo run --release --features bench --bin typing -- --server`).

# Links: in the preview, and in what is published

One builder sitting, two halves, on branch `links` from `main` (`bc25edc`), one commit. This is not a roadmap step.

1. **The preview.** A click on a link to one of the site's documents opens that document in the editor as well. A click on an outside link opens the system browser. List and tag pages can be browsed without the cursor pulling the page back.
2. **What is published.** Header links to drafts are left out of the build. Broken site links and addresses missing `https://` are caught in the editor and listed in Publish. One shared checker does both.

## Decisions (settled by David, 2026-12-05: all as recommended)

1. **Rubric or the `vimrc` is open when a preview link is clicked.** The page goes to the link and the editor stays where it is. Rubric already never moves the page, and looking at the frame on other kinds of page while editing it is useful.
2. **How long the page stays somewhere the writer browsed to.** It stays until the editor opens another document. Moving the cursor or typing in the same document does not pull it back.
3. **The save fails or the file changed on disk (`prepare_leave` refuses).** The page goes back to the open document, and the save problem shows as it does today.
4. **`target="_blank"` on an internal link.** Treated like a plain click, in the preview.
5. **`tel:` and other schemes besides `http`, `https` and `mailto`.** Nothing happens.
6. **What is left out of the published header.** Any header link whose target the build will not have: a draft page, a tag that no published post carries, or `/posts/` when every post is a draft. This uses the same route table as the link check.
7. **Links to a draft page.** The editor shows a `draft-link` warning only when the linking document will be published (not itself a draft). Links inside `::: header` in `rubric.md` are exempt, because decision 6 leaves them out. Publish lists the linking page under Problems.
8. **`rubric.md` in Publish → Problems.** Listed as `Rubric` when it has any problem: a link, a diagnostic, or an unresolved words line. Today its problems are only logged.
9. **Sites that change Hugo's addresses.** Site links (those starting with `/`) are not checked when `hugo.toml` sets `permalinks`, `uglyURLs`, `languages`, `defaultContentLanguageInSubdir` or `disablePathToLower`. Without this, every link on such a site could be reported falsely. Bare-domain checks still run.
10. **Copy.** `broken-link`: `no page at /about/` (in the style of `missing-file`'s `no file at … in static/`). `bare-domain`: `missing https://`, with the fix `Use https://dumbbunny.io`. `draft-link`: `/about/ is a draft`. Publish row for `rubric.md`: `Rubric`.

## Part 1: preview clicks

### 1a. Authoritative addresses (`src/server/pages.ts`, `app/src/state.rs`)

- `SitePage` gains `url: string`, from `pageUrl(relative(site.pages, full), text)` in `workspace.ts`. That function already honors front matter `url:` and `slug:`. Export it, or move it to `pages.ts` and import it back into `workspace.ts`. Tag pages (`SiteTag.page`) get theirs too (`/tags/<slug>/`).
- In Rust, `PageEntry` gains `url: Option<String>`. `SitePages::parse` keeps each tag's `page` as a new `tag_pages: Vec<PageEntry>`, which is used for lookup only and is not a drawer row.
- Add a shared path normalizer, `links::norm_path(&str) -> String`: percent-decode, lowercase, a leading `/`, and a trailing `/` unless the last segment has an extension (`/index.xml`). Its twin in TS is used by the checker in 2b. Keep `links::page_url` for header-link ops. It is fine to prefer the entry's `url` where one is at hand, but that is not required.

### 1b. The page view: policy decisions (`app/src/page.rs`)

On the wry view's `webview()`, connect `connect_decide_policy`. This uses `webkit2gtk` 2.0.2, as pinned in `Cargo.lock`. wry 0.57.2 connects its own handler only when a navigation handler is given, and the app gives none. Handle only these:

- `PolicyDecisionType::NavigationAction` and `NewWindowAction`, cast to `NavigationPolicyDecision`, whose `navigation_action().navigation_type() == NavigationType::LinkClicked`. Everything else returns `false` (WebKit's default). That covers the frame page's own loads, `location.assign`, reloads and the loads of third-party `<iframe>` embeds, so a YouTube embed never launches the browser.
- Classify the request URI with a pure function, `page::link_target(page_origin: &str, uri: &str) -> LinkTarget`:
  - `Internal(path_with_query_and_fragment)`: same scheme, host and port as `frame_origin(page_url)`.
  - `External(uri)`: passes `sites::opens_in_browser` (new; see below).
  - `Ignore`: anything else (`tel:`, `javascript:`, `file:`, `data:`, other schemes).
- Act on the result:
  - `External`: `decision.ignore()`, call the new `external(uri)` callback, and return `true`.
  - `Internal` from `NavigationAction`: `decision.use_()`, call the new `link(path)` callback, and return `true`.
  - `Internal` from `NewWindowAction`: `decision.ignore()`, load it in the frame with the same path as `PageCmd::Load`, call `link(path)`, and return `true`.
  - `Ignore`: `decision.ignore()` and return `true`.
- `Owned` keeps `site_origin`, set from each `PageCmd::Load` and cleared on `about:blank`, for the classification.
- `attach` takes the two new callbacks, `link` and `external`. `main.rs` routes them to `state::page_link` and `sites::open_in_browser`.
- Add `sites::opens_in_browser(url)`: `opens_as_url(url)`, or `mailto:` followed by a non-empty address with no whitespace or control characters. Add `open_in_browser`, which spawns `xdg-open` or `open` like `open_url`. Leave `opens_as_url` and `open_url` as they are: Publish keeps http(s) only.

### 1c. App: following a click (`app/src/state.rs`, `drawer.rs`, `posts.rs`)

`state::page_link(s, path, tx) -> bool` does the following, in order:

1. Stop if `s.waiting_for_page`, `s.site_theme.open`, `s.parts.open`, or `s.sites.open`. The page browses, and those screens put their own page back when they close.
2. Stop if `s.post` is `Rubric` or `Vimrc`, or `s.rubric.open` is set (decision 1).
3. Take `norm_path(path)`, without the query and fragment. If it equals the open document's address, stop. That covers fragments, queries, reloads, and the `loaded:` that follows an editor-driven switch.
4. Find the entry whose `url` normalizes to the same path, in `pages` (home, page or post) and then `tag_pages`. If the list has not come yet (the app started on one file never asks for it) or none matches, ask `rubric/pages` again and keep the path in `s.link_pending`; `follow_up` tries it once more when the answer comes and otherwise stops. List pages, `/posts/rubric-sample/`, `/posts/rubric-part/`, feeds and static files all end here, and the page just browses.
5. Open it through one shared helper, `drawer::open_path(s, path, tx) -> bool`, which `open_row` uses too. The helper sets `s.switched`, calls `state::switch_document` (which runs `prepare_leave`: save, then the one-time untitled rename), and calls `drawer::sync_selection(s)`. It closes the drawer if it is open.
6. If the switch is refused, send `PageCmd::Load(toolbar::browser_url(s))` so the page shows the open document again (decision 3). Return `false`.

The one-time untitled rename calls `posts::request_pages`, so a newly named page's header link resolves without reopening the drawer.

No loop can form: the switch sends `rubric/cursor`, the relay's cursor matches the page's `rubric-source`, and the page only scrolls. `loaded:` does not drive switching (the click callback does), so it stays as it is.

### 1d. The cursor-yank race (`src/server/site-process.ts`, `src/server/main.ts`, `rubric-live.js`)

**Cause.** The relay replays `last` to every new `EventSource`, and `rubric-live.js` calls `location.assign(c.url)` for any cursor whose `source` differs from its own. After any in-page navigation, the stale cursor pulls the page back. Generated pages (`/posts/`, `/tags/x/`, pagination) have no `rubric-source`, so every cursor moves them.

**Fix: the cursor says when the editor's document changed, and a page the writer browsed to ignores everything older.**

- **Server (`main.ts`).** Add a counter, `shared.show`. It goes up when an editor sends `textDocument/didOpen` for a page document (not `rubric.md`). It also goes up when a `rubric/cursor` arrives whose `source` differs from the last cursor's. The cursor body becomes `{ source, url, line, show }`, and `shared.lastCursor` compares the whole body, so a re-open with the same line is sent again.
- **Relay (`site-process.ts`).** `startRelay` picks `run`, a random id for each relay start, and adds `run` to every cursor it pushes. On connect, it replays `last` with `replay: true`. Builds and `highlight` are unchanged.
- **Page (`rubric-live.js`).**
  - It remembers the last cursor's `run` and `show`.
  - On a plain left click on a same-origin `a[href]` (no modifiers, no `download`, `!defaultPrevented` checked in the bubble phase), with `target` empty, `_self` or `_blank` (decision 4), it stores `sessionStorage["rubric-browsed"] = JSON.stringify({ run, show })`. When no cursor has been seen yet on the page, an existing mark is kept; with none, it stores `{}`.
  - When `{}` is stored and a `replay: true` cursor arrives, the mark latches `{ run: c.run, show: c.show }`, so later moves in the same document do not pull the page back.
  - On a page with `stays` (the sample or a part's preview), it calls `preventDefault()` on those same-origin link clicks, so the picker's page never leaves. Outside links still reach the app's policy handler.
  - When a cursor arrives:
    - If `c.source === source`, remove the mark and follow, as today. When `location.hash` is set, skip the first follow after load, so a link to `/about/#team` keeps its anchor.
    - Otherwise, the page is browsing when a mark is stored and either `c.replay` is set or `c.run === mark.run && c.show <= mark.show` holds. A browsing page ignores the cursor.
    - Otherwise, remove the mark and `location.assign(c.url)` as today (when `c.url !== location.pathname && !stays`).
- **Back to the open document.** Clicking the already-open document in the drawer loads its page again when the page shows another address (`/posts/`, a tag page).
- **Kept as they are.** At startup the app lands on the open document: no mark is stored yet, so the replay moves the page. A document switch in the editor bumps `show`, so the page follows it. A Neovim browser tab follows buffer switches the same way, and when the writer browses in that tab, it stays until Neovim opens or switches to another document.
- Verify `hugo server` runs without `--navigateToChanged` (the default is off); `site-process.ts` does not pass it today.

## Part 2: deployed links

### 2a. The route table (`src/core/links.ts`, new; `src/server/routes.ts`, new)

These are pure functions in `core`. The file reading happens in `server/routes.ts` and `build.ts`.

- `Routes`:
  - `pages`: normalized URL → `{ draft, uri }`, from `pageUrl` plus each page's front matter `aliases`.
  - `tags`: each tag slug, with whether it has a published post or a published tag page.
  - `sections`: the first path segment of each page under `pages/<section>/`.
  - `posts`: whether any post is published.
- `routes(site, { include?, publish })` reads `pages/` with `parsePageMeta`, extended to return `aliases` and `url`. It caches per file by mtime, so a run stats every file and re-reads only the files that changed. Open documents use their editor text. With `publish: true`, drafts (other than `include`) are left out.
- `accepts(routes, path, staticHas)`. Strip `?…` and `#…`, then `norm_path`, case-insensitively. A path is accepted when it is:
  - `/`, or a page's URL or alias;
  - `/posts/` only when a post is published (or `pages/posts/_index.md` is), and `/tags/` only when a tag is active (or `pages/tags/_index.md` is published), so decision 6 drops them when empty;
  - `/tags/<slug>/` for a known tag;
  - `/<section>/` for a known section;
  - any accepted list route followed by `page/<n>/`;
  - `index.xml` under any accepted list route;
  - `/sitemap.xml` or `/robots.txt`;
  - a file in `site.static` (`fileExists`), or `<path>/index.html` there;
  - any path under a taxonomy other than `tags` that is named in `hugo.toml` `[taxonomies]`, or under `categories`.
- Decision 9: when `hugo.toml` sets `permalinks`, `uglyURLs`, `languages`, `defaultContentLanguageInSubdir` or `disablePathToLower`, every `/` path is accepted.

### 2b. Scanning and classifying (`src/core/links.ts`)

`scanLinks(text, code: Set<number>) -> LinkRef[]`, where `code` is `scan(text).code` (front matter and fenced code, fences included). Each `LinkRef` holds `{ line, start, end, url }`, and the span covers the destination only: for `<dest>`, inside the brackets, so `Use https://…` inserts there.

- Use a hand scanner, not one regex. It finds inline links `[text](dest "title")`, with nested `[]` in the text and balanced `()` in the destination, `<dest>` destinations, and reference definitions `[id]: dest`.
- It skips:
  - lines in `code`;
  - `:::` directive lines, whose settings are the part's own business;
  - inline code spans (backtick runs of equal length on one line, masked first);
  - images (`![…](…)`, which `missing-file` covers);
  - an escaped `\[`;
  - raw HTML (`<a href>` is not scanned);
  - autolinks (`<https://…>`).

`classify(url)`:

- **Not checked:**
  - a fragment only (`#x`);
  - any scheme (`^[a-z][a-z0-9+.-]*:`, which includes `http`, `https`, `mailto` and `tel`);
  - protocol-relative (`//`);
  - any relative path that is not a bare domain (`walk.md`, `photo.jpg`, `notes.pdf`, `../x/`, page-bundle siblings). These are never reported.
- **`site`:** Starts with `/`, and is checked against `accepts`.
- **`bare-domain`:** The part before the first `/`, `?` or `#` is a host with at least two labels (`^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$`, case-insensitive), and either it starts with `www.` or its last label is in a short fixed list of TLDs that are never file extensions: `com org net io co dev ai app me xyz info blog site page edu gov uk us ca de fr nl eu au nz jp in social so fm tv gg ly to is`. That list leaves out `md sh rs py pl zip mov` and the like. The fix is `https://` + `url`.

### 2c. Diagnostics and fixes

- Add `broken-link`, `bare-domain` and `draft-link` to `Code` in `src/core/diagnostic.ts`, each with a one-line comment. All are warnings.
- In `src/core/fix.ts`, add a `bare-domain` case: insert `https://` at `d.start`, `preferred`, with the title `Use https://<url>`.
- Add `#linkNotes(doc)` to `workspace.ts`, beside `#fileNotes`, using `routes(site, { publish: false })` (the preview shows drafts):
  - `bare-domain` for any document;
  - `broken-link` for a `site` link that is not accepted;
  - `draft-link` for a link to a draft page, only when the linking document is not a draft and the link is not inside a `::: header` block of `rubric.md` (decision 7).
  - Each note carries `data.fix` through `toNoteFix(fixesFor(...))`. The `vimrc` is never sent to the server, so nothing more is needed for it.
- `codeActions` also runs the link check over the range, so Neovim gets `Use https://…` as a code action.
- In the app, `problems.rs` needs no new handling. The new codes are not in `ignored_code`, so their underline, tip and `Tab` fix work as they do for `missing-file`. Add one parse test.

### 2d. Publish (`src/build.ts`, `src/core/frame.ts`, `app/src/publish.rs`)

- Add `dropMissingHeaderLinks(entries, keep: (url) => boolean): FrameEntry[]` in `core/frame.ts`. For each entry where `(e.family ?? e.part) === "header"`, it removes each body line that is a link item (the `parseHeaderLinks` line regex, moved to core and shared with `server/frame.ts`) and whose URL is a `site` link that `keep` refuses. It removes that item's more-indented continuation lines with it. Other lines and other parts are untouched.
- In `build.ts`, build `routes(site, { include, publish: true })` once in `publishOutline` and once in `buildSite`.
  - `publishOutline` hashes `framePage(dropMissingHeaderLinks(...))`. The hash order is kept, so a site with nothing dropped keeps its hash.
  - `writeFrame` (publish only, since `buildSite` is its only caller) writes the filtered frame.
  - Under decision 6, `keep` is `accepts(publishRoutes, …)`. If decision 6 goes the other way, `keep` is "not a draft page".
- `rubric.md` on disk and the preview's `workspace.#writeFrame` are not touched.
- `drawPage` runs the link check with the publish routes. A published page with any `broken-link`, `bare-domain` or `draft-link` is a `problem`, and each one is logged with `say` in the existing `path:line:col: code: message` form. A link to an included draft is not a `draft-link`.
- `rubric.md`: the frame text is checked the same way, with header links that are dropped exempt. Under decision 8, it becomes a `PageProblem { uri: <rubric.md uri>, title: "Rubric" }` when it has any problem.
- In `publish.rs`, `Ask::Page(uri)` calls `state::open_rubric(s, None, tx)` when the path is `<site>/rubric.md`, and `switch_document` otherwise.
- New pages still join `::: header` as drafts (`posts::new_page`), and Layout → Header still removes and reorders them. Nothing changes there.

## Files

- **Server and catalog:**
  - `src/core/links.ts` (new) and `src/server/routes.ts` (new);
  - `src/core/diagnostic.ts`, `src/core/fix.ts`, `src/core/frame.ts` and `src/core/index.ts`;
  - `src/server/frame.ts` (the shared link-item regex), `src/server/pages.ts`, `src/server/workspace.ts`, `src/server/main.ts` and `src/server/site-process.ts`;
  - `src/build.ts`;
  - `catalogs/universal/assets/js/rubric-live.js`. This is a JS asset, not a catalog value or description, so the catalog version does not change.
- **App:**
  - `app/src/page.rs`, `app/src/main.rs`, `app/src/state.rs` and `app/src/drawer.rs`;
  - `app/src/links.rs` (`norm_path`), `app/src/sites.rs` (`opens_in_browser`) and `app/src/publish.rs`.

## Tests

The tests assert behavior and state, never message wording. A message's address is asserted where the address is the point. Each new test must fail when its rule is removed.

**`bun test`:**

- `test/links.test.ts` (new, core and pure, under 100 ms):
  - `scanLinks` finds the right spans and skips front matter, fences, inline code, images, escapes and directive lines;
  - `classify` treats `dumbbunny.io`, `sub.example.com/path` and `www.foo.md` as domains, and `walk.md`, `photo.jpg`, `notes.pdf`, `archive.zip` and `../x/` as not;
  - `accepts` covers Hugo routes, pagination, feeds, static files, aliases, `#`/`?`, other taxonomies, and the decision 9 switch;
  - `dropMissingHeaderLinks` covers a custom header family, nested items, and a footer left alone;
  - the `fixesFor` `bare-domain` case yields `https://`.
- `test/workspace.test.ts`:
  - the three codes appear with the right spans;
  - `bare-domain` carries `data.fix`;
  - no `draft-link` in a draft page, and none for `rubric.md` header links;
  - `codeActions` includes the fix.
- `test/publish.test.ts`:
  - the built HTML has no header link to a draft;
  - `rubric.md` is byte-identical afterward;
  - with `include` the link stays, and the outline hash changes with it;
  - the hash is unchanged for a site with nothing dropped;
  - a page with a broken link is in `problems`, and `rubric.md` is under decision 8.
- `test/pages-request.test.ts`: `url` honors `slug:` and `url:`, and tag pages have theirs.
- `test/site-process.test.ts` (relay): the replay carries `replay: true` and `run`; `show` goes up on a source change and on `didOpen`, and not on a same-source line move.
- `test/live.test.ts`:
  - a page that was browsed to ignores the replay and same-`show` cursors;
  - it moves on a newer `show`, and clears its mark when `c.source === source`;
  - a `stays` page blocks same-origin link clicks;
  - with a hash, the first follow is skipped;
  - a page that was not browsed still moves on the replay (startup and Neovim tabs).

**`cargo test`:**

- `page::link_target`: same origin vs other port, `https`, `mailto`, `tel`, `javascript:`, and an empty host.
- `sites::opens_in_browser`.
- `links::norm_path`.
- `SitePages::parse` keeps `url` and `tag_pages`.
- `state::page_link`:
  - it switches the document and drawer selection;
  - a same-document link with `#x` or `?y` does nothing;
  - nothing happens with Rubric or the `vimrc` open, or under each screen in step 1;
  - an unknown path does nothing;
  - a refused `prepare_leave` returns `PageCmd::Load` of the open document.
- `publish` `Ask::Page` for `rubric.md` leaves `s.post == Post::Rubric`.

**Also run:**

- `bun run typecheck`.
- `bun run test:slow`, because LSP answers change (the code action).
- `cargo test -- --ignored`, because server and app wiring change.
- The typing measure, `cargo run --release --features bench --bin typing -- --server`. `#linkNotes` runs on every change, so report its cost on `sites/app-slice/pages/posts/long.md`. The target is under 2 ms.

## Checking it by hand (builder, before reporting)

- Use a private Xvfb with lavapipe, `--stub`, a temporary copy of `sites/app-slice`, and a temporary `XDG_CONFIG_HOME`. Put a fake `xdg-open` first on `PATH` that only logs its argument, so no real browser starts.
- With `xdotool`, click in the preview:
  - a header link to a page: the editor switches;
  - `Posts`: the page stays on `/posts/` while the cursor moves in the open post;
  - a post in that list: the editor switches;
  - an outside link and a `mailto:`: logged by the fake `xdg-open`, and the page stays;
  - a YouTube embed page loading: nothing is logged.
- Take a Paper and an Ink snap of a `bare-domain` tip.
- Stop every process you started and confirm it is gone.

## Not in this sitting

- Checking `<a href>` in raw HTML.
- Checking `#fragment`s against headings.
- Relative-link resolution.
- Intercepting external form submissions.
- `target="_top"` links.
- Rewriting `links::page_url` callers to use the entries' `url`.

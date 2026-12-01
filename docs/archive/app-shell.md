# The app: the shell (the design round, and the plan for part 1)

Written 2026-11-26 as the handover to the session that plans the shell; that session reviewed the round the same day and wrote the plan below for the part that does not wait on the designer. Part 2 (making and changing posts, Sites) is planned once the designer's next round is back.

## Where things stand (2026-11-29): start here

This file is long because it is the shell's whole record. A new planning and reviewing session reads this section, "How the work is done", "Rules for every sitting" with Part 2's changes to them, and then only the sections named here.

**Built and committed on branch `shell-3`** (last commit `43f7619`, not merged to `main`): sitting 10, sitting 11 whole (Lucide icons, tips, the date picker, the stepper's end, the Draft strip), the server stopping when the app closes, nothing fading, a press outside closing what is open, the fixes from David's notes on section U (any reasonable date, ink instead of the accent, `Keep` and `Remove` in the key's row), and the page holding still when a post's details change (`src/server/hold.ts`, `rubric-live.js`). David passed sections U and V by hand on 2026-11-29.

**Committed since (`56300c0`, `c051528`):** sitting 12, the drafter's chooser, and sitting 13, David's notes on it ("The fourth round, reviewed, and sitting 12: the drafter", "Sitting 13", and their "Decisions the build made"). David ran section W twice on 2026-11-29; the findings' "Sitting 12" has what was seen and measured.

**Left in the shell, in order:**

1. **The page view**: built and committed. Sitting 14, the page pulled back as a scaled frame (`d1aae74`), and sitting 15, a click in the page moving the writing there (`82b08d9`); the findings have both, and sections X and Y of `testing/TESTING.md` the rows left.
2. **The polish pass**: built and committed. Sitting 16, the look (`72f5a2e`), and sitting 17, the motion and the behavior (`3314024`); the findings have both, and section Z of `testing/TESTING.md` the rows left. **The shell is done.** Left from the list, each small: the server's `Connection is disposed` on close (a fix in `src/server/`), Neovim following a click in the page (item 13), a click inside a part that holds parts (item 14), and a hover drawn a frame late when something closes under a still pointer, which needs a change in Rune.

**After the shell:** [roadmap.md](roadmap.md), written 2026-11-30, has the order and what each step is done by: the theme picker ([app-theme.md](app-theme.md): the brief and the designer's round are done, the build plan is not written), real by default, more drafting tools (Codex, Antigravity, Pi), the first run, Publish, Parts, the package for Linux, the Mac, the launch.

**Open, David's to decide:** a sentence on every row of the theme picker or only the highlighted one; whether Neovim's plugin is dropped (recommended: not yet); whether to ask Rune for a hover resolved in the frame that draws it.

**Not seen by anyone:** Neovim's preview at length with the cursor hold (David ran V8 to V10 once); a day-first locale for typed dates; HiDPI; the Mac build; rows O14 (Settings floating on Hyprland), S12 and Q3 to Q5 of `testing/TESTING.md`.

**The design:** the artifact in memory (`rubric-app-design-source`), last pulled at version `1795974065-404a` into `reference/rubric-design/` (ignored by git). `bun reference/rubric-design/render.ts <design folder> <out folder> <label regex>` draws the Overview's cards headless; pictures of each round are in `shots-round3c/`, `shots-round4b/` (the drafter) and `shots-theme/`.

**Mistakes of the reviewing session worth not repeating:** passing hand-drawn icons that read as something else; planning a step that a commit had already built (check `git log` before writing a prompt); naming a cause from a recording without checking what was pressed (the "autosave" jump was a second press); raising a bug on thin evidence.

## Where things stood (2026-11-26)

- `main` has slices 1 to 3 and the move to the newer Rune (PRs #9, #12, #13). Slice 4 ([app-slice-4.md](app-slice-4.md)) is committed on branch `slice-4` (`2f224af`) and not merged.
- David ran all of section E of `testing/TESTING.md`. Everything passed but E15: the failed bar was drawn one line above its `::: new:` line (`reference/screenshots/failed-bar-misplaced.png`). **Not reproduced.** `a_draft_edge_stays_on_its_line_through_edits_around_it` in `app/tests/headless.rs` (uncommitted) tries Return and typing under the line, a long word on the line split off with Return, edits on the line above, and the same in a long post that scrolls: all pass. One lead, unconfirmed: `state::sync_draft_boxes` asks for a line's box when a key is handled, before the text is laid out again, and asks again only when the writing's size changes. David will say how he got there when it happens again (`RUBRIC_APP_TRACE=app/target/trace.log` records the keys). Do not change the code before it is reproduced.
- Rune was the fork `lennox-davidlevy/rune` at `ac6b482` while part 1 was built, and moved back to `anomalyco/rune` at `9396dcb` on 2026-11-27, once the typing fix was merged there (the findings, "Back to Rune's own repository").
- The keyboard: `XMODIFIERS=@im=none` stays in `main.rs`. David runs with `RUBRIC_IME=1` for a week (from 2026-11-26); if no key is lost it comes out.
- The order of the app's work is in [plan.md](plan.md), step 9, "The order from here": the whole app on Linux, then the Mac. The shell is next, then zoom.

## How the work is done

David decides and tests by hand in his own window. A planning session writes a plan that stands alone in `docs/`; a builder builds it in sittings and never commits; the planning session reviews the diff and David's notes.

- **Planner and reviewer:** the Fable session for work that needs judgment (a slice's plan, a design round, a move of Rune). For simpler work an Opus session plans and reviews.
- **Builder:** an Opus session since Part 2 (Neon, Gemini in Google's Antigravity, built Part 1). The prompt for a builder says to read `CLAUDE.md` first, then the plan, and to report what it built, what it could not check, any row or test that did not pass, and a one-sentence commit message.
- **Review:** read the diff against the plan, run `cargo test` and `cargo test -- --ignored` in `app/`, `bun test` (and `bun run test:slow` when `editors/nvim/` or what the server answers an editor changed) and `bun run typecheck` when a file under `src/`, `test/` or `catalogs/` changed, and the typing measure (`cargo run --release --features bench --bin typing -- --server`), check nothing is left running, and check the builder's summary against the record (one said "everything passed" when two rows had not).
- **Rows for David:** a section of `testing/TESTING.md`, ten rows at most, only what a person must judge (tests and the builder's pictures cover the rest), one action a row, what to do on the left and what to expect on the right. He writes notes at the bottom of that file.
- **Try it first (from 2026-11-29).** A builder stops when the feature runs and its own tests pass, and says how to start it. David uses it for a few minutes. The rows, the findings and this file's record are written after that, once, for what he kept.
- **Feel goes to the polish list.** A note about how something feels is added to the polish pass. Only something broken is fixed before the next sitting, as that sitting's first step.
- **Review by risk.** The full review above is for a sitting that touches the server, saving or anything that can lose writing. Otherwise: read the diff, run the app's tests, look at the builder's pictures.
- **Who starts the builder.** For a small, well-specified fix the planning session starts an Opus subagent itself and reviews what it returns. A big sitting is David's own Opus session, so he can steer it. On trial since 2026-11-29.
- **A branch a sitting (from 2026-11-30).** The builder makes a new branch from `main` for each sitting, after the last sitting's branch is merged, named by the step and the sitting (`site-26`). It stops and says so when the last one is not in `main` yet.
- **`CLAUDE.md` is not a record.** Its State section is a few lines that change only when one stops being true; no sitting adds to it.
- No session opens a window on David's display, calls Jev, or runs a real draft.

## The design round

The design is the artifact https://claude.ai/artifact/SZkBTRdK4mhb9RVEi96JUJ (David's link to it is a chat with the designer; it is the same artifact). The local copy is `reference/rubric-design/` (ignored by git), pulled 2026-11-25 and equal to the live one when this was written: `RubricWindow.dc.html` and `Rubric Overview.dc.html`. `shots/` lacks pictures 01 to 05.

Before this round the design had one frame each of: a title row (window buttons, a drawer toggle, the title with `Saved`, `Publish`), a drawer (the site's name with `Sites`, `New post`, Posts with title, date and draft, Pages, then `Theme`, `Parts`, `Publish`), Sites (a `New site` tile and a tile a site) and the page dragged to a phone's width.

David gave the designer the brief below on 2026-11-26 and has a round back. **The next session's first job:** pull the artifact again (the Artifact tool's `read` with `paths` `project/RubricWindow.dc.html`, `project/Rubric Overview.dc.html`, `project/support.js`), compare it with the local copy, draw the new screens (serve the folder, headless Playwright on the Overview's cards at scale 2) and review them against the brief: what is there, what is missing, what breaks a rule, what Rune cannot draw. Then say what to send back to the designer, or, if the round holds, write the build plan here.

### The brief, as sent

Add the screens below to RubricWindow as new `screen` values, list them in the Overview under a new group "Shell", and extend the Menus table with any new keys (Mac and Linux). Keep every token, font, spacing and motion rule. Reuse the panel rows for any menu. Design states, not single frames.

1. **The toolbar.** What lives in it and in what order: the drawer toggle, the post's title and saved state, the view (both panes, writing only, page only), zoom, page width, open the page in the browser, Publish. Quiet enough to ignore; anything better as a menu or a key goes there. Two windows: the Mac with its window buttons, and Linux, where the system draws no title bar and the app's row is the top of the window. States: default, hovered, on, too narrow for everything.
2. **The drawer.** Posts: the current one marked, hover, draft against published, unsaved changes, a long list, no posts yet. Making a post (where its name is typed, what it is called before it has a title). A post's own menu: rename, duplicate, delete (asks once, Keep first). Pages beside posts. The keyboard: the key that opens it, arrows, Return, Esc. Where Theme, Parts, Publish and Sites sit. Shown over both panes and over writing only.
3. **Sites.** The tiles, hover, the current site. New site (what is asked and what is not). Opening a folder that is a Rubric site already. A site whose folder is gone. No sites at all, with one action. A site's own menu: rename, remove from the list (never deletes files).
4. **Zoom and page width, as one idea.** One control for the writing's size and the page's scale. The page zoomed out shows the whole page on a ground of another color. Widths: phone and desktop (a tablet only if it earns its place); decide whether width is the divider's job or a control's, and replace the old phone frame. Keys for in, out and reset, a pane.
5. **Saving.** The app saves by itself: what the title row says while writing, once saved, and when a save fails (title, one sentence, one fix).
6. **In line with what was built** (text only): `Own` reads `Custom`; `Back to quote` is `Cancel` while a draft runs, is ready or failed, and `Revert to original` on a kept variant; Insert part… with an empty field lists the groups with counts and a group opens its parts in a second panel, the field reading `Search parts`; `No picking key` reads `No Jev key`; menus open with Tab or a right-click on the line, and a right-click on writing shows Cut, Copy, Paste only; the two page states under the writing, `Page restarted` and `Page stopped` with `Reload`.

Rules: text states the action or the fact, never addresses the writer; a warning is a title, one sentence and one fix that starts with a verb; no number the writer does not act on; very few animations, nothing loops, no glow, only the four movements in the motion table unless a fifth is argued for; not a code editor; every screen in Paper, and the toolbar, drawer and Sites in Ink too. Not in the round: Parts, the theme picker and builder, Appearance, and what Publish does once pressed. At the end, the decisions David might overrule and what could not be settled.

## The round, reviewed 2026-11-26

The round was pulled (the local copy now equals it; all 97 cards are in `reference/rubric-design/shots/`, the Shell group is 51 to 86) and holds for the toolbar, the drawer's list, the View popover and saving. It went back to the designer for:

- **What opens over the page.** The page is a native web view above everything the app draws. The View popover in page-only view, the post menu and its Delete step (drawn right of the drawer), tips for the controls at the right, and the status line in page-only view all land on it.
- **States named, not drawn:** Rename in place (a post, a site), tips for every control, the drawer's keyboard highlight, Sites on Linux and the way back from it, Open folder… on a folder that is no site, where Open in browser goes when the bar is narrow, Delete… on a draft.
- **A post's front matter.** The design starts a post at its `#` line; real posts hold `title`, `date`, `draft`, `tags` and `cover` in front matter. Where they are seen and set, and what New post asks, is not designed.
- **Settings.** There is no place for the app's settings (the Jev key after the first run, the folder new sites go in) nor a site's (name, address, where it publishes); the drafter sits in Appearance. A Settings window and a site's settings were asked for. Where a site publishes is later (David, 2026-11-26): writers deploy wherever they want, so no one host is built in; the designer draws it as one row that opens its own step, left empty.

Decided with David, 2026-11-26: the title is the front matter's `title`; the View button ships with the panes only, and the steppers and widths come with the zoom slice; Linux keeps one close button.

**The second round, reviewed the same day** (the local copy equals it; 123 cards, the Shell group is 51 to 112). It answers every point: tips stay in the toolbar; in page-only view the page gives up a 300-point column at the left for View and the drawer, 320 at the right for Publish and a strip at the foot for the status line; a post's menu and its Delete step open inside the drawer; the keys' row has a ring and the open post an edge and weight; the writing shows the title as its first line with one quiet line under it (date, Draft, tags, cover) that opens a Post panel (Ctrl+Shift+I), and New post asks nothing; Sites has a way back and its own row on Linux; Settings is a window of its own (Ctrl+,) and a site has its settings from the drawer's foot. Four slips went back and a third pull the same day has them fixed (Site settings stands alone; Model is a list that follows the drafting tool and fits any name; a menu low in the drawer opens upward; No sites has no way back). The design holds for the whole shell. For part 2: the writing no longer shows front matter, so the app holds the body apart from it and every line sent to the server is shifted by it.

## Part 1: the plan

Three sittings: the window and the toolbar; saving, and the server's list of a site's pages; the drawer, and switching between them. Not in part 1: New post, a post's menu (Rename, Duplicate, Delete), Sites, the drawer's foot (Theme, Parts, Publish), the Publish button, zoom and widths, tips at the right of the toolbar.

### Who builds it

Neon builds from this file, one sitting at a time, on a new branch `shell` off `slice-4`. The session that wrote it reviews each sitting's diff before the next starts. The builder reads `CLAUDE.md`, this file, `docs/app-slice-4.md` ("Decisions the build made") and in `docs/app-slice-findings.md` "Slice 4" and "The move to Rune `41cfc07`", and nothing from an earlier conversation.

A sitting stops at its end and says what it built, what it could not check, any test that did not pass, and a one-sentence commit message. Where this plan says "find out", the answer goes in the findings before the code that depends on it. Where the plan and the code disagree, the code is right: say so and go on. Where a decision is missing, take the smaller choice and write it under "Decisions the build made" at the end of this file; stop only for something that would change what the writer sees in a way neither this plan nor the design shows.

### What is known, checked 2026-11-26

Read in the source, not run, unless it says so.

- **The design.** `reference/rubric-design/RubricWindow.dc.html`; the pictures are `reference/rubric-design/shots/`: the toolbar 51 to 64, the drawer 65 to 69 and 77, the View popover 89 and 93, saving 97 to 99 and 102. The values below are the design's.
- **The window now** (`app/src/main.rs`): `AppSpec::new("Rubric", SIZE, init, view)` with no window options, so the system's frame. `lib.rs` `title_row` draws the title and `Saved` in a 40-point row (`TITLE`).
- **Rune, at `ac6b482`** when this was checked (`~/.cargo/git/checkouts/rune-*/ac6b482/`; since 2026-11-27 the pin is `9396dcb`, with no API the app uses changed):
  - a window with no frame: `WindowOptions.borderless` (`crates/rune/src/window/spec.rs`), set with `App::window_options`; a row that moves the window: `El::window_drag()` and `El::no_window_drag()` (`crates/rune/src/el/layout.rs`); edges that resize it: `El::window_resize(ResizeEdge)`; `Tx::close_window()`. Rune's own `Titlebar` keeps the native frame on X11, so it is not the way here.
  - layers: the app's panels are its own (`panel.rs`, drawn in `rune_kit::root(window, layer)`); the kit has `popover::anchored(k, content, anchor_key, Placement, gap)`, `scrim`, and tips through `El::help(text)` with `HelpLook::delay`.
  - movement: `El::offset_motion(Anim::new(Curve::tween(seconds, Easing)))`, `opacity_motion`, and `Transition` presets (`crates/rune-motion/src/transition.rs`).
  - lists: `El::scroll(ScrollSpec)`, `rune_kit::scroll_bar`, `El::virtual_rows`; `El::on_hover_change`; `El::on_secondary_press`.
  - `Tx::open_url(&str)` opens `http:` and `https:` with `xdg-open`.
- **The page** is a child X11 window over the app's drawing (`app/src/page.rs`). It takes its place from the `"page"` element's layout (`state::page_laid_out`), in pixels; a width or height of 0 hides it.
- **The page follows the document.** `rubric/cursor` makes the server tell the page the document's address (`workspace.cursor` gives `{source, url, line}`; `rubric-live.js` goes to `url` when it is not the page's). Opening another document and sending its cursor moves the page; nothing else is needed.
- **The server** keeps one text for each open document (`documents.onDidOpen`, `onDidClose` in `src/server/main.ts`) and watches `pages/` for files saved by others; a page an editor holds open is the editor's. `pageKind` (`src/site.ts`) says home, post or page from a path inside `pages/`. A site's pages are every `.md` under `pages/` (`src/build.ts` lists them so).
- **Saving now**: Ctrl+S (`editor.rs`) calls `state::save`, which writes the file whole and prints a failure. `state::clean` compares the text with what was last written.
- **Keys the app binds**: Ctrl+T and Ctrl+, (themes), Ctrl+S, Ctrl+Shift+R (Reload on a stopped page), and inside menus Ctrl+. Ctrl+R Ctrl+Enter. Ctrl+O, Ctrl+1, Ctrl+2, Ctrl+3 and Ctrl+Shift+B are free.
- **Not known:** whether the web view still attaches and sits right in a window with no frame; whether Rune draws an SVG path or the icons must be built from boxes and lines; whether Hugo's server draws a post with `draft: true` (it is run without `--buildDrafts` as far as a search shows).

### Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| The window on Linux | No system frame; the app's row is its top, moves the window when dragged, and ends in one close button. The window's edges resize it | The design. On Hyprland nothing else changes |
| The window's corners | Square | The design's 10-point corners need a see-through window; not worth its risk now |
| The toolbar's order | Drawer, View, the title and the saved state in the middle, Open in browser, close | The design, less Publish |
| Publish | Not drawn until it does something (step 5) | A button that does nothing |
| The View popover | Both panes, Writing only, Page only, with a tick on the one shown and their keys. No steppers, no widths | Decided: they come with zoom |
| What is open at the left when the writing is narrower than it | The page gives way: while the drawer or the View popover is open its left edge is at 300 points or more, and it goes back when they close. In page-only view a failed save's status line takes a strip 34 points high at the window's foot the same way | The second round (pictures 93 and 102), and the same rule for a narrow window |
| Tips | Inside the toolbar, beside their control, never under it: name and key in a box 26 points high. Right of the control for the drawer and View, left of it for Open in browser and close | The second round |
| The title | The front matter's `title`; without one the first heading; without one the file's name | Decided |
| The saved state | `Edited` in `ink3` while the text is not written, `Saved` in `ink2` once it is, `Not saved` in the failed color at weight 600 when a write failed | The design |
| When it saves | One second after the last change, and at once before another post opens and when the window closes. Ctrl+S saves now | The design says about a second |
| A failed save | The status line under the writing: `Post not saved`, one sentence, `Retry` with Ctrl+S. It stays until a save works. The app tries again by itself at the next change | The design. A draft's line in the status gives way to it |
| Opening another post while a save fails | It does not open; the status line already says why | Nothing is ever dropped unsaved |
| What the app is started with | A file, as now, or a site's folder: then its newest post opens, or its home page when it has no posts | Sites comes in part 2 |
| The drawer's rows | The site's name as a heading (no `Sites`, no key), `Pages`, then `Posts`. No New post, no foot, no `···` | Part 2 and later |
| Pages | Home first (the site's `_index.md`, named `Home`), then the others by title. `rubric.md` is not listed | The design |
| Posts | Newest first by `date`; those with none last, by title | |
| A row's second line | The date as `12 June`, with the year when it is not this one; `Draft` after it when `draft: true`. Nothing else | `Unpublished changes` waits for Publish; `Not saved` on a post that is not open cannot happen |
| The row that is open | An accent edge 2 points wide at its left and its title at weight 600, with no fill | The second round |
| The row the keys are on | A ring in the accent, 1.5 points, radius 6; a row under the pointer has the hover fill | The second round |
| The drawer's keys | Ctrl+O opens and closes it; Up and Down move, Return opens the row and closes the drawer, Esc closes it. Typing does nothing while it is open | The design |
| Where the caret is in a post opened again | At its start | Remembering it is later |

### Sitting 1: the window and the toolbar

**Files.** `app/src/main.rs`, `app/src/lib.rs`, `app/src/state.rs`, `app/src/editor.rs`, a new `app/src/toolbar.rs`.

1. **Find out first**, in the nested window (`app/scripts/run-nested.sh`, the stub): with `borderless` the page attaches, sits in its pane and follows the divider and a resize. If it does not, stop the borderless work, keep the system's frame, build the rest of the sitting and say so.
2. **The window.** On Linux, `borderless`; the row is `window_drag`, its buttons `no_window_drag`; a strip 4 points wide at each edge and corner resizes (`window_resize`), under the row's controls, not over them. On the Mac nothing changes in this sitting.
3. **The row** (40 points, `bg`, a hairline under it, 12 points of padding at the sides): at the left, 4 points apart, the drawer button (28 by 26, radius 6) and View (26 high, 6 of padding, its icon and a small chevron in `ink2`); the title and the saved state in the middle of the window, 10 points apart, the title at 13 points weight 500 and never wider than 520 points (it ends in an ellipsis); at the right Open in browser (28 by 26) and, 14 points on, the close button (a 24-point circle filled with `hover`, a 10-point cross). A button under the pointer, or whose popover or drawer is open, is filled with `hover`. The icons are the design's (16-point boxes, 1.2-point lines); find out whether Rune draws a path, else build them from boxes and lines.
4. **Too narrow.** When the title at its full width would touch the buttons, it shortens first (to 300 points at the least); under that Open in browser leaves the row and is the last item of the View popover, under a hairline (picture 58).
5. **View.** Pressing it opens a panel under it (the app's own panel rows: three items with their keys, the one shown ticked), hung from the button, not the caret's line; Esc, a choice or a press elsewhere closes it. Ctrl+1 is both panes at half and half, whatever the split was (David, 2026-11-27, after running it), Ctrl+2 writing only, Ctrl+3 page only; they work with the popover closed. The divider still drags and snaps. The button is filled while one pane is hidden.
6. **The page gives way** (Decisions): one value in the state, the right edge of what is open at the left, read where the page's element takes its width. This sitting uses it for the View popover; sitting 3 for the drawer.
7. **Open in browser.** Ctrl+Shift+B or the button: `Tx::open_url` with the page's address for this post, which is the server's address (`rubric/serving`) and the path the page is on. Find out where the app can read that path (the server's cursor answer goes to the page, not the app); if it cannot, the server says it in a small notification of its own. With no server address yet the button is dimmed.
8. **Tips** (Decisions): `Posts and pages` with Ctrl+O, `View`, `Open in browser` with Ctrl+Shift+B, `Close window` with Ctrl+W, which also closes the window. Pictures 52, 54, 55 and 61.
9. **The title** from the front matter (`state::title_of`): `title:` plain or quoted, then the first heading, then the file's name.
10. `testing/TESTING.md` gains section F, rows for this sitting; `CLAUDE.md`'s State says where the app stands.

**Tests** (headless, each under 100 ms). The title is the front matter's, then the heading's, then the file's name. Ctrl+2 hides the page (its bounds go to 0) and Ctrl+1 brings back the split it had. The View panel opens from the button, ticks the pane shown, and a choice closes it and changes the split. With the split at page only and the popover open, the page's left edge is at 300 points; closed, it is back at 0. At a window 760 wide Open in browser is not in the row and is the View panel's last item, and the title's box does not cross a button's. Ctrl+W asks the window to close. Ctrl+Shift+B with an address asks to open it, and without one asks nothing. The close button asks the window to close.

### Sitting 2: saving, and the site's pages

**Files.** `app/src/state.rs`, `app/src/editor.rs`, `app/src/lib.rs`, `app/src/draft.rs` (the status line), `app/src/main.rs`; `src/server/main.ts`, `src/server/workspace.ts` or a new `src/server/pages.ts`, `test/`.

1. **Autosave.** A change sets a time one second on; when it passes with no later change the file is written (`state::save`). Find out what wakes the app then without work while nothing is due: the ticker thread in `main.rs` parks when it has nothing to count, and is the pattern. The app must still rest under 1% CPU with a clean post.
2. **The saved state** in the title row and **the failed save** in the status line (Decisions). The sentence says what the system said in a few words (`The site folder could not be written.` is the design's for a folder that refuses). Retry and Ctrl+S save again.
3. **Closing** the window saves first; if that fails the window still closes and the failure is printed.
4. **The server's list.** A request `rubric/pages` with no parameters answers `{ site: string, pages: [{ uri, kind: "home" | "page" | "post", title, date?: "YYYY-MM-DD", draft: boolean }] }`: every `.md` under `pages/`, `site` the home page's title or the folder's name, each title by the rule of sitting 1 from the editor's text when the document is open and from the file otherwise, in the order of Decisions. Front matter that does not parse gives the file's name and no date. It reads files on each call and keeps nothing.
5. **Started with a folder** (Decisions): the app starts the server on it, asks `rubric/pages`, and opens the first post, or the home page.

**Tests.** Bun: `rubric/pages` on a copy of `testing/` gives home first, pages by title, posts newest first with the undated last, `draft` true only where the file says so, and the title of an open document from the editor's unsaved text. App, headless with a temp file: a change is not written before a second and is after; a second change before the second moves the write on; the title row's state is edited, then saved; a path that cannot be written gives the failed state and the status action, and Retry on a path that now can clears both; a `new:` line's status gives way to the failed save. One ignored test with the real stub server: the app started on a copy of the site's folder opens its newest post.

### Sitting 3: the drawer

**Files.** A new `app/src/drawer.rs`, `app/src/lib.rs`, `app/src/state.rs`, `app/src/editor.rs`, `app/src/toolbar.rs`.

1. **The drawer** is 300 points wide, from under the title row to the window's bottom, over the writing, filled with `pop`, a hairline at its right; padding 14 at the top, 8 at the sides and bottom. The site's name at 14 points weight 600 (padding 6 by 10). A heading (`Pages`, `Posts`) at 12 points in `ink2`, padding 14, 10, 6. A row has padding 7 by 10 and radius 6: the title at 13 points on one line, ending in an ellipsis; under it, for a post, the date and `Draft` at 12 points in `ink2`, 1 point down. `No posts` in `ink3` when there are none. The list scrolls under the site's name with the kit's scroll bar when it is longer than the drawer; a long list is drawn with `virtual_rows` only if 500 posts measure slow without.
2. **It slides** in from the left in 140 ms and out the same way; the writing behind does not move. Nothing else in this sitting moves.
3. **Opening it** (the button, Ctrl+O) asks `rubric/pages` and draws what the app last had until the answer comes; the open row has the keys at first. Panels close when it opens. A press outside it closes it. While it is open the keys of Decisions are its own and the writing takes none. Closing gives the keys back to the writing.
4. **The page gives way** to the drawer by sitting 1's rule: in page-only view and in a window whose writing is narrower than 300 points.
5. **Opening a row.** The open post is saved first (Decisions for a failure). Then `textDocument/didClose` for it, the new file is read, and everything in the state that belongs to a document starts again as `State::open` makes it (the text and its undo, the version at 1, the pick, the menus, the drafts and their marks, every answer waited for), while what belongs to the window stays (the server, the page, the look, the split, the sizes). Then `didOpen` and `rubric/cursor`, which moves the page. An answer that comes late for the post before is dropped. A file that cannot be read leaves the open post open and says so in the status line: `Post not opened`, one sentence.
6. **From sitting 2's review.** `state::open_document` exists (starting on a folder uses it) and resets only the text and the saving state: finish it here. The drawer's titles, dates and order are the server's (`rubric/pages`), never the app's own reading of a file, so one rule decides a title. Before any write, autosave included, the file is compared with what the app last wrote or read; when another editor changed it, nothing is written and the status line says `Post changed on disk`, one sentence, with `Reload` (the file's text replaces the writing) — find out the cheapest sound comparison (size and modified time, then the text only when they differ).
7. Rows for David in section H; the findings gain "The shell, part 1" with each "find out", the typing measure (`cargo run --release --features bench --bin typing -- --server`, p95 under 4 ms) and the time from Return on a row to the new post's text drawn (the aim: under 50 ms, the server's answer not waited for).

**Tests** (headless, the recording client). Ctrl+O opens the drawer and sends `rubric/pages`; the answer's rows are drawn in its order with the open one marked. Down and Return on the next post send `didClose` for the first and `didOpen` for the second with its text, then `rubric/cursor` for it; the title row has its title; the version is 1; undo does not bring back the first post's text. An unsaved change in the first post is on disk before the second opens. With a first post that cannot be written, Return opens nothing and the first stays. An answer to a request made for the first post changes nothing after the switch. Esc closes the drawer and the next letter goes into the writing. With page only, the page's left edge is at 300 points or more while the drawer is open. One ignored test with the real stub server: two posts opened in turn, and the page's address asked of the relay is the second's.

### Rules for every sitting

- No real drafts, nothing that costs money. The app runs the real server by default: always start it with `--stub` or `RUBRIC_STUB=1`, and `run-nested.sh` without `--real`, but for one live check a sitting on a private display: Jev's picks only, twenty calls at most, counted in the report. Never read `.env`.
- No window on David's display: the nested window only (`app/scripts/run-nested.sh`). Do not touch a site process the session did not start, nor `testing/` but `testing/TESTING.md`; tests copy the site to a temp folder.
- Change nothing outside `app/`, the server files a sitting names with their tests, this file, `docs/app-slice-findings.md`, `testing/TESTING.md` and `CLAUDE.md`. Do not change the Rune pin; `app/Cargo.toml` changes only if a sitting cannot be built without it, said in the report.
- Text the writer sees states the action or the fact, in American English. Tests assert what was sent, saved and opened, never a row's wording.
- `cargo test` in `app/` and `bun test` pass at the end of each sitting, each under 30 seconds; `cargo test -- --ignored` when a sitting adds one.
- Do not commit. Stop every process the session starts and check that it is gone.
- Every run of the app by a session has an `XDG_CONFIG_HOME` of its own, in a temp folder, so nothing is written to David's `~/.config/rubric/` (his sites list, settings and key). Seven temp sites were left in his list on 2026-11-29.

### Decisions the build made

One line each: what was chosen, and why the plan did not settle it.

- In page-only view (`split == 0.0`) the 6-point divider stays at the left edge so it remains draggable back (matching existing `lib.rs` and `headless.rs`), so the page's resting left edge is `DIVIDER` (6 points); while the View popover (or drawer) is open, `page-cover` takes `[0, left_cover]` (`300` points) in `p.pane` with a 1-point `p.line` right border (matching picture 93).
- Without Publish on Linux the toolbar's buttons are narrower than the design's Mac bar, so the narrow breakpoint hides Open in browser from the row (moving it to the end of the View popover under a hairline) at or below 760 points, while reserving a fixed 74 points beside the title for the saved state word (`Saved`, `Edited`, `Not saved`) so `title_max` shrinks smoothly with no jump at 760 points and never wobbles across save-state transitions.
- The server notifies the editor with `rubric/page` (`{ uri, url }`) on open, cursor, and front-matter URL changes whenever a page's path changes for that connection; the app joins it with `rubric/serving` for Open in browser.
- Side resize strips (`West`, `East`) sit beneath `panes` so a divider snapped to either edge stays draggable, top strips sit inside `title-row` beneath its controls, and bottom strips span the bottom 4 points of the window.
- The `page` element and its cover spacer use `El::instant_changes()` so the native X11 web view updates its bounds in one step instead of thrashing through spring frames when the View popover opens or closes.
- Toolbar tips (`Posts and pages` with `Ctrl+O`, `View`, `Open in browser` with `Ctrl+Shift+B`, `Close window` with `Ctrl+W`) use Rune's `El::help_side(Side::Right | Side::Left)` so each 26-point tip sits inside the 40-point toolbar beside its control and never overlaps the native web view.
- The web view is never unmapped with `set_visible(false)` once attached (unmapping and remapping at the same size left WebKitGTK blank); in writing-only view `state::page_laid_out` keeps its last size and parks it fully outside the window (`+64` px past right and bottom), moving it back when the pane returns.
- The drawer button is dimmed (`ink3`) with no hover fill until sitting 3 implements the drawer.
- Keys delivered to the page's X11 window while the page does not hold keys are stopped in GTK (`key-press-event` / `key-release-event` on `webview.toplevel()` and `webview`) and forwarded to Rune via `Tx::send_key`; a press in the page (`button-press-event`) hands keys to WebKit until the next press anywhere in the app (`El::on_any_press` sends `PageCmd::Keys(false)`) or any window-wide app chord (`toolbar::window_chord`), which still goes to the app, stops at the page, and returns keys to the app.
- Window-wide shortcuts live in one table (`toolbar::SHORTCUTS` / `toolbar::Shortcut`) read by `toolbar::key`, `toolbar::window_chord`, `look::themes_key`, `draft::status_key`, tooltips, and the View popover, so adding a shortcut changes one place.
- Autosave uses Rune's `Tx::wake_after` and `AppSpec::poll` (`state::poll`, combining `insert::poll` and autosave) rather than a second background thread, keeping idle CPU at 0.00% and allowing virtual-clock headless tests.
- In page-only view (`split <= 0.0`), a failed save or stopped page draws the 34-point status bar full-width at the window's foot below `panes` so the native web view yields 34 points at the bottom (matching picture 102).
- `rubric/pages` (`src/server/pages.ts`) gives `_index.md` its own title by sitting 1's rule (also used as `site`, falling back to the folder's name when `_index.md` has no front-matter title or heading); sitting 3's drawer labels `kind: "home"` as `Home`.
- Starting the app on a site folder (`State::open_folder`) connects to the server asynchronously, requests `rubric/pages`, and opens the newest post (or home page when there are no posts) via `state::open_document` without blocking the first frame.
- A view switch (`Ctrl+1`, `Ctrl+2`, `Ctrl+3`, and the View popover's pane choices) is a fifth movement beside the design's four, decided by David on 2026-11-27: the native web view sits on top of everything, so it always slides at the larger of its old and new sizes (`begin_view_slide` / `begin_cover_slide` resize once at start when growing or entering from off-window, `page_presented` sends position-only `PageCmd::Move` via `gtk::Window::move_` following `rt.presented("page")` each frame, and resizes once at rest when shrinking); what lies underneath (writing pane, yielded column, drawer) is laid out in its final place from Frame 0 when uncovered and held in place until rest when covered (`Ctrl+1 ↔ Ctrl+2` glides writing and page together), and in page-only view opening/closing the drawer or View popover slides the page over the same 140 ms curve as the drawer.
- Opening the drawer blurs `"editor"` (`tx.blur()`) and consumes non-drawer keys in `drawer::key` while keeping window chords active, and closing focuses `"editor"` when `split > 0.0`, so neither keystrokes nor IME commits enter the writing while the drawer is open and typing returns cleanly on close.
- A press inside the native X11 web view (`state::page_pressed`) closes an open drawer or View popover and re-syncs `left_cover`, so clicking outside the drawer dismisses it over the page pane as well as the writing pane.
- `Post changed on disk` offers two click-only actions (`Reload` and `Overwrite`, neither with a key; David's decision of 2026-11-27, overriding the one-fix warning rule so unsaved writing can be kept or dropped without losing it) and rescues unsaved writing to `<site>/.rubric/unsaved/<path inside pages>.md` (or the system temp folder without a site root) when closing with a conflict so `pages/` never gains an extra page; `Post not opened` flashes as a warn status (also claiming the 34-point foot strip in page-only view) so it clears automatically without a dismiss button.
- Clean external disk changes reload silently (keeping the caret's line where possible) via Rune's `El::on_window_focus` on `rune_kit::root` (calling `Tx::live_only()` when one `stat(2)` matches `DiskStamp`, so unchanged focus gain skips file reads and view rebuilds), on `drawer::open`, and before `state::switch_document`.
- The drawer renders plain rows inside `rune_kit::scroll_bar` rather than `virtual_rows` after measuring 500 posts at `3.86 ms` open and `1.48 ms` per arrow key in release, with `.instant_changes()` on its scroll viewport so only the drawer's 140 ms slide moves.

## Part 2: the plan

Written 2026-11-27. Part 1 is on `main` (PRs #15 and #16) with the check for a post changed on disk, and Rune is back on `anomalyco/rune` at `9396dcb` (PR #17). The design holds for all of it (the round's third pull; pictures in `reference/rubric-design/shots/`, the Shell group 51 to 112).

Five sittings, built in one run with a stop after each (David, 2026-11-27: the builder goes through all of it while the planner is away, and the planner reviews the commits afterwards): a post's details in place of raw front matter; making, renaming, duplicating and deleting posts; Sites; zoom and the page's widths; Settings, a site's settings and the drawer's foot. Not in part 2: the site's theme picker, Parts, and Publish with where a site publishes. Their rows in the drawer's foot are not drawn until they do something.

**The stops.** At the end of each sitting the builder stops, reports, and waits. David runs that sitting's rows natively, writes notes at the bottom of `testing/TESTING.md`, commits the sitting as one commit, and says to go on. Notes that name a fault are fixed before the next sitting starts, in a commit of their own. So the review afterwards has one commit a sitting to read, and the findings say what no one saw.

"Who builds it" and "Rules for every sitting" are part 1's, with these changes: the branch is `shell-2` off `main`; the pictures to build from are named in each sitting; and before reporting, the builder runs the real app on Xvfb against a temp copy of the site, with Hugo listening first, checks the sitting's rows there and looks at every screenshot. A motion is checked with a frame about every 15 ms through it, in Ink: no column of the ground, no blank page.

### What is known, checked 2026-11-27

- **Posts on disk.** Every `.md` under `pages/` is a page; a post is one under `pages/posts/`. Its address is its file's name unless the front matter has `url` or `slug` (`pageUrl`, `src/server/workspace.ts`). Front matter is YAML between `---` lines: `title`, `date`, `draft`, `tags`, `cover`, and others the app must not lose (`hide`, `slug`, whatever the writer added). Hugo stops on a post with none (the findings, slice 1).
- **The app today** holds the whole file in the writing field (`State.edit`), sends the whole text to the server (`state::sent`), and speaks to the server in lines of that text: `rubric/cursor`, the pick asked for a line, `rubric/part`, `rubric/draft`, the diagnostics and `rubric/drafted` coming back (`state.rs`, `ghost.rs`, `draft.rs`, `part.rs`, `insert.rs`, about 60 places that read or write a line number).
- **The server** needs no change for sitting 4: it goes on getting the whole file's text. `rubric/pages` gives each page's title, date and draft from the editor's text when open.
- **The design, a post's details** (pictures 70 and 71): the writing's first line is the title, 30 points at weight 600 in the writing's font, with `Title` in `ink3` when empty; 6 points under it one quiet line, 12.5 points in the interface's font and `ink2`, the facts joined by ` · ` (`12 June · Draft · coast, walking · estuary.jpg`), which fills with `hover` under the pointer; 22 points under that the writing. The quiet line, or Ctrl+Shift+I, opens the Post panel hung under it, 320 points wide: Title, Date, Draft (a tick), Tags, Cover with `Change…`.
- **The design, the drawer** (pictures 65, 70, 72 to 76): `New post` under the site's name with Ctrl+N; a row's `···` when hovered, or a right-click, opens its menu inside the drawer under the row (above it when it would cover the drawer's bottom): Rename, Duplicate (Ctrl+D), Delete… (Ctrl+Delete); Delete… is a second step in the same place, titled `Published` with one sentence or `Draft, never published`, with Keep (Esc) first and Delete in the failed color; Rename edits the title in the row, Return keeps it, Esc undoes it.
- **The design, Sites** (pictures 78 to 88): tiles four across (a `New site` tile first, the open site ringed in the accent), each with its name and `Updated …`; `···` on a hovered tile opens Rename (in place), Show folder, Remove from list; `Open folder…` at the top right; New site is a sheet with Name and Kept in (`Change…`) and Create; a folder that is a site already offers to open it; a folder that is none offers `Make a site here`; a site whose folder is gone is dimmed, with Find folder… and Remove from list; no sites at all is `New site` and `Open folder…` alone. The top row has `‹` and the open site's name at its left (Esc), and no drawer or View.
- **Rune**: a folder chooser is behind the feature `native-file-dialog` (off in `app/Cargo.toml`; `Tx::open_folder`, the XDG portal on Linux). There is no call to show a folder; `xdg-open <folder>` does it. `rubric new <folder>` makes a site (`src/new-site.ts`).
- **The app's own settings** are in `$XDG_CONFIG_HOME/rubric/` (`theme::config_dir`; `app.json` holds the look).
- **Not known:** whether the server's watcher takes a page away when its file is deleted or moved while the server runs; whether a Rune text input can be styled and placed as the title line with the caret passing between it and the writing; what the XDG portal does on Hyprland with no portal for files installed.

### Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| What the writing field holds | The post's body only. The front matter is kept apart, as text, and the file written is the front matter, a blank line and the body | The design. A writer never sees YAML |
| What the server is told | The whole file's text, as now. Every line the app sends is the body's line plus the front matter's lines, and every line that comes back has them taken off, in one place | The server does not change, and nothing else in the app learns about front matter |
| Changing front matter | Only the keys the Post panel shows are ever rewritten, each on its own line; every other line of the front matter is kept byte for byte, comments and order included | Nothing a writer added by hand is lost |
| Front matter the app cannot read | (It does not parse, or a key the panel shows is written in a form the app does not write, such as a list over several lines.) The post opens as it does today, front matter in the writing, with no title line and no quiet line | Never guess at a file |
| A post with no front matter | Opens with an empty title line. The first change to its details writes front matter | Hugo needs it |
| The title line | A field of its own above the writing. Return or Down at its end goes to the writing's start; Up or Backspace at the writing's start goes to its end. It never holds a line break | The design |
| The top row's title and the drawer's | The front matter's title; `Untitled` while it is empty | The design |
| The date | Shown as `12 June`, with the year when it is not this one; typed in the panel as `2026-06-12` or `12 June 2026`, and kept as written if it cannot be read | No date picker in the design |
| Tags | Typed with commas; written as `tags: [a, b]` | The form the sample posts use |
| Cover | `Change…` opens the system's file chooser on the site's `static/` folder; the address written is the file's place under it. The row needs sitting 6's chooser, so it is drawn in sitting 6, not before | No row before it works |
| New post | `pages/posts/untitled.md` (`untitled-2.md` and so on), with `title: ""`, today's date and `draft: true`. It opens with the caret in the title | The design: it asks nothing |
| A new post's file name | Renamed once to the title's words (lowercase, hyphens, ASCII; `-2` if taken) when the post is first left with a title, by switching or closing, and only while it is still `untitled*` and a draft. Never renamed after | The file's name is the post's address; it must not move once it may have been published |
| Rename | Changes the title only | The address stays |
| Duplicate | A copy beside it as a draft, named `<name>-copy.md`, its title the same with ` copy`, opened at once | The design: a copy below it, as a draft |
| Delete | The file moves to `<site>/.rubric/trash/`, never unlinked. The second step's title is `Draft, never published` when `draft: true` and `Published` with no sentence otherwise, until Publish exists to say more | A delete that can be undone by hand. The app does not know yet what is published |
| Deleting the open post | The newest other post opens; with none, the home page | |
| Pages | Home and the other pages have no menu and cannot be deleted or renamed here | The design shows the menu on posts |
| The list of sites | `$XDG_CONFIG_HOME/rubric/sites.json`: each site's folder, its name as last read and when it was last opened. A site joins it when it is opened or made | Beside the app's other settings |
| Starting the app | With a file or a folder, as now, and the site joins the list. With nothing: the site last opened; with none, Sites | |
| Changing sites | The open post is saved, its server stopped, the other site's started. One site at a time, one window | The smallest thing that works |
| A tile's picture | Drawn by the app from the site's theme: its ground, ink and accent, the site's name, and its newest post's title in the theme's heading font if the app has it, else the interface's. Not a picture of the page | The page is a web view; a tile is not |
| `Updated …` | `today`, `yesterday`, then the date. From the newest change under `pages/` | No count of days to work out |
| Rename a site | Writes the home page's title and `hugo.toml`'s. The folder keeps its name | |
| Remove from list | Takes the site off the list. No file is touched | The design |
| New site | Name, and Kept in: `~/Sites/<name as a folder>` unless changed. Create runs `rubric new` on it and opens it | The design |
| Unsaved writing kept at closing | When `.rubric/unsaved/` holds a file for the post that opens, the status line says `Unsaved writing kept`, one sentence, with `Open` (it replaces the writing, and the kept file is removed once that is saved) and `Discard` | Found in review: nothing told the writer the file was there |

### Sitting 4: a post's details

**Pictures.** 70, 71, and 51 for the writing's first lines.

**Files.** A new `app/src/post.rs` (the front matter and the body, apart and together; the line shift), `app/src/state.rs`, `app/src/lib.rs`, `app/src/editor.rs`, `app/src/draft.rs`, `app/src/part.rs`, `app/src/insert.rs`, `app/src/ghost.rs`, `app/src/toolbar.rs`.

1. **Find out first** the three things under "Not known" that this sitting stands on: a title field above the writing that scrolls with it and trades the caret with it (if Rune cannot, the title is edited in the Post panel only and drawn as text; say so and go on), and write each answer in the findings.
2. **`post.rs`.** Splitting a file's text into front matter and body and joining them again gives back the same bytes for every post in `testing/pages/` and `sites/app-slice/pages/`. Reading the five keys; rewriting one key's line, adding a key that is not there, removing `draft` when it is unticked. What cannot be read (Decisions) is said plainly by the function, not guessed.
3. **The line shift, in one place.** Every message to the server and every answer goes through two functions (the body's line to the file's, and back). No other module adds or takes off the front matter's lines. A diagnostic or a draft on a line of the front matter is dropped.
4. **The writing** holds the body. Undo never crosses into the front matter. Saving, the check for a post changed on disk, Reload and Overwrite work on the whole file as now.
5. **The title line and the quiet line**, as the design draws them, above the writing in the same column and scrolling with it. Typing in the title rewrites `title` and the top row follows. The quiet line shows only what the post has.
6. **The Post panel** from the quiet line or Ctrl+Shift+I: the app's own panel rows, hung under the quiet line, with Title, Date, Draft and Tags (Cover waits for sitting 6). A change is written into the front matter at once and saved as any change is. Esc closes it and gives the keys back to the writing.
7. **Posts the app cannot read** open as today (Decisions), and a test holds one of each kind.
8. The typing measure, with the title line and the shift in: p95 under 0.4 ms a letter. A new measure: opening the 20 KB post split and joined.
9. Rows for David in a new section I of `testing/TESTING.md`; the findings gain "The shell, part 2"; `CLAUDE.md`'s State.

**Tests.** `post.rs` directly: every sample post splits and joins to the same bytes; each key read; each key rewritten leaves every other byte; a key added; `draft` removed; the unreadable kinds refused. Headless with the recording client: a pick asked on the body's third line is asked of the server at that line plus the front matter's; a diagnostic for a file line comes back on the right body line and one inside the front matter is dropped; typing in the title changes the `title` line of what is sent and saved, and nothing else in the front matter; Return in the title puts the caret at the writing's start; the Draft tick adds and removes the line; a date that cannot be read is kept as typed; a post with front matter that does not parse shows it in the writing and has no title field. One ignored test with the real stub server: a pick on a line of a post with six lines of front matter places its part on that line of the page.

### Sitting 5: making and changing posts

**Pictures.** 65, 70, 72 to 76.

**Files.** `app/src/drawer.rs`, `app/src/state.rs`, `app/src/post.rs`, a new `app/src/posts.rs` (the files: make, copy, move to the trash, rename), `app/src/toolbar.rs`, and the server only if step 1 says so.

1. **Find out first** what the server and Hugo do when a page's file appears, is renamed or goes while they run: the list (`rubric/pages`), `content/`, and the page in the web view. If a page that is gone stays drawn or listed, the server takes it away when its file goes; that is this sitting's one server change, with its test.
2. **New post** (the row, Ctrl+N): Decisions. The drawer closes and the caret is in the title.
3. **The file's name follows the first title** (Decisions), with the open document closed and opened again under its new name so the server and the page follow.
4. **A post's menu**, inside the drawer: `···` on the hovered row and a right-click; under the row, or above it when it would pass the drawer's bottom. Up, Down, Return and Esc work in it; Ctrl+D and Ctrl+Delete act on the row the keys are on while the drawer is open.
5. **Rename** in the row; **Duplicate**; **Delete…** with its second step (Decisions). After each the list is asked for again.
6. **Unsaved writing kept** (Decisions).
7. Rows for David in section J; the findings; `CLAUDE.md`.

**Tests.** `posts.rs` directly, in a temp site: the names `untitled`, `untitled-2`; the name from a title with accents, marks and a clash; a copy's name and front matter; a deleted post is in `.rubric/trash/` with its bytes and gone from `pages/`. Headless: Ctrl+N makes the file, opens it and sends `didOpen` for it; leaving a titled new post renames it once and a second leaving does not; Rename changes only the `title` line; Delete… on the open post opens the newest other; Keep and Esc change nothing on disk; the menu's rectangle stays inside the drawer's for the first and the last row. One ignored test with the real stub server: a new post is in `rubric/pages`, and after Delete it is not.

### Sitting 6: Sites

**Pictures.** 78 to 88.

**Files.** A new `app/src/sites.rs`, `app/src/main.rs`, `app/src/state.rs`, `app/src/lib.rs`, `app/src/toolbar.rs`, `app/src/drawer.rs`, `app/src/post.rs` (Cover), `app/Cargo.toml` (the one feature).

1. **Find out first:** the folder chooser on this machine (what `Tx::open_folder` does on Hyprland, and what the writer sees when no portal answers: then a field to type the folder in, never a dead button); and where a site's theme colors can be read without starting its server (the generated palette files of its catalog), for the tiles.
2. **The list** (Decisions) and **starting the app** with nothing named.
3. **The screen**: from the site's name at the drawer's top and Ctrl+Shift+O. The page is put away as in writing only, the top row is the design's, Esc or `‹` goes back. Arrows move between tiles and Return opens one.
4. **Changing sites** (Decisions): no process of the site left is still running a second later, and the test says so.
5. **A site's menu**, **Rename**, **Show folder**, **Remove from list**; **a folder that is gone**.
6. **New site** and **Open folder…**, with a folder that is a site already and one that is none.
7. **Cover** in the Post panel, now that a file can be chosen.
8. Rows for David in section K; the findings; `CLAUDE.md`.

**Tests.** `sites.rs` directly: the list read, written and kept when it does not parse (it is moved aside, never deleted); a site added twice is there once; the newest change found; a folder that is gone marked. Headless: starting with nothing opens the last site, and Sites when there is none; choosing a tile saves the open post, stops its client and starts the other's; Remove from list touches no file in the site; Rename writes the two titles and nothing else. One ignored test: a site made by New site is opened, listed, and its first post drawn.

### Sitting 7: zoom and the page's widths

**Pictures.** 89 to 93 and 96.

**What is known.** The writing's size is two constants (`fonts::BODY` 17, `fonts::LINE` 29). Rune's own `Cx::zoom` scales the whole window and is not this. The page has no zoom command yet; wry 0.57.2 has `WebView::zoom(scale)`. The design's `--ground` is `#e4e3de` in Paper, `#0c0c0b` in Ink, `#e3d9c6` in Sepia and `#161a20` in Fjord.

**Decisions.**

| Decision | Choice | Why |
|---|---|---|
| The writing's steps | 80, 90, 100, 110, 125, 150, 175 and 200 percent. The size and the line's height scale together; the column's widest scales with them, so a line holds the same words | Text that reflows, as the design says |
| The page's steps | Whole, 50, 67, 75, 90, 100, 110, 125 and 150 percent | The design: the last step down is Whole |
| The page under 100 percent | The page is laid out at the pane's width and drawn smaller: the web view is the pane's width times the step, centered, on the ground color with a hairline at its edges | The design: a sheet on a ground, not a wider layout |
| Whole | The step at which the page's full height fits the pane; never over 100 percent | |
| Phone width | The web view is 390 points wide, centered on the ground, at any pane width and with the page's zoom on top. Ctrl+Shift+M goes between it and Desktop width | The design. No tablet |
| What is kept | Both zooms in `app.json`. The width is Desktop at each start | A writer's size is theirs; a phone check is a moment |
| Keys | Ctrl+- Ctrl+= Ctrl+0 for the writing, Ctrl+Alt+- Ctrl+Alt+= Ctrl+Alt+0 for the page, Ctrl+Shift+M for the width. They join the one list of window shortcuts, so they work with the pointer over the page | The design |

**Files.** `app/src/fonts.rs`, `app/src/lib.rs`, `app/src/state.rs`, `app/src/toolbar.rs`, `app/src/panel.rs` (a stepper row), `app/src/page.rs`, `app/src/theme.rs` (the ground).

1. **Find out first:** that every place a size of the writing is assumed (the panels' place, the draft lines' boxes, the pick after the caret, the title line) follows a change of size without a frame at the old one; and how the page's full height is read for Whole (a script's answer from the web view, or the relay), and what it costs.
2. **The View popover** gains its two stepper rows and the two width rows, as picture 89. A step that cannot go further is dimmed.
3. **The writing's zoom**; **the page's zoom**, **Whole**, and **Phone width**, with the ground drawn by the app around the web view. The slides between views and for the drawer still hold: no frame with a page at a wrong width, no blank frame.
4. The typing measure at 200 percent: p95 under 0.4 ms a letter.
5. Rows for David in section L; the findings; `CLAUDE.md`.

**Tests.** Each step up and down and the reset, for both, with the ends dimmed. At 125 percent the writing's column holds the same words a line as at 100. The page's bounds at 50 percent are half the pane's width, centered; at Phone width 390 points at any pane width; both together. Whole is asked again when the pane's height or the page's changes. The zooms are in `app.json` and read back at the next start. With the pointer over the page, Ctrl+Alt+= reaches the app.

### Sitting 8: Settings, a site's settings and the drawer's foot

**Pictures.** 103 to 110, and 65 for the foot.

**What is known.** The app's look is kept in `app.json` and changed today from a panel on Ctrl+, and Ctrl+T (`look.rs`). The server knows the drafting tools and the writer's choice (`rubric/harnesses`, `rubric/drafter`, `rubric/setDrafter`). The Jev key reaches the server today only as `TYPESAFE_API_KEY` in its environment, which Bun loads from the repo's `.env`; no session reads, prints or commits that file. `hugo.toml` holds a site's `title` and `baseURL`.

**Decisions.**

| Decision | Choice | Why |
|---|---|---|
| Where Settings is drawn | A window of its own if Rune opens a second one that takes keys and closes alone; otherwise a screen in the app's window with the page put away, as Sites is | The design asks for a window; nothing is promised before Rune is read |
| Ctrl+, and Ctrl+T | Ctrl+, opens Settings. Ctrl+T keeps the quick list of app themes | The design gives Ctrl+, to Settings |
| App theme | System (follows the system's light or dark), Paper, Ink, Sepia, Fjord: the looks the app has, applied as the row is chosen | The design |
| Markdown | Styled, as now, or Plain: every line at the writing's size and weight with its marks in ink | The design's Plain |
| Drafting tool, model, effort | The server's lists and the writer's default, read and set through the requests it has. The model is a list that follows the tool and fits any name | The design's last round |
| Where the Jev key is kept | `$XDG_CONFIG_HOME/rubric/jev.key`, readable by its owner only (mode 600), written by the app alone. The server uses `TYPESAFE_API_KEY` from its environment when it is set, as now, and this file otherwise, read again when it changes | The app needs a key of its own once it is not run from the repo |
| What Settings shows of the key | From the app's file: its first four and last four characters, with Show, Change… and Remove… (Keep first; the file is deleted). When the key comes from the environment: `Set outside the app`, and Change… alone, which writes the app's file. The app never opens `.env` | The design; the rule on `.env` |
| A key's check | None in the app. A key that fails shows as the existing `No Jev key` or the server's own error when a line is next asked | No call to Jev that the writer did not ask for |
| New sites in | The folder New site starts from, kept in `app.json`, `~/Sites` at first | The design |
| A site's settings | A screen like Sites, from the drawer's foot: Name (the home page's title and `hugo.toml`'s, as Rename a site) and Address (`hugo.toml`'s `baseURL`, typed without `https://` and written with it and a closing `/`). Only those two lines of `hugo.toml` are rewritten | The design |
| Publishes to | Not drawn | It leads nowhere until where a site publishes is decided |
| The drawer's foot | A hairline and one row, `Site settings`. Theme, Parts and Publish are not drawn | No row before it does something |

**Files.** A new `app/src/settings.rs`, `app/src/look.rs`, `app/src/markdown.rs`, `app/src/drawer.rs`, `app/src/sites.rs`, `app/src/main.rs`, `app/src/lsp.rs`; `src/jev.ts` and its test.

1. **Find out first:** whether Rune opens a second window (Decisions), and what the server sends when the key is missing or refused, so nothing new is invented for it.
2. **Settings**, each row working as it is drawn: App theme, Markdown, the drafter's three, the Jev key, New sites in.
3. **The key's file** and the server reading it (Decisions). No test and no check on Xvfb calls Jev: the stub only. A test proves the file's mode, that Remove deletes it, and that the server prefers its environment.
4. **A site's settings** and **the drawer's foot**.
5. Rows for David in section M, with the two that need a real key marked as his alone (a key typed in Settings, then a line asked); the findings; `CLAUDE.md`.

**Tests.** Each setting changed is in `app.json` and read back at the next start. Plain draws no heading sizes and Styled does. The drafter chosen is sent with `rubric/setDrafter` and a model list follows the tool. The key's file: written at mode 600, shown as eight characters, deleted by Remove, never created by Show. Bun: `src/jev.ts` takes the environment's key over the file's, the file's when there is none, and neither gives the existing no-key answer. A site's Name and Address rewrite their two lines of `hugo.toml` and leave every other byte. The foot's row opens the screen and Esc returns to the post.

### Decisions the build made (part 2)

One line each: what was chosen, and why the plan did not settle it.

- When a managed post has none of date, draft, tags, or cover (such as a page with only `title:` or a file with no front matter yet), the quiet line shows `Post details` in `ink3` so the writer still has a visible click target to open the Post panel; the moment any fact is present, only those facts are shown in `ink2`.
- All LSP line shifting is centralized at `state::notify`/`state::request` and `state::incoming` through `post::to_file_line` and `post::to_body_line`, recording each in-flight request's front-matter line offset in `State::req_shift` so adding or removing a front-matter line (such as `draft: true`) mid-flight still maps the response to the right body line; `state::clean` checks equality via zero-allocation `post::Post::matches_full`.
- `post::split` also classifies Hugo TOML front matter (`+++`) and duplicate managed keys as `Post::Raw` (alongside unclosed `---`, malformed YAML, block scalars, and multi-line lists for managed keys) so the app never prepends YAML front matter over an existing TOML header or guesses which duplicate key to edit.
- Rewriting `title:` preserves double quotes when the existing `title:` line was double-quoted or when YAML syntax requires quoting (including empty `title: ""`), and writes plain scalars otherwise; `Date` accepts `YYYY-MM-DD`, `12 June 2026`, `12 Jun 2026`, and `June 12, 2026` into canonical `YYYY-MM-DD`, removes `date:`/`tags:` when cleared, and keeps unparseable dates as written.
- `state::editor_laid_out` and `"post-quiet"`'s `on_layout_tx` call `Tx::live_only()` when no draft marks or panels depend on their rects, avoiding redundant view rebuilds on edits, scrolling, and focus gain.
- On the server, `Workspace::close` removes `content/<rel>` (and both `close` and `fromDisk` clear `#written.delete(target)`) when a deleted or renamed page is no longer on disk, so deleting/renaming an open post never leaves stale content in `content/` or skips recreating a later file with the same name (`untitled.md`); `parsePageMeta` returns `"Untitled"` (with `fromContent: false`) when parsed YAML front matter has an explicit empty `title: ""`; and `runSite` (`src/server/site-process.ts`) passes `--buildDrafts` to `hugo server` so new posts, duplicates, and `draft: true` posts render live in the preview while `rubric build` continues to exclude drafts from `public/`.
- A post's menu and its Delete confirmation step reuse `State::panels` (`drawer::POST_MENU`, `drawer::POST_DELETE`, width `284` pt inset `8` pt inside the 300-point drawer), anchored from each row's laid-out rectangle (flipped upward when opening below would cross the drawer's bottom), with `Chord::bare(Key::Escape)` rendering the `Esc` keycap on `Keep`; `look::keys_home` and `look::follow` leave focus out of `"editor"` while `s.drawer.open` is true.
- In-place Rename stores its `TextEdit` directly on `Drawer::rename_edit` alongside `renaming_uri: Option<String>` so `on_edit` never panics on stale input events; `+ New post` (`Ctrl+N`) switches from page-only view to both panes if `s.split <= 0.0` so the focused title field is visible; deleting the open post keeps the drawer open while opening the newest other post (or Home) and requesting fresh `rubric/pages`.
- `Unsaved writing kept` sits right below `Post changed on disk` in `draft::line` (also claiming the 34-point foot strip in page-only view) with click-only `Open` and `Discard` actions; `Open` records `State::unsaved_remove_on_save` and removes the rescued file from `.rubric/unsaved/` only after `write_to_disk` succeeds.
- On Linux, `Tx::open_folder` / `Tx::open_file` (Rune `native-file-dialog` feature) talk to `org.freedesktop.portal.FileChooser`; whenever no portal answers (`Err(_)`), every chooser button (`Open folder…`, `Find folder…`, New site's `Change…`, and Post panel's `Cover` `Change…`) falls back to an inline text field so no button is ever dead.
- Sites tiles read each site's active theme from `rubric.md` (`::: theme <name>`) or `hugo.toml` (`[params.rubric] theme`), resolve its `palette` and `pairing` in `<catalog>/themes.yaml`, and parse `--paper`, `--ink`, and `--accent` from `<catalog>/assets/css/palettes/<palette>.css` directly on disk without starting a server; tile updates use the newest `.md` mtime under `pages/`.
- Switching sites bumps `State::site_gen` (dropping late callbacks from the previous server), resets `page_url`/`page_path` and sends `PageCmd::Load("about:blank")`, stops the previous site's server + Hugo process via `bun src/cli.ts stop <old_site>` on a worker thread before starting the new `Client`, and `page.rs` retries loopback `http://127.0.0.1:` loads for up to ~3.2 s on `load-failed` so switching to a freshly started Hugo never stalls on `Connection refused`.
- Entering or leaving the Sites screen calls `Tx::instant()` with a distinct `"sites-window"` root (`Transition::none()`) and parks the native web view off-window immediately in both `sites::open` and `state::page_attached` (preventing crossfade overlap and any stray child web view rectangle when launching onto an empty Sites screen).
- Choosing a `Cover` image inside `<site>/static/` strips `<site>/static` to a site-relative `/...` URL; choosing an image outside `<site>/static/` copies it into `<site>/static/images/<unique-name>` and writes `/images/<unique-name>` into `cover:`.
- `catalogs/universal/layouts/page.html` automatically draws `parts/cover.html` right after `before-title` whenever `cover` is neither already placed in `rubric.md` nor listed in `hide:` (matching `post-meta` and `tags`), and `runSite` (`src/server/site-process.ts`) ensures `<site>/static/` exists before starting `hugo server` so Hugo always watches `static/` for newly added cover images; `running(root)` also requires `s.socket === socketPath(root)` and `runSite` stops any still-running server from an earlier path after a site folder is moved.
- Clicking anywhere in the empty writing area below the text (`"writing-body"` in `app/src/lib.rs`, inset by `toolbar::EDGE` to keep the 4-pt left window-resize strip working) places the caret at the end of `s.edit` and focuses `"editor"`.
- Widened the View popover from `240` to `252` pt (`toolbar::VIEW_WIDTH`) so `Ctrl+Alt+0` fits cleanly beside the Page stepper while `44 + 252 = 296 <= 300` keeps the page-only yielded column (`LEFT_COVER = 300.0`) unchanged.
- `Row::Step` handles `−`/`+`/reset clicks and `Left`/`Right`/`Return` inside View without closing it, and the View popover container and disabled `−`/`+` buttons swallow presses (`preserve_focus_on_press(true)`) so clicking a dimmed end never falls through to `panel-scrim`; `Key::Plus` is accepted alongside `Key::Equals` for zoom-in shortcuts.
- Writing zoom synchronizes `s.editor_rect`, `s.quiet_rect`, and `s.draft_boxes` in the same frame via a keyed 0×0 `El::on_mount` hook (`writing-zoom-{pct}`) inside Rune's `deliver_mounts` pass (after layout, before paint), and captures the caret's pre-zoom screen Y so `tx.scroll_to_y("writing", ...)` keeps the caret anchored at the same spot on screen across zoom changes (or centered if it was off-screen).
- Reworked Page zoom (after David's Section L feedback on `long.md`): dropped vertical `Whole` (which collapsed long posts to an unreadable sliver) in favor of a real `1200`-point Desktop canvas (`toolbar::DESKTOP_WIDTH`, above every skin breakpoint including `72rem` sidenotes) with steps `50%`, `Fit`, `100%`, `125%`, `150%` (`50%` is WebKitGTK's undistorted floor above WebCore's compiled-in 9 px `minimumLogicalFontSize`). At `100%`/`125%`/`150%`, Desktop fills the pane crisply while writing; `Fit` scales the full `1200`-point desktop layout to fit the pane (`SHEET_PAD = 16.0` pt) on `--ground` (`~55%` in a split pane, `100%` in Page-only); `50%` pulls back to a `600`-point desktop sheet; Phone width (`390` pt) scales as a centered sheet across all steps without reflowing. `ViewSlide` holds `final_zoom` so shrinking slides (`Fit` from Page-only to Both panes) defer `PageCmd::Zoom` until rest alongside the single shrinking `PageCmd::Bounds`.
- Added `"ground"` to all four bundled themes (`#e4e3de` Paper, `#0c0c0b` Ink, `#e3d9c6` Sepia, `#161a20` Fjord) with an automatic `bg`/`ink` blend fallback for any custom theme file that omits `"ground"`, and gave `"page-frame"` `Transition::none()` so its 1-pt hairlines disappear cleanly on frame 0 of any view or drawer slide instead of fading out across the ground.
- Settings is a second Rune window (`App::window`, 540×604 points, made `.windowless()` so nothing is created until the first `Ctrl+,`). Esc, `Ctrl+W` or its close button hide it alone, closing the main window ends both, and the window grows to fit an open confirmation or field and shrinks back after.
- The main window pushes a `settings::Snapshot` to Settings when it opens and on every change while it is visible. Settings sends choices back through callbacks on the same event loop, so `rubric/setDrafter` is sent from one place (`state.rs`) whichever window made the change. `app.json` has one writer, `theme::edit_app_json`, which the theme, the zooms, Markdown, the drafter and New sites in all go through (sitting 9; before it, three functions each read and rewrote the file).
- `System` is a fifth theme row saved as `"theme": "system"`, following `Cx::system_dark()` (the XDG portal's `color-scheme` on Linux). The quick list on `Ctrl+T` keeps its Light/Dark mode and named themes as before.
- Choosing a drafting tool asks the server for that tool's models (`rubric/drafter` with `harness`). It applies the server's `suggested` model, or the first listed, through `rubric/setDrafter`, so a tool is never chosen with no model. The list scrolls to the chosen model whenever it or the list changes.
- `jev.key` is written whole through a mode-600 temp file and a rename, with a trailing newline, and is read trimmed. Settings shows `Set outside the app` only when the app's own environment has `TYPESAFE_API_KEY`. The server reads the file again for every request, so a key typed in Settings works at the next line asked, with no restart.
- A `jev-error` diagnostic on the caret's line takes the status line ahead of draft states: `No Jev key` · `Parts not suggested` with `Settings` (`Ctrl+,`) when the server says no key is set, otherwise `Could not reach Jev` with the server's own detail and no action.
- Address is written as `https://<host>/`: a typed `http://` or `https://` is dropped and any trailing `/` added, and an empty Address writes `/`. Name rewrites `hugo.toml`'s `title` and the home page's `title:` (the open document too, when the home page is open). Nothing is written until Save (David, 2026-11-28). `Cancel` and `Save` appear under the rows once either differs from disk. Save or Return writes both lines at once, and Cancel puts the rows back. Esc with edits does what Cancel does, then leaves on a second press. `‹`, switching screens or closing the app drop unsaved edits without asking.
- New sites in falls back to an inline path field when no folder portal answers, as the other choosers do. A typed `~` is expanded, and the folder is not created until a site is made in it.
- Sitting 9: `rubric/leave` stops at once only a process an editor started (`--background`, which has an idle wait); one started with `rubric` in a terminal stays until stopped.
- Sitting 9: a connection whose stream ends before its messages are handled leaves on its `exit` or after 100 ms, so a `rubric/leave` sent just before the app closes the bridge is seen. Under parallel tests the socket's `end` came first and the old site's process stayed.
- Sitting 9: a folder named in `serve.json` is gone when no `rubric.md` is there: a moved folder's old process had already written `content/` and `.rubric/` back at the old path.
- Sitting 9: a client arriving for a site already left says `rubric/leave` only when the app is not back on that site (`state::client_arrived`), whose newer client may be connected.
- Sitting 9: a post's first rescue is `.rubric/unsaved/<path>.md` and later ones `<path>.md.rescues/2.md`, `3.md` (not the plan's `coast-2.md`, which can be another post's rescue: the app names posts `x-copy-2` and `untitled-2`); the highest is offered, Discard removes that one, and deleting the post moves them all to the trash as `<name>-unsaved.md`. Closing the window reads a date still held in the Date field.
- Sitting 9: deleting the open post saves it first only when it has unsaved writing, a failed save or a change on disk, so a clean post's file is moved as it is.
- Sitting 9: the Date field holds what is typed in `State::date_typed`; Return reads it, and leaving reads it from `look::sync_field` (another row) and `look::close_panels` (Esc, a click elsewhere). A date read on leaving stays in the field as typed; only Return rewrites the field as `12 June 2026`.
- Sitting 9: while no page is open, the writing and the title are `.disabled(true)` (Rune: no focus, no keys) and `s.post` is `Post::Raw`, so no title field draws. `Retry` on `Site not started` starts the server through the same hook a switch uses, with a new `site_gen`.
- Sitting 9: Site settings works out `hugo.toml` first and writes nothing when it refuses. With the home page open, the name is set in memory and the whole text saved and sent; a home page not open is rewritten on disk as before (`sites::rename_home_on_disk`). The Sites screen's tile Rename still rewrites the home page on disk.
- Sitting 9: `rewrite_hugo_top_string` keeps a trailing `# comment` and refuses a quoted key, a `"""` or `'''` value, or a quote that does not close on its line; the reason is the sentence under `Site settings not saved`.
- Sitting 9: Duplicate drops `slug`, `url` and `aliases` with their indented or `- ` lines. Whether a post opens raw is read from its file (or `s.post` when open) as its menu opens; `posts::duplicate` refuses one, so `Ctrl+D` does too.
- Sitting 9: `libc = "0.2"` is in `app/Cargo.toml` for `localtime_r`; it was already in the lock through Rune, so no crate was added.
- Sitting 9: every typed folder goes through `sites::typed_folder` (New site's path, the manual folder field, Settings' New sites in); a refused one stays in its field with `Start the folder with / or ~/.` under it, and a `newSitesIn` in `app.json` that is not absolute is ignored.
- Sitting 9: `sites::save_list` reads the file first and refuses when it cannot read it or it does not parse (one that could not be moved aside).
- Sitting 9: `Remove from list` on the open site is remembered in `Sites::removed_open` until a site is chosen again.
- Sitting 9: `sites::grid_cols(width)` gives the grid's columns to both the layout and Up/Down; Up and Down stop at the grid's edges.
- Sitting 9: `rubric/jevKey` is asked when Settings opens and after `Save key` or `Remove key` (`SettingsState::on_key_changed`); with no answer (no server), Settings goes by the app's own environment. Answers Settings waits on are dropped when the site changes.
- Sitting 9: the key's field is `.secure().revealed(key_revealed)` with `Show`/`Hide` in its row. A secure field takes keys and paste but no input-method composition (Rune).
- Sitting 9: `app.json` that does not parse is moved aside as `app.json.corrupt` (then `-2`, `-3`); one that cannot be read is not written.
- Sitting 9: the drawer's open-post bar is gone; the row's text keeps the 10-point inset the bar and its gap gave it.
- Sitting 9: a click in the writing's margin is a background press: `Tx::press_point`, then `tx.text_line` of the last byte decides "below the last line" and `tx.text_offset_at` places the caret, both read after the handler in the same frame.
- Sitting 9: `baseof.html` adds `cover` to `$framed` for a page (`.Kind == "page"`) with `cover:` set, no cover in the frame and none hidden; `page.html` draws the fallback on the same condition.
- Sitting 9: the real-Hugo cover test is `a_cover_image_added_while_hugo_runs_is_served_and_drawn_on_the_page` in `app/tests/server.rs` (ignored); `bun test` keeps a stand-in check that `static/` exists before Hugo starts.

## Part 2: the review (2026-11-28) and sitting 9

The planning session read `main..shell-2` (`9b72117` to `39a16d6`) against the plan above, with three independent readers, and reran everything. `cargo test` 258 pass; `bun test` 336 pass in about 43 s (over the 30 s rule); the typecheck is clean; every typing p95 is under 0.4 ms. `cargo test -- --ignored` has one failure, and the Sites ignored test leaves its second site's process running. The build follows the plan; what follows is what must change before `shell-2` is merged. One sitting, built by an Opus session on `shell-2`, under "Rules for every sitting" and Part 2's changes to them. It may change, beside `app/`: `src/server/site-process.ts`, `src/server/main.ts` or wherever a request is answered, `src/jev.ts`, `src/cli.ts`, `catalogs/universal/layouts/baseof.html` and `page.html`, and their tests.

Every step has a test that fails without it. Line numbers are HEAD's (`39a16d6`).

### Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| The date | The Date field writes `date:` only when what is typed can be read, and only on Return or on leaving the field, never a keystroke at a time. Text that cannot be read stays in the field, drawn in the failed color, and the front matter keeps the date it had. It reads what it read before and also `6/12/2026` and `06/12/2026` as month, day, year. This replaces "kept as written if it cannot be read" | Hugo refuses a page whose date it cannot read (David's I13). A date picker is a question for the designer, not this sitting |
| A date's time of day | When what is typed is the same day as the date already there, the line is not rewritten | `2026-06-12T08:30:00+01:00` lost its time when Return was pressed on the unchanged field |
| A new post's date | The writer's own day, not UTC's | In an American evening a new post was dated tomorrow |
| Changing sites when another editor uses the old one | The app tells the server it is leaving (`rubric/leave`, a notification). When the last editor of a site has left this way, the site's process stops at once; when another editor is still connected, it goes on. The app no longer runs `rubric stop` on a site it leaves | One process a site is shared with Neovim. `rubric stop` took its language server away |
| A site folder that was copied | `runSite` stops the process named in the folder's `serve.json` only when that process's own folder (`root` in `serve.json`) is gone | A copy of a running site killed the original's server |
| A site that does not start | The status line says `Site not started` with `Retry`. Until a site's first page is open the writing takes no keys | Writing typed while a site starts was never saved |
| Which Jev key is in use | The server says where its key comes from (`rubric/jevKey` answers `{ "source": "environment" \| "file" \| "none" }`, never the key). Settings shows `Set outside the app` whenever the answer is `environment`, whatever its own file holds. The order stays: the environment (which for a server run from the repo includes `.env`) before the file | The app cannot see the server's environment, and a key typed in Settings was shown as in use when it was not |
| A file the app cannot edit safely | `hugo.toml` that cannot be read, a quoted key (`"title" =`), or a value over several lines: nothing is written and the screen says `Site settings not saved` with one sentence. A post that starts with a byte order mark opens raw | Never guess at a file |
| Duplicate | The copy drops `slug`, `url` and `aliases`. A post that opened raw has no Duplicate row | Two pages had one address; a raw copy was not a draft |
| The open post in the drawer | Its title at weight 600 and nothing else: the 2-point accent bar is gone | David's J note |
| A click in the writing's margins | Places the caret where a click on that line's text would (`Tx::text_offset_at`), and at the end only below the last line | It sent the caret to the end of a long post |

### Sitting 9: the review's fixes

**Files.** `app/src/posts.rs`, `post.rs`, `state.rs`, `main.rs`, `sites.rs`, `settings.rs`, `drawer.rs`, `lib.rs`, `panel.rs`, `app/tests/headless.rs`, `app/tests/server.rs`; the server files named above; `test/site-process.test.ts`, `test/jev.test.ts`; `testing/TESTING.md`; `docs/app-slice-findings.md`; this file; `CLAUDE.md`.

1. **The fixture, first.** `443a66f` committed a hand test's leftovers. Put back from `main`: `sites/app-slice/hugo.toml` and `sites/app-slice/pages/posts/long.md` (`git checkout main -- <both>`), and take `sites/app-slice/parts/` out of git and off disk (`git rm -r`). `cargo test -- --ignored` then passes 8 of 8; if it does not, stop and say so. In `app/tests/server.rs`, `a_new_site_opens_its_first_post_joins_sites_list_and_switching_stops_old_site_process` ends with the second site's process stopped and checked gone.
2. **Writing that could be lost.**
   - `posts::delete_post` (`posts.rs:447`): when the post is the open one, `state::save` first; a save that fails or meets a change on disk deletes nothing and flashes `Post not deleted`. Its file in `.rubric/unsaved/` goes to the trash with it.
   - `state::save` (`state.rs:1873`) returns true without writing while `waiting_for_page`. Keep that, and make the state unreachable with text: while `waiting_for_page` the writing and the title take no keys and no click focuses them, and `s.post` is reset when a site is left. `main.rs:107` (`Err(e) => eprintln!`) sets the `Site not started` status with `Retry`, which starts the server again.
   - `settings::save_site_settings` (`settings.rs:357` to `404`): with the home page open, `state::save` first (refusing as above), then the name is set in memory and the whole in-memory text saved; never the file rewritten from disk under an open document. `hugo.toml` is read once, both lines changed in one string, and written once, and not at all when neither differs.
   - `hugo.toml` read with `unwrap_or_default()` (`sites.rs:494`, `settings.rs:259`): only a missing file is empty; any other error is returned and nothing is written. `sites::rewrite_hugo_top_string` (`sites.rs:411`) keeps a line's trailing `# comment` and refuses a quoted key or a value over several lines (Decisions).
   - `state::shut` (`state.rs:1725`) writes rescued writing over an earlier rescue of the same post: the second gets a name of its own (`coast-2.md`), and the status line offers the newest.
   - `post::split` (`post.rs:361`): text starting with U+FEFF is `Post::Raw`. Direct tests of split and join for CRLF, no final newline, front matter only, an empty body, and `---` inside the body.
3. **The date** (Decisions): `post::set_date` (`post.rs:263`), `post::parse_date` (`post.rs:808`), the field's `on_input_change` (`lib.rs:511`), `posts::today_iso` (`posts.rs:31`; the local day through `libc::localtime_r`, no new crate). The test at `headless.rs:3552` asserts the broken date is written: it now asserts the front matter is unchanged and the field keeps the text.
4. **Sites.**
   - `rubric/leave` and the copied folder (Decisions): `src/server/site-process.ts` (`server.clients()` at line 262 is the count; the kill at lines 182 to 190), `sites::stop_site_process` (`sites.rs:800`) removed with its callers in `main.rs:86` and `sites.rs`. A quick A, B, C switch leaves no process of B: the client that arrives for a site already left sends `rubric/leave` before it is stopped.
   - `test/site-process.test.ts:326` runs real Hugo and may download it. It becomes a test with the stand-in (`static/` exists before Hugo is started), and the real-Hugo part moves to `app/tests/server.rs` as an ignored test. `bun test` is back under 30 s; say the time.
   - `app/tests/server.rs:665`: the clock starts at the switch, and Hugo's pid is checked gone as well as the site's.
   - A typed folder that is not absolute after `~` is refused in the field (`sites.rs:163`, `810`, `1124`). `sites::load_list` (`sites.rs:209`): a file that cannot be read or moved aside is never written over. `Remove from list` on the open site stays removed (`sites.rs:844` puts it back). Up and Down move by the grid's columns (`sites.rs:1394`, `1559`). `sites::show_folder` (`sites.rs:796`) waits for its child on a thread.
5. **The cover.** `catalogs/universal/layouts/baseof.html:29`: a page that draws the fallback cover loads `css/parts/cover.css` (add `cover` to `$framed` under the same condition `page.html` uses). The fallback reads `cover` only, not `image`, and is not drawn where the frame already places a cover. Check the picture on Xvfb in Paper and one skin beside a framed cover: same crop and width.
6. **The click in the margins** (Decisions): `"writing-body"` in `lib.rs:736` uses `on_background_press_tx`, so the column is not a button.
7. **Settings.**
   - `rubric/jevKey` (Decisions) in the server beside `resolveJevKey` (`src/jev.ts`), asked when Settings opens and after a key is saved or removed; `settings.rs:1332` and `1358` draw from the answer. The key's field is `.secure()` until Show.
   - `app.json`: a file that does not parse is moved aside as `sites.json` is, not replaced (`settings.rs:105`, `theme::save`, `save_zooms`). The requests Settings is waiting on are dropped when the site changes (`sites.rs:933`).
   - `format_base_url` (`settings.rs:234`) drops a scheme in any case.
8. **The drawer** (Decisions): `drawer.rs:839`, the bar and its key removed.
9. **Zoom.** `writing_zoom_keeps_caret_anchored_in_view_on_a_long_post` (`headless.rs:4368`) is driven with `rt.key` on Ctrl+= and Ctrl+- with the writing focused, and checks the caret's place after one frame. If it fails, that is David's L note found: fix it. If it passes, say so and leave the code. The stepper test (`headless.rs:4267`) covers all four ends.
10. **Tests that assert wording** assert state instead: `headless.rs:3916`, `4156`, `4788`, `4842`, `5114`, the drawer foot's text checks, and the `format_updated` and `Folder missing` asserts in `sites.rs`. `headless.rs:4805` (Show never creates the file) is made able to fail.
11. **The record.** In "Decisions the build made (part 2)": the line on `app.json` "written in one place" says what is true; one line each for what this sitting chose. In the findings, Sitting 7's "Found out first" no longer describes Whole's height measure as built, and a "Sitting 9" section has the numbers and what no one saw. `docs/local-decision-model.md` and `.pathlight/` in `.gitignore` are David's and stay.
12. Rows for David in a new section N of `testing/TESTING.md`: the date (three that are read, two that are not, a partly typed one), a new post's date, delete after typing, a site that does not start, a switch with Neovim on the old site, a copied site, the cover beside a framed one, a click in the margin of a long post, the key's row with a key in the environment, Site settings with the home page open, the drawer's open post, and Ctrl+= with the caret mid-post.

**Not in this sitting.** The page's view and zoom (its own slice, David's L notes); where Settings and a site's settings are reached from, and a draft's mark on the page (questions for the designer, David's I and M notes); `renameat2` for the name checks; the `catalogs/blog` and `catalogs/slice` covers.

**Stop and report** when a step cannot be done as written, when a test passes without the fix it is for, or when `rubric/leave` cannot be made to stop Hugo within a second.

## The third round: the brief, as sent (2026-11-28)

From David's notes on sections I to M of `testing/TESTING.md`, after part 2 was built. Sitting 9 does not wait for it.

Change the screens below in RubricWindow, list new ones in the Overview under the group "Shell", and extend the Menus table with any new keys (Mac and Linux). Keep every token, font, spacing and motion rule. Reuse the panel rows for any menu. Design states, not single frames.

Across the whole app, for this round and every screen already drawn:

- **An icon where an icon says it.** Wherever what a control does can be read from an icon, it is an icon, with no word beside it. Go through every screen and say which words go.
- **Fewer words everywhere.** Every label, row, title and sentence is cut to the least that is understood. A word that repeats what the screen already shows goes.
- **Tips carry the keys.** A control's key is in its tip, beside its name, not printed in the row or the bar. Say where a key still has to be seen without hovering (a menu's rows), and why.

1. **The page's view.** Zooming out is pulling back from the page, as Figma or Mural do, not shrinking its type: the page keeps its real layout and the writer sees more of it, on the ground. Design the steps or the continuous zoom, what Fit is and whether it is where the page starts, the phone's width beside the desktop's, and how the pointer and the keys move it. What the writer sees in the app must be what the browser shows at that width. States: at 100, pulled back, a long post, a short one, phone, in both panes and in page only.
2. **Settings, reached by a button.** A button for Settings somewhere it makes sense, seen without knowing a key; Ctrl+, stays. Say where, in both windows (Mac and Linux), and when the drawer is closed.
3. **A site's settings.** Not a lone row at the drawer's foot. Draw the whole foot as it will be once Theme, Parts and Publish exist, and where a site's name and address are set from: the foot, the site's name at the drawer's top, or its tile's menu in Sites. Name and address are a form with Save and Cancel; nothing is written while typing.
4. **A post's date.** The writer must not need to know a format. A picker, or a field that reads what is typed (`12 June`, `6/12/2026`), or both. States: empty, a date, text that cannot be read, a date in another year.
5. **Draft.** The rendered page says a post is a draft, more than the quiet line under the title does. Draw it on the page in the app (it is never on the published site), and in the drawer's row.
6. **The drawer's open post.** No bar or hairline beside it. Another way to mark the open one, apart from the keys' row.
7. **A control at its end.** A stepper's `+` at the last step reads as there and unavailable, not as gone.
8. **The Draft row.** The row that starts a draft names what drafts it (`Draft (the stub)` in the test build, the model's name otherwise). Say what the row shows, in the fewest words, and where the tool, model and effort are seen when wanted.

Rules: text states the action or the fact, never addresses the writer; a warning is a title, one sentence and one fix that starts with a verb; no number the writer does not act on; very few animations, nothing loops, no glow, only the motion table's movements unless another is argued for; not a code editor; every screen in Paper, and the page's view, the drawer and Settings in Ink too. Not in the round: Parts, the theme picker and builder, and what Publish does once pressed. At the end, the decisions David might overrule and what could not be settled.

## Part 3: the third round, reviewed (2026-11-28), and sittings 10 and 11

The designer answered the brief above in three passes; the last is version `1795916113-289d` of the artifact, pulled into `reference/rubric-design/` (pictures of the drawer and Settings in `shots-round3c/` and `shots-round3d/`). It passes. Part 2 with sitting 9 is on `main` (PR #18) after David's rows in section N. Two sittings, built by an Opus session on branch `shell-3`, under "Rules for every sitting" and Part 2's changes to them. The page's view (pulling back) is its own slice after these and is not planned here.

The rule both sittings serve, David's, and a failed review when broken: **an icon where an icon says it, the fewest words, keys in tips, never in rows outside a menu, and never capitals.** The Overview's table "Words that went" is the list; where this plan and that table differ, this plan holds.

### What is known, checked 2026-11-28

- `drawer.rs:684` to `727` draws the header as the site's name, the word `Sites` and its key, then a `New post` row with its key; `drawer.rs:760` draws the foot as one row, `Site settings`. `post_sub` already gives `12 June · Draft`, and the open post is weight alone.
- Tips exist only in the toolbar (`.help(…)` with `.help_side(…)`, seven uses in `toolbar.rs`). Whether a tip can be drawn in the drawer, a panel or the status line without leaving the app's own window is not known.
- Settings is a second Rune window (`main.rs:181`: borderless on Linux, not resizable, `min_size` only). It changes height for the key's Remove step (`settings.rs:23`, `25`, `1054`). On David's Hyprland it opened tiled at the top left. Rune's `WindowOptions` at the pin has `position`, `min_size` and `max_size`, and no window type or parent.
- The server's stand-in names itself `the stub` (`src/server/main.ts:160`); the app ran the stand-in unless started with `--live` (since 2026-11-30 the real server unless `--stub` or `RUBRIC_STUB=1`: [app-real.md](app-real.md)). A real drafter's short name is its model and effort (`brief` in `src/server/harness.ts`).
- The drafting tools are a fixed pair (`HARNESSES` in `src/server/harness.ts:15`), and Settings draws them as two segments (`settings.rs:1280`). The Draft menu's drafter panel already lists them as rows.
- There is no Theme screen and no Parts screen in the app, and the page draws nothing for a draft.

### Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| The drawer's top | The site's name alone, and at the right the Sites icon (the design's stacked squares). The name opens the site's form; the icon opens Sites. No word, no key | David: "just have the title of the site" |
| New post | A `+` at the right of the `Posts` heading. The row is gone | The drawer is already open |
| The drawer's foot | One icon, the gear, at the right, opening Settings. The design's Theme and Parts icons are not drawn until those screens exist | No control that does nothing |
| A site's name and address | A form inside the drawer under the name: Name, Address, Cancel, Save, with sitting 9's rules for what is written. The full-window screen and its `‹` are removed. The design's `Publishes to` row is not built | It is empty until Publish is decided |
| `Changed` under a post | Not built | It means nothing until Publish exists |
| Settings, found without a key | The drawer's gear, and on Linux a gear in the toolbar left of the close button. `Ctrl+,` stays | The design |
| Settings on a tiling desktop | The window has one size for every state (the Remove step fits inside it), `max_size` equal to `min_size`, and `position` centered over the main window when it opens | A window that cannot change size is floated by Hyprland and its like; Rune offers no dialog type. Not seen working: see step 5 |
| The drafting tool in Settings | A list, drawn as the Model list is, one row for each tool the server names, the chosen one checked, one not installed dimmed. The label is `Tool`. A tool's shown name comes from the server | David will add Codex, Antigravity and others; two segments do not hold five. A new tool must need no change in the app |
| The Draft row | `Draft` and, quiet at its right, the model's name alone (`Opus`); the row's tip has tool, model and effort (`Claude Code · Opus · low`). The same for Reroll, Draft variant and Draft new part. The bordered chip is gone | The design |
| The stand-in's name | `Test`, in the row and the tip | `the stub` says nothing to a reader |
| Rename | The title only; the folder keeps its name | David, K13: an address that changes breaks links |
| Keys | Printed only in a menu's rows and beside ghost text and a fix (`Tab`). Everywhere else in the control's tip, after its name | The design's "Icons, words, keys" |

### Sitting 10: fewer words

**Files.** `app/src/drawer.rs`, `toolbar.rs`, `settings.rs`, `main.rs`, `panel.rs`, `draft.rs`, `part.rs`, `insert.rs`, `sites.rs`, `lib.rs`, `state.rs`, `look.rs`, `app/tests/headless.rs`, `app/tests/server.rs`; `src/server/main.ts`, `src/server/harness.ts` and their tests; `testing/TESTING.md`; `docs/app-slice-findings.md`; this file; `CLAUDE.md`.

1. **Tips, found out first.** Draw a tip (name, then key) on a control in the drawer, in a panel and in the status line, on Xvfb. If `.help` works outside the toolbar and stays inside the window and off the page, use it; if not, one small tip element drawn by the app, used everywhere below. Say which in the findings. Every icon this sitting adds has a tip and an accessible name, and a test finds each by that name.
2. **The drawer** (Decisions). The header, the `+` beside `Posts` (tip `New post`, `Ctrl+N`), the gear foot. `FOOT_HEIGHT` and the keyboard order follow: Up from the first row reaches the header, Tab reaches the gear. `No posts` stays.
3. **The site's form.** `settings::open_site_settings` and its screen become a form in the drawer (the design's card "Site name and address"): opened by the name, closed by Cancel, Esc or Save; Save is unavailable until something differs; `save_site_settings` is called unchanged. A refused save shows its one sentence in the form. The rows under it stay where they are (the form covers, it does not push).
4. **The toolbar.** On Linux the gear, left of close, with its tip. The `‹ site` button shown from Sites loses its printed `Esc`.
5. **Settings.** One size, fixed hints and the centered place (Decisions). The Tool list. The key's Show, Change and Remove and the folder's Change are icons (eye, pencil, bin, folder) with tips; `Drafting tool` reads `Tool` and `New sites in` reads `New sites`; the sentence under a missing key goes. David's row for this step is the only proof of floating: he opens Settings on Hyprland and says whether it floats, centered. If it does not, stop and report with what `hyprctl clients -j` says of the window; do not add a desktop rule and do not move Settings into the main window unasked.
6. **The Draft row** (Decisions). `with_chip` in `draft.rs` and its users in `part.rs` and `insert.rs`; the server's stand-in name in `src/server/main.ts:160` with the test that reads it. The row's tip is the server's `full` form reshaped as tool, model, effort.
7. **Heads and words that repeat.** Panel heads that say what the row or line already says go (the design's list: the part's name, `Similar parts`, `Takes`, `Change …`, `Reroll with changes`, a group's name, `Drafting 0:14` where the status line has it, `Post` over the details). The status line's Stop, Retry, Reload and Keep are icons with tips; `Post not saved` reads `Not saved` and its sentence `The folder can't be written.`. View's three panes and two widths are icons in a row each, and the reset keys beside the steppers go to the `−` and `+` tips. In Sites: `Open folder…` is a folder icon (the words stay on the empty screen), the `+` tile has no label, `Updated …` goes and `Folder missing` stays, and the tile menu has no Rename. First run reads `No drafting tool` / `Drafting needs Claude Code or OpenCode.` and `No parts are suggested without it.`.
8. **No capitals.** Search `app/src` for text drawn in capitals and for any uppercase transform; there should be none, and a test over the app's text constants is not wanted. Say what was found.
9. **Tests.** Each change above has a test that fails without it and asserts state, not wording: what a press of the named control opens, what is saved, what is enabled. Tests that pinned a removed word are rewritten, not deleted, unless they covered only that word.
10. **The record.** `testing/TESTING.md`, a new section O, one row a test: the drawer's top, `+`, the gear, the site's form (Save, Cancel, a refused save), Settings floating on Hyprland, the Tool list, the key's icons, the Draft row and its tip, a tip in each of the four places, the status line's icons. The findings get a "Sitting 10" section; `CLAUDE.md`'s State says what is built.

**Not in this sitting.** Sitting 11's list; the page's view; a new drafting tool on the server (each needs its own way to run headless, resume and stay apart from the writer's settings, and a paid bench run: its own plan); Theme and Parts screens; Publish.

**Stop and report** when a tip cannot be kept inside the window, when a decision above cannot be built as written, or when a test passes without its change.

### Decisions the build made (sitting 10)

One line each: what was chosen, and why the plan did not settle it.

- Tips are Rune's `.help`, placed beside their control (left) wherever above or below would reach the page: the status line's actions, the drawer's Sites icon, `+` and gear, the toolbar's gear. Found in step 1 (the findings, "Sitting 10").
- A press elsewhere in the drawer closes the site's form, as it closes a post's menu; closing the drawer closes the form too. What was typed and not saved is dropped either way, as with Cancel.
- With nothing changed, `Return` in the site's form closes it.
- Heads removed beyond the design's list, by the same rule: `New part` over its field, and a setting's name over its choices. The drafter panel's `Tool` and `Model` and a part's `Look` name a group, not the row that opened them, and stay.
- The status line: Stop, Retry, Reload and Keep are icons; every action's name and key are in its tip. A warning's fix in words (`Overwrite`, `Settings`) keeps its key drawn beside it, as "Keys" allows; `Draft`'s key is in its tip only.
- The gear also sits on the Sites screen's bar on Linux, left of close: Sites has no drawer, and Settings must be found there without a key.
- The toolbar's title keeps the wider side's clearance (the right, with the gear) at every width, so it does not jump when Open in browser leaves the bar at 760 points.
- Settings is 540 by 724 points, the Remove step's height; resting, about 80 points stay empty below New sites. It opens centered over the main window's content (`settings::centered_over`), placed from the main window's `WindowHandle::placement`, kept from `on_window`.
- The Tool list is a 92-point box, as the Model list is, whatever the number of tools.
- The server sends each tool's shown name (`label` in `rubric/harnesses`, from `tools()` and `TOOL_NAMES` in `harness.ts`) and the default drafter's tool (`drafterTool` in a line's view, `tool` in the answers to `rubric/drafter` and `rubric/setDrafter`, so a tool changed in Settings is never named by the old one). A drafter chosen for one line names its tool as the server's list does. The app reads a tool with no label as its name, made readable. The stand-in is `STUB_NAME`, `Test`.
- The Draft row's model is the server's short name's first part, made readable (`opus` reads `Opus`); a drafter chosen for one line shows its model, or its tool with none.
- The steppers' tips: `Zoom out` or `Zoom in` with its key, and under it `Actual size` with the reset key. `Return` on the row still resets.
- `Return` on View's icon rows takes the chosen icon again (Both panes puts the divider back at half). `Left` and `Right` choose the next icon and close View, as choosing a pane always has, so they move one step at a time.
- A part with no settings opens its menu on its first row, not on a hairline.
- With Rename gone from a tile's menu, the in-place rename on the Sites screen is removed; `rename_site_on_disk` stays for New site. `Updated …` is gone, and with it `format_updated` and `newest_change_days`.
- `a_sites_own_part_is_headed_custom` was removed: it covered only the head the design removes (`Tide table · Custom`).

### Sitting 11: the date, the draft and a control at its end

0. **Icons, first** (David, 2026-11-28). Every icon in the app comes from Lucide (lucide.dev, ISC license); none is drawn by hand. The designer's hand-drawn ones misread: the gear as brightness, Sites as copy, and the phone. Copy each icon's SVG path into the app at one pinned Lucide version, in one file, with the license beside it; nothing is fetched at run time. Replace every `rune::Icon` the app defines, the toolbar's included, so all match at one stroke width. Settings is `settings` (the gear with teeth), Sites is `globe`, Desktop width `monitor`, Phone width `smartphone`, the key's actions `eye`, `pencil` and `trash-2`, a folder `folder`, new post `plus`, a row's menu `ellipsis`, the calendar `calendar`; for the rest take the Lucide icon of the same meaning and list each choice in the findings. The test that icons draw non-empty pixels covers every one. Every icon is drawn at one size and one stroke width for its place (toolbar, drawer, panel, status line), sits on whole pixels, and is checked in a picture on Xvfb in Paper and Ink at 100% and 200% scale: no blur, no clipped stroke, optically centered in its button. This step may be built alone, before the rest of the sitting, with these three changes (David, 2026-11-29):
   - **Words that become icons.** The toolbar's saved state: `Edited` is a small dot beside the title, `Saved` shows nothing, `Not saved` keeps its words. The cover's `Change…` in a post's details is `image`, with its tip. View's `Writing` and `Page` labels beside the steppers are the icons their panes use in the row above. Words stay on menu rows, on a form's Cancel and Save, on `Publish`, and on a field's label.
   - **A menu's rows get no icons.** A row is read; an icon beside each word is decoration.
   - **A tip sits level with its control.** The tip's center line is its control's center line (David, O22: the Keep tip sat higher than its tick). Check every place a tip is drawn: toolbar, drawer, panels, status line.
   - **Models while a tool is chosen** (David, O18). Choosing another tool empties the Model list at once and shows one quiet row, `Loading`, until that tool's models arrive; the last tool's models are never shown under the new tool. A tool's models are kept once loaded, so going back is instant, and Settings asks for every installed tool's models when it opens. The same in the Draft menu's drafter panel. A test: after the tool changes and before the answer, no row of the old tool's models can be pressed.
   - **A tip's contents line up.** The name and the key cap share one row and one center line: the cap is centered on the name's x-height, with the same space above and below both. If Rune's `.help` cannot do that with a cap, say so and draw the tip with the app's own element everywhere.
0b. **David's notes on sections R and S (2026-11-29), before the rest.**
   - **No colored border anywhere.** The rule: nothing in the app has an accent-colored border, ring or outline. A keyboard highlight, a selected row and the current item are a shaded fill, or where a fill cannot be seen, a 1-point hairline in the ink color (dark on a light theme, light on a dark one). Left today: the drawer's ring on the site's name, the gear and the row the keys are on (`drawer.rs:759`, `825`, `1015`), and Sites' ring on the tile the keys are on and the current site (`sites.rs:1617`, `1660`). A drawer row with the keys is shaded as a hovered row is; the open post stays weight alone, so the two can be told apart. In Sites the tile with the keys gets the ink hairline and the current site a check after its name (the design's fourth round). Then search `app/src` for any other use of the accent color on a border or outline and say what was found. A test: no element with the keys has an accent outline, in the drawer and in Sites.
   - **The key's buttons.** `Save key` reads `Save` and `Remove key` (the Remove step's button) reads `Remove`; the pencil's and bin's tips keep their names. Save is the same height as Cancel and the field beside it when it is lit and when it is not: measure all three and say the numbers.
   - **The Draft row's note has no tip.** The tip beside `Draft`, `Reroll`, `Draft variant` and `Draft new part` that names the tool, model and effort goes (David, R4: it says what the row already shows). Sitting 12 keeps it gone.
1. **The date's picker** (the design's cards "Date: none", "typed", "unreadable", "another year", "picker"). The field keeps sitting 9's rules. A calendar icon in the field opens a month under it; a day pressed writes the date and closes it; the week starts on the system's first day (`nl_langinfo(_NL_TIME_FIRST_WEEKDAY)` through `libc`, Sunday when it cannot be read). Text that cannot be read shows `Not a date` once and one fix, `Use <today>`.
2. **Draft on the page.** Decided 2026-11-29 after the builder's find: the app draws the band itself, as a strip of its own above the page, not in the page. The page pane gives up the strip's height at its top (as it gives up the foot strip for the status line in page-only view), and the strip reads `Draft` in the caption font on the pane's ground color with a hairline under it. It shows when the open post's front matter says `draft: true`, from the app's own copy of the front matter, so it follows the Draft switch in the same frame with no rebuild; it is there in both panes and in page-only view, at every zoom and width, and it does not scale with the page. Nothing changes in any catalog, so nothing can reach `rubric build`, and every catalog gets it. One element with the text as a parameter: the theme picker's `Sample` band is the same strip. Why not in the catalog's `baseof.html` behind `hugo.IsServer` (the builder's cheapest): it waits for a rebuild, it covers one catalog, it shrinks with the page when the view pulls back, and it cannot say `Sample`. Tests: the strip is there for a draft and gone for a published post, the page's rectangle is shorter by the strip's height and back again, and the switch moves it in the frame it is pressed.
3. **A stepper at its end.** The `−` or `+` that cannot go further stays in place, outlined and dimmed (`Row::Step` in `panel.rs`); it takes no press.
4. Rows for David in section P of `testing/TESTING.md`, and the record as in sitting 10.

**Not in these sittings, still open.** Jev behind the parts search (C61, C62); the polish notes from sections N and earlier; moving `test/nvim.test.ts` to a slow suite so `bun test` is under 30 s.

**A behavior wanted, not yet planned (David, 2026-11-28).** A left click on a word or a part in the rendered page moves the writing to that place: the writing scrolls to the line and the caret goes there. It is the page-to-writing half of what already exists the other way (the page follows the caret through the relay, `assets/js/rubric-live.js`), and the design's "Menu from the page" card needs the same lookup from a place on the page to its line. To settle when it is planned: a click on a link in the page (follow it, or go to its line), how exact the place is (the block's line is known; the word within it may not be), and that a click never changes the writing.

### Before sitting 11: the server after the app closes (2026-11-29)

Found in David's run of section O. A site's server outlives the app: closing the app says nothing to it, so it waits its idle minute, and an app started again inside that minute joins the old server with the environment and config folder it began with (Settings then reports the old server's key). One server lived over an hour with no editor; `sites/app-slice/.rubric/logs/site.log` ended with `Error: Connection is disposed` thrown from `sendNotification` as an editor went away, so the likely cause is a disconnect that throws before the editor is counted as gone and the idle timer never starts. Not reproduced.

Built by an Opus session on `shell-3`, before the icons step. It may change `src/server/site-process.ts`, `src/server/main.ts`, `src/server/bridge.ts`, their tests, and in `app/` whatever closes the app.

1. **Reproduce first.** A test in `test/site-process.test.ts` with the stand-in Hugo and a short `RUBRIC_IDLE_MS`: an editor whose connection dies uncleanly (socket destroyed mid-session, and again while the server is sending to it) leaves a server that stops by itself and takes Hugo with it. If it already passes, find what does reproduce the hour-long server before changing code, and say what it was.
2. **Fix what it finds.** An error while an editor disconnects never keeps the editor counted: the count drops and the idle timer starts whatever the send did. Nothing sends on a connection that is closed.
3. **Closing the app says it is leaving.** Every way the app ends (the close button, `Ctrl+W`, the window manager's close, a signal it handles) sends `rubric/leave` after its last save and before it drops the connection, so a server the app started stops at once when the app was its last editor, Hugo too. Another editor on the site keeps it, as now. A test in `app/tests/server.rs` (ignored suite): the app's client closes and the site's process and Hugo's are gone within a second; with a second client attached they stay.
4. **Settings and the key.** When the server's key comes from the environment (`Set outside the app`), no Change pencil is drawn; a test that the control is absent then and present otherwise.
5. **Rows.** `testing/TESTING.md`: rows N18, O15 and O17 say to start the app with `TYPESAFE_API_KEY=` set empty; a new row: close the app, and `pgrep -af "src/cli.ts"` prints nothing within a second.

**Stop and report** if the hour-long server cannot be reproduced and no cause is found, or if `rubric/leave` on close cannot stop Hugo within a second.

## The fourth round: the drafter, the brief as sent (2026-11-29)

From David's notes on section O. The icons step does not wait for it.

Design one control for choosing what drafts, in RubricWindow, and list its states in the Overview under the group "Shell". It is used in two places and must be the same in both: beside the Draft row in a menu at the caret, and in Settings. Keep every token, font, spacing and motion rule.

What it chooses: a tool (Claude Code and OpenCode today; Codex, Antigravity, Pi and others later, so design for eight), a model (three for Claude Code; OpenCode has dozens, each named `provider/model`), and an effort (the steps differ by model: some have none, some low, medium and high, some a fourth, extra high).

The rules, David's, and a failed review when broken: every interface icon is a Lucide icon, named in the Overview; an icon where an icon says it and the fewest words; keys in tips; never capitals; no pills or badges; elegant and simple before clever.

1. **The Draft row.** It shows what will draft, at a glance: the tool's own mark, the model's name, and the effort as a small meter (`sonnet` with two of three bars lit). No word for the effort. Design the meter for none, three and four steps; it must read as effort, not signal or battery. The marks for Claude and OpenCode come from Simple Icons (simpleicons.org), one color, drawn in the text's color; design what stands in for a tool it does not have (Codex, Antigravity and Pi are not there today).
2. **The chooser.** Opened from that row and drawn in Settings. It never grows past a set height: a long model list scrolls inside it, with a field at its top that filters as fast as typing. Tools as a list that holds eight, each with its mark; one not installed is dimmed. Effort as the meter itself, pressed or stepped with the arrow keys, not a row of words. Decide whether tool, model and effort are one panel or steps, and say why.
3. **States.** Claude Code with three models; OpenCode with forty and a filter typed; nothing matches; models still loading after the tool changes (never the last tool's models); a model with no effort; a model with four; a tool not installed; the same control in Settings; at the foot of the window, where it must open upward; the narrow writing pane. In Paper, and the main state in Ink.
4. **The stand-in.** A test build drafts with a stand-in that names itself `Test`. Say how the row shows it so it is never taken for a model, in the fewest words, or that it shows nothing.

Not in the round: the theme picker (its own brief), Parts, Publish. At the end: the Menus table's rows for the control, the words that went, the decisions David might overrule, and what could not be settled.

**For the polish pass: nothing waits on an animation (David, 2026-11-29).** The app answers at the speed of thought. A hover, a press, a focus ring, a highlighted row and a tip appear and go in the frame the pointer or key asks for them: no fade in, no fade out, no color easing. Movement is kept only where something changes place and the eye must follow it (the drawer's slide, a pane's slide), and it never delays input: a key pressed during a slide acts at once. To do in the pass: list every transition and color motion in `app/src` and in the Rune kit pieces the app uses (some hovers already set `Spring::NONE`; find the ones that do not), remove each that is not a change of place, and measure hover-to-drawn and key-to-drawn as the typing measure does, with a budget of one frame.

### Before sitting 11: what David saw on 2026-11-29 (motion, fields, the model list, a press outside)

Seen in the app, not from rows. Built by an Opus session on `shell-3`, in `app/` only. Each step has a test that fails without it, asserting state, and each is looked at on Xvfb frame by frame where it is about what a frame shows.

1. **A menu appears whole.** Every panel opens with `opening()` (`app/src/lib.rs:347`): a fade and a scale from 0.98 on a spring, which is why View's icons seem to shrink, grow and then sharpen. Remove it: a panel, a popover, the drawer's menus and forms, and a tip are fully drawn in the frame that opens them and gone in the frame that closes them (`Transition::none()`, no removal fade). The drawer's slide and a pane's slide stay. Then look for the same in what was not named: capture the first three frames after opening View, a line's menu, the drafter's panel, a post's menu, the site's form and Settings, and say what moved in each; nothing may differ between the first frame and the third.
2. **A text field never changes its row's height, and has no colored outline.** The Jev key's field is 28 points with a 2-point accent border in a shorter row (`settings.rs:1384`, and the Remove step at `1427`), so the row grows when it opens. Every text field in the app (the key, a post's rename in the drawer, Sites' name and folder, a panel's field, the site's form, post details) is the height of what it replaces, with a 1-point border in the hairline color and no accent border, ring or glow; focus is shown by the caret alone. The places with an accent border today: `drawer.rs:936`, `lib.rs:434`, `456`, `568`, `settings.rs:1385`, `1427`, `sites.rs:1772`, `1870`. The rows at `lib.rs:434` and `456` are a keyboard highlight on a segmented row, not a field: make it the row's shaded fill, as a menu's highlighted row is, not a border. A test: opening the key's field leaves the rows under it where they were, to the point.
3. **The Model list changes once.** David sees the models appear and then replace themselves for a moment when the tool changes. Not reproduced here; find it before fixing. Capture every frame from the press on a tool until the list is still, in Settings and in the drafter's panel, with both tools' models already kept. Likely causes, to confirm or rule out: the rows are keyed by position (`settings-model-{idx}`), so one tool's rows turn into the other's and Rune eases the change; the list is set twice, once at the press from the kept models and again when the main window's answer comes back with the same models; `reveal_model` scrolls to the chosen model a frame after the list is drawn; the tick moves when the answer names the tool's own default model. The end state: one frame with the old list, the next with the new list complete, its chosen model in view and ticked, and nothing after. Rows keyed by tool and model; the list lands its changes at once; an answer that changes nothing draws nothing.
4. **A press outside closes it.** With Settings open, a press anywhere in the main window closes Settings (as Esc does: a key half typed is dropped) and does nothing else; the next press acts. Not on losing focus: on Hyprland focus follows the pointer, and the folder chooser takes focus too. Then every menu the same: go through each thing that opens over the window (a line's menus and their second panels, View, the drafter's panel, a post's menu and its Delete step, the site's form, post details, the date's picker when it exists, Sites' new-site sheet and tile menu) and say for each what a press outside does today; make each close and swallow that press. One list in the findings, one test for each.
5. Rows for David in `testing/TESTING.md`, a new section: one for each step, the Model list twice (Settings and the drafter's panel).

**Stop and report** if the Model list's flicker cannot be seen in captured frames (say what was captured), or if a press in the main window cannot reach it while Settings is open.

### Decisions the build made (sitting 11, steps 0b, 1 and 3)

- The Sites tile with the keys has its ink line on a ring 3 points outside the card: on the card, light ink on a light site's card cannot be seen in Ink.
- The key's Save is unlit (`hover` fill, `ink3`, the design's `BTNS`) and takes no press while the field is empty.
- The month opens with `Alt+Down` on the Date row as well as the calendar, and takes the arrows, Page Up, Page Down, Return and Esc while open; Esc and a press outside close it alone.
- The month is always six weeks tall, so it keeps its height from one month to the next.
- A date typed another way shows how it reads at the field's right, as the design's "typed" card; the design's red field border is not built (the text is red), nor its `None` placeholder.
- `Not a date` and its fix are a panel row of their own (`Row::Warn`), there only when the Date row's text was left or submitted and cannot be read, and gone while it is typed in.
- Step 2 was decided on 2026-11-29 (the app's own strip, above) and is built: the findings, "Sitting 11, step 2".

## The fourth round, reviewed (2026-11-29), and sitting 12: the drafter

The designer's answer is version `1795971873-bef2` (pictures in `reference/rubric-design/shots-round4b/`: the row `262`, the chooser `278`, `282`, `290`, opening upward `296`, in Settings `294`). It passes after one send-back: the meter is drawn for two to five steps, the chooser fits inside the window and opens upward when there is no room below, and the step's name sits beside the meter where it is set. Built after sitting 11, by an Opus session on `shell-3`.

### Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| The Draft row's note | The tool's mark, the model's name, the effort as bars; no word for the effort; no meter for a model with no effort. No tip on it. The same on Reroll, Draft variant and Draft new part | The design; David's O20 |
| The meter | As many equal bars as the model has steps (two to five today, whatever the server lists), the chosen step and those under it filled. It is drawn by the app, not an icon | The steps differ by model: Claude Code five, OpenAI four, others two or none |
| The chooser | One panel, 432 points wide and a set height: tools at the left, each with its mark; the tool's models at the right, scrolling inside; under them `Effort`, the meter and the step's name. A filter field above the models only when they do not all fit. At the caret it takes the menu's place with `‹ Draft` to go back, and opens upward when there is no room below. In Settings it is drawn in place under `Drafting`, replacing the Tool, Model and Effort rows | One control in both places |
| Tools listed | Those the server names, one not installed dimmed and not pressable. The design's Codex, Antigravity and Pi rows are not drawn until the server has them. The design's Install action is not built | Nothing that does nothing |
| Marks | David's files in `app/marks/<tool>.svg` (from Lobe Icons, 24-unit box), named as the server names the tool, compiled into the app and drawn in the text's color. Only a mark that is one flat shape is used; one with gradients, a mask or several colors is not drawn until its one-color version replaces it. `app/marks/SOURCES.md` says where each came from and its license. A tool with no usable mark gets Lucide `square-terminal` | The design |
| The stand-in | Lucide `flask-conical` and `Test`, no meter | The design |
| The field and the highlight | The filter field has a hairline border and no accent outline; a highlighted row is shaded. Nothing in the chooser fades or scales in | David's rules of 2026-11-29, which the design's cards predate |
| Effort while models load | The meter and its name are not drawn until the tool's models and the model's steps are known; never another tool's steps | Left open by the models fix |

### Sitting 12

**Files.** `app/src/draft.rs`, `settings.rs`, `panel.rs`, `look.rs`, `lib.rs`, `state.rs`, `icons.rs` (or a `marks.rs` beside it), `part.rs`, `insert.rs`, `app/tests/headless.rs`, `app/tests/server.rs`; `src/server/main.ts` and `harness.ts` only if an answer lacks what the chooser needs; `testing/TESTING.md`; the findings; this file; `CLAUDE.md`.

1. **What the server says, checked first.** For the chosen tool and model the app needs: the tools with their shown names and whether installed, the tool's models, and the chosen model's effort steps in order. Say which request gives each today (`rubric/harnesses`, `rubric/drafter`) and add only what is missing, with a test. A model's steps must be asked per model, since OpenCode's differ by model.
2. **The meter.** One element: `n` bars, `k` filled, at two sizes (the row's and the chooser's). In the chooser each bar is pressable and has its step's name as its tip; Left and Right step it when it has the keys; the name beside it follows. A direct test of what is filled for 2, 3, 4 and 5 steps and for none.
3. **The row's note** (Decisions) in place of today's model name, everywhere `with_chip` is used.
4. **The chooser at the caret**, replacing the drafter panel (`DRAFTER` in `draft.rs`): the two columns, the set height, the models' scroll with the chosen one in view, the filter (shown only when the list scrolls; typing filters at once on any part of `provider/model`; nothing matching shows one quiet row), `Loading` as built, `‹ Draft` and Esc, Tab from tools to models to effort, and upward when the line is near the window's foot. In a narrow writing pane the tools are a row of marks above the models (the design's card 298). A choice is kept as it is made, as now.
5. **The chooser in Settings**, the same element, in place of the three rows; Settings keeps its one size.
6. **Tests** assert state: what a press on a tool, a model and a bar chooses and sends; that a filter narrows what can be pressed; that the chooser's rectangle is inside the window at the top, middle and foot of the writing; that no step of another tool's can be pressed while loading.
7. Rows for David in a new section of `testing/TESTING.md`, and the record as in sitting 10.

**Not in this sitting.** New tools on the server; installing a tool from the app; the theme picker.

**Stop and report** if the server cannot say a model's steps before the model is chosen, or if the chooser cannot be one element in both windows.

### Decisions the build made (sitting 12)

- Step 1. `rubric/harnesses` already gave each tool, its shown name and whether it is installed, and `rubric/drafter` with `harness` (and `model`) gave the tool's models and one model's efforts. Added: the efforts least first (`ordered` in `harness.ts`; OpenCode lists its variants in its own order), `steps` in `rubric/drafter` (every listed model's efforts, so a model's bars draw the moment it is chosen, with nothing asked), and the drafter in parts for the row's note (`drafterNote` in a line's view, `note` in the answers to `rubric/drafter` and `rubric/setDrafter`). Under `--stub` the note is the stand-in in every answer, since the stand-in drafts whatever is set.
- A drafter with no effort set (the tool's own default) has no meter on the Draft row, since its level is the tool's and the app cannot know it. In the chooser the model's bars are drawn with none filled and `default` beside them, so a step can still be pressed.
- The effort's row keeps its place under the models when a model has no steps, so the list is the same height from model to model. The filter shows when the tool's whole list does not fit that room: OpenCode's 31 models here, not Claude Code's four.
- A tool chosen at the caret starts with a model, as Settings already did (the one it offers first, else its first). Before, a tool chosen at the caret had no model until one was pressed.
- A model chosen, or a tool's starting model, keeps the effort (`chooser::effort_for`, at the caret and in Settings): none stays none, since the tool's own default holds for every model; one the model offers stays; one it lacks becomes its nearest step, the lower on a tie (`xhigh` on a model of low, medium and high is `high`). Found in review: the first version took the lowest step, which for OpenAI's models is `none`, and turned a default into no reasoning.
- The row's note names a `provider/model` by its model, as the tool spells it (`gpt-6-luna`), and a short name readably (`Sonnet`); it is cut at 120 points so the row's key cap stays.
- The keys at the caret: Tab goes tools, filter, models, effort and round; Left from the tools goes back to the menu, as on any second panel; the filter has the keys while it is lit, and a letter typed on the tools or the models goes to it; while it is typed in, the row Return chooses is shaded. In a narrow pane Left and Right walk the marks and Down goes to the models.
- The back row is Lucide's `chevron-left` and the menu's name for every panel drawn in another's place (it was a `‹` glyph). The design's `Esc` cap beside it is not drawn: keys go in tips, and Esc goes back from every panel.
- The filter has Lucide's `search` and no placeholder word. A list with no match is one quiet row, `No match`; a tool that lists no models says `Default model`; Settings with no site says `No site open`.
- In Settings the chooser is drawn full width under a `Drafting` caption, in place of the Tool, Model and Effort rows, and Settings keeps its one size. Settings gives the arrows, Return and typing to the chooser while no key or folder field is open, the keys starting on the chosen tool's chosen model each time Settings opens; Tab and Esc stay Settings' own.
- The marks are compiled in (`include_str!`, `app/src/marks.rs`); a file that names a color, a gradient, a mask or a `url()` is refused and the tool draws `square-terminal`. All eleven in `app/marks/` pass.

### Sitting 13: David's notes on section W, and the review's faults (2026-11-29)

David ran section W; his notes are under "W notes" in `testing/TESTING.md`. The review of sitting 12 left three faults. One sitting, by an Opus session on `shell-3`, under "Rules for every sitting".

**Decisions (David's, 2026-11-29, but where marked).**

| Decision | Choice |
|---|---|
| Key caps | No key is drawn in any menu or popover row, anywhere in the app: the draft menus, a part's menu, Insert, View's rows and steppers, the status line. The keys still work. A key is shown only in a tip that already shows one. They come back only if David misses them |
| The Draft row's note | The tool's mark, the model, the bars, then Lucide `sliders-horizontal` in the second color. No tip. With the cap gone the note is no longer cut at 120 points: a model's name shows whole (without its provider, as now) and the menu widens to hold it, up to the chooser's width |
| Looking is not choosing | A press on a tool (or the keys moving to it) only shows that tool's models. Nothing is saved, sent as a choice or changed on the Draft row until a model is pressed. This holds at the caret and in Settings |
| What shows the chosen tool | The chosen tool's row ends with the ink check its chosen model has. The tool being looked at is shaded, as a keyed row is. While another tool is looked at none of its models is ticked and no meter is drawn. In the narrow row of marks the chosen tool's mark is ink and the others the second color; the one looked at is shaded. No word says which is chosen. (The planner's; David sees it in W.) |
| A model pressed in a tool looked at | That tool and model become the choice; the effort is the nearest step that model has to the one held (`chooser::effort_for`), none staying none |
| Where a tool's list starts | The keys start on the model last chosen for that tool in this run, else the one the tool offers first, in view. Nothing is kept in `app.json` for it |
| A choice at the caret | For that line only; Settings holds the default (the planner's recommendation; David is trying it) |
| The meter's bars | Each bar's pressable area is at least 16 points wide and the row's height, the drawn bar wider than today's 5 points to match. No minus and plus (the planner's; David may ask for them after W) |

**Files.** `app/src/chooser.rs`, `draft.rs`, `settings.rs`, `panel.rs`, `look.rs`, `toolbar.rs`, `part.rs`, `insert.rs`, `icons.rs`, `app/tests/headless.rs`; `testing/TESTING.md`; the findings; this file; `CLAUDE.md`. No server change is expected: say so in the report if one is needed, before making it.

1. **Key caps out.** Remove the drawing, not the keys: every `Item.key`, `Row::Step` key and `IconChoice` key still acts. A test that a row's width no longer reserves room for a cap is not wanted; a test that each key still acts already exists and must still pass.
2. **The Draft row's note** as decided, wherever `note_of` is drawn. A headless test that a 28-character model name is not cut in the row.
3. **Looking is not choosing**, in `chooser_act` and `settings_act`/`pick_tool`. The chooser needs two things it has as one today: the tool chosen and the tool shown. Tests, each failing on today's code: in Settings a press on a second tool sends no `rubric/setDrafter` and leaves `app.json` as it was, and a press back on the first shows its model ticked and its effort as before; at the caret the same press leaves the line's choice and the Draft row's note as they were; a model pressed in the tool looked at sets tool, model and the nearest effort in one choice; closing and opening the chooser shows the chosen tool again.
4. **The chosen tool's check and the narrow row's ink**, with a test that exactly one tool is marked chosen while another is looked at.
5. **The review's faults.** (a) A model chosen in a tool whose models were not kept when it was pressed keeps the line's effort (it was dropped: `chooser_act` set none before the answer came); step 3 may make this fall out, and the test is still wanted. (b) `drafter_panel` fills the chooser's effort from the default drafter when the line's choice has none: the chooser shows what the line will draft with. (c) Remove `model_hover` and `settings::model_key` if nothing uses them, and correct the comment on `pick_model`.
6. **The bars' press area.**
7. **Pictures.** On a private Xvfb with the stub, kept in the session's scratch folder and named in the report: the menu with the Draft row for a long OpenCode model; the chooser looking at OpenCode while Claude Code is chosen, wide and narrow; Settings the same; each in Paper and Ink.
8. Section W of `testing/TESTING.md` rewritten for what changed (W1, W2, W7, W11, W16, W19 at least), rows only; the record as in sitting 10.

**Stop and report** if looking at a tool cannot be done without the server taking it as the choice.

### Decisions the build made (sitting 13)

- The chooser keeps the tool chosen (`tool`) and the tool shown (`shown`, empty for the chosen one), the chosen model (ticked only while its tool is shown) and `first`, where the keys start in a tool looked at. A model pressed clears `shown`. At the caret `shown` lives in the panel's chooser; in Settings in `SettingsState::shown`, cleared when Settings closes.
- The keys moving to a tool (Up and Down, or Left and Right in the row of marks) look at it, as a press does; Return on the tool shown goes into its models.
- The model last chosen for each tool is kept for the run, at the caret (`State::last_models`) and in Settings (`SettingsState::last_models`) apart: a choice at the caret is the line's, Settings holds the default.
- Settings asks the main window for a tool's models with `on_tool_models` (`state::load_tool_models`, reusing the requests that fetch every tool's models as Settings opens), which chooses nothing. `query_settings_drafter` lost its `auto_apply`: nothing chooses a model for the writer any more. When its answer comes, an effort of none stays none unless the server names one, and one the model lacks becomes its nearest step (it had become the first step).
- The bars are drawn 8 points wide, 8 apart, each taking a press across 16 points and the effort row's 40; the keys' shade sits behind them, 26 points tall.
- The note's sliders are drawn in the note's second color, 14 points, after the bars. The menu's width is figured from the label and the note as measured (`Panel::drawn_width`), so it widens only for a name that needs it.
- At the caret, an answer with a tool's models scrolls its starting model into view: before, that came from the tool press choosing a model.
- A tool whose models cannot be listed shows the reason in the models' place when looked at in Settings (`tool_errors` in the main window, sent with the snapshot), never `Loading`.

## The page view: sittings 14 and 15 (planned 2026-11-29)

Two things: the page pulled back like a canvas without changing its layout, and a click in the page moving the writing there. Each is one sitting in David's own Opus session, under "Rules for every sitting" and the working rules of 2026-11-29 in "How the work is done" (stop when it runs, David tries it, the records are written after).

### What was measured (the planner, 2026-11-29)

WebKitGTK 2.54.1 driven from Python on a private Xvfb, a test page 1200 points wide with paragraphs at 10, 12, 14 and 17 px in a 700 px column, the line count of each read from the page:

| How the page is made smaller | At 50% | At 25% |
|---|---|---|
| The web view's zoom (`WebView::zoom`, what the app does today for `Fit`, `50%` and Phone) | Every size computes to 9 px on screen; the 12 px paragraph goes from 2 lines to 3, the 10 px from 1 to 2 | 2 lines become 5 |
| CSS `zoom` on the root | The same | The same |
| CSS `transform: scale()` on the page's own root | No reflow, but the viewport is the small width, so the theme's breakpoints see a phone | The same |
| The page in a frame 1200 px wide, the frame scaled with `transform` | No reflow; the page's viewport is 1200 and `(min-width: 1100px)` matches | The same, and at 10% |

So: **the page does scale cleanly below 50%, down to any size, but only as a scaled frame.** And today's `Fit` and `50%` are not what a browser shows: WebKit will not draw text under 9 px, so small text is drawn too big and paragraphs rewrap. The findings' "50% is WebKitGTK's undistorted floor" holds only for text of 18 px and over. WebKitGTK has no setting for that floor (its font settings: `minimum-font-size`, already 0, and `zoom-text-only`).

What the app hangs on the page is on the GTK widget, not in the page's script (`page.rs`: the keys, a press, a press outside), so a frame does not cut it off. The page's script reaches the server through the relay (`rubric-live.js`: `EventSource` on the relay's `/events`), from inside a frame as well.

### Decisions, made here (David may overrule any)

| Decision | Choice | Why |
|---|---|---|
| How the page is drawn under 100% | The web view loads a small page of the app's own holding one frame: the site's page at its real width (Desktop 1200, Phone 390), scaled with `transform`. `WebView::zoom` is used only at 100% and over, as now | The measurement; "what the writer sees in the app must be what the browser shows at that width" |
| The steps | `25%`, `33%`, `50%`, `Fit`, `100%`, `125%`, `150%`; `Fit` no longer stops at 50% in a narrow pane | The design's 25 to 200 with Fit in its place, less 200 |
| Continuous zoom | Ctrl+scroll over the page zooms between 25% and 100% around the pointer; the stepper shows the nearest step's name until a step is pressed. Not kept across starts; the last step pressed is | The design. Above 100% the page reflows, which is another thing, so the wheel stops at 100 |
| Moving about | The wheel scrolls the page as now. When the sheet is wider than the pane, a horizontal wheel or Shift+wheel moves it sideways. No drag to pan, no space bar | A page is a column; a canvas that drifts off in two directions is not wanted until David asks |
| A click in the page | A plain left click on anything but a link puts the caret at the start of the block's line in the writing and scrolls it into view. The writing never changes; the keys stay where they were going (the writing has the focus after). A click on a link does what it does today. A click while a menu is open only closes it, as now | "A behavior wanted", 2026-11-28 |
| How exact | The block's first line. The word within it is not attempted | The page knows each block's line (`link[data-rubric-line]`), not each word's |
| How the click reaches the app | The page tells the relay (a `POST` beside `/events`), and the server sends the open editors a notification with the page and the line. Not wry's IPC | It works inside the frame, in the page-only view and for Neovim's preview with no more code |

### Sitting 14: the page pulled back

**Files.** `app/src/page.rs`, `state.rs` (`page_sheet`, `apply_page_view`), `toolbar.rs`, `lib.rs`, `app/tests/headless.rs`; later `testing/TESTING.md`, the findings and this file.

1. **Find out first, and report before building further if any fails:** the frame page loaded in wry (from a string or a file; say which) with the site's page inside it from `127.0.0.1`; that the page's load is still known (`loaded` in `page.rs` reads the main frame today), a link followed inside the frame, the restart after a crash, and the theme picker's `Sample`; that the keys and presses still reach the app; that the page still follows the caret and holds still as in section V; and the cost of a wheel scroll in a long post at 33% (frame time, against today's `50%`).
2. **The frame** for every view under 100%, Desktop and Phone, sized so the sheet is `width × scale` wide and the frame's own height is the pane's over the scale. No frame at a wrong size and no blank frame when the step, the view or the drawer changes.
3. **The steps and `Fit`** as decided; the keys as now.
4. **Ctrl+scroll** around the pointer.
5. **Sideways** when the sheet is wider than the pane.
6. **Tests:** `page_sheet` for each step and width in a narrow and a wide pane (state, not pixels); that a step under 100% never sends `WebView::zoom` another value than 1. One picture each, on a private Xvfb with the stub, of `long.md` at `Fit`, `33%` and `25%` in Paper, and of a 12 px caption at `Fit` beside the same in a browser-width capture, kept and named in the report.

**Stop when it runs** and say how to start it; David tries it before rows are written.

**Stop and report** if the frame loses the caret-following, the hold, or the keys, or if scrolling at 33% is visibly slower than today's 50%.

### Sitting 15: a click in the page

A server change, so its review is the full one.

**Files.** `catalogs/universal/assets/js/rubric-live.js`, `src/server/site-process.ts` (the relay), `src/server/main.ts` or `workspace.ts` (the notification), their tests; `app/src/state.rs`, `lsp.rs`, `app/tests/headless.rs` and `app/tests/server.rs`; `editors/nvim/` only if the notification costs it nothing to follow (say so, do not build it unasked).

1. **The page:** on a plain left click (no modifier, not on a link, a button, a form control or anything that takes the press itself, and not the end of a text selection), find the block's line from the nearest `link[data-rubric-line]` at or before the click, and `POST` it to the relay with the page's path. Nothing in any catalog's parts changes.
2. **The server:** the relay passes it on as a notification to the editors that have that page's post open: the document and the line. A line past the end of the text, or a page no editor has open, is dropped. A test at the request level.
3. **The app:** the caret goes to the start of that line and the writing scrolls it into view, at once; a menu open closes first; the post is not changed and not marked edited. Headless tests on state: the caret's line, the scroll, the text unchanged, a line out of range ignored.
4. **The catalog's version** is bumped only if the script's change needs it (say which rule decides).

**Stop when it runs.**

**Stop and report** if a click's block cannot be told for parts that hold other parts, or if the click arrives after the page has been rebuilt for newer text (say what the server should do with a stale line).

## The polish pass: the list (gathered 2026-11-29, not yet planned)

Everything saved up, in three runs. Each item is checked against the code before it is planned, since some may be fixed already.

**The look** (one sitting, app only)
1. Less bold: every text at weight 500 or more (16 places counted in sitting 11) goes to regular unless it marks the one current item in a list.
2. The Draft strip: the word at the pane's left edge with the strip's own padding, a Lucide icon before it, the interface's body size ("For the polish pass: the Draft strip and the drawer's top").
3. The drawer's top: the name at the left, `settings-2` opening the site's form, a gap, the Sites icon, changed from the globe (the same section).
4. The chooser: a tool looked at opens its list at the top, not at the model it offers first; in the narrow row of marks the chosen tool is told apart by more than ink against gray.
5. `Drafting` in Settings sits above its box while the other rows have their label at the left: David to say whether it stays.

**The motion and the behavior** (one sitting, app only)
6. Nothing waits on an animation ("For the polish pass: nothing waits on an animation"): list every transition and color motion, remove each that is not a change of place, the scroll bar's fade and the hover one frame late among them, and measure hover-to-drawn and key-to-drawn with a budget of one frame.
7. The drawer closes unlike the other menus on a press in the page.
8. A right-click on another line while a menu is open.
9. Settings showing the effort from before a `rubric/setDrafter` when a `rubric/drafter` answer follows it closely (sitting 13, not settled: find out first).
10. The page's frame, what sitting 14 left unknown: the restart after a crash, `Sample`, the off-screen position in `page_attached` figured in points without the scale, and the `Gdk-CRITICAL _gdk_frame_clock_freeze` line in the app's log.
11. The server's log on close: `Error: Connection is disposed` after `rubric/leave` (seen in sitting 12's review; find out whether it is new).

**Small, each its own short run**
12. Done: `test/nvim.test.ts` is `test/nvim.slow.ts`, run by `bun run test:slow`; `bun test` is 25 s.
13. Neovim's preview following a click in the page (sitting 15).
14. A click inside a part that holds other parts going to the inner part's line, if the inner parts can be marked without changing a catalog's parts (find out first).

**Decided (David took the planner's recommendations, 2026-11-29):** the Draft strip's icon is `pencil-line`; the Sites icon is `layout-grid`; the accent comes off a form's `Save`, `Create`, `Open` and `New site`, which are filled in ink with the ground's color for the word (the accent stays on the caret, a draft's edge bar and status, and Markdown's marks); a right-click on another line while a menu is open closes it and opens that line's menu; 25% stays the smallest page step; `Drafting` stays above its box, since the chooser needs the width.

### Sitting 16: the look

App only, started by the planning session as an Opus subagent. Items 1 to 5 of the list, with the decisions above.

1. **Bold.** Every text at weight 500 or more in `app/src` (about 30 places: `band.rs`, `lib.rs`, `drawer.rs`, `toolbar.rs`, `sites.rs`, `settings.rs`, `fonts.rs`, and the width measured in `draft.rs`) goes to 400. Kept at 500 at most: the one current item in a list, if any place marks one that way. The writing's own headings and Markdown's bold are not interface text and stay.
2. **The accent off the forms' buttons**, as decided; no white text on a fill that is not the accent.
3. **The Draft strip** and **the drawer's top**, as their polish section says, with the decided icons (Lucide, copied into `icons.rs` from `lucide-static` at the pinned version, each added to `ALL`).
4. **The chooser:** a tool looked at opens its list at the top with the keys on its first row; in the narrow row the chosen tool's mark carries a 2-point ink bar under it, the others none.
5. **Tests** on state where one can fail (what `first` is for a tool looked at; that the chosen mark is the only one with the bar); no test of weights or colors.
6. **Pictures**, a private Xvfb with the stub, Paper and Ink: the writing with the Draft strip, the drawer open, Sites with its new-site form, Settings, the chooser narrow. Kept and named in the report.

Stop when it runs. No rows or records.

### Decisions the build made (sitting 16 and David's notes on it, 2026-11-29)

Committed in `72f5a2e`. David tried it and passed it.

- Interface text is weight 400 everywhere. Left heavier: the open post's title in the drawer's list (500, the one current item), the post's title above the writing and the headings in the writing and in a Sites tile's picture (the writing's own type).
- Form buttons are ink with the ground's color for the word; a quiet one (`Cancel`) is a hairline. Every word button is `BUTTON` (26 points) tall. Their text is still 13 points in Sites and 12 elsewhere.
- No key is drawn anywhere, tips included (`tip.rs`); `Tip::key` is kept and does nothing, so the keys can come back in one place.
- Sites' four sheets have `Cancel` left of the primary button (`sites::close_sheet`, what Esc does).
- The View popover stays open on a pane or a width, by pointer or key; Esc, a press outside, the View button and `Open in browser` close it.
- The Draft strip is `pencil-line` and the word at 13 points, 12 points from the pane's left edge. The drawer's top is the name as text, `settings-2` (tip `Site settings`) for the site's form, and `layout-grid` for Sites; the globe is gone.
- A tool looked at in the chooser opens at its top row (`chooser::first_of`); the model last chosen for a tool is no longer kept. In the row of marks the chosen tool has a 2-point ink bar under its mark.
- `test/nvim.test.ts` is `test/nvim.slow.ts`: `bun test` is the everyday run (23 s), `bun run test:slow` the Neovim suite.

### Sitting 17: the motion and the behavior

The shell's last sitting. App only, in David's own Opus session, under "Rules for every sitting" and the working rules of 2026-11-29. Items 6 to 11 of the list. Steps 1 to 3 are find-outs: report each before changing code for it, in the same run, and go on.

**Find out first**
1. **The stale effort** (item 9): can Settings show the effort from before a `rubric/setDrafter` when a `rubric/drafter` answer asked earlier arrives after it? Read `state.rs` (`settings_drafter_req`, `settings_set_drafter_req`, `incoming`) and write a headless test that sends the answers in that order. If it can, the later answer for an older request is dropped; if it cannot, say why and keep the test.
2. **The page's frame** (item 10): on a private Xvfb, kill the page's web process and see it come back in its frame at the same step and address; say what the theme picker's `Sample` needs from the frame when it is built (nothing is built for it now); read `page_attached` for the off-screen position figured in points without the scale and fix it if it is wrong at scale 2; find what logs `Gdk-CRITICAL _gdk_frame_clock_freeze` and whether it is the app's doing.
3. **The server's log on close** (item 11): close the app against the stub and read `.rubric/logs/site.log` and the server's stderr for `Connection is disposed`. Say where it comes from and whether `git stash` of nothing, on `main`, shows it too (use `git worktree`, not a checkout). Report only; a fix in `src/server/` is another run.

**Build**
4. **Nothing waits on an animation** (item 6, and its polish section): list every transition, spring and color motion in `app/src` (about 85 calls in 13 files) and in the Rune kit pieces the app draws (the scroll bar, at least), as a table in the report: where, what moves, kept or removed. Kept: only a change of place (the drawer's slide, a pane's slide, the page's view slide). Removed: every fade, color easing and scale, the scroll bar's fade and the hover drawn a frame late among them. A key pressed during a slide acts at once.
5. **Measured:** hover-to-drawn and key-to-drawn for a toolbar button, a menu row and a drawer row, in the typing measure's way (`--features bench`), with a budget of one frame; the numbers before and after in the report.
6. **The drawer and a press in the page** (item 7): a press in the page while the drawer is open closes it and goes no further, as for every other thing open (`state::covered`, `pressed_outside`). A test on state.
7. **A right-click on another line while a menu is open** (item 8, decided): the menu closes and that line's menu opens, in the one press. A right-click on the same line, or anywhere that has no menu, only closes it. A test on state for each.
8. **Pictures** are not needed for motion; one each, Paper, for steps 6 and 7 if they can be caught.

**Checks.** `cargo test` and `cargo test -- --ignored`; the typing measure, whose numbers must not rise. `bun test` only if step 3 leads into `src/`, which it should not.

**Stop when it runs** and say how to see each change. No rows, findings or records.

**Stop and report** if removing a motion needs a change inside Rune (the pin does not move), or if a hover cannot be drawn in the frame that asks for it.

### Decisions the build made (sitting 17, 2026-11-30)

- The drawer's slide out is the app's own: Rune fades whatever leaves, so the closed drawer stays drawn and inert for the slide, then goes with no transition.
- Scroll bars use Rune's native style through `crate::scroll_bar`; the kit's own bar, which fades and widens, is used nowhere.
- A choice in Settings outranks a `rubric/drafter` answer asked before it; that answer keeps only the tool's models.
- The late hover under a still pointer is left: both ways the app can draw a hover are late there, and the fix is in Rune.
- `Sample`, the server's log on close and the `Gdk-CRITICAL` line were found out and not built; the findings have each.

### After sitting 11: David's notes on section U (2026-11-29)

Small fixes, one run, before or after sitting 12. Sitting 11's other rows passed.

1. **Removing the Jev key.** The confirm step is two buttons, `Keep` and `Remove`, at the row's right, and no sentence (`Parts stop being suggested` goes). Regular weight.
2. **The chosen day** in the Date field's month is filled in ink with the pane's color for its numeral, regular weight, not the accent. The check after the chosen tool, model and open site is ink too. The accent stays on the caret, a draft's state and the one button a form's Return presses (`Save`, `Create`); David may take that last one away.
3. **The Date field reads any reasonable date.** A writer types a date as they would anywhere, and `06/20/26` failed. `post::parse_date` takes, in any order that can be told apart: a two-digit year (`26` is 2026; always 20xx), `/`, `.` or `-` between numbers, a month's name or short name with or without a comma or year (no year means this year), `today`, `tomorrow`, `yesterday`. Two numbers that could each be the month (`06/07/26`) follow the system's order, read from `LC_TIME` as the week's first day already is (`nl_langinfo` `D_FMT`; month first where it cannot be read); when only one order is a date (`20/06/26`), that order. What was read still shows at the field's right as it is typed, which is how a writer sees a wrong guess before Return. No date crate unless it is smaller than the function; unit tests, one a form, under 100 ms.
4. **The page jumps when Draft is pressed.** Reproduce first on Xvfb and say what moves. Suspected, not checked: the switch edits the front matter, the server redraws, and the page scrolls to the caret's line (`rubric-live.js`, a smooth scroll) while its height changes by the strip's 28 points. Wanted: a change to the front matter alone never scrolls the page, and the page's top stays where it was when the strip comes or goes. If the fix is in `rubric-live.js` it changes what Neovim's preview does too; say so.
5. **Bold.** For the polish pass, not this run: every text at weight 500 or more in the app (16 places) is listed and each goes to regular unless it marks the one current item in a list.

### The page's jump on Draft: what was measured, and the fix (2026-11-29)

Steps 1 to 3 above are built. Step 4 was measured and not changed. Pressing Draft moves the page three times: the strip takes its 28 points (wanted); the cursor goes to the page one line off, since the `draft:` line came or went, and the page, still Hugo's old one with the old line numbers, smooth-scrolls about 120 points to the next block; half a second later the new page arrives, follows the caret again and scrolls back, ending about 9 points off because the pane's height changed. The cause is wider than the Draft switch: any edit that adds or removes a line above the caret sends the page the new line numbers before it has them, from Neovim too.

Decided here (David may overrule):

1. **The server holds the cursor while the page is behind.** After an edit that changes the post's count of lines, the relay in `src/server/site-process.ts` keeps the latest cursor and sends it when the page for that text has been drawn, never before. An edit inside a line holds nothing. This fixes the far jump for every editor; nothing in `rubric-live.js` changes for it.
2. **After a redraw the page moves only when it must.** When the redraw's follow finds the caret's block already in view, it does not scroll; when the block is out of view it scrolls as now. A move of the caret follows as now. This is in `rubric-live.js`, so Neovim's preview changes the same way: the page no longer re-centers on each redraw while the block being written is in view.
3. Tests: a server test that a cursor sent after a line-adding edit reaches the page only after the redraw, and that one after an in-line edit is not held; the app on Xvfb as it was measured, the page's scroll position the same 1 s after the press as before it, in both directions.

**David's recording (2026-11-29, `reference/screenshots/draft-jump.mp4`, caret on the post's first heading, read frame by frame).** Two things happen, and the measurement above saw only the first. (a) From the press to about 0.35 s: the strip, a small scroll of a few points and its return, as measured. (b) About 1.7 s after the press: the page smooth-scrolls to its very top (the site's name and the cover), rests there about 0.4 s, and smooth-scrolls back. This is the jump David means. It comes about when the 1-second autosave's write would reach Hugo (1 s, the write, a rebuild), so the suspect is the saved file causing a second draw of the page, a whole reload and not a change in place; not checked. Before points 1 and 2 above are built, reproduce (b) with the caret on the first heading and the recording running 4 s past the press, name what draws the page the second time and why it starts from the top, and fix that first: one press of Draft draws the page once, in place, and the page's scroll position 3 s after the press is what it was before it. Every other edit to a post's details (title, date, tags, cover) is checked the same way.

**Found, and built (2026-11-29).** (b) is the second press, not the autosave: in the recording the quiet line loses `Draft` and the edited dot comes back at 4.49 s, so Draft was turned off there. Turned off with the caret on the first heading, the cursor's line falls one before the old page's first marker, and `follow` scrolls to the top; the build brings it back. The autosave's write draws nothing (the server ignores a disk change to a page an editor holds), and nothing reloads. Points 1 and 2 are built: `src/server/hold.ts` (the relay holds a cursor whose page's count of lines differs from the one drawn, until Hugo's build, or 3 s), the workspace says each draw's count (`onWrote`), and `rubric-live.js` leaves a cursor that comes during a redraw to the redraw, which scrolls only when the cursor's block is out of view. On Xvfb, Draft on and off, at the first heading and mid-post, title, date and tags: the strip's 28 points in the frame of the press, then no scroll through 4.5 s. Rows in section V of `testing/TESTING.md`.

### For the polish pass: the Draft strip and the drawer's top (David, 2026-11-29)

1. **The Draft strip.** The word starts at the pane's left edge with the strip's own padding, not at the page's 7% inset. A Lucide icon before it, and the word a step larger (the interface's body size, not the caption's). The icon is David's pick from Lucide's `draft` results; suggested `pencil-line`, with `eye-off` if it should say "not published" more than "being written". `Sample` in the theme picker takes the same shape with its own icon.
2. **The drawer's top.** The site's name at the left; at the right `settings-2` (the sliders), which opens the site's form, then a gap, then the Sites icon. The name alone no longer has to be known as a button. The Sites icon changes from the globe; suggested `layout-grid`, since Sites is a screen of tiles and the globe reads as "the web" or "open in browser". Check each alone, as the icon rule says.

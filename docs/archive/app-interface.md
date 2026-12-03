# The interface pass: sitting plan

Written 2026-12-02. Branch `interface`, off `main`. Four sittings, one commit each, one merge to `main` when the pass finishes. Worked per [workflow.md](workflow.md).

The design is [interface-pass.md](interface-pass.md) and its canvas, https://claude.ai/artifact/WiyMRqf1kYt7bec9Y6SFGE (boards at `…#artboard-<name>`). The boards are HTML mockups: sizes, colors and copy are copied, the markup is not. Where this plan and the design differ, this plan holds, because it carries David's decisions of 2026-12-02 below.

## Decided (David, 2026-12-02)

1. **Option A.** `Rubric` is a document with `Text | List`. Layout stops being a screen and its foot icon goes.
2. **Draft status in both places** for this pass: at the line and in the bottom line. One set of action labels on the line, the bottom line and the panels: `Draft` (not started), `Stop` (running), `Keep` and `Reroll` (ready), `Retry` (failed).
3. **Page-kind scope: taken.** Written `on=home,pages,posts` on the part's `:::` line in `rubric.md`. Omitted means the part's default: every page for page-family parts, `posts` for post-family parts. Tag and section list pages count as Pages.
4. **`on` stays out of `catalog.yaml`.** It is a frame-level built-in setting for parts with `place === "site"`, as `look` settings are built in. No catalog version bump. It never enters Jev's `detailQuestions`.
5. **Header zones: deferred.** Today's header links screen is restyled to `A-Header` without Start and End. Search, Light and dark, and Languages stay top-level rows.
6. **Page placeholder for an undrafted `::: new:`: taken, preview only.** It never reaches published output.
7. **Site settings window: taken.** `Publish to` shows `Folder` alone. No other hosts, disabled or not, and no Accounts section.
8. **Hosts and Accounts: deferred.**
9. **Vim: a core subset in its own sitting** (sitting 4 lists it).
10. **View popover in words:** `Writing | Both | Page`. `Fit` and today's Page zoom steps (`25, 33, 50, Fit, 100, 125, 150`) stay unchanged.
11. **No grip in List.** Page order comes from fixed slots in `frame.html`. Grips stay on header links, where order is real.
12. **Frame click relay and page highlight: in this pass,** in sitting 2. Markers are gated on `hugo.IsServer`.

One thing David left open inside those answers is marked **Open** where it falls (sitting 2, post-only parts). The builder reports what it finds; it does not unlock them without David's yes.

## Out of this pass

Header Start and End zones; the same screen for Footer and Sidebar; hosts and Accounts; reordering in List; a dotted underline (Rune has solid only); Vim marks, macros, named registers, text objects, `/` search and `:` commands. The roadmap's "auto-scroll lower frame previews on the Parts preview page" falls away, since Parts no longer lists frame parts.

## What the code is today

Facts the sittings rest on, from the audit of 2026-12-02. A builder checks any it leans on.

- **No shared chrome.** Each side screen hand-builds its bar and close button (`layout.rs:935`, `parts.rs:850`, `site_theme.rs:804`, `publish.rs:547`, `settings.rs:1645`). Group headings are written four times (`drawer.rs:1072`, `layout.rs:993`, `parts.rs:920`, panel `Row::Head`). `small_button` exists twice at different sizes (`layout.rs:1142` at 26×24, `parts.rs:840` at 28×28).
- **Panels** are clamped to the writing pane (`panel.rs:495`), because the page is a native X11 child window that paints over everything right of it. A second panel sits beside the first, or replaces it when the pane is narrow.
- **Page zoom** under 100% is already truly scaled: the sheet keeps its real width (1200 or 390) and is scaled by a transform (`page.rs:80`, `state.rs:2904`). Steps today: 25, 33, 50, Fit, 100, 125, 150 (`toolbar.rs:42`).
- **Scope is not in `rubric.md`.** It is two fixed family lists (`src/server/frame.ts:67`) and one filter (`frame-list.html`, `$postOnly`, where a post is a dated page).
- **`rubric/frameEdit`** returns whole new text and cannot reorder. Unknown settings are refused (`frame.ts:334`).
- **A stand-in** must declare every setting of the built-in it stands for (`src/parts.ts:167`), and receives `.s`, `.inner`, `.page`.
- **A click on a frame part sends nothing** (`rubric-live.js`, `lineAt`). There is no path from the editor to highlight an element in the page.
- **Completion** from the server lists only unused keys and does not mark the current value (`workspace.ts:1689`). `parsePlain` (`src/core/plain.ts:32`) returns `undefined` on an incomplete token such as `::: quote si` or `::: quote size=`.
- **The caret** is Rune's own: a 1.5-point bar, color only, with no way to hide it (`crates/rune/src/runtime/paint/helpers.rs:254`). `editor::key` runs before the field's own editing (`editor.rs:194`).
- **The draft label** at a line's right end exists as text only, and is skipped when the line wraps or has no room (`lib.rs:270`).
- **An undrafted `::: new:`** passes through `preprocess` as raw text (inferred from `preprocess.ts:153`, not run).
- **Publish** builds to a folder only (`src/build.ts`). Site settings is a drawer form with Name and Address (`settings.rs:730`).
- **The typing measure** prints numbers and asserts none; its budget is a comment (`app/src/bin/typing.rs:99`).

## Shared measurements

Copied from [interface-pass.md](interface-pass.md). Sitting 1 builds these once; every later sitting uses them and adds no variants.

- **Side-screen bar:** 44 high, 8 inset. Left slot holds a name, a field or a segmented control; right slot holds 28-point ghost icon buttons, `×` always last and never circled. Drawer, Theme, Parts and Rubric use it.
- **Row:** 30 high (44 with a second line), 13 regular, 10 inset, radius 6. A 56-point trailing column for `···` and › is always reserved, so edges line up; its icons show on hover or focus. Hover, focus and selected are one fill (`hover`).
- **Group heading:** 11.5 `ink3`, 26 high, text at the bottom, 10–14 above.
- **Segmented control:** 26 high, 2 padding, each segment as wide as its words plus 12 a side, left-aligned under what it belongs to. In a panel row (label + control) it fills the row. Never full pane width.
- **Buttons:** one primary per surface, filled `ink` with `bg` text (Publish, Save, Keep where it is the main act), 28 high; secondary outlined in `line` on `pop`; everything else ghost.
- **Panel:** `pop`, 1-point `line`, radius 8, padding 4, one soft shadow. Every Tab, Draft, Reroll, completion, problem and scope panel.
- **Window bar:** 36 high, title centered, the same ghost `×`.
- **Weight:** 400 everywhere but the post title. Still at 500: `app/src/site_theme.rs:819`, `:938`, `:980`; `app/src/drawer.rs:1136`, `:1164`; the key sheet's title (`lib.rs`).
- **Tokens:** `bg`, `pane`, `pop`, `ink`, `ink2`, `ink3`, `line`, `hover`, `accent`, `on`, `fail`, `ground` (`theme.rs:193`). No new tokens.

Copy and UI rules are `workflow.md`'s: American English, the shortest factual text, never addressing the writer, Lucide SVGs only, icons before words except where this plan names words, regular weight, no ALL CAPS, no pill badges, no colored borders, instant feedback with no fades, no shortcut key caps in rows or tooltips.

## Rules for every sitting here

- Start the app with `--stub` or `RUBRIC_STUB=1`. No paid runs. No window on David's display: `--snap`, or a private Xvfb with lavapipe, against a temporary copy of the site and a temporary `XDG_CONFIG_HOME`. Stop what was started and check it is gone.
- **Visual checks:** every changed surface as a `--snap` scene in Paper and in Ink (`RUBRIC_APP_THEME=paper|ink`), inspected by eye against its board. Add a scene for each new surface beside the existing ones (`main.rs:349`).
- **Tests** assert behavior and state: what was saved, what is enabled, where the caret is. No exact sentences, no full seeded lists. Find by role, label or test id.
- **Typing measure:** `cargo run --release --features bench --bin typing -- --server`. Every typing case stays under 1 ms p95; `type_new_line` stays under 0.4 ms p95. Sittings 3 and 4 record before and after.
- The builder stops when it runs and tests pass, says how to start it, and writes no `testing/TESTING.md` rows. It spawns no reviewer.

---

## Sitting 1: shared chrome and the outer screens

**Risk: low to medium.** Mostly app-only. The medium parts are the placeholder (it touches `preprocess`, which feeds the build) and `Include` (it saves the open post).

Boards: `Chrome`, `Parts`, `Theme`, `Settings`, `Publish`, `A-Drawer`, `Band`, `KeySheet`.

### Find out first

1. Whether `rune_kit`'s `popover::raised` gives the panel's radius 8 and one soft shadow as drawn, or needs arguments changed (`lib.rs:739`).
2. What an undrafted `::: new:` renders today, by building a fixture page with one. Then where the placeholder is best gated: `hugo.IsServer` in a partial, or a preview flag into `preprocess`. Either way `rubric build` output must not contain it.
3. Whether `rubric/publishState` lists an undrafted `::: new:` line as a problem. If not, it must after this sitting.
4. Whether killing Hugo during a publish leaves the folder in a state that the next publish refuses (`Outcome::Refused`, the `.rubric-built` marker in `build.ts:28`). This decides `Cancel` (below).
5. Which panes `Ctrl+1`, `Ctrl+2` and `Ctrl+3` choose today (`toolbar.rs`, `Panes`).

### Build

- **Shared pieces** in one place (`panel.rs` or a new small module): side-screen bar, row with its reserved trailing column, group heading, segmented control, the three buttons, window bar. Replace the per-screen copies listed above. The weight fixes ride along.
- **Theme, Parts, Drawer, Settings** moved onto them. Theme's switch becomes a 26-high segmented control as wide as its words.
- **Drawer** (`A-Drawer`): foot is Theme, Parts, Settings. Sites gets its own icon, `library`, so Parts and Sites no longer share one. The Layout foot icon stays until sitting 2 removes the screen.
- **Settings:** Drafting becomes one line (tool · model · effort) with `Change…`, which opens the existing chooser. No `Vim keys` yet (sitting 4). No Accounts.
- **Site settings window** in place of the drawer form: window bar with the site's name, `Name`, `Address`, `Publish to` listing `Folder` alone with its folder, `Cancel` and a primary `Save`. The folder moves here from the Publish window.
- **Publish window** (`Publish`), the act only:
  - `To`: the folder, with `Change…` opening Site settings. Not set up, it shows the `Folder` row in place.
  - The open post, when it is a draft: `Draft` with `Leave out | Include`. Toggling it updates the displayed `With it` counts live. On `Include`, the **app** clears `draft: true` in the open post and saves it, then calls `rubric/publish`. The server never changes an open file.
  - `With it`: counts of posts and pages, and how many drafts are left out. These come from the server; add them to `rubric/publishState`.
  - `Last`, then one primary `Publish`. While building: `Building`, the time. Done: the folder with `Open` (opening the folder, as today).
  - `Cancel` while building only if check 4 shows it is clean. Otherwise leave it out.
- **View popover** (`Band`): `Writing | Both | Page` in words; a row each for Writing and Page with `−`, the percentage, `+`, and a reset shown only away from 100%; `Desktop | Phone` with icons. `Fit` and today's Page zoom steps (`25, 33, 50, Fit, 100, 125, 150`) stay unchanged. The pane keys keep choosing the panes they choose today, whatever the segments' order.
- **Page strip** (`band.rs`): the same 28-point slot on `ground`. `Draft` in `ink` with `pencil-line` and `Left out of Publish` at the right in 12 `ink2`; `Sample` in `ink2` with `eye`.
- **Placeholder:** an undrafted `::: new:` shows in the live page as a dashed box with its words, `Not drafted`, and its body. Drawn with theme slots only. Preview only.
- **Key sheet** (`KeySheet`): `Picks parts from ::: lines.` goes. In its place a small picture: the `:::` line in mono, an arrow, the quote it becomes. Then the field, `Get a key`, `Later`, `Save`.

### Tests

- Site settings: `Save` writes the name, address and folder; `Cancel` writes nothing.
- Publish with `Include`: the open post's front matter no longer has `draft: true` on disk before the build starts, and the built folder contains the post. With `Leave out`: the file is unchanged and the folder lacks it.
- `rubric/publishState` counts drafts left out, and lists an undrafted `::: new:` as a problem.
- A site with an undrafted `::: new:` built with `rubric build`: the output has no placeholder markup. The same page from the live server has it.
- Each pane key still shows the pane it showed before.
- Page zoom: stepping down from 100 and back reaches `Fit` and the same steps as before.

### Done when

Every outer screen sits on the shared pieces in Paper and Ink, with no 500 weight left outside the post title; Publish works from the window with a draft included or left out; `bun test`, `bun run typecheck`, `cargo test` and `cargo test -- --ignored` pass.

---

## Sitting 2: Rubric as a document

**Risk: high.** It changes the server's frame answers, the catalog's frame templates, and how `rubric.md` is saved while open. Full review: diff, all suites, `bun run test:slow`, typing measure.

Boards: `Main`, `A-List`, `A-Header`, `A-Change`, `A-Drawer`, `Parts`.

### Find out first

1. **Autosave from List.** `links::write_titled` (`app/src/links.rs:161`) updates `s.edit` when `rubric.md` is open and calls `state::changed`, but not `state::schedule_save`. Confirm what `changed` does, then make every List edit schedule a save.
2. **Post-only parts off posts.** For `cover`, `post-meta`, `author`, `tags`, `share`, `related`, `pager`, `comments`: does each template render safely on Home and on a page with no date, tags or author?
   - **Open, David's:** constrain these to `Posts`, or allow other kinds for the ones verified safe. Until he answers, constrain them.
3. **Where `on` is parsed.** `activeBlocks` reads only the part and its settings today. Find the one place built-in settings such as `look` are accepted for site parts, and confirm `on` can join it without touching `catalog.yaml` or `detailQuestions`.
4. **Stand-ins.** Confirm a kept stand-in header is still valid once `on` exists, since a stand-in must declare every setting of its built-in. `on` must not count as one.
5. **Markers and sticky headers.** A marker for a frame part must not wrap it, or a sticky header breaks. Try a preceding `link` element, as the writing's markers are, emitted by `rubric/frame.html` so stand-ins get it without change.
6. **What the title area does for `rubric.md`.** It has no front matter title. Find how `post.rs` handles a file that is not a managed post.

### Build

**Server and catalog**

- `on=home,pages,posts` on a frame part's line: any of the three, comma-separated. Omitted is the default above. All three written is the same as every page. An unknown kind is a problem with a fix; its code joins the `Code` union in `src/core/diagnostic.ts`.
- Kinds: Home is the home page; Posts are dated pages, as today; Pages are everything else, tag and section lists included.
- `rubric/frame` gives each part its scope and its default. `rubric/frameEdit` accepts a scope and writes or removes `on=`, leaving the line without it when the scope equals the default.
- The frame page written for Hugo carries each part's scope, and `frame-list.html` filters by it in place of `$postOnly`.
- Completion and the Neovim plugin offer `on` and its values on frame part lines. Jev is never asked about it.
- **Click relay.** Under `hugo.IsServer` only, each frame part is marked with its name. A click on one posts the part to the relay, and the server tells the editor which part. A new call from the editor tells the page to highlight one part and to clear it. Published output has no markers.

**App**

- **Drawer:** a `Rubric` row under Home with the caption `Around every page`. The Layout foot icon and the Layout screen go. `Ctrl+Shift+L` opens `Rubric` (or returns to the previous document when already in `Rubric`).
- **The document:** opens in the writing desk with the title `Rubric`, a caption (`Around every page · 6 parts`), and `Text | List` at the top right. The page pane keeps showing the page it was showing. Opening Rubric never navigates it.
- **Text** is the file.
  - Tab on an empty line opens the same `insert` panel as in a post, cut to frame parts and grouped by where they show, with `In use` on parts already there, and `Draft new part`.
  - Tab on a part's line opens the same `part-menu`, plus `Position` (`Scrolls | Stays`, presenting `header`'s existing `sticky` setting rather than duplicating it), `On` (the scope, opening its list), and `Contents` (header only, opening its links).
  - Each frame part's scope shows at the end of its `:::` line in 12 `ink3`. It is drawn, not typed, and is skipped as the draft label is when the line wraps.
- **List** is today's checklist in page order: header, banner, a `The writing` divider, the parts after it, then `Not used`. The scope is each row's caption and opens the scope list. `···` opens the same panel as Tab in Text. › opens the part's contents where it has any. No grip.
- **Scope list:** `Every page`, `Home`, `Pages`, `Posts`. The three kinds are multi-select; `Every page` clears them.
- **Both views edit the one buffer.** A List edit lands as one undo step in the open text, shows at once in Text, and schedules a save.
- **Click in the page:** on a frame part, the caret goes to its line (Text) or its row lights (List). The part whose line holds the caret, or whose row is selected, is highlighted in the page.
- **Header links** (`A-Header` without zones): a back button `Rubric` (returning to whichever view, `Text` or `List`, opened it), the title `Header`, `Scrolls | Stays`, a caption, then one list of links with grips and `−`, then `Not in it` with `+` and `Address…`. Search, Light and dark, and Languages are not rows here.
- **Parts:** writing parts and the site's own parts only, so Enter always inserts. Its last row, `Header, footer and more`, opens Rubric.

### Tests

- `on=home` on a banner: the built home page has the banner; a post and a tag page do not. `on=pages`: a tag page has it. Omitted on `tags`: only posts have it. An unknown kind gives the diagnostic.
- `frameEdit` with a scope equal to the default leaves no `on=` on the line; with another, writes it; the rest of the file is byte-for-byte unchanged.
- A site with a kept stand-in header still loads and draws it after `on` exists.
- Toggling a part in List with `rubric.md` open: the buffer changes, Text shows it, and the file on disk matches after the save delay. One undo restores the text.
- Tab on an empty line in `rubric.md` lists frame parts and no writing parts. In a post, the reverse.
- Enter on any Parts row inserts at the caret; no row leaves Parts except the last.
- A click relayed for `footer` moves the caret to the footer's line. A built site (`rubric build`) contains no frame markers.
- `bun run test:slow`, since LSP answers change.

### Done when

There is no Layout screen; everything it did is reachable from Rubric in Text or List; scope works per kind on a built site; a frame click and its highlight work both ways in the stub app on a private display; all suites pass and the typing measure is unchanged.

---

## Sitting 3: inline writing surfaces

**Risk: medium to high.** Editor UI, pointer handling over the text field, and one LSP answer. Full review with the typing measure.

Boards: `Inline-Problem`, `Inline-Complete`, `Inline-Draft`.

### Find out first

1. **Presses over the text field.** Can an element placed over `text_input` take a press, and does the editor keep focus and its caret afterward? If it cannot, say so and stop before building line buttons: the fallback is David's to choose.
2. **A panel that opens without a key.** The problem tip and completion open by themselves, with different key rules:
   - **Problem tip (passive):** arrows, `Enter` and typed keys must all reach the editor untouched (so the writer can arrow away); only `Tab` takes the fix and `Esc` dismisses.
   - **Setting completion (active):** typed keys and `Backspace` reach the editor and filter locally; `Up`/`Down`/`Right`/`Enter`/`Tab`/`Esc` drive the panel.
   Confirm `editor.rs` / `look::key` can support both without stealing keys.
3. **`rubric/part` on an incomplete line.** Confirm it answers for `::: quote` and what it gives for `::: quote si` and `::: quote size=`.
4. Record the typing measure before any change.

### Build

- **Problem at the word.** With the caret on an underlined problem, a panel under the word: the message in 12 `ink2`, then its fix as a row (`Remove color`), taken with Tab as today. It closes when the caret leaves the problem. The bottom line no longer repeats problem messages (`jev-error` and `new:` draft status stay in the bottom line).
- **Setting completion.** After a space on a `:::` line with a known part, a panel at the caret lists the part's settings, each with its current value in `ink3`. Right, or the row's ›, opens that setting's values beside it, the current one checked. Choosing writes `key=value` on the line. It is the same panel stack as Tab's.
  - The app fetches `rubric/part` once, when the caret enters or a space follows a known part name, keeps the answer, and filters it locally as the writer types. No request per keystroke.
  - If check 3 shows `rubric/part` fails on a trailing incomplete token, the server resolves the part by its name and ignores that token.
- **Draft status at the line,** right-aligned on the `::: new:` line in 12:
  - not started: `Draft` (ghost button, `pencil-line`);
  - running: `Drafting · 0:42` with `Stop`;
  - ready: `Ready` in `accent` with `Keep` and `Reroll`;
  - failed: the reason with `Retry`.
  - The line's left mark is dashed for not started and running, solid `accent` when ready, solid `fail` when failed.
  - A line that wraps or has no room shows no line status; the bottom line covers it.
- **The bottom line** stays, tightened to the board: 40 high, the state and the part's words at the left, `Reroll` and `Keep` as secondary buttons at the right.
- **One set of labels** on the line, the bottom line and the part menu: `Draft`, `Stop`, `Keep`, `Reroll`, `Retry`.

### Tests

- Caret onto an unknown setting: the fix is offered; Tab removes the setting from the text. Caret off it: Tab opens the part menu instead.
- With the tip showing, typing a character inserts it at the caret and the tip never takes it.
- After `::: quote ` the settings are offered; typing `si` narrows to `size` with no further request to the server (count requests in the stub); choosing a value leaves `size=<value>` on the line once, not twice.
- `::: quote size=` still gets values offered.
- Pressing the line's `Draft` starts the draft and the caret stays where it was. `Stop`, `Keep`, `Reroll` and `Retry` each lead to the state the same action leads to from the part menu.
- A wrapped `::: new:` line shows no line status and the bottom line still acts.

### Done when

The three surfaces match their boards in Paper and Ink; every typing case is under 1 ms p95 and `type_new_line` under 0.4 ms p95, with before and after in the report; all suites pass, `test:slow` included if an LSP answer changed.

---

## Sitting 4: Vim keys

**Risk: high.** Modal editing changes what every key does in the writing. Full review with the typing measure.

Boards: `Inline-Problem` (the block caret and `Normal`), `Settings`.

### Find out first

1. **The block caret without a new Rune pin.** Draw a block over the character under the caret from the caret's rectangle and the glyph's advance. Check: can the glyph show in `on` color over an `accent` block, and does Rune's own bar disappear inside it? Check end of line, an empty line, a wide glyph and 200% writing zoom, in consecutive frames in Ink.
   - If it cannot be done cleanly, stop and report with the options (a block under the text with the glyph in its own color; an underline caret; a Rune change). Do not change the pin without David's yes.
2. **Undo.** How `TextEdit` groups undo, and whether a multi-step change such as `cw` plus typed text can be one step.
3. **The clipboard.** Whether `y`, `d` and `p` share the system clipboard or keep their own, as the app's Cut and Copy do. Linewise yanks must paste as lines.
4. **Key order.** Where in `editor::key` the Vim layer sits, so an open panel, the drawer and the toolbar keep their keys.
5. Record the typing measure before any change.

### Build

- **A Vim engine in its own module,** pure where it can be: text, caret and a key in; text, caret, mode and register out. The editor calls it from `editor::key`. Off by default.
- **Settings:** `Vim keys` with `Off | On`.
- **Modes:** Normal, Insert, Visual by character (`v`) and by line (`V`). Turned on, the writing starts in Normal.
- **Motions:** `h j k l`, `w b e`, `0 ^ $`, `gg G`, `f t F T` with `;`, `%`.
- **Operators and edits:** `d c y` with any motion above and doubled (`dd cc yy`); `x`; `p P`; `o O`; `a A i I`; `r`; `u` and `Ctrl+r`; counts (`3j`, `2dw`).
- **`.`** only if it falls out of the engine cleanly; otherwise it is left out and the report says so.
- **Indicator:** outside Insert the caret is a block, and the mode's word (`Normal`, `Visual`) sits at the writing pane's bottom left in 12 `ink3`. Nothing shows in Insert.
- **Esc:** an open panel or popover closes first. Otherwise Insert and Visual return to Normal. In `Rubric`, Esc never leaves the document.
- **With the rest of the editor:** Tab keeps its meaning in every mode (the part menu, a fix, completion). In Normal, typed letters never reach the text, ghost text is not offered, and the closing `:::` is still added when `o` or Insert typing opens a part. The title field is not modal.

### Tests

- The engine, directly and fast: each motion and operator on small texts, with counts, at the start and end of a line and of the text, on empty lines, and across multi-byte characters. Caret and text asserted.
- `dd` then `p` puts the line back as a line. `yw` then `P` pastes in place.
- `u` after `cw` and typing restores the word in one step (or as many as check 2 allows, stated).
- Through the app: with Vim on, `j` in Normal moves the caret and changes no text; `i`, a letter, Esc leaves the letter and Normal mode.
- Esc with a panel open closes the panel and keeps the mode. Esc in `Rubric` stays in `Rubric`.
- With Vim off, every existing editor test passes unchanged.
- Add a typing case for Insert with Vim on, and one for Normal motions.

### Done when

The listed keys work in posts and in Rubric; the caret and indicator match the board in Paper and Ink, or the fallback is agreed; with Vim off nothing changed; every typing case is under 1 ms p95 and `type_new_line` under 0.4 ms p95 with Vim on and off; all suites pass.

---

## After the pass

The reviewer records what David keeps in `testing/TESTING.md`, moves the interface list's finished items out of `roadmap.md`, updates `CLAUDE.md`'s State line, and archives this file and `interface-pass.md` to `docs/archive/` once merged.

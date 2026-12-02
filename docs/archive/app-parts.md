# Parts: the catalog and the writer's own, as a screen

Roadmap step 7 ([roadmap.md](roadmap.md)). Planned 2026-12-01 with David. Done when every part, in the writing or around it, can be found, drafted or changed without knowing its name or opening a terminal. Two sittings on branch `parts`, worked per [workflow.md](workflow.md), both reviewed as high-risk (each touches the server).

## What is known, checked 2026-12-01

- **Listing and inserting exist for a line.** `rubric/parts` answers the site's own parts, then the catalog's in its 7 groups, or Jev's order when given words, filtered to the open file's place. `Insert part…` (`app/src/insert.rs`) filters by name and description and asks Jev after a pause.
- **Drafting and changing exist for the writing.** `rubric/draft` (build, reroll, take, keep, cancel, stop, remove, plain, everywhere) with the app's menus (`app/src/draft.rs`, `app/src/part.rs`). `Remove` moves a part to `.rubric/logs/removed/` (`putAway`, `src/parts.ts`). Every request is `uri` + `line`; nothing is addressed by name.
- **The record.** `.rubric/logs/drafts.jsonl` holds each draft's words, start time, name and outcome (`kept for the site`, `kept as a variant`, …).
- **Own frame parts are refused.** `parseOwnPart` throws for anything but `place: writing` (`src/core/catalog.ts:246`). `Part.for` is already parsed, `rubric/frame` already lists own frame parts beside the one they stand for, and `frameEdit` already switches the other off and moves the body (`src/server/frame.ts`).
- **A stand-in would not be drawn.** `rubric/frame.html` places frame parts by name in `$places`, with `sidebar` and `page-contents` special-cased; `baseof.html` asks `frame-has "header"` and `"footer"` by name before drawing the plain fallbacks; `hide` names parts by name.
- **Drafting is off in `rubric.md`.** `src/server/workspace.ts` returns nothing for the site document at the draft offer (near line 645), `#ownPart` (823), `look` (1098), `#newNotes` (1531) and the fixed-part note (1992). `changeable()` (`src/parts.ts`) requires `place: writing` and no script.
- **The brief and the check know only the writing.** `brief()` lists writing parts; `hugoCheck` draws a draft in a page body (`src/server/draft.ts`).
- **Scripts.** `sidebar`, `search`, `theme-switch` and `reading-progress` have one, and a site's part brings none. The sidebar's (489 bytes) closes the phone drawer when the screen widens; the drawer works without it.
- **`rubric.md` in the app.** Only one block opens (`Post::Block`, `state::open_block`), with `‹ Layout` in the bar. `Post::Raw` is a document with no details. The server already treats `rubric.md` as a document (Neovim opens it), and Layout writes into the open text when it is open (`layout::in_rubric`).
- **No per-part preview.** `samples.yaml` and each part's `body` say what to show in a part. The theme picker's sample post (`src/server/sample.ts`) is drawn into `content/` only, never listed, never built.
- **The drawer's foot** reserves Parts (`app/src/drawer.rs:940`); the design has the `layout-grid` button and an empty `parts` state.

## Decisions (David, 2026-12-01)

| What | Decision |
|---|---|
| Where Parts lives | A pane in the writing pane's place, as Layout. The drawer's `Parts` button toggles it; `×` at its top right closes it |
| Preview | The page pane draws the selected part with its sample in the site's theme, on an isolated page like the theme picker's sample: never a real page, never in `pages/`, `rubric/pages`, or published output. No thumbnails |
| Grouping | `On this site` first (newest first, each with its date and the words asked, variants under their part), then the catalog's 7 groups, then one group for frame parts |
| Search | Instant over name, description and the words asked. Jev only after a pause with no match, as `Insert part…` |
| Insert | Enter puts the part at the caret line of the document that was open and returns to the writing. A frame part's action opens Layout at it |
| New and changed parts off a line | A draft always lives on a line. Parts and Layout write the line (`::: new: words`, or the part's line with its change) and the existing menus take over |
| What a frame part stands for | Every own frame part names one built-in in `for:`. The drafter writes it from the words, the check refuses a missing or unknown one, and Layout starts the words with the part's name |
| Which frame parts can change | The writing's rule (no script, passes the drawing checks), plus `sidebar`, whose stand-in keeps the built-in's script. `search`, `theme-switch` and `reading-progress` stay fixed |
| Removing own parts | `Remove` in the row's `···`, confirmed with `Remove` / `Keep`, the use count shown only above zero. No restore UI |
| `rubric.md` | An icon button in Layout's bar, tip `Edit rubric.md`. It switches to the writing pane with `‹ Layout` in the toolbar, as a frame block does today. No drawer row |
| Left out | The page's right-click menu; "keep for every theme" from the Parts screen |
| Paid | One real header draft at most in sitting 1, asked first |
| Design | No round. Follow the theme picker, Layout and drawer patterns; all panes are polished together in the interface pass |

Planner's calls, cheap to reverse, David to confirm at review: a frame part is never offered "keep for every theme" in this step; Layout gets no drafting row, since a draft is watched on its line in `rubric.md`.

## Sitting 1: frame parts and `rubric.md` (server, layouts, app)

### Find out first, each reported before it is built on

1. Every place the layouts name a frame part: `frame.html`'s `$places` and its two special cases, `baseof.html`'s fallbacks and script and CSS loading, `page.html`'s cover, `frame-list.html`'s `hide`, the header's tools slot. As a list.
2. Whether `variant=` on a frame line in `rubric.md` draws the variant today, from `frame()` through the sidecar to `draw.html`.
3. What a drawing of each changeable frame part is given (`.s`, `.inner`, `.page`) and what it must keep working: the header's links with `aria-current`, its tools slot, the site's name; the sidebar's phone drawer and how its script finds it.
4. Which built-in frame parts pass `drawingProblems` as they are. The list is what Layout offers `Change…` on.

### Server and layouts

5. **Own frame parts.** `parseOwnPart` accepts `place: site` when `for:` names a built-in frame part that can change; a variant (`header--name`) needs none. The error for a missing or unknown `for` names the choices.
6. **Drawn by what they stand for.** The layouts place a frame part by its family: itself, the part an own part is `for`, the part a variant is of. The fallbacks, `hide`, and a page's `Leave out` go by family too, so hiding the header hides its stand-in. The sidebar's stand-in or variant loads the built-in's script. No catalog value or description changes, so no version bump.
7. **`changeable` for the frame** per the decision, from one function used by the server, the check and `rubric/frame`.
8. **A stand-in keeps the built-in's settings.** As a variant must (`missingSettings`), so Layout's switches and `frameEdit` keep working on it.
9. **Drafting in `rubric.md`.** The five places above stop refusing the site document. A words line that nothing fits offers a draft; a `::: new:` line gets its note, its menu's view, builds, takes, reroll, stop and cancel; a frame part's line gets `Change…` (a variant), another take when it is the site's own, and `Remove`. Jev is asked only what it is asked today.
10. **A frame draft on screen.** While its line shows it, the draft is drawn in its family's place and the part it stands for is not, on every page.
11. **Keep.** A kept frame part goes to `parts/<name>/`. Its line becomes the part's block, and the block it stands for is taken out with its body moved across when the new block is empty (the header's links), as `frameEdit`'s switch does. The server answers the new text; the editor writes it. `global` is refused for a frame part.
12. **The brief for the frame.** What the part stands for and where it is drawn, what its drawing is given, what it must keep (find-out 3), the built-in's files as the starting point, the settings it must keep, and `for:` in `part.yaml`. The rules for the writing that do not apply to the frame are left out.
13. **The check.** `checkDraft` holds a frame draft to `for:`, the settings, the drawing rules, and a Hugo build that draws it in its place around a page, with links in a header's body.
14. **The stub drafter** answers a frame request with a part that passes the check: for a header, one that draws the block's links.
15. **`rubric/frame`** says for each part whether it can change.

### App

16. **`rubric.md` whole.** A Lucide icon button in Layout's bar (accessible name and tip `Edit rubric.md`) opens the file in the writing pane as a document with no title or date, `‹ Layout` in the toolbar. It saves as a post saves and meets a change on disk as a block does. The page stays on the one last shown. Layout's own changes keep landing in the open text.
17. **The same menus there.** In `rubric.md`: Tab on an empty line lists frame parts and `New part…`; a part's line opens its settings, `Change…`, takes and `Remove`; a `new:` line opens the draft menus. A kept frame part's new text replaces the open text in one undoable edit.
18. **Layout's rows.** A part that can change gets `···` with `Change…` and `New…`. `Change…` switches the part on if it is off, opens `rubric.md` with the caret on its line and the change field open. `New…` asks for words in the existing field, starting with the part's name (`header `), writes the `::: new:` block at the end of `rubric.md`, and opens it there with the draft menu. An own frame part's row shows beside the built-in it stands for, as `rubric/frame` already orders them, and switching one on switches the other off.

### Tests

- `bun test`: an own part with `for: header` is read, and one with no `for` or an unknown one is a problem; a stand-in header draws the site's links and the plain header does not draw beside it; `hide: header` hides the stand-in; switching between the built-in and the stand-in keeps the links byte for byte; a stub draft from a `new:` line in `rubric.md` reaches ready, and keep answers a text with the part's block in, the stood-for block out, and every other byte kept; a variant of a frame part draws on its line only; a frame draft missing a built-in setting is refused; `global` is refused; a frame part is never in a page's `rubric/parts` nor a writing part in `rubric.md`'s; `search` is not changeable and `sidebar` is.
- `cargo test`: opening `rubric.md` whole holds the file's exact text and saves it back unchanged; `‹ Layout` returns to Layout and the document it opened from; a Layout switch while `rubric.md` is open changes the open text and not the disk; `New…` leaves a `new:` line whose words start with the part's name.
- `cargo test -- --ignored` and `bun run test:slow`: server answers and `rubric.md` handling changed for both editors.

### The paid check

Asked before it runs: one real draft of a header from `rubric.md` on a private display, looked at in Paper and Ink at three widths, its cost and time reported. Jev calls counted, 20 at most.

## Sitting 2: the Parts screen (server and app)

### Server

1. **`rubric/library`** (name it once): every part the site can use, with no Jev call. For each: name, readable name, description, kind (catalog, own, variant), place, group, what it stands for or is a variant of, whether it takes writing, whether it can change, and for an own part its date and the words asked (from `drafts.jsonl`'s kept lines, else the folder's time), and how many blocks on how many pages use it. Own parts newest first.
2. **Words.** With `words`, the writing's parts in Jev's order, as `rubric/parts` does; asked once after a pause and only when nothing matches locally.
3. **`rubric/libraryRemove { name }`**: what `remove` does for a line, by name: the part and its variants to `.rubric/logs/removed/`, its takes forgotten, every open document redrawn.
4. **The preview page.** `rubric/libraryPreview { name? }` draws one part alone with its sample (`samples.yaml`, else its `body`) in the site's theme, on a page of its own beside the theme picker's sample: in `content/` only, never listed, never in `rubric/pages`, the build or the publish tree, taken away when the pane closes or the server leaves. A frame part is drawn in its place around that page only. Find out first how one page gets a frame the others do not, and report it. It answers the page's address.

### App

5. **The pane.** `Parts` at the drawer's foot (Lucide `layout-grid`) toggles it, in the writing pane's place and as a column in page-only view, as Layout. `×` at its top right. A search field with the focus, the groups per the decision, one row a part: its readable name, and for an own part its date and the words asked.
6. **Looking.** The arrow keys and the pointer move the selection; the page pane shows the selected part's preview page. Closing the pane puts the page back on the one it showed.
7. **Search.** Rows filter as each character is typed over name, description and words asked. With no match, after the pause, Jev's order; with still none, the one row is `New part` with the typed words.
8. **Insert.** Enter or a press on a writing part puts it on the caret's line of the document that was open (the line itself when empty, a new one below when not), with its closing line unless it takes nothing, closes the pane and returns to the writing. A frame part opens Layout at its row. With no document open that the part's place fits, the row does nothing.
9. **`···` on a row.** `Change…` where the part can change: a writing part is inserted as in 8 with the change field open; a frame part goes sitting 1's way through `rubric.md`. `Remove` on an own part: `Remove` / `Keep`, with the use count only above zero.
10. **`New part`** by the search field: the existing words field, then a `::: new: words` line at the caret of the open document, the pane closed, the draft menu open.

### Tests

- `bun test`: the library lists a kept part with its words and date from the record, a variant under its part, and a use count from open text; remove by name moves the part and its variants and leaves pages' lines unknown; the preview page is not in `rubric/pages`, not in a build's output, and gone after it is closed; a frame part's preview does not change another page's frame.
- `cargo test`: the foot button and `×` open and close the pane and restore the view and the page; the filter finds a part by a word only in what was asked for; Enter on an empty caret line leaves the part's opening and closing lines there and the writing focused; Enter with a written line adds below it; a frame part opens Layout; `Remove` with `Keep` removes nothing.
- `cargo test -- --ignored`: the library, preview and remove against the stub server.

## Not in this step

The page's right-click menu. Keep for every theme from Parts, and for frame parts at all. Restoring a removed part. A drafting row in Layout. Thumbnails. Feel and polish of the pane, which go to the interface pass list in [roadmap.md](roadmap.md).

## Checks before reporting, each sitting

`bun run typecheck`, `bun test`, `cargo test` and `cargo test -- --ignored` in `app/`, `bun run test:slow` in sitting 1. Screenshots of each new state in Paper and Ink from `--snap` or a private Xvfb, started with `--stub` against a temporary copy of the site and a temporary `XDG_CONFIG_HOME`. Every process started is stopped and checked gone. Nothing committed by the builder.

## Review

Full, both sittings: the diff, all suites, and the typing measure (`cargo run --release --features bench --bin typing -- --server`), since both change what the server does with open text.

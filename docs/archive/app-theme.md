# The app's theme picker

After the shell (`docs/app-shell.md`), the first step toward a whole app: a writer chooses how the site looks, in the app. Picker only (David, 2026-11-29); the theme builder is a slice of its own, later. This file holds the brief for the designer; the build plan is added here once the round is reviewed.

## What exists

- 72 themes in `catalogs/universal/themes.yaml`, each a name and one sentence, with a picture of a sample post's first screen (`catalogs/universal/previews/<theme>.png`), its colors and its fonts.
- The server lists them (`rubric/themes`), restyles the writer's own pages while one is looked at (`rubric/previewTheme`), and orders the list by words through one Jev question. The choice is one line in the site's `rubric.md` (`::: theme paper`). All of it works from Neovim (`docs/plan.md`, "Themes").
- The app has no screen for it. The drawer's foot holds one icon, the gear.
- A theme is one palette, one pairing of fonts and one scale of sizes and spacing (72 palettes, 21 pairings, 25 scales in `catalogs/universal/themes/`); the theme line can swap a piece (`::: theme paper palette=dracula`), and the server lists each kind as it lists themes.
- Not built on the server: a sample page for a site with nothing written (`docs/plan.md`, "Themes", last point). The app's picker needs it, so the build plan starts there.

## The Neovim picker, which David likes and the app starts from

`editors/nvim/lua/rubric/themes.lua`, a snacks.nvim picker. A narrow list of names at the left, with `dark` in gray after a dark theme's name; a field above it that filters by name and sentence as it is typed. At the right, for the theme under the cursor: its picture, its name, two rows of color blocks with each color's name under it (paper, ink, accent, muted, rule, tint, band), then `Type`, `Size` and `Pieces` as three short lines, then its one sentence. Moving through the list restyles the writer's pages in the browser; Return writes the choice; Esc puts the theme back. With words on the line the title says what the list was ordered by.

## The brief, as sent (2026-11-29)

**Start from the Neovim picker**, described here, which David uses and likes: a narrow list of names at the left with a filter field above it, and beside it, for the highlighted theme, a picture, its colors as blocks, its type and its one sentence; moving through the list restyles the real page. Carry that into the app: the list of names, the instant filter, and looking by moving. The app has what Neovim lacks, the writer's own page beside the list, restyled as the list is walked, so say what the picture is still for (seeing many at once, or a site with no post) and what of the colors, type and sentence stays, under the fewer-words rule. Where the points below leave a choice open, the Neovim picker's answer is the default.

Design the theme picker for Rubric's app in RubricWindow, replacing the earlier "Theme picker" screen, and list its states in the Overview under a group "Theme". Leave the theme builder as it is; it is not in this round. Keep every token, font, spacing and motion rule. Reuse the panel rows and the Sites screen's pieces where they fit.

What it is for: a writer picks the look of the published site from 72 designed themes. A name means nothing until it is seen, so the writer looks and picks. Each theme has a name, one sentence, a small picture of a sample post, its colors and its fonts. While a theme is looked at, the page pane shows the writer's own post in that theme; leaving without choosing puts the site's theme back.

Rules across the round, David's, and a failed review when broken:

- **Every icon is a Lucide icon** (lucide.dev), named in the Overview beside its control. None is drawn by hand. Check what each reads as alone.
- **An icon where an icon says it, and the fewest words.** No label that repeats what a picture shows. No sentence where a word will do.
- **Keys live in tips**, after the control's name, except in a menu's rows.
- **Never capitals**, and no pills or badges.
- Text states the action or the fact and never addresses the writer. Very few animations, nothing loops.

Design these:

1. **How it is reached.** The Theme icon in the drawer's foot, left of the gear's side (Lucide `palette` unless another reads better). Say what else reaches it, if anything, and its key.
2. **Where it lives.** The writer's own page is the preview, and nothing may be drawn over the page pane. Decide between the picker in the drawer's column, in the writing pane's place, or its own screen with the page beside it, and say why. It must work at the window's narrow width and in page-only view.
3. **72 themes, seen quickly.** Pictures first. Decide grid or list, how many are seen at once, what a tile or row shows beyond the picture (the name; whether the sentence, colors and fonts are shown always, on the highlighted one, or never), and how light and dark themes are told apart without a label.
4. **Finding one.** A field: typing filters at once by name and sentence; words that match no name order the whole list by fit (`warm and bookish`), every theme still there. Say how the two are told apart, or why they need not be.
5. **Looking and choosing.** The highlighted theme restyles the page. Return or a press chooses it, the screen closes and the writing is back. Esc leaves with the site's theme unchanged. The site's current theme is marked.
6. **States.** Open with the current theme marked; one highlighted that is not the current; the field with a filter; ordered by words; nothing matches; pictures still loading; the order could not be asked (the list stays, unordered); a site with no post yet (a sample page stands in); the theme chosen and the screen gone. In Paper, and the main state in Ink too. Linux keys beside the Mac's.
7. **Not the app's theme.** Settings has "App theme" (how the app looks). Say how a writer never confuses the two: the name of this screen, the icon, and where each lives.

8. **The first day, with nothing written.** The theme is most often chosen right after a site is made, before there is a post: the page beside the list would be empty. A sample post stands in (a title, a few paragraphs, a quote, a list, an image), restyled as the list is walked, and is never part of the site. Design this as the main case, not an exception: what the writer sees, and how they can tell it is a sample and not their writing, without a sentence saying so.
9. **Two steps: the theme, then its colors.** A theme sets the whole look (layout, type, spacing, colors). After it, the writer may swap its colors alone for another of the 72 palettes, keeping the rest; Neovim does this with a second list of the same kind. Design the second step: how it is reached from the first (and later, on its own), a palette shown as its colors and not a picture, the page restyled as the list is walked, the theme's own colors marked as where it started and how to get back to them. Either can be changed again at any time, from the same icon: a site a year old opens the picker with its theme and its colors marked, and changing one keeps the other where it can. A writer who wants only step one never has to see step two. Say whether fonts (21) and spacing (25) belong beside colors as the same kind of step, or wait for the builder.

Not in the round: the theme builder; making a theme from words or from a site; Parts; Publish.

At the end: the Menus table's rows for this screen, the words that went, the decisions David might overrule, and what could not be settled.

## The round, reviewed (2026-11-30)

The designer's round is in the artifact at version `1795974065-404a`; its cards are `reference/rubric-design/shots-theme/` (`labels.tsv` names each). It passes, and is built as drawn but for the changes under "Decisions".

What it is: the picker takes the writing pane's place, with the page beside it as the preview. A switch at the top, `Theme` and `Colors`. Under it one field, then a list. A theme's row is three blocks of its colors (paper, ink, accent), its name and its one sentence; the site's theme has a check at the row's end; the row looked at is shaded. Walking the list restyles the page. Return or a press chooses and the screen goes; Esc leaves the site as it was. No pictures: the page is the picture. With no post written, a sample post stands in and the strip above the page reads `Sample` where a draft's reads `Draft`. `Colors` is the same list for the 72 palettes: five blocks and a name, the theme's own colors first with a rule under them. In a narrow pane a row is the blocks and the name, and the sentence shows under the row looked at only. In page-only view the list takes a column at the left and the page gives it up.

### What is known, checked 2026-11-30

- `rubric/themes` (`src/server/main.ts:340`) answers only for an open document, and takes the words to order by from the theme line at `line` in it. The app has no `rubric.md` open and its words are typed in a field.
- `rubric/previewTheme` restyles every page until it is sent with no theme. It needs nothing new.
- In Neovim the choice is an edit to the open `rubric.md`, which the editor saves. The server writes only `content/` and `.rubric/`, so the app writes `rubric.md` itself, as it writes `hugo.toml` (`app/src/settings.rs`, `write_hugo_lines`: only the lines it owns change).
- The sample page is not built on the server (`docs/plan.md`, "Themes", last point).
- The strip above the page is one element with its word as a parameter (`app/src/band.rs`, sitting 11's decision).
- Ordering by words is one Jev question a query. The tests and the stand-in use the stub's ranker; nothing live runs unasked.

### Decisions, made here (David may overrule any)

| What | Decision | Why |
|---|---|---|
| A row's sentence | On every row when the pane is wide, under the highlighted row only when narrow, as drawn | Settles the question left open in `app-shell.md` |
| Pictures | None. The 72 previews stay for Neovim | The page is the picture |
| The key | `Ctrl+Shift+T` opens it (the Mac's `⌘⇧T`); shown nowhere | Keys are shown nowhere in the app (David, 2026-11-29) |
| The title | The toolbar reads `Theme` while it is open | As drawn |
| `Publish` in the toolbar | Not drawn, as today | It does nothing yet |
| Who writes the choice | The app, into `rubric.md`: the theme line replaced or added, every other byte kept | The server never writes the writer's files |
| A palette chosen | `palette=<name>` on the theme line; the theme's own palette removes it | The line Neovim writes |
| Choosing a theme with a swapped palette | The swap is dropped | A new theme starts as its designer made it |
| The field, typing | Filters by name and sentence at once. When nothing matches and there is a space or four letters, the whole list is ordered by fit after 300 ms without a key, and the field's icon changes | One Jev question a pause, never one a key |
| `Sample` | Shown when the site has no post, in the frame the page already uses; a press in it moves nothing | Sitting 17's find-out lists what it needs |
| Fonts and spacing | Not in the picker | They wait for the builder |
| The themes' names | Sitting 18 lists the ones that read badly or alike; David decides; none is renamed in these sittings | A name is in writers' `rubric.md` files and in what Jev reads |

### Sitting 18: the server's part (David's Opus session; full review)

Find out first, and report each before building on it:
1. Whether a change to `rubric.md` on disk, with no editor holding it open, restyles the site (`workspace.ts:205` and `:308` suggest so). If not, that is built here.
2. What `previewTheme` does when the choice then lands in `rubric.md`: no frame in the old theme between the two.
3. The names: read `catalogs/universal/themes.yaml` and list names that are near another, misleading for what the theme looks like, or hard to say. Report only.

Build:
4. **The list without a document.** `rubric/themes` takes `{ site: true, words?: string }` beside its present form: the list for the site, `current` read from the site's theme line, and ordered by `words` when given, with the same `ranked` and `error` fields. The present form does not change, and Neovim is not touched.
5. **The palettes** in the same answer if they are not there already: name and the five colors, the theme's own marked.
6. **The sample page.** A post that is never part of the site: a title, a date, a few paragraphs, a quote, a list, an image, a heading. Served at one fixed address by the site's Hugo only while a preview asks for it, restyled by `previewTheme` like any page, never written under the writer's `pages/`, never in `rubric build`'s output, never in `rubric/pages`. `rubric/themes` says whether the site has a post, and gives the sample's address when it has none.
7. Tests: the list for a site with no document open; order by words with the stub; an order that fails leaves the list whole with `error`; the sample is served, restyled, absent from a build and from the page list; the present form of `rubric/themes` answers as before.

Checks: `bun run typecheck`, `bun test`, `bun run test:slow` (the answers to an editor change). Stop and report if the sample cannot be served without writing into the writer's folders, or if step 1 needs a watcher the server does not have.

### Sitting 18, as built (2026-11-30)

- **The request.** `rubric/themes { site: true, words?: string }` answers `{ themes, palette, pairing, scale, current: { name, palette?, pairing?, scale? }, post: boolean, sample?: "/posts/rubric-sample/", ranked?, error? }`. `current` is the theme line's, else `hugo.toml`'s, else `paper`. A palette is a name, a scheme and eight colors; the app draws five of them. The form with a document answers as before.
- **A change to `rubric.md` on disk restyles the site** through the watcher, with no editor holding it. Nothing was built for it.
- **No frame in the old theme on choosing:** when the list closes and no editor holds `rubric.md`, the server reads it from disk before it redraws. So the app writes `rubric.md` first, whole and by rename, and only then sends `rubric/previewTheme` with no theme.
- **The sample** is `content/posts/rubric-sample/` (a page and a picture), drawn on the first `site` request while the site has no post, never listed, and removed when a post exists, when the server stops and by `rubric build`. It stays while the site has no post, not only while the picker is open, which is what sitting 20 wants.
- **The names** were read and nothing renamed; the report is in "The themes' names" below.

### The themes' names (sitting 18's report; David's to decide)

The 72 names are the imported themes' own, and many say nothing to a writer or mislead: `m10c`, `xmin`, `hextra`, `geekdoc`, `loveit`, `anatole`, `yinyang`, `base16-*`; `book` (a documentation layout), `coder` (nothing code-like), `schematic` (a book serif); `paper`, `papermod` and `papercolor-*` look nothing alike; twenty Risotto themes (`dracula`, `gruvbox-*`, `catppuccin-*`) are one monospace layout; `windows-95` is the dark one; `github`, `windows-95` and `material` are brands. Two sentences read "a ochre" and "a olive". A rename changes what Jev reads and what a site's `rubric.md` says, so it bumps the catalog's version and needs the old names kept as aliases. Recommended: its own short run before launch, after the picker shows the list for what it is.

### Sitting 19: the picker (app; review by risk, except the write to `rubric.md`)

1. The palette icon in the drawer's foot, left of the gear; `Ctrl+Shift+T`. Its tip is `Theme`.
2. The screen in the writing pane's place: the switch, the field, the list as drawn, the check, the shaded row. Up, Down, Page Up, Page Down, Home and End walk it; the pointer over a row does not restyle, a press chooses.
3. Looking: the row walked to is sent with `rubric/previewTheme`, the last one wins, and the page keeps its last look until the new one is drawn. Esc, the toolbar's close or any way out sends it with no theme.
4. Choosing: the app writes the theme line (`settings.rs`, beside `write_hugo_lines`; whole, by rename), then sends `rubric/previewTheme` with no theme, in that order; the screen goes, the writing and its caret are back as they were. A failed write says so in the status line and the site is left as it was.
5. The field: the filter, the order by fit, nothing matching, the order that could not be asked with `Retry`.
6. Tests: the line written for a site with no theme line, with one, with one that has a palette swap and with other lines around it, byte for byte; Esc sends the preview off and writes nothing; a late answer to an older query is dropped; the caret and the text are untouched by a visit.

### Sitting 19, as built, and David's notes on it (2026-11-30)

Built as planned; David ran it natively and keeps it. Decided in the build: names are shown capitalized with spaces (`Gruvbox dark`) and the filter matches either form; choosing replaces the whole theme line, dropping every swapped piece; choosing the site's own theme writes nothing; opened from writing only or page only, both panes show until it closes; no hover shade on a row; `Colors` is drawn dimmed until sitting 20; `Ctrl+T`, the post's details and the writing's zoom do nothing while it is open. The line writer (`settings::with_theme_line`) reads `rubric.md` by the server's rules in `src/core/scan.ts` (front matter, code fences, which line is the theme line) and was read against them in review.

David's notes, which change the plan:
- **Choosing does not close it.** A press on a row, or Return, chooses: the line is written, the check moves, the page stays in that theme, and the picker stays open. Esc or a close control closes it, with the last choice kept; a row only looked at and not chosen is put back to the checked one. This replaces "the screen closes" in the brief's point 5 and in sitting 19's step 4.
- **A close control:** Lucide `x` at the right end of the switch's row, tip `Close`.
- **A Down feels late.** The row looked at moves in the key's own handler (`walk_to`), so the frame after the key should show it. Not measured. Suspects: the page's restyle (every page rebuilt and reloaded, at 1200 points in the scaled frame) holding up the window's frames, or the page's own lag (100 ms before the server writes, Hugo's 500 ms tick) read as the list's.
- **The real sentences are long and lowercase** and are cut off in every row. With the names, one pass over the catalog's text, later ("The themes' names").
- A site with no post could not be tried: sitting 20.

### Sitting 20: colors, the first day, the narrow forms (app; review by risk)

0. **Find out first, and report before fixing:** measure a Down in the picker from the key to the frame that shows the row moved, with the typing measure's method, three ways: the page idle; the page restyling from the Down before; Down held. The budget is one frame. If the restyle holds up the window's frames, say where the time goes (the web view's load on the shared display, the app handling `loaded`, the frame's sizing) and fix it in the app if it can be fixed there; a fix that needs the server (restyling in place without a reload) is reported, not built.
0b. **Choosing does not close** (David's notes above): a press or Return writes, moves the check and stays; Esc and the `x` close, keeping the last choice and putting back a row only looked at. The tests that pinned closing on choose are rewritten to this.
1. `Colors`: the palettes, the theme's own first and checked until another is chosen; walking restyles; choosing writes `palette=`.
2. The first day: with no post the page shows the sample and the strip reads `Sample`. Making a site ends in the picker.
3. The narrow pane's rows, and page-only view's column.
4. Tests: `palette=` written and removed; the strip's word; a press in the sample moves nothing.

Each sitting: stop when it runs, say how to see each change, write no rows or records. The typing measure's numbers must not rise.

### Sitting 20, David's notes, and sitting 21 (2026-11-30)

David ran sitting 20 natively. The shade, staying open, `Colors` and the narrow rows are kept. Two things were wrong:

- **The sample never shows for a new site.** `rubric new` writes `pages/posts/first.md` (a title and a date, no body), so a new site has a post and "no post" is never true on the first day. What the writer sees is a title, a date and the footer. And the sample as built is thinner than what Neovim's pictures show, which are drawn from the catalog's `page/sample.md` (a lead, prose, a quote, a callout, headings).
- **Going to page only with the picker open closes it.** It should stay, as the column.

Decided here (David may overrule):

| What | Decision | Why |
|---|---|---|
| The sample's text | The catalog's `page/sample.md`, the page the previews are drawn from, with its picture | One sample, the one the themes were judged on |
| When the sample is there | Always available: `rubric/themes { site: true }` always draws it and gives its address. `post` stays in the answer | A writer with one short post also wants to see a quote and a callout in a theme |
| What the picker shows | The sample when the open post's body is under 50 words, else the writer's page. A control flips between the two and the flip holds until the picker closes | The first day shows something worth judging; a year-old site shows itself |
| The control | One icon at the right of the switch's row, before the `x`: Lucide `file-text`, tip `Sample`, shaded while the sample shows | An icon where it says it |
| The strip | `Sample` while the sample shows; the post's own (`Draft` or none) otherwise | As built |
| View changes while open | Page only keeps the picker as its column, both panes keeps it in the writing pane's place; writing only does nothing while it is open | The writer is choosing a look and needs the page |

Sitting 21 is two small runs started by the planner: the server's (the sample's text and always giving it; full review) and the app's (the default, the control, the view changes).

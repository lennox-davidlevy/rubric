# The site: pages, tags and what is around the writing

Roadmap step 5 ([roadmap.md](roadmap.md)). Planned 2026-11-30 with David. Done when a new site has a header with links, a footer and a home page worth publishing, and each can be changed without a terminal. Worked per [workflow.md](workflow.md), with one change: **a design round comes first**, and its review may change the sittings below before any is built.

Not everything here is built in this step. The step builds the ground so that the rest is added later without redrawing a screen or moving where something is stored. "Later, on this ground" at the end lists what waits.

## The writer this is for

A blogger learning to cook. They make a site, pick a theme, and want an About page, posts, and posts sorted by what they are about: cooking, raising kids, technology. They have never heard of a frame, a front matter or a menu, and never type an address.

## The model

Four things a writer makes:

| Thing | How many | How |
|---|---|---|
| Home | One, made with the site | The top of the drawer. Never made, never deleted |
| Pages | A few (About) | `New page`. A new page joins the header |
| Posts | Many | `New post` |
| Tags | A few | Typed in a post's details. Listed in the drawer |

Two things that wrap them. A post is a page: it has everything in the first group, and the second group on top. The server already makes this split (`$postOnly`, `catalogs/universal/layouts/_partials/rubric/frame-list.html`):

| Around | Parts |
|---|---|
| Every page | header, banner, footer, sidebar, breadcrumbs, search, the light and dark switch, languages, social links, page contents, reading progress |
| Every post | cover, date and reading time (`post-meta`), author, tags, share, related, next and previous (`pager`), comments |

Three places a writer changes things, one job each:

| Place | Holds | State |
|---|---|---|
| Theme | How the site looks | Built ([archive/app-theme.md](archive/app-theme.md)) |
| The list of what is around the writing | What every page and every post has | This step |
| A page's details | Title, date, tags, and what this one page leaves out | Built, but for the last |

## What is there today, read from the code 2026-11-30

| What | Today |
|---|---|
| An empty `rubric.md` | The site still has a plain header (its name, and a Hugo menu nothing fills) and a plain footer (© and RSS): `catalogs/universal/layouts/baseof.html:98`, `:121`. A post has a plain date line and its tags: `page.html:11`, `:21` |
| The rules for `rubric.md` | In the server and the catalog, not the Neovim plugin. 19 parts carry `place: site` (`catalog.yaml:696` on); `rubric.md` is asked only about those (`workspace.ts:460`, `catalog.ts:110`); a part in the wrong file is left as text with `wrong-place` (`preprocess.ts:115`); Insert part… lists by place (`workspace.ts:1044`) |
| What holds writing | Six of the 19 take something inside: header, banner, footer, sidebar, author, social. The other 13 are on or off, some with a setting (`catalog.yaml:696` to `:880`) |
| `rubric.md` to the page | Every placed block becomes an entry with its settings and its body (`src/core/frame.ts:19`), written to `content/rubric-frame/index.md`; a change on disk with no editor holding the file redraws the site (`workspace.ts:363`) |
| The header part | Draws the site's name and the block's own list as its links (`_partials/parts/header.html`). It does not read Hugo's menu |
| Hiding on one page | `hide: [...]` in the front matter (`frame-list.html`). Nothing checks the names. The app keeps the line and offers no way to set it (`app/src/posts.rs:639`) |
| Hiding the header | Brings the plain one back: the fallback asks only whether this page's frame has a header, and a hidden one counts as none (`baseof.html:98`). The same for footer, `post-meta` and tags. Read from the templates, not run |
| Home | `pages/_index.md`, made by `rubric new` (`src/new-site.ts:22`), listed first in the drawer as `Home` (`app/src/drawer.rs:837`). Its `:::` lines work. The layout always draws a dated list of posts under its writing (`home.html:7`), which the writer cannot see, change or drop |
| The post list | A part: `style` (dated, titles, cards), `count`, `tag` (`catalog.yaml:633`). A card is a title and a summary, with no picture (`_partials/rubric/post-list.html`) |
| Pages | The drawer lists them and cannot make one: `New post` only (`drawer.rs:959`) |
| Tags | A row in a post's details (`app/src/post.rs:34`). Hugo gives each a page, drawn as a plain dated list (`list.html`). The drawer does not show them; `rubric/pages` does not send them (`src/server/pages.ts`) |
| A new site | An empty `rubric.md`, `hugo.toml`, a home page holding only its title, one empty post (`new-site.ts:19`). The app runs `rubric new`, then the theme picker (`app/src/sites.rs:854`) |
| `rubric.md` in the app | Never opened. The theme picker rewrites its theme line on disk and keeps every other byte (`app/src/settings.rs:364`). Opened as a document it would get a title field, and a typed title would write front matter into it (`post.rs:210`, `:390`) |
| A page's address | Its file's name, and renaming a title can rename the file (`posts.rs:179`) |

Not checked: how the header part looks beside the plain header in each of the 72 themes; how a click in the page finds its line today; whether a tag's page can carry its own title and words from a file under `pages/tags/`; Neovim and the app holding `rubric.md` at once.

## Decisions, made here (David may overrule any)

| What | Decision | Why |
|---|---|---|
| One idea for sorting posts | Tags. No categories, no sections (David, 2026-11-30) | Two ideas that do nearly the same thing are never told apart |
| About | Made by the writer with `New page`; `rubric new` makes none (David, 2026-11-30) | An empty About in a published header is worse than none |
| The frame's front door | A list in two groups, `Every page` and `Every post`, each part on or off. Not `rubric.md` opened as a document | 13 of 19 parts are on or off; a stranger reads a list and does not read a file of `:::` lines |
| Where the frame is stored | `rubric.md`, and nowhere else. The list writes blocks into it. Neovim and anyone who types `::: a sidebar with recent posts` edit the same file | One store. Nothing built for Neovim changes |
| Who works out an edit to `rubric.md` | The server: it answers the list, and for a change it answers the new text. The app writes the file, as it writes the theme line; with the file open it changes the open text | The server already reads directives (`scan.ts`); a second reader in Rust would drift. The server still writes only `content/` and `.rubric/` |
| The header's links | Lines in the header block of `rubric.md`, in order. `New page` adds one; a page's details can take it out; deleting a page removes it; a rename that moves the file rewrites it. A tag joins the same way. An outside address is a line typed there | Order is the lines' order, one place holds pages, tags and outside links, and `frame.ts` already carries the block's body. Hugo's menus would need a weight in every page and a second store for tags. This replaces "menus" as first said in the discussion |
| If the header part fails in some themes | Find-out 1 of sitting 26. If it cannot stand in for the plain header everywhere, the links go to `hugo.toml`'s menu and the plain header keeps drawing them; the app's side does not change | The writer's side is the same either way |
| A new site's `rubric.md` | The theme line, a header with `Posts`, a footer with `RSS`, in plain form, so Jev is asked nothing | A first site has a frame without the writer doing anything |
| Home | An ordinary page. `rubric new` writes `::: post-list` into it. The layout's own list stays only for a home page with no post list | The writer sees what Home is made of and changes it as any part. Sites made before lose nothing |
| A card's picture | A card draws the post's cover when it has one | A cooking blog is its pictures |
| One page that differs | A row in the page's details listing only what the site has on; unticked writes `hide`. With nothing on, no row. A page that is not a post lists only the first group | It is a fact about that page and is already stored there |
| A hidden part | Is gone, fallback and all | The bug above |
| A name in `hide` that is no part | A problem, with the underline (a new `Code`) | A misspelled name hides nothing and says nothing |
| The six that hold writing | Planned: pressed in the list, `rubric.md` opens in the writing pane at that block, with no title line and no details. The design round may put them in the list itself | The editor exists; a second small editor does not |
| The theme line with `rubric.md` open | Shown, as line 1. The picker changes the open text | Hiding it needs the line shift front matter has; nothing is gained |
| The page beside `rubric.md` | Stays on the page last shown | The server answers no cursor for it (`workspace.ts:452`), and that page is where the change is seen |
| Words | `Every page`, `Every post`, `New page`; parts by the names Insert part… shows. The design round has the last word | The name says what the list is, so nothing explains it |
| Left for later | Everything under "Later, on this ground" | The step is the ground |

## The design round

David gives the brief below to the designer of the artifact (https://claude.ai/artifact/SZkBTRdK4mhb9RVEi96JUJ). When a round is back, the planning session pulls it (the Artifact tool's `read` with `paths` `project/RubricWindow.dc.html`, `project/Rubric Overview.dc.html`, `project/support.js`), draws the new cards (`bun reference/rubric-design/render.ts`), and reviews them against the brief: what is there, what is missing, what breaks a rule, what Rune cannot draw, and **what the design argues against in this plan**. The decisions and the sittings are then revised here, once, before sitting 27. Sitting 26 does not wait: nothing in it is seen in the app.

### The brief

Design how a writer shapes a whole site in Rubric, not one post. Add the screens below to RubricWindow as new `screen` values, list them in the Overview under a new group "Site", and extend the Menus table with any new rows and keys (Mac and Linux). Keep every token, font, spacing and motion rule. Reuse the panel rows for any menu or list. Design states, not single frames.

**Who it is for.** Someone starting a blog about learning to cook. They want an About page, posts, and posts sorted by subject: cooking, raising kids, technology. They have never used a site builder and will read nothing that explains. Use this site in every screen: its name, an About page, three tags, a dozen posts, some with a cover photo.

**What the app has today.** The drawer: the site's name with `Sites`; `Home` and the other pages; Posts with `New post`; at its foot `Theme` and `Settings`, with `Parts` and `Publish` to come. A post's details: title, date, draft, tags, cover. The page drawn beside the writing. A theme picker. A panel that inserts a part.

**What is new.** A site has four kinds of thing the writer makes: Home (one, always there), pages (a few), posts (many) and tags (a few, typed on a post). Around them are parts the site draws by itself. Some are around every page: the header with its links, a banner, the footer, a sidebar, breadcrumbs, search, a light and dark switch, links to the writer's profiles, the page's headings kept in view, a reading progress mark. Some are around every post: the cover, the date and reading time, an author box, tags, share buttons, related posts, next and previous, comments. A post is a page, so it has the first group too, with the second on top; the two are not either-or. Most are on or off. Six hold a little writing of their own: the header (its links), the footer (its links), the banner (a notice), the sidebar, the author box, and the profile links. A few have one choice (the sidebar left or right, the header staying while the page scrolls) and comments needs the name of a service before it works.

1. **The drawer as the map of the site.** Home, pages, tags, posts, in the order that reads best. `New page` beside `New post`. A page's menu. Tags as a group: pressing one shows its posts; no tags, no group. States: a new site (Home and one post), the cooking site, forty posts with a tag chosen, a long list of pages.
2. **What is around the writing.** One place that lists the parts in two groups, working names `Every page` and `Every post`, each on or off, with the page beside it changing as one is switched. Decide where it is reached from (the drawer's foot beside Theme is the plan's guess) and what it is: a panel, a screen like Sites, or something on the page itself. A stranger must understand from the names and the page alone that a part switched on here is on every page; no sentence says so. States: a new site (header, footer, date and tags on), many on, a part with one choice, comments with no service yet, both groups too long for the window.
3. **The six that hold writing.** Where the banner's notice or the author's few lines are written: in that list, or in the writing pane where posts are written (the plan's guess, because the editor is already there). Pick one, show it, and say what the other would cost the writer. Switching one of these off loses its writing: the confirmation is the action's verb and a way back, with one sentence only for what is lost.
4. **The header's links.** They are an ordered list of pages, tags and outside addresses. A new page joins by itself. Design how a page or a tag is taken out and put back, how the order changes, and how an outside address is added, in one place. The writer never types the address of their own page. States: a new site (`Posts`), the cooking site (About, three tags, Posts), too many for the header's width.
5. **One page that differs.** In a page's details, a way to leave out parts the site has on: this post without comments, About without the sidebar. It lists only what is on; with nothing on it is not there. A page that is not a post offers only the first group. Say how a part left out is brought back.
6. **Home.** What the writer sees when they open Home on a new site: a line for their own words and the list of posts as a part they can see. How the list's look is changed (titles with dates, titles alone, cards with the cover photo) and how a second list for one tag is added. States: a new site with one post, the cooking site as cards, no posts.
7. **A new site to the first post.** The states from `New site` to the caret in the first post: the name, the theme, then writing. Add a step only if it earns its place, and argue for it.
8. **From the page.** The writer presses the header, or the comments, in the page beside the writing. Design what that does (the plan's guess: it opens the list at that part) and a right-click's menu on it, with a row that leaves it out of this page. This is built later; design it now so the list does not have to change when it comes.
9. **Room for later.** Show, without full states, where these go so nothing above is redrawn for them: a tag's own page with a title and a few words on top; posts and pages that differ as kinds (a sidebar on posts only); `Parts` and `Publish` at the drawer's foot.

Rules, David's, and a failed review when broken: text states the action or the fact, never addresses the writer, and never says what will happen or why; a control is named in a word or two; an icon where an icon says it, with no word beside it; every icon is a Lucide icon, named in the Overview; keys in tips and menu rows only; never capitals; regular weight, bold only for the one current item in a list; no pills or badges; no colored borders or rings, only a shaded fill or an ink hairline; a number only when the writer acts on it; a warning is a title, one sentence and one fix that starts with a verb; a hover, a press and a tip draw in one frame with no fade; movement only when something changes place, from the motion table; not a code editor and not a site builder's dashboard. Every screen in Paper, and the drawer, the list and a page's details in Ink too.

Not in the round: the theme picker and builder, Parts, Appearance, and what Publish does once pressed.

At the end: the Menus table's new rows; every word a writer sees, in one list, and the words that were cut; where the design departs from the plan's guesses above and why; the decisions David might overrule; what could not be settled.

## The round, reviewed (2026-11-30)

Two rounds, pulled at `1796081847-ddbc` and `1796082663-9405` into `reference/rubric-design/round-site/` and `round-site2/` (ignored by git), drawn in `shots-site/` and `shots-site2/`. The second added drafting frame parts, asked for after the first. The round holds; what it settled replaces the guesses above where they differ.

| What | Settled | Cards |
|---|---|---|
| The drawer | Home; Pages with +; Tags, only once a post has one; Posts with +. A tag pressed is bold and Posts shows only its posts. A tag's menu: `Page for this tag` (later, drawn dimmed), `Rename` | `site-drawer*`, `site-page-menu`, room for later |
| The list's name and place | `Layout`, an icon at the drawer's foot (Lucide `panels-top-left`, ⌘⇧L in its tip) beside Theme. It takes the writing pane's place, as Theme does, with the page beside it | `layout-button`, `layout-new` |
| The list | Two groups, `Every page` and `Every post`, a checkbox a part, the page redrawn as one is switched. A part's one choice is a two-way switch under its row while it is on (`Scrolls`/`Stays`, `Left`/`Right`). Comments with no service: `No service`, `Comments are not shown.`, `Set service…` | `layout-*` |
| A part's row | › opens what it holds; `···` opens `Edit…`, `Change…`. Turning off one that holds writing: `Its notice is lost.`, `Keep`, `Turn off` | `layout-part-menu`, `layout-off` |
| What holds writing | Banner, footer, sidebar, author and profiles are written in the writing pane, titled with the part's name, saved as a post is. The header's links are a list of their own | `banner-write`, `author-write` |
| The header's links | `In the header`: pages and tags with their icons, dragged to order, `−` to take out; `Not in it` with `+`; `+ Address`. Too many for the width: the rest under `More` in the page. `‹ Layout` once, in the bar, Esc in its tip | `header-*` |
| One page that differs | `Leave out` in the details, with what is left out beside it; it opens the two groups of what is on, checked | `post-leave`, `about-leave` |
| Home | A line of the writer's own, then `::: posts`. The part's menu: Style (`Dates`, `Titles`, `Cards`) and Tag. A second list is a second `posts` part | `home-*` |
| A new site | Name, then the theme over a sample post, then the caret on the first post's title. No other step | `start-*` |
| From the page | A press on a part opens Layout at it. A right-click's menu sits in the writing pane, since nothing draws over the web view: `Edit…`, `Change…`, `Leave out here`, `Turn off` | `page-press`, `page-rclick` |
| Change… on a frame part | The flow the writing has: words, then `Draft variant` with what drafts | `page-change`, `layout-change` |
| A new frame part | `+ New part` at the foot of each group: words, then `Draft`. While it drafts, its row reads `Drafting 0:12` with Stop. Drafted, it is a row beside the built-in parts; a drafted header switched on takes the built-in header's place | `layout-newpart`, `layout-drafting`, `layout-drafted` |

Taken from the round into the decisions:

- **`post-list` becomes `posts`.** A rename changes what Jev reads, so the catalog goes from version 13 to 14. The CSS class stays `post-list` (the skins and the layout's list use it). A page that still says `post-list` is read as `posts` for one version, through the same path that reads a renamed variant.
- **The header's links belong to the site, not to a header part.** They are the body of whichever header block is on. A drafted header draws that body as its links, as the built-in one does; the drafter's brief says so. Switching headers moves the body to the new block.
- **One part in each place at a time.** A drafted part says which built-in part it stands for (`for: header` in its `part.yaml`). Switching it on switches that one off, and back.
- **Drafting a frame part** lifts the rule that a writer's own part goes in the writing (`src/core/catalog.ts:235`), and gives the drafter the frame's places and the layout's slots (`src/server/draft.ts:160` lists writing parts only).

**Starters, added by David after the round.** A part that holds writing shows the shape of what it expects, for built-in parts and drafted ones alike. Most of it exists: the catalog has a `body` for each of its 42 parts that hold writing, the drafter's brief requires one (`src/server/draft.ts:223`), accepting a pick on an empty block writes it (`workspace.ts:646`), and Neovim draws an empty block's starter faded and fills it on a key (`editors/nvim/lua/rubric/starters.lua`, from `rubric/starters`). The app does neither: Insert part… writes an empty block (`app/src/insert.rs:481`) and nothing reads `rubric/starters`. So:

- An empty block in the app shows its part's starter faded, drawn as ghost text is (`app/src/ghost.rs`), and the accept key fills it. Typing in the block drops it.
- The same in a block opened from Layout (an empty banner shows its notice's shape).
- Switching a part on in Layout writes its starter, so the page shows it at once; that text is the writer's to replace.
- A part that holds writing with no `body` fails the catalog's check, and a draft with none is refused, so every part, built-in or drafted, has one.

Fixed in the build, not sent back:

- The drafting row's Stop is a filled square, never an empty one beside a checkbox (`layout-drafting` reads as two checkboxes).
- `Edit…` is not in `···` when the row has ›; the menu holds `Change…` alone, or the row has no `···`.
- Text in red only for `Turn off` and `Remove`, as `Delete` is today.

## The sittings

Revised after the round. Each is one builder session, tried by David before its rows are written.

### Sitting 26: the ground (server, layouts, catalog, `rubric new`; nothing seen in the app)

Find out first, each reported before it is built on:
1. The header part against the plain header: draw a post in every theme with `::: header` holding five links (`bun scripts/theme.ts look`, three widths) and list any theme where the part is worse than the plain one, or where five links do not fit and `More` is needed.
2. Whether a tag's page takes a title and words from `pages/tags/<tag>/_index.md` with nothing changed, and what `rubric/pages` calls that file.
3. Every place a fallback is drawn when the frame has no part (`baseof.html`, `page.html`), as a list.
4. Every `post-list` written in `testing/`, `samples.yaml`, the examples and the tests.

Build:
5. A hidden part is gone: each fallback also asks whether this page hides it. A name in `hide` that is no frame part is a problem with its own `Code`, underlined at the name.
6. `post-list` renamed `posts` (catalog version 14), the old name read as the new for one version; the CSS class kept.
7. Home: `rubric new` writes `::: posts` into `pages/_index.md`; `home.html` draws its own list only when the page has none.
8. A card draws the post's cover when it has one.
9. The header part: links that do not fit wrap onto a second row aligned with the first (`risotto.css` pushes it right today). No `More`: find-out 1 (2026-11-30) found five links on one row at 768 and 1280 in every skin but Risotto, and two rows at 360 in all, which a blog's header commonly does; `More` waits for a site with more links than that.
10. `rubric new` writes `rubric.md`: the theme line, a header with `Posts`, a footer with `RSS`, in plain form.
11. `rubric/frame`: the frame's parts in the two groups, each with its readable name, whether it is on, its settings and values, whether it holds writing, its lines in `rubric.md`, and the writer's own frame parts with what each stands for. From the open text when an editor holds the file, else from disk.
12. `rubric/frameEdit { part, on?, settings?, links? }`: answers the whole new text of `rubric.md` and writes nothing. On adds the block in plain form with its starter body (a header's, the current links); off removes the block and nothing else; switching to a part that stands for another moves the body and switches the other off. Every other byte kept.
13. `rubric/pages` also answers the tags, each with its count of posts. A tag's own page (`pages/tags/<slug>/_index.md`, which Hugo already draws with its title and words above the posts, find-out 2) is kind `tag`, sent with its tag and not among the pages.
14. The catalog's check fails a part that holds writing and has no `body`; a draft with none is refused.

Tests (`bun test`): each fallback gone when hidden; the unknown name's problem; `post-list` still drawn as `posts`; a new site's home with one list; a card with and without a cover; `frameEdit` on, off, a setting, links, and a switch between two headers, with a comment and a typed block kept byte for byte; tags counted from open text. `bun run test:slow`, since what the server answers an editor grew. Full review.

### Sitting 27: date fix, starters, pages, and tags (server + app)

1. **Local date fix:** fix `src/new-site.ts:18` to format today's date in local time instead of UTC (`toISOString`), with a test.
2. **Starters in the app** ("Starters" above): an empty block's starter drawn faded from `rubric/starters`, filled on the accept key, gone once the block holds anything. Tests assert the text after accepting and that a typed character leaves no starter behind.
3. **Pages:** `New page` (+ by Pages) makes a page under `pages/` with no date and adds it to the header through `frameEdit`. Deleting a page removes its link; a rename that moves the file rewrites it. Tests assert what `rubric.md` holds after each, and that an open `rubric.md` is changed in memory, never under an open document.
4. **Tags:** tags in the drawer from `rubric/pages`; pressing a tag makes it bold and filters Posts to its posts; `Rename` rewrites the tag in every post that has it and in the header. Tests assert the posts shown for a tag, every file a rename changes, and the header's lines.

### Sitting 28: Layout, header links, Leave out, and frame block editing (app)

1. **Layout screen:** `Layout` at the drawer's foot (Lucide `panels-top-left`, no shortcut hint shown) in the writing pane's place, over `rubric/frame` and `frameEdit`; the page redrawn on each change; the two-way switches; comments' `No service`; `Keep` and `Turn off` for a part that holds writing. The theme picker changes the open text when `rubric.md` is open.
2. **Header links screen:** reached from the header row in Layout — `In the header` (pages and tags with icons, dragged to order, `−` to take out), `Not in it` (pages and tags with `+`), `+ Address`, `‹ Layout` in the bar.
3. **One page that differs:** `Leave out` in a page's details, writing `hide`, showing only what is on and only `Every page` for a page that is not a post.
4. **What holds writing:** banner, footer, sidebar, author, and profiles opened from › in the writing pane as a block document titled with the part's name, no details, saved back into its block in `rubric.md` as a post saves (check line shift model in `post.rs:984` and disk conflict with Neovim holding the file; page stays on the one last shown).

Tests: on/off and header link edits reach `rubric.md` with every other byte untouched; `Leave out` lists only what is on and `hide` survives a save with other front matter untouched; block editing changes only that block, asks `:::` lines only about writing parts, and writes nothing outside the block.

### Later (after Publish): Sitting 29 — changing and drafting frame parts (server and app)

Deferred until after Publish so a site is ready to show first.

Find out first: what the drafter needs to draw a frame part (the slot it is drawn in, the page it is around, the header's links as its body) and one stub draft of a header that reads the links; whether `Change…` on a frame part needs anything the writing's variants do not.

Build: a writer's own part may be `place: site`, with `for:` naming the built-in part it stands for; the drafter's brief for the frame; `Change…` from a part's `···` and from the page's right-click menu, as in the writing; `+ New part` at the foot of each group; the drafting row with Stop; a drafted part beside the built-in ones, and switching one on switches the other off. Tests against the stub drafter: a drafted header draws the site's links; switching headers keeps the links; a frame part never appears in a page's Insert part… nor a writing part in Layout. Full review. One paid draft at most, asked first.

### Rules for these sittings

Work Step 5 on one step branch (commit each sitting cleanly on it, then merge once when Step 5 is done) and follow [docs/workflow.md](workflow.md): the app started with `--stub` or `RUBRIC_STUB=1`; never read `.env`; no real drafts except Sitting 29's one when authorized; no window on David's display; nothing committed by the builder.

## Later, on this ground

Each of these is added without moving a store or redrawing the list, which is what the step is for:

- A press on a frame part in the page opens Layout at it; the right-click menu in the writing pane (`page-press`, `page-rclick`).
- A tag's own page: a title, a few words, and its posts as cards (`Page for this tag` in the tag's menu).
- A link typed in the writing offers the site's pages and tags.
- A link to a page that is gone, as a problem.
- Posts and pages that differ as kinds, without ticking each page.
- A second list of links (the footer's) managed as the header's is.
- `rubric.md` reached by name from the drawer, for a writer who wants the file.

## Open, David's to give

1. Whether sitting 31 (drafting frame parts) is inside this step or rides after Publish. Recommended: after Publish; a site is ready to show without its own header.

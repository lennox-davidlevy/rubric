# The site: pages, tags and what is around the writing

Roadmap step 5 ([roadmap.md](roadmap.md)). Planned 2026-11-30 with David. Done when a new site has a header with links, a footer and a home page worth publishing, and each can be changed without a terminal. Worked as "How the work is done" in [app-shell.md](app-shell.md) says, with one change: **a design round comes first**, and its review may change the sittings below before any is built.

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
| Theme | How the site looks | Built ([app-theme.md](app-theme.md)) |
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

## The sittings

Drafted before the design round. Sitting 26 stands as written; 27 to 30 are revised after the round's review. Each is one builder session, tried by David before its rows are written.

### Sitting 26: the ground (server, layouts, `rubric new`; nothing seen in the app)

Find out first, each reported before it is built on:
1. The header part against the plain header: draw a post in every theme with `::: header` holding two links (`bun scripts/theme.ts look`, three widths) and list any theme where the part is worse than the plain one. David decides from the pictures whether the links live in the header block or in `hugo.toml`'s menu.
2. Whether a tag's page takes a title and words from `pages/tags/<tag>/_index.md` with nothing changed, and what `rubric/pages` calls that file.
3. Every place a fallback is drawn when the frame has no part (`baseof.html`, `page.html`), as a list.

Build:
4. A hidden part is gone: each fallback also asks whether this page hides it. A name in `hide` that is no frame part is a problem with its own `Code`, underlined at the name.
5. Home: `rubric new` writes `::: post-list` into `pages/_index.md`; `home.html` draws its own list only when the page has none.
6. A card draws the post's cover when it has one, cropped as the theme's other pictures are. A change to what a part draws, not to what Jev reads, so the catalog's version stays.
7. `rubric new` writes `rubric.md` as decided: the theme line, a header with `Posts`, a footer with `RSS`.
8. `rubric/frame`: the site's frame parts in the two groups, each with its readable name, whether it is on, its settings and their values, whether it holds writing, and the lines it has in `rubric.md`. Read from the open text when an editor holds the file, else from disk.
9. `rubric/frameEdit { part, on?, settings?, links? }`: answers the whole new text of `rubric.md` and writes nothing. On adds the block in plain form with its starter body; off removes the block and nothing else; every other byte is kept.
10. `rubric/pages` also answers the site's tags, each with its count of posts.

Tests (`bun test`): each fallback gone when hidden; the unknown name's problem; a new site's home with its list and no second one; a card with and without a cover; `frameEdit` on, off and a setting, with a comment and a typed block beside it kept byte for byte; tags counted from open text. `bun run test:slow`, since what the server answers an editor grew. Full review: it touches the server and a writer's file.

### Sitting 27: pages and the header's links (app)

`New page` in the drawer, made as a post is but under `pages/` with no date. It joins the header through `frameEdit`. A row in a page's details takes it out and puts it back. Deleting a page removes its link; a rename that moves the file rewrites it. Tests assert what `rubric.md` holds after each, and that an open `rubric.md` is changed in memory, never under an open document.

### Sitting 28: what is around the writing, and one page that differs (app)

The list as the design round drew it, over `rubric/frame` and `frameEdit`; the page beside it redrawn on each change; a part's one choice; comments' service. The confirmation for switching off a part that holds writing. In a page's details, the row that leaves parts out, writing `hide`. The theme picker changes the open text when `rubric.md` is open. Tests: on and off reach `rubric.md` and nothing else changes; the details row lists only what is on and only the first group for a page; `hide` survives a save with the other front matter untouched.

### Sitting 29: the six that hold writing (app)

As the round settles. Planned: `rubric.md` in the writing pane as its own kind of document, with no title line and no details, opened at the block; the page stays on the one last shown; autosave as for a post. Find out first what the app does with no cursor answer, and the disk conflict with Neovim holding the file. Tests: no front matter is ever written into `rubric.md`; a `:::` line typed there is asked only about the frame (the stub).

### Sitting 30: tags (app)

Tags as a group in the drawer, from `rubric/pages`; pressing one lists its posts; a tag joins and leaves the header as a page does. Tests assert the list shown for a tag and the header's lines.

### Rules for these sittings

Those of `docs/app-shell.md`, "Rules for every sitting": the app started with `--stub` or `RUBRIC_STUB=1`; never read `.env`; no draft; no window on David's display; nothing committed. No sitting here needs a live call.

## Later, on this ground

Each of these is added without moving a store or redrawing the list, which is what the step is for:

- A press on a frame part in the page opens the list at it; a right-click leaves it out of this page (brief, item 8).
- A tag's own page: a title, a few words, and its posts as cards.
- A link typed in the writing offers the site's pages and tags.
- A link to a page that is gone, as a problem.
- Posts and pages that differ as kinds, without ticking each page.
- A second list of links (the footer's) managed as the header's is.
- `rubric.md` reached by name from the drawer, for a writer who wants the file.

## Open, David's to give

1. The names: `Every page` and `Every post`, or the designer's.
2. After find-out 1: the header's links in `rubric.md` or in `hugo.toml`.
3. Whether tags (sitting 30) are inside this step or ride after Publish. Recommended: inside; a blog sorted by nothing is the first thing the cooking blogger trips on.

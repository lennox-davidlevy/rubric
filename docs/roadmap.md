# Roadmap: from the shell to people using it

Written 2026-11-30, when the shell was finished ([archive/app-shell.md](archive/app-shell.md)). One page. It replaces the order in [plan.md](plan.md), step 9, from its point 3 on. Each step gets its own plan in `docs/` when it starts, and is worked per [workflow.md](workflow.md).

## Where it is

The app opens a site, lists its home page, pages, tags and posts, makes and changes them, saves by itself, shows the page beside the writing at any size, follows a click in the page, drafts new parts (writing and frame) with Claude Code, OpenCode, Codex, Antigravity or Pi, picks a theme, edits site layout (header links, frame blocks, Leave out, `rubric.md`), browses/previews/removes parts on the Parts screen, publishes to a chosen static folder, and has Settings and Sites. It runs on Linux from the repo, against the real Jev unless started with `--stub`.

## What "ready to show" means

Someone on Linux or a Mac installs one thing, makes a site, picks how it looks, writes a post with `:::` lines, and gets a folder they can put on any host. Beside the app they need a Jev key and, for new parts only, one drafting tool: Claude Code, OpenCode, Codex, Antigravity or Pi. Everything up to step 9 serves that sentence; anything that does not is after it.

## The order

| # | Step | What it is | Done when |
|---|---|---|---|
| 1 | Theme picker (done 2026-11-30) | The writer picks one of 72 themes, then its colors, with their own page restyled as they look ([archive/app-theme.md](archive/app-theme.md); the design round is done). Starts with the server's sample page for a site with nothing written, and a pass over the themes' names. | A new site gets its look without a terminal. |
| 2 | Real by default (done 2026-11-30) | The app starts the real server and asks Jev unless told to use the stand-in. One paid live session, asked first. | A typed `:::` line is picked by Jev in the app. |
| 3 | More drafting tools (done 2026-11-30; [archive/app-tools.md](archive/app-tools.md)) | Codex, Antigravity (`agy`) and Pi beside Claude Code and OpenCode: each run headless by the server (`src/server/harness.ts`), listed with its models and efforts in the chooser, shown as not installed when it is missing. One paid draft a tool, asked first. | A writer with any one of the five can draft a part. |
| 4 | First run (done 2026-11-30; [archive/app-first-run.md](archive/app-first-run.md)) | The Jev key and the drafting tool asked for as an introduction, not met as an error. Problems in the writing: the underline, the message, its one fix. | A stranger's first five minutes need no help. |
| 5 | The site (done 2026-12-01; [archive/app-site.md](archive/app-site.md)) | Pages beside posts, tags, a home page the writer can see and change, and what is around every page and every post (header and its links, footer, sidebar, comments) switched on and off in the app. | A new site has a header with links, a footer and a home page worth publishing, and each can be changed without a terminal. |
| 6 | Publish (done 2026-12-01; [archive/app-publish.md](archive/app-publish.md)) | Build the site to a folder. No host built in. | The folder opens as the site from any static host. |
| 7 | Parts (done 2026-12-02; [archive/app-parts.md](archive/app-parts.md)) | The catalog and the writer's own parts as a screen: see them, insert one, find one drafted last month, draft new parts or change existing ones (both writing parts and layout/frame parts like header, footer and sidebar), and open `rubric.md` from Layout so frame editing shares the same `:::` writing flow. | Every part (post or frame) can be found, drafted, or changed without knowing its name or opening a terminal. |
| 8 | Package for Linux | One install with no list of things to get first: the Bun server as one compiled file (no Bun on the machine), the pinned Hugo inside it and not downloaded, the fonts, and the web view with its media plugins either inside the package or pulled in by it. The Neovim plugin ships apart and connects to the same server. The compiled server's size and start time are measured here; a bad number moves the Rust rewrite up from "Later". | It runs on a machine that has never seen the repo, with nothing installed by hand but a drafting tool. |
| 9 | The Mac | The build, the page beside the writing (attached on Linux only today), its package. | The same app, installed on a Mac. |
| 10 | Launch | Below. | |

Small things ride along with whichever step touches their code: Neovim following a click in the page, a click inside a part that holds parts, the app's Appearance window, an image setting's row, the right-click menu on a part in the page.

## The interface pass: the list

A full pass over the app's look and feel, after Parts and before the package (David, 2026-11-30). Items gathered as they come up:

- **Suggestions while typing a setting** (David, 2026-11-30). Neovim lists a part's settings and their values as they are typed (the server's `completionProvider`); the app does not yet, though Tab shows them all. Bring the same list into the app as the writer types a key or a value.
- **A problem's message at the word** (David, 2026-11-30). An unknown setting, or any underlined problem, says what is wrong in a tip beside the word when the caret is on it, not only in the status line at the bottom. The fix stays one key away.
- **Vim motions in the app** (David, 2026-11-30). A way to move and edit with Vim's keys in the writing, efficient enough that someone used to Neovim does not miss it.
- **Layout, Parts, and `rubric.md` mental model** (David, 2026-12-01 & 2026-12-02). Revisit the ergonomics, cohesion, and overlap across Layout, Parts, and `rubric.md`: explore putting `rubric` directly in the drawer using the same `<Tab>` flow for frame parts (with frame-level controls at the top for which page kinds get a part), auto-scroll lower frame previews (`author`, `footer`, `tags`, `related`, `pager`) into view on the Parts preview page, and decide kept frame-part ordering when a banner sits above a newly drafted header stand-in.
- **A draft's mark on the page** (David, 2026-12-01). A draft says so on the rendered page, more than the quiet line under the writing.
- From step 4: a `:::` line shown becoming a part in the key sheet; the sheet's `Picks parts from ::: lines.` and the status line's `Parts are not suggested.` cut or kept; the messages "Cached pick … no longer fits" and "Incomplete setting (key=value)"; a dotted underline if Rune gains one.

## Launch

There is no audience yet, so it borrows them, quiet first and loud once.

- **From step 8, quietly:** five to ten people David picks, on Linux, with the package. What they trip on goes into steps 4 and 9.
- **Before the loud day:** one page that shows it in thirty seconds (a short clip of a `:::` line becoming a part, an install line, a link to the repo); and two write-ups that stand on their own: what a small typed-question model is good for (Jev picking parts, with the numbers from `docs/lsp.md`), and a native editor on Rune with a web view in its window (the measurements in `archive/app-slice-findings.md`).
- **The loud day, after step 9:** Show HN; the Hugo forum; TypeSafe's and Rune's own channels, since it is a showcase for both; the Claude Code and OpenCode communities for drafting parts; r/neovim for the plugin, which works today.
- The same page and write-up pattern serves Pathlight.

## Later, in no order

The theme builder. More catalogs. A faster page while typing (words sent to the page ahead of Hugo). A model on the writer's own machine in Jev's place, which removes the key. A Rust rewrite of the server. Windows.

## Open, David's to decide

1. **The Jev key.** A developer will get one; a writer will not. Recommended: launch to developers with their own key, and settle a proxy or an account only when someone who is not a developer wants in.
2. **Linux alone before the Mac for the loud day?** Recommended: no. The quiet users are on Linux; the loud day waits for the Mac, because most of the people it reaches use one.
3. **Parts before the package?** Recommended: as ordered. If the quiet users should come sooner, Parts can move after step 8 and nothing else changes.
4. **Whether Neovim's plugin stays.** Recommended: yes, through launch. It is a second door for the people most likely to try it.

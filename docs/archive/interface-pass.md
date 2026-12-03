# The interface pass: design

Written 2026-12-02 from a design round with David. The pictures are a Design canvas, https://claude.ai/artifact/WiyMRqf1kYt7bec9Y6SFGE (private to David's account; a Claude Code session signed in as him can read it by that link). Each board below links to its frame as `…#artboard-<name>`. The boards are mockups in HTML, not Rune: sizes, colors and copy are meant to be copied, the markup is not.

Nothing here is built. Items marked **new scope** go beyond the roadmap and need David's yes before a builder takes them.

## Boards

| Problem | Board | What it shows |
|---|---|---|
| 1, Option A | `Main` | The `rubric` document in Text view; Tab on an empty line opens the post insert menu, scoped to frame parts (`In use` on parts already there). |
| 1, Option A | `A-List` | The same file in List view, ordered like the page, `The writing` as a divider; scope menu open on Banner; the page highlights the banner. |
| 1, Option A | `A-Header` | Header contents: Start and End zones, every item a row with a grip and `−`, `Not in it` with `+`; one row mid-drag. |
| 1, Option A | `A-Drawer` | Drawer with `Rubric` under Home; foot is Theme, Parts, Settings; Sites has its own icon (`library`). |
| 1, Option A | `A-Change` | Tab on `::: header`: Position, On (scope), Contents, Look, words, `Change…` (variants, Similar parts), Remove. |
| 1, Option B | `B-Layout` | Today's Layout, tightened, kept for comparison. |
| 2 | `Chrome` | The shared measurements below. |
| 2 | `Parts`, `Theme`, `Settings`, `Publish` | Each screen on the shared pieces. |
| 3 | `Inline-Problem`, `Inline-Complete`, `Inline-Draft` | Problem tip at the word with Vim Normal; setting keys and values at the caret; draft status at the line beside a tightened bottom line. |
| 4 | `Band` | Draft strip, the not-drafted placeholder on the page, the View popover. |
| 5 | `KeySheet` | Key sheet with a `:::` line becoming a quote. |
| — | `Ink` | `Main` in Ink, as a check. Every board has a Paper/Ink tweak. |

## Decisions

**Rubric is a document.** `rubric.md` gets a drawer row under Home (`Rubric`, caption `Around every page`). It opens in the writing desk with `Text | List` at its top. Text is the file, where Tab on an empty line opens the same `insert` panel as in a post with the list cut to frame parts, and Tab on a part's line opens the same `part-menu` a quote gets, plus Position, On and Contents. List is the checklist Layout is today, in page order (header, banner, the writing, tags, author, footer), then `Not used`. Both views edit the one file. A click on a frame part in the page puts the caret on its line (Text) or lights its row (List). Layout stops being a screen and its foot icon goes. A row's `···` in List opens the same panel as Tab in Text.

**Scope.** Each frame part says where it shows: `Every page`, or any of `Home`, `Pages`, `Posts` (multi-select). Text shows it at the end of the `:::` line in 12 ink3; List as the row's caption. **New scope:** `rubric.md` has only Every page and Every post today; the server and the frame templates need it.

**Header contents.** The header's › opens Start and End zones. The site name, links, Search, Light and dark, and Languages are all rows that drag within and between zones; `Not in it` lists what can join. Search, Light and dark, and Languages leave the top-level list. In Text, the order is the order of lines inside `::: header`. Footer and Sidebar get the same screen. **New scope:** whether the catalog's header can place items by zone.

**Parts** lists writing parts and the site's own parts only, so Enter always inserts. Its last row, `Header, footer and more`, opens Rubric.

**Problems at the word.** With the caret on an underlined problem, a panel under the word: the message in 12 ink2, then its fix as a row (`Remove color`), taken with Tab as today.

**Setting completion.** After a space on a `:::` line, a panel of the part's settings with each current value in ink3; Right (or the row's ›) opens its values beside it, the current one checked. The same panel stack as Tab's.

**Vim.** `Vim keys` `Off | On` in Settings. Outside Insert, the caret is a block and the mode's word (`Normal`, `Visual`) sits at the writing pane's bottom left in 12 ink3. Nothing shows in Insert.

**Draft status at the line**, as Neovim's ghost text does, right-aligned on the `::: new:` line in 12: `Draft` (ghost button); `Drafting · 0:42` with `Cancel`; `Ready` in accent with `Keep` and `Reroll`; the failure's reason with `Retry`. The line's left mark is dashed for not started and running, solid accent when ready, solid fail when failed. The bottom line stays, tightened, until David picks one.

**The page strip.** Same 28-point slot on ground. `Draft` in ink with `pencil-line` and `Left out of Publish` at the right in ink2; `Sample` in ink2 with `eye`. **New scope:** a `::: new:` block not yet drafted shows on the page as a dashed box with its words and `Not drafted`; that is the server's or the catalog's to draw.

**View popover.** `Writing | Both | Page`; a row each for writing and page zoom with `−`, the percentage, `+`, and a reset only away from 100%; `Desktop | Phone` with icons. Below 100% the page is drawn smaller, not cropped.

**Key sheet.** `Picks parts from ::: lines.` goes. In its place a small picture: the `:::` line in mono, an arrow, the quote it becomes. Then the field, `Get a key`, `Later`, `Save`.

**Settings** gains `Vim keys` and `Accounts` (GitHub, Cloudflare, Vercel, Netlify: Connected or Connect). Drafting shows as one line with `Change…`, which opens the existing chooser.

**Site settings** become a window like Settings: Name, Address, `Publish to` (Folder, GitHub Pages, Cloudflare Pages, Vercel, Netlify) and the chosen host's fields. **New scope:** the window itself, and every host but Folder (the roadmap's step 6 has no host).

**Publish** is the act only: `To` with `Change…` (opens Site settings), the open post's `Draft` with `Leave out | Include` (Include clears `draft: true` as it publishes), what goes with it and how many drafts are left out, the last publish, one `Publish`. Not set up, it lists the hosts in place. While building, the time and `Cancel`; done, the address with `Open`.

## Shared measurements

- **Side-screen bar:** 44 high, 8 inset. Left slot holds a name, a field or a segmented control; right slot holds 28-point ghost icon buttons, `×` always last and never circled. Drawer, Theme, Parts and Rubric use it.
- **Row:** 30 high (44 with a second line), 13 regular, 10 inset. A 56-point trailing column for `···` and › is always reserved, so edges line up; its icons show on hover or focus. Hover, focus and selected are one fill (`hover`).
- **Group heading:** 11.5 ink3, 26 high, text at the bottom, 10–14 above.
- **Segmented control:** 26 high, 2 padding, each segment as wide as its words plus 12 a side, left-aligned under what it belongs to. In a panel row (label + control) it fills the row. Never full pane width.
- **Buttons:** one primary per surface, filled `ink` with `bg` text (Publish, Save, Keep where it is the main act); secondary outlined in `line` on `pop`; everything else ghost.
- **Panel:** `pop`, 1-point `line`, radius 8, padding 4, one soft shadow. Every Tab, Draft, Reroll, completion, problem and scope panel.
- **Window bar:** 36 high, title centered, the same ghost `×`.
- **Weight:** 400 everywhere but the post title. Still at 500: `app/src/site_theme.rs:819`, `:938`, `:980`; `app/src/drawer.rs:1136`, `:1164`.

## Where it lands

| Change | Files |
|---|---|
| Rubric row, foot icons, Sites icon | `app/src/drawer.rs`, `app/src/icons.rs` |
| Text and List views, scope, header contents | `app/src/layout.rs`, `app/src/state.rs`, `app/src/insert.rs`, `app/src/part.rs`, server `rubric/frame`, `rubric/frameEdit` |
| Parts without frame parts | `app/src/parts.rs` |
| Bars, rows, segments, weight | `app/src/panel.rs`, `app/src/layout.rs`, `app/src/parts.rs`, `app/src/site_theme.rs`, `app/src/drawer.rs` |
| Problem tip, completion | `app/src/problems.rs`, `app/src/panel.rs`, `app/src/post.rs`, server `completionProvider` |
| Draft status at the line | `app/src/draft.rs` |
| Vim indicator | `app/src/editor.rs`, `app/src/settings.rs` |
| Page strip | `app/src/band.rs` |
| View popover | `app/src/toolbar.rs` |
| Settings, Site settings, Publish | `app/src/settings.rs`, `app/src/publish.rs` |
| Key sheet | `app/src/lib.rs` (the sheet), `app/src/state.rs` |

## Open, David's to decide

1. Option A or Option B (`B-Layout`).
2. Draft status at the line, the bottom line, or both.
3. Which **new scope** items above to take: page-kind scope, header zones, the page placeholder, the Site settings window, hosts in Publish.

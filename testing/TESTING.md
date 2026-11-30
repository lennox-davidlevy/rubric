# Live test: before the app

What changed in the plan's "Before the app" list (docs/plan.md, under step 8), item by item. Earlier tables: [TESTING-command.md](TESTING-command.md), [TESTING-variants.md](TESTING-variants.md), [TESTING-jev-and-drafts.md](TESTING-jev-and-drafts.md), [TESTING-full.md](TESTING-full.md).

Write what you find in **Notes** at the bottom, by test number.

Last updated: 2026-11-30 (sections AA and AB).

**Since 2026-11-30 the app runs the real server by default.** Jev picks (a fraction of a cent a call) and a draft is a real one. Add `--stub` after the file's name, or set `RUBRIC_STUB=1`, for the stand-in. Rows in sections A to AA that say "the stub" or "no key needed" were written before this and mean the app started with `--stub`; `--live` is now ignored.

## Set up

1. Quit every Neovim, then `git pull` on `main` (or check out the branch named in the commit).
2. Open `testing/pages/posts/walk.md` in Neovim. The notice gives the address.

## T. The full theme check

`look` on all 72 passed; a measure of every theme with a sidebar on either side, at 1100 to 2560px, found the header and footer centered over the writing everywhere but in the five skins whose header is a column of its own down the left (Hyde, Anatole, m10c, Book and Relearn, which Zen and Tome use too): the sidebar rule of 2026-11-16 padded that column by the sidebar's width, so Hyde's name broke a letter a line, Book's and Anatole's header slid out of sight, and the menus were cut. They keep their column now.

| # | Do this | Expect |
|---|---|---|
| T1 | Make `my-garden` as in R9 of TESTING-command.md and add the `::: sidebar` from its S2. Then `::: theme hyde` in `rubric.md`, on a wide screen | The dark column on the far left with the name whole and the menu under it, the sidebar beside it, the writing to the right. |
| T2 | The same in `book`, then `anatole`, then `relearn` | The header column at the far left, its name and links readable, in each. |
| T3 | `::: sidebar side=right` in `hyde` | The dark column still at the far left, the sidebar on the right. |
| T4 | Back to `paper`, sidebar on the left | The header and footer centered over the writing, as before. |
| T5 | `hyde` with the sidebar on the left, and the `::: header` block taken out of `rubric.md` | The site's name still in the dark column at the far left. |

## L. Leftovers from the live tests

Catalog version 13. L1 to L3 ask Jev (a cent or two); L4 and L5 make no calls.

| # | Do this | Expect |
|---|---|---|
| L1 | `::: a big quote from the book`, pause | `quote size=large`, with no `text=bigger` beside it. |
| L2 | `::: a quote in bigger type`, pause | A quote at size large or with `text=bigger`, never both. |
| L3 | On `::: quote`, add ` : big`, pause | `size=large` only. |
| L4 | Make a variant of a quote and keep it (or use one from E in TESTING-variants.md). Put `::: quote variant=<its name>` on two lines of one page and on a line of a second page. On the first line, **Remove**. | The first line goes back to `::: quote`. The other two keep `variant=<name>` with a warning that the site has no such variant, and the page draws all three as plain quotes, not as text. |
| L5 | `::: quote variant=nothing-like-it` on a quote with a variant left | The same warning; drawn as the plain quote. |

Hugo for macOS (`.pkg` only in the release) is unpacked by Rubric now, tested here with a made package and against the real release; on a Mac with no Hugo, a first `rubric` should fetch it into `~/.cache/rubric/hugo/0.169.0/hugo`. Nothing to do on Linux.

## A. The app slice (branch `app-slice`)

Step 9's first slice: the post on the left in Rune, the page on the right in a web view, one pick taken with Tab. The plan is [docs/app-slice.md](../docs/app-slice.md); the findings and numbers are in [docs/app-slice-findings.md](../docs/app-slice-findings.md). Start it with `app/scripts/run-nested.sh` (from anywhere): the app in a Xephyr window with an i3 of its own inside, drawing in software; the site's process starts with it, with the stub (no Jev calls): a pick comes only for a line that names a part (`::: a quote`, `::: a callout`), never from other words. The Xephyr window goes to workspace 6:Slack (`WORKSPACE=` names another, empty leaves it where it opens). The app takes the size the window has a second after it opens (tiled, floated or full screen in your i3); a later change of that size is not followed, so restart the script after one. Closing the Xephyr window, or Ctrl+C in its terminal, stops all of it. Do not open `sites/app-slice` in Neovim: its server is the live one, and a stub process and a live one refuse each other.

**On Omarchy (Hyprland), run it natively:** `app/target/release/rubric-app sites/app-slice/pages/posts/long.md` from the repo, after `cargo build --release` in `app/`; it opens through XWayland, with the stub, and the rows below judge Rune itself. Close the window to stop it; the site's process stops a minute later. What follows is for the Fedora machine with Xorg.

**Never straight on the NVIDIA display.** The app's window crashes Xorg there through a fault in NVIDIA's driver 575.64.05 (the findings, "The Xorg crash"); the nested run keeps its GPU work off the driver. Drawn in software, it is slower than it would be on the GPU, so A2, A3 and A14 judge the software path, not Rune's speed.

| # | Do this | Expect |
|---|---|---|
| A1 | Start the app | Window with the post on the left, ready to type at once; the page on the right within a second. |
| A2 | Type a paragraph fast | Letters appear with no lag; the page gains the paragraph in place. |
| A3 | Hold a key down for five seconds mid-post | No stutter in the editor; the page catches up when the key is released. |
| A4 | Move the caret from top to bottom | The page scrolls to follow. |
| A5 | Drag the divider left, right, and to each edge | Both panes resize together; each edge snaps; dragging back restores both, and typing still goes to the writing. |
| A6 | Start it with the Xephyr window full screen in your i3, then again tiled beside another window | Both panes fill the window each time. (Resizing after it starts is a Xephyr gap; see above.) |
| A7 | Click a link in the page, then click in the editor and type | The page goes there; typing goes to the editor. |
| A8 | On a new empty line type `::: a quote` | A closing `:::` appears below; a dimmed pick after the caret. |
| A9 | Press Tab | The line becomes the part; the page draws it. |
| A10 | After A9, undo once (Ctrl+Z) | The words come back. |
| A11 | Press Tab on a plain line | Nothing changes; the caret stays in the editor. |
| A12 | Ctrl+S, then `cat` the file | It holds what was typed. |
| A13 | Close the Xephyr window, then `pgrep -fa 'rubric-app\|Xephyr\|cli.ts\|hugo server\|WebKitWebProcess'` | Nothing, the site's process and Hugo included (unless the site's process was running before). |
| A14 | Type plain prose in Neovim on a post in `testing/`, and the same in the app | The app feels at least as immediate. This is the row that decides. |

After A12, `git checkout sites/app-slice/pages/posts/long.md` restores the post (once the slice is committed).

## B. The app's menu and a new part (branch `app-slice-2`)

The second slice: Tab on a `::: new: words` line opens a menu at the caret, which drafts the part, keeps it, rerolls it or cancels it; a line under the writing says where the draft is. The plan is [docs/app-slice-2.md](../docs/app-slice-2.md); what was found is under "Slice 2" in [docs/app-slice-findings.md](../docs/app-slice-findings.md). Start it as in A, with `app/scripts/run-nested.sh`. Drafts are the stub's (at once, no cost) unless a row says `LIVE=1`: "slow" in the words makes one take a second, "failing" makes it fail. In a menu: Up and Down move, Return or Tab chooses, Esc closes, any other key closes it and types.

| # | Do this | Expect |
|---|---|---|
| B1 | On a new line at the end of the post type `::: new: a tide clock` | The line is gray. Under the writing: `+ Tab drafts a part`. |
| B2 | Tab | A menu at the caret, inside the writing pane: New part, Draft (the stub), Cancel. |
| B3 | Return on Draft | The line turns blue; under the writing `◆ tide-clock drafted …`; the page draws the part. |
| B4 | Tab, Keep tide-clock, This site | The line becomes `::: tide-clock`; `✓ tide-clock kept` for four seconds; `ls sites/app-slice/parts` has it. Ctrl+Z brings `::: new: a tide clock` back. |
| B5 | `::: new: a brass bell`, draft it, then Tab, Reroll…, Notes…, type `name it tide-two`, Return | A field in the menu's place takes the typing, not the post. Then `◆ tide-two drafted`, drawn in the page. |
| B6 | Tab, Cancel on that draft | The line becomes `::: a brass bell` (no `new:`), as in Neovim; the draft leaves the page. |
| B7 | `::: new: a failing thing`, draft it | The line turns orange; `✗ draft failed · Tab retries`; Tab offers Retry. |
| B8 | Open a menu, then type a letter | The menu closes; the letter is in the writing. |
| B9 | Drag the divider far left, put the caret on a `new:` line, Tab | All of the menu is inside the narrow writing pane; none of it is under the page. |
| B10 | On a new line type `::: a brass gong`, wait for `→ draft a new part`, Tab | The line becomes `::: new: a brass gong` and its menu opens. |
| B11 | Draft a part, then Tab, Keep, Every theme. **Then undo it** (the line under this table) | `✓ … kept for every theme · catalog version N`, one more than before; the line is the part's. |
| B12 | Open and close a menu a few times, and choose Draft, while watching `top` | No stutter; the app's CPU falls back to nothing within a second. (In the nested window it draws in software, so a short burst is expected; this row matters on the native run.) |
| B13 | `LIVE=1 app/scripts/run-nested.sh`, then `::: new: a tide clock`, Tab, Draft (a few cents) | The seconds count up under the writing; a real part in about 22 s, drawn in the page. |
| B14 | `::: new: a quote from the keeper`, Tab | The menu starts with `Similar: quote`. Return on it lists the part; the page draws a quote on the line while it is looked at; Esc goes back to the first menu and the page to the line; Return on `quote` makes the line `::: quote`. |

**After B4 and B11, undo what they wrote.** `git status` shows it. B4: `git clean -fd sites/app-slice/parts`. B11: `git checkout catalogs/universal`, then `git clean -n catalogs/universal` to see the part's new files and `git clean -fd catalogs/universal` to remove them. The post: `git checkout sites/app-slice/pages/posts/long.md` if it was saved.

## C. The designed app (branch `slice-3`)

The third slice: the design's look, one panel for every menu, and the menus in it. The plan is [docs/app-slice-3.md](../docs/app-slice-3.md); what was found is under "Slice 3" in [docs/app-slice-findings.md](../docs/app-slice-findings.md). Start it natively: `cd app && cargo build --release`, then `app/target/release/rubric-app sites/app-slice/pages/posts/long.md`. Ctrl here is Cmd on the Mac.

| # | Do this | Expect |
|---|---|---|
| C1 | Start the app | A row over both panes reads `The long walk` and `Saved`. The writing is a serif (Literata), the row a sans (Instrument Sans). `#`, `**` and `:::` are light gray. |
| C2 | Type a letter | `Saved` goes. |
| C3 | Ctrl+S | `Saved` comes back. |
| C4 | Ctrl+T | A list of themes at the caret, inside the writing pane, Paper checked. |
| C5 | Down, a few times | Each move draws the whole app in that theme at once. |
| C6 | Esc | The theme from before. |
| C7 | With the list open, type a letter | The list closes, the theme from before, the letter in the writing. |
| C8 | Ctrl+T twice | The list opens and closes; the theme from before. |
| C9 | With the list open, Right on `Mode` (the first row) | Paper and Sepia dim; the app stays Paper. |
| C10 | Down | Ink, drawn at once. |
| C11 | Return | The list closes; Ink. |
| C12 | Quit and start again | Ink, dark. |
| C13 | Start again with `app/themes/nord.json` copied to `~/.config/rubric/themes/mine.json` | The app starts as before. |
| C14 | Ctrl+T | `Mine` is last, noted `Custom`. |
| C15 | Move the pointer over a row | That theme is drawn. |
| C16 | Click a row | That theme is kept; the list closes. |
| C17 | With the pointer resting where the list opens, Ctrl+T | The checked theme has the focus; nothing changes under the still pointer. |
| C18 | Up twice, the pointer still | The highlight is on the last theme; nothing changes under the pointer. |
| C19 | Start once with `RUBRIC_APP_THEME=fjord` before the command | Fjord. |
| C20 | Start from a terminal with these in `~/.config/rubric/themes/`: `a.json` reading `not json`, `b.json` reading `{}`, `c.json` reading `{ "theme": {} }`, and `d.txt` | Four lines on stderr, one for each file, each saying why it was skipped. |
| C21 | On a line reading `::: new: a tide clock`, Tab | Under the writing: `Not started`, the words, `Draft Ctrl+Enter`. A panel with `Draft` and its chip. |
| C22 | Tab | The highlight moves down a row, or stays on the last; no draft starts. |
| C23 | Click the chip | A second panel beside the first: tools, models, effort. |
| C24 | Choose a model | The chip names it. |
| C25 | Esc | The second panel closes. |
| C26 | Return on `Draft` | The status line counts the draft with `Stop Ctrl+.`, then reads `Ready` with `Keep Ctrl+Enter`. |
| C27 | In the line's menu, Return on `Reroll with changes…` | A second panel with a field. |
| C28 | Type `name it tide-two` | The letters go into the field, the first one too; the writing is untouched. |
| C29 | Return | Another take drafts; the status line reads `Ready` when it is done. |
| C30 | In the line's menu, Return on `Takes (2)` | The takes, the one shown checked. |
| C31 | Up and Down | Each move draws that take in the page. |
| C32 | Esc | The take shown before is drawn again. |
| C33 | Ctrl+Enter | The line becomes `::: tide-two`; `Kept` shows for 4 s. |
| C34 | On a line reading `::: new: a failing bell`, Ctrl+Enter | When it fails, the status line names the failure and its reason, with `Reroll Ctrl+R`. |
| C35 | Tab | The panel shows the failure above `Reroll`. |
| C36 | On the first line of a quote block (`::: quote`, a line of words, `:::`), Tab | A panel headed `Quote` under the start of the line: `Size` and `Align` as segments, `Cite` and a words field, `Look`, `Change…`, `Remove` in red. The page draws the quote. |
| C37 | Down and Up over every row, ten times each way | The highlight follows every key. |
| C38 | With the panel closed (Esc), type a letter | The letter lands in the writing. |
| C39 | In the quote's menu, Tab and Shift+Tab | Tab moves the highlight down a row, Shift+Tab up; neither chooses. |
| C40 | Right on `Size` | The line reads `::: quote size=large` at once and the page follows; the panel stays where it was. |
| C41 | Ctrl+Z | The line goes back; the panel closes. |
| C42 | In the quote's menu, on `Cite`, type `A. Keeper` | The letters go into the field, the first one too. |
| C43 | Return | The line gains `cite="A. Keeper"`; the panel does not move. |
| C44 | On the words field, type `bigger` | The letters go into the field. |
| C45 | Return | The line ends ` : bigger`, the caret after it, the pick showing. |
| C46 | Tab | The pick is taken. |
| C47 | In the quote's menu, Return on `Change…` | A second panel with a field and `Draft variant`. |
| C48 | Type `torn edge` | The letters go into the field. |
| C49 | Return | The line ends ` : torn edge`; the status line reads `Drafting` with `Stop Ctrl+.`. |
| C50 | Tab | `Stop` and `Cancel`. |
| C51 | Once the status line reads `Ready`, Ctrl+Enter | The line reads `::: quote variant=…`. |
| C52 | Tab | Rows `Every quote as …` and `Revert to original`. |
| C53 | Return on `Revert to original` | The line reads `::: quote` again. |
| C54 | In the quote's menu, Ctrl+Delete | The `:::` lines go, the words inside stay; `Removed` shows. |
| C55 | Ctrl+Z | Both lines come back. |
| C56 | Tab on `::: tide-two` (from C33) | `Custom` in the heading; `Reroll`, `Add to every site` and `Remove…`. |
| C57 | Ctrl+Delete | A second panel titled with the blocks that use it. |
| C58 | Return on `Keep` | The second panel closes. |
| C59 | In `Remove…` (Ctrl+Delete), Return on `Remove from site` | `Removed` once the server has done it; `sites/app-slice/parts/tide-two` is gone. |
| C60 | On an empty line, Tab | `Insert part…`, `New part…`, `Cut` and `Copy` dimmed, `Paste`. |
| C61 | Return on `Insert part…` | The list takes the menu's place: a field, then each group with its count. |
| C62 | Down to `Writing (7)`, then Right | Its parts in a panel beside, each with its description; the page draws `Lead` at the line. |
| C63 | Esc, then Esc | The text and the page as they were. |
| C64 | In `Insert part…`, type `quote` | The list turns flat with `Quote` at once as the letters are typed. |
| C65 | Return | `::: quote` and its closer. |
| C66 | On a line reading `::: three numbered steps`, the caret inside the words, Tab | `Steps` first, `Similar parts (N)`, `Draft new part`. |
| C67 | Return on `Steps` | The line reads `::: steps`. |
| C74 | From another terminal, `pkill -P "$(pgrep -x rubric-app)" -f WebKitWebProcess` | `Page restarted`, `audio and video off`; the page comes back. |
| C75 | The same again within 10 s | `Page stopped` in red with `Reload Ctrl+Shift+R`. |
| C76 | Ctrl+Shift+R | The page comes back; `Page stopped` goes. |
| C77 | Start with `RUBRIC_APP_THEME=paper RUBRIC_APP_MODE=light` before the command | Paper. |
| C78 | Ctrl+T | Ink, Fjord and the other themes with only a dark half are dim. |
| C79 | Down | Sepia; Ink is passed over. |
| C80 | Click `Ink` | Nothing changes. |
| C81 | Up twice | `Mode` has the highlight. |
| C82 | Right | Paper and Sepia dim, Ink and Fjord not; the app stays Sepia. |
| C83 | Up | The highlight goes to the last theme that is not dim. |
| C84 | Down | The highlight is back on `Mode`. |
| C85 | Esc | Paper, light. |
| C86 | On an empty line, Tab, then Return on `Insert part…`, Right on `Writing (7)` | The parts beside the groups. |
| C87 | Left | Back to the groups; the page as it was. |
| C88 | Type `a` | The list turns flat with no groups, at most twelve rows tall, with a scroll bar. |
| C89 | Down twenty times | The rows scroll under the field; the field stays where it is. |
| C90 | Esc | The text and the page as they were. |
| C91 | Drag the divider until the writing pane is about 400 wide, then Tab on an empty line, `Insert part…`, Right on a group | The parts in the groups' place, with `‹ Insert part` on top. |
| C92 | Click `‹ Insert part` | The groups again. |
| C93 | Esc, drag the divider back, then Tab on an empty line near the bottom of the window, `Insert part…`, type `a` | The list opens above the line, twelve rows tall. |
| C94 | Esc. On an empty line with a blank line above it, Tab, `Insert part…`, Right on `Writing (7)`, Down to `Callout` | The page draws a callout holding faded sample text. |
| C95 | Down to `Sidenote`, then Up to `Quote` | Each drawn with faded sample text. |
| C96 | Esc twice, then type `::: section ` (with the space) | A closer appears; the page draws a section holding faded sample text. |
| C97 | Esc. On an empty line, Tab, `Insert part…`, type `warning` | `Callout` shows at once as the letters are typed. |
| C98 | Clear the field, then type `a quote from the keeper` | The groups come back when cleared; after typing stops, `Quote` appears a moment later from the server. |
| C99 | Esc. On an empty line above a paragraph, type `::: three numbered steps` (leaving the block empty) | A closing `:::` appears below; one line of gray (`→ steps`) shows after the caret, with nothing over the `:::` or the paragraph below. |
| C100 | Tab | The line becomes `::: steps` and the starter lines appear between the fences. |

Run every row. There is no C68 to C73: they needed a machine without `gst-plugins-base` and `gst-plugins-good`, and the run of 2026-11-26 saw what they asked. C77 to C96 are sitting 6: themes with one mode, the list that wraps, Insert part…'s groups, lists of at most twelve rows and the starters. C64 and C97 to C100 are sitting 7: instant search in Insert part… with server fallback, and one-line ghost text. C21 to C67 run with the stub, so nothing is paid for. A tool or model chosen in C24 is only checked, never run. The menus open with Tab; a right-click is still the editor's own menu. Delete is ⌫ on the Mac. Never choose `Add to every site` (C56): it writes the catalog.

**After the rows, undo what they wrote:** `rm ~/.config/rubric/app.json ~/.config/rubric/themes/{mine.json,a.json,b.json,c.json,d.txt}`, then close the app and run `app/scripts/clean-test.sh`, which puts the site back.

## D. The move to Rune `41cfc07` (branch `rune-move`)

Move of Rune's pin from `0ca0756` to `41cfc073ca5845f1d689a41535d796f37a8f7eba` with its eight patches; no new app features. Findings and before/after numbers are under "The move to Rune `41cfc07`" in [docs/app-slice-findings.md](../docs/app-slice-findings.md). Start natively from a terminal: `cd app && cargo build --release`, then `app/target/release/rubric-app sites/app-slice/pages/posts/long.md`.

| # | Do this | Expect |
|---|---|---|
| D1 | Start the app as above | The writing on the left, the page on the right, and no second title bar or frame around the window. |
| D2 | Type a sentence | Each letter shows at once, as it did before the move. |
| D3 | Hold a letter key down for five seconds in the middle of the post | The letters keep pace with the key; no stutter. |
| D4 | Ctrl+T, Down, Return | The theme is kept. |
| D5 | On `::: quote`, Tab, then Right on `Size` | The line gains `size=large`; the page follows. |
| D6 | On an empty line, Tab, Return on `Insert part…`, type `callout`, Return | `::: callout` and its closer. |
| D7 | On a line reading `::: new: a brass clock`, Tab, Return on `Draft` | The status line reads `Ready`. |
| D8 | Ctrl+Enter | The line becomes the part's; `Kept` shows. |
| D9 | Right-click in the writing | The editor's own menu, as before. |
| D10 | Leave the window untouched for 30 s and watch `top` for `rubric-app` | Under 1% CPU. |
| D11 | On `::: quote`, Tab then Esc, ten times | Ten `menu drawn` lines in the terminal, none over 50 ms. |
| D12 | Quit. Start again with `RUBRIC_IME=1` before the command | The app starts as before. |
| D13 | On `::: quote`, Tab, Down to `Cite`, Return, type a letter, Return | The letter is in `cite=`. |
| D14 | Type a letter in the writing | The letter lands in the writing. |
| D15 | D13 and D14 again, twenty times in all | No key is ever lost. If the keys stop, note which round. |

D2 and D3 matter most: measured without a window, a typed letter costs about 5 ms on this Rune against 0.2 ms before.

**After section D, put the site back:** close the app, `rm -f ~/.config/rubric/app.json`, and run `app/scripts/clean-test.sh`.

## E. Right-click, in-place panels, and draft lines

Start the release build natively on the sample post (stub, no Jev key needed): `app/target/release/rubric-app sites/app-slice/pages/posts/long.md`.

| # | Do | Expect |
|---|---|---|
| E1 | Right-click on a plain line of writing (nothing selected) | The caret moves there; a menu opens under that line with Cut (dim), Copy (dim), Paste. |
| E2 | Right-click on an empty line | The caret moves there; the Insert menu opens under that line (`Insert part…`, `New part…`, Cut, Copy, Paste). |
| E3 | Right-click on a `::: quote` line | The caret moves there; the Quote part menu opens under that line. |
| E4 | Type `::: three steps` on a new line, move the caret to another line, then right-click on `::: three steps` | The caret moves to `::: three steps`; the words menu opens under it. |
| E5 | Type `::: new: a brass clock` on a new line, move the caret elsewhere, then right-click on `::: new: a brass clock` | The caret moves there; the draft menu (`Draft`) opens under that line. |
| E6 | Select a few words in a paragraph, right-click inside the selection, and click Copy; click an empty line and press Ctrl+V | The selection stays on right-click, Cut and Copy are not dim, and Ctrl+V pastes the selected words. |
| E7 | Type `::: a quote` on a new line and wait for the dimmed pick to show, then right-click on that line | The line stays `::: a quote` (the pick is not taken) and the words menu opens under it. |
| E8 | On `::: quote`, add ` cite=a : torn edge`, wait for `⇒ change quote`, and press Tab | The part menu and `Change quote` open directly under the `::: quote` line from the first frame, with no jump from the top left; the `Change quote` field has the keys. |
| E9 | On `::: quote`, press Tab then Esc ten times | Ten `menu drawn …: part, server …` lines in the terminal, none over 50 ms. |
| E10 | On `::: new: a brass clock` (before drafting) | A dotted gray 2-point bar 18 points left of the line and `Not started` in gray at the line's right end. |
| E11 | Press Tab and Return on `Draft` | While drafting, a dashed accent bar on the left and `Drafting 0:XX` at the right; once finished, a solid accent bar and `Ready` at the right. |
| E12 | Press Ctrl+Enter to keep the draft | The line becomes the part's; the bar and `Ready` label disappear. |
| E13 | Type `::: new: a failing bell`, press Tab and Return on `Draft` | Once failed, a solid red/warn bar on the left and `Failed` at the right end. |
| E14 | Scroll the writing pane down and back up past `::: new: a failing bell` | The bar and `Failed` label move with the line and disappear once scrolled out of the writing pane. |
| E15 | On `::: new: a failing bell`, type enough words to reach the right edge of the column | The `Failed` label disappears before the text touches it; the bar on the left stays. |

**After section E, put the site back:** close the app and run `app/scripts/clean-test.sh`.

## F. The shell, sitting 1: the window and the toolbar (branch `shell`)

Start the release build natively from the repo's root (stub, no Jev key needed): `cargo build --release --manifest-path app/Cargo.toml`, then `app/target/release/rubric-app sites/app-slice/pages/posts/long.md`.

| # | Do | Expect |
|---|---|---|
| F1 | Start the app as above | Borderless window with no system title bar; the 40-point top row of the window holds Drawer, View, `The long walk` + `Saved` centered, Open in browser, and the circular close button. The page attaches in the right pane and draws the post. |
| F2 | Drag the divider left and right | The page follows the divider inside its pane with no offset or clipping. |
| F3 | Resize the window | Both panes and the page resize cleanly with no offset or clipping. |
| F4 | Float the window in Hyprland and drag an empty spot of the top row | The window moves; dragging a button does not move the window. |
| F5 | Drag from each of the 4-point window edges and corners | Each edge and corner shows a resize cursor and resizes the window without blocking the top row's controls. |
| F6 | Edit `title:` in the post's front matter (`title: "Three days on the coast path"`) | The centered title in the top row updates live to `Three days on the coast path` (front matter `title:` beats the `#` heading). |
| F7 | Hover over the Drawer button | Drawer fills on hover with a pointer cursor; after a brief pause a 26-point tip reads `Posts and pages` `Ctrl+O` inside the top row to its right. |
| F8 | Hover over the View button | View fills on hover; after a brief pause a tip reads `View` inside the top row to its right. |
| F9 | Hover over Open in browser | Open in browser fills on hover; after a brief pause a tip reads `Open in browser` `Ctrl+Shift+B` inside the top row to its left. |
| F10 | Hover over the circular close button | Close fills on hover; after a brief pause a tip reads `Close window` `Ctrl+W` inside the top row to its left. |
| F11 | Click the View button | A popover hangs right under the View button with `Both panes` (ticked, `Ctrl+1`), `Writing only` (`Ctrl+2`), `Page only` (`Ctrl+3`). |
| F12 | Press Esc | The View popover closes. |
| F13 | Drag the divider to an uneven split (~35/65) | Both panes hold the ~35/65 split. |
| F14 | Press `Ctrl+2` (writing only) | The page hides and the View button stays filled. |
| F15 | Press `Ctrl+1` (both panes) | The divider returns to half and half (50/50), the page draws immediately (not blank), and typing lands in the writing. |
| F16 | Press `Ctrl+3` (page only) | The writing hides and View stays filled. |
| F17 | Hover Drawer and Close while in page-only view | Their tips still show cleanly inside the top row without overlapping the page. |
| F18 | Click View while in page-only view | The page yields a 300-point column at the left in the pane's color with a hairline at its right edge, so none of the View popover is covered. |
| F19 | Press Esc | The View popover closes and the page snaps back to the left edge beside the divider. |
| F20 | Press `Ctrl+1` | Both panes return and typing lands in the writing. |
| F21 | Resize the window slowly down through 760 points wide (floating) | The title's max width shrinks smoothly with no jump at 760 points; at 760 wide or narrower Open in browser leaves the top row without the title touching any button. |
| F22 | Click View while 760 wide or narrower | Open in browser appears as the View popover's last item under a hairline. |
| F23 | Click Open in browser in the narrow View popover | Opens this post's live URL (`http://127.0.0.1:1415/posts/long/`) in the system browser and closes the popover. |
| F24 | Resize back to full width and press `Ctrl+Shift+B` | Opens this post's live URL in the system browser. |
| F25 | Click Open in browser in the top row | Opens this post's live URL in the system browser. |
| F26 | Rest the pointer over the page (without clicking it) and type a word | The word lands in the writing. |
| F27 | Press `Ctrl+3` (page only) with the pointer over the page | Page-only view opens. |
| F28 | Press `Ctrl+1` with the pointer still over the page | Both panes return. |
| F29 | Click in the page, select a word, and press `Ctrl+C` | The word is copied from the page. |
| F30 | Click in the writing and press `Ctrl+V` | The copied word pastes into the writing. |
| F31 | Click in the page, then press `Ctrl+2` | The page hides (writing only) without clicking in the app first. |
| F32 | Press `Ctrl+1` | Both panes return. |
| F33 | Type a word without clicking in the writing first | The word lands in the writing. |
| F34 | Click the circular close button | The window closes cleanly with no `rubric-app` or `WebKitWebProcess` left running. |
| F35 | Start the app again and press `Ctrl+W` | The window closes cleanly with no `rubric-app` or `WebKitWebProcess` left running. |

**After section F, put the site back:** run `app/scripts/clean-test.sh`.

## G. The shell, sitting 2: saving, and the site's pages (branch `shell`)

Start the release build natively from the repo's root (stub, no Jev key needed): `cargo build --release --manifest-path app/Cargo.toml`, then `app/target/release/rubric-app sites/app-slice/pages/posts/long.md`.

| # | Do | Expect |
|---|---|---|
| G1 | Start the app as above | The top row of the window reads `The long walk` and `Saved`. |
| G2 | Type a word at the end of a paragraph | The top row reads `Edited` right away; `cat sites/app-slice/pages/posts/long.md` does not hold the word yet. |
| G3 | Wait just over a second without typing | The top row reads `Saved`; `cat sites/app-slice/pages/posts/long.md` holds the word. |
| G4 | Type a letter, wait half a second, then type another letter | The top row stays `Edited` until about a second after the second letter, then reads `Saved`. |
| G5 | Leave the window untouched for 10 s and watch `top` for `rubric-app` | Under 1% CPU. |
| G6 | In another terminal, run `chmod 555 sites/app-slice/pages/posts` | The folder is read-only; the top row still reads `Saved`. |
| G7 | Type a word in the writing and wait just over a second | The top row reads `Not saved` in red; a status line under the writing reads `Post not saved`, `The site folder could not be written.`, with `Retry` and `Ctrl+S`. |
| G8 | Type `::: new: a brass clock` on a new line and leave the caret on it | `Post not saved` stays in the status line in place of the `new:` line's status. |
| G9 | Press `Ctrl+3` (page only) | The `Post not saved` status line spans a 34-point strip across the bottom of the window below the page. |
| G10 | Press `Ctrl+1` (both panes) | Both panes return; `Post not saved` is under the writing again. |
| G11 | In the other terminal, run `chmod 755 sites/app-slice/pages/posts` | The folder is writable again; `Not saved` stays until saved. |
| G12 | Click `Retry` in the status line | The file is written on disk, `Post not saved` disappears, and the top row reads `Saved`. |
| G13 | Run `chmod 555 sites/app-slice/pages/posts` in the other terminal and press `Ctrl+S` | `Not saved` and the `Post not saved` status line show at once. |
| G14 | Run `chmod 755 sites/app-slice/pages/posts` in the other terminal, type one letter, and wait just over a second | Autosave tries again on its own after the change, writes the file, and clears both `Not saved` and the status line. |
| G15 | Type a word and immediately press `Ctrl+W` (within a second) | The window closes cleanly and `cat sites/app-slice/pages/posts/long.md` holds the word. |
| G16 | Start the app on the site's folder: `app/target/release/rubric-app sites/app-slice` | Opens the site's newest post (`The long walk`) with its page drawn on the right. |

**After section G, put the site back:** run `chmod 755 sites/app-slice/pages/posts`, close the app, and run `app/scripts/clean-test.sh`.

## H. The shell, sitting 3: the drawer (branch `shell`)

Before starting, add two extra posts to `sites/app-slice/pages/posts/` (or test on a copy with at least three posts, including one with `draft: true` and one from an earlier year, plus `pages/_index.md`), then start the release build natively: `cargo build --release --manifest-path app/Cargo.toml`, then `app/target/release/rubric-app sites/app-slice`.

| # | Do | Expect |
|---|---|---|
| H1 | Hover over the Drawer button at the top left | The button is no longer dimmed; it fills on hover with a pointer cursor and shows the `Posts and pages` `Ctrl+O` tip inside the toolbar to its right. |
| H2 | Click the Drawer button | A 300-point drawer slides in from the left over the writing (140 ms) without moving the writing behind it; the Drawer button stays filled. |
| H3 | Inspect the drawer's rows | The site's name at the top, then `Pages` (`Home` first, then other pages; no `rubric.md`), then `Posts` newest first (`12 June` for this year, with year for earlier years, `· Draft` on drafts). The open post has a 2-point accent bar at its left and a bold title with no fill. |
| H4 | Move the pointer over another row | That row gets the hover fill; moving away clears it. |
| H5 | Press `Ctrl+O` | The drawer slides out to the left (140 ms); the page stays drawn and in place. |
| H6 | Press `Ctrl+O` again, then type `abc` | Nothing is typed into the writing while the drawer is open. |
| H7 | Press `Esc`, then type a word in the post's body | The drawer slides out, keys return to the writing, the word lands in the post, and the top row reads `Edited`. |
| H8 | Within a second (before autosave writes), press `Ctrl+O`, press `Down`, and press `Return` | The first post's unsaved change is written to disk before switching; the drawer closes; the second post opens with its title in the top row (`Saved`), caret at the start, and the page navigates to it. |
| H9 | Press `Ctrl+Z` right after switching | Nothing from the first post comes back. |
| H10 | Press `Ctrl+O`, then click outside the drawer in the writing pane | The drawer slides closed and keys return to the writing. |
| H11 | Press `Ctrl+O`, then click inside the live page pane | The drawer closes cleanly. |
| H12 | Drag the divider to an uneven split (~35/65), then press `Ctrl+1` | The divider jumps to half and half (50/50). |
| H13 | Drag the divider to ~65/35, open the View popover, and click `Both panes` | The popover closes and the divider jumps to half and half (50/50). |
| H14 | Press `Ctrl+3` (page only), then press `Ctrl+O` | The page yields a 300-point column at the left so the drawer sits beside it without overlap or blanking. |
| H15 | Press `Esc` while in page-only view | The drawer slides out and the page returns cleanly to the left edge beside the divider, neither blank nor misplaced. |
| H16 | Press `Ctrl+1`, then drag the divider left so the writing pane is narrower than 300 points and press `Ctrl+O` | The page gives way so its left edge sits at 300 points while the drawer is open, and returns when closed. |
| H17 | In another terminal, run `chmod 555 sites/app-slice/pages/posts`, type a word in the open post, press `Ctrl+O`, arrow to another post, and press `Return` | The switch is refused, the first post stays open with its unsaved text, the top row reads `Not saved`, and the status line reads `Post not saved` with `Retry`. |
| H18 | Run `chmod 755 sites/app-slice/pages/posts` and click `Retry` | The post saves and the status line clears. |
| H19 | Open the drawer, delete another post's file from disk in the other terminal, then click that deleted post in the drawer | The open post stays open and the status line says `Post not opened`. |
| H20 | In the other terminal, edit and save the currently open post's file on disk, then type a word in the app and wait just over a second | The external change on disk is NOT overwritten; the top row reads `Not saved` and the status line reads `Post changed on disk`, `Another program changed this file.`, with `Reload` and `Overwrite` (neither with a key). |
| H21 | Click `Reload` in the status line | The writing is replaced with the file's text from disk, the status line clears, the top row reads `Saved`, and the page updates to the reloaded text. |
| H22 | From both panes, press `Ctrl+2` (writing only) | The writing pane and the page move together smoothly to the right in one motion, with no gap between them and no blank page, until the page slides out and writing fills the window. |
| H23 | Press `Ctrl+1` (both panes) | The writing pane and the page move together smoothly back to half and half in one motion, with the page sliding in from the right flush against the divider and no blank frame. |
| H24 | Press `Ctrl+3` (page only) | The page grows to full width and glides smoothly left over the writing pane to the left edge, with no bar of window ground color and no blank frame. |
| H25 | From page only, press `Ctrl+1` (both panes) | The writing pane sits in its final place under the page from the first frame while the page glides smoothly right at full width to uncover it (no bar of window ground color on the left, middle, or right), then settles cleanly to half width. |
| H26 | From page only (`Ctrl+3`), press `Ctrl+O` to open the drawer and `Ctrl+O` (or `Esc`) to close it | On open, the page glides smoothly right over 140 ms uncovering the drawer in place (no ground-color bar or blank cover gap) and settles to its narrower width; on close, the page grows and glides smoothly left over 140 ms covering the drawer back to the left edge. |
| H27 | With the open post `Saved` and the caret on a middle line, switch focus to another window, edit and save the post on disk, then switch focus back to the app | The writing updates to the file's text by itself with no status message, the top row stays `Saved`, and the caret stays on that line (or the last line if shorter). |
| H28 | With the open post `Saved`, edit and save it on disk from another terminal without unfocusing the app, then press `Ctrl+O` | The writing updates to the file's text by itself with no status message as the drawer opens. |
| H29 | Press `Esc`, type a word in the open post, edit and save the post on disk from another terminal before autosave runs, and wait just over a second | The file on disk is not overwritten; the top row reads `Not saved` and the status line reads `Post changed on disk`, `Another program changed this file.`, with `Reload` and `Overwrite` (no keys). |
| H30 | With `Post changed on disk` showing, press `Ctrl+O`, arrow to another post, and press `Return` | Switching is refused, the current post stays open with its unsaved writing, and `Post changed on disk` stays in the status line. |
| H31 | Click `Overwrite` in the status line | The conflict clears, the top row reads `Saved`, and the file on disk holds the app's writing at once. |
| H32 | Trigger `Post changed on disk` again (type a word, edit and save the post on disk from another terminal, wait just over a second), then press `Ctrl+W` | The window closes cleanly; the original post on disk keeps the external edit, `<site>/.rubric/unsaved/<path inside pages>.md` holds the app's writing (nothing new under `pages/`), and the terminal prints where it went. |

**After section H, put the site back:** run `chmod 755 sites/app-slice/pages/posts`, remove any extra test posts you added and `sites/app-slice/.rubric/unsaved`, close the app, and run `app/scripts/clean-test.sh`.

## I. The shell, sitting 4: a post's details (branch `shell-2`)

Before starting, copy `sites/app-slice` to a temp folder (or test in `sites/app-slice` and restore with `app/scripts/clean-test.sh` afterwards) and add a post `pages/posts/coast.md` with YAML front matter holding a `# comment`, `title: "Three days on the coast path"`, `date: 2026-06-12`, `tags: [coast, walking]`, `hide: [comments, pager]`, `cover: /images/estuary.jpg`, and a `::: a quote` block in its body, plus a post `pages/posts/unreadable.md` whose `tags:` is a multi-line YAML list (`tags:\n  - coast\n  - walking`). Start the release build natively: `cargo build --release --manifest-path app/Cargo.toml`, then `app/target/release/rubric-app <site>/pages/posts/coast.md`.

| # | Do | Expect |
|---|---|---|
| I1 | Open `coast.md` as above | No raw `---` front matter in the writing. Above the writing: `Three days on the coast path` in 30-point Literata bold, `12 June · coast, walking · estuary.jpg` in 12.5-point sans 6 points below it, then a 22-point gap and the body. The live page draws on the right. |
| I2 | Press `Up` with the caret at the start of the writing | Caret jumps to the end of the title line. |
| I3 | Type ` in June` in the title line and wait just over a second | The top row and the live page update to `Three days on the coast path in June`; after autosave, `cat` shows only the `title:` line changed while `# comment`, `hide: [comments, pager]`, and `cover:` stayed byte-for-byte identical. |
| I4 | Press `Return` in the title line | Caret jumps to the start of the writing; no line break is inserted into the title. |
| I5 | Press `Backspace` at the start of the writing | Caret jumps to the end of the title line. |
| I6 | Press `Down` at the end of the title line | Caret jumps to the start of the writing. |
| I7 | Paste multi-line text into the title line | Line breaks are flattened to spaces; the title stays on one logical line. |
| I8 | Type a word in the writing, then press `Ctrl+Z` twice | Only the writing edit is undone; undo never crosses into the title or front matter. |
| I9 | Hover over the quiet line under the title | The quiet line fills with the hover color and shows a pointer cursor. |
| I10 | Click the quiet line | The Post panel opens hung under the quiet line (`Post` + `Ctrl+Shift+I`, `Title`, `Date` showing `12 June 2026`, `Draft`, `Tags` showing `coast, walking`; no `Cover` row yet). |
| I11 | Press `Esc`, then press `Ctrl+Shift+I` | `Esc` closes the panel and returns keys to the writing; `Ctrl+Shift+I` opens the Post panel again. |
| I12 | In the Post panel, edit `Date` to `15 July 2026` and press `Return` | Quiet line updates to `15 July`, the live page updates to `July 15, 2026`, and front matter writes `date: 2026-07-15`. |
| I13 | Edit `Date` to `early summer` and press `Return` | Kept as written (`date: early summer` in front matter and `early summer` in the quiet line). Then change `Date` back to `15 July 2026`. |
| I14 | Toggle `Draft` on, wait for save, then toggle `Draft` off and wait for save | Ticking `Draft` adds `draft: true` and shows `Draft` in the quiet line; unticking removes the `draft:` line from the file and clears `Draft` from the quiet line. |
| I15 | Edit `Tags` to `coast, cliffs`, press `Return`, then press `Esc` | Front matter writes `tags: [coast, cliffs]`, quiet line shows `coast, cliffs`, live page tags update, and `Esc` returns keys to the writing. |
| I16 | Put the caret at the end of `::: a quote` in the body and press `Tab` once the pick shows | The dimmed pick appears on that exact body line (shifted past front matter) and `Tab` turns it into `::: quote` drawn on the live page. |
| I17 | Open `sites/app-slice/pages/posts/long.md` and scroll down through the post | The title line and quiet line (`16 November`) scroll away together with the writing. |
| I18 | Open `unreadable.md` (multi-line YAML `tags:`) | Front matter is shown raw in the writing with no title line and no quiet line; `Ctrl+Shift+I` does nothing. |
| I19 | Open a `.md` file with no front matter (outside the site or added briefly) | Opens with a dimmed `Title` placeholder, `Untitled` in the top row, and `Post details` under it; pressing `Up` and typing a title creates `---` front matter and saves cleanly. |
| I20 | Switch to the Ink theme (`Ctrl+T`) and open the Post panel (`Ctrl+Shift+I`) | Title, quiet line, and Post panel render cleanly in Ink with no visual artifacts or blank page frames. |

**After section I, put the site back:** remove `coast.md`, `unreadable.md`, and any temp file you created, close the app, and run `app/scripts/clean-test.sh`.

## J. The shell, sitting 5: making and changing posts (branch `shell-2`)

Start the release build natively on `sites/app-slice` (stub, no Jev key needed): `cargo build --release --manifest-path app/Cargo.toml`, then `app/target/release/rubric-app sites/app-slice`. (For J16–J17 you can test `Unsaved writing kept` at the end by creating one file under `sites/app-slice/.rubric/unsaved/`.)

| # | Do | Expect |
|---|---|---|
| J1 | Press `Ctrl+O` to open the drawer | `+ New post` with `Ctrl+N` sits right under `App Slice`, above `Pages` and `Posts`. |
| J2 | Click `+ New post` (or press `Ctrl+N` with the drawer closed) | Drawer closes, `sites/app-slice/pages/posts/untitled.md` is created (`title: ""`, today's date, `draft: true`), top row reads `Untitled`, dimmed `Title` placeholder shows with the caret inside it, and the quiet line reads `<today> · Draft`. |
| J3 | Type `Morning on the headland` in the title line and wait just over a second | Top row updates to `Morning on the headland` and saves to `untitled.md`. |
| J4 | Press `Ctrl+O`, select `The long walk`, and press `Return` | `untitled.md` is renamed once to `morning-on-the-headland.md` on disk (`ls sites/app-slice/pages/posts`), `The long walk` opens, and its page draws on the right. |
| J5 | Press `Ctrl+O`, open `Morning on the headland`, change its title to `Evening on the headland`, wait for save, and switch back to `The long walk` | The file stays `morning-on-the-headland.md` (never renamed a second time). |
| J6 | Press `Ctrl+O` and hover over `Home` under `Pages`, then right-click `Home` | No `···` button appears on `Home` and right-clicking opens no menu. |
| J7 | Hover over `Evening on the headland` under `Posts` | The row fills with the hover color and a `···` button appears at its right end. |
| J8 | Click `···` on `Evening on the headland` (or right-click the row) | A post menu opens strictly inside the drawer under the row: `Rename`, `Duplicate` (`Ctrl+D`), hairline, `Delete…` (`Ctrl+Delete`) in red. |
| J9 | Click `Rename` in the menu, type `Discarded name`, and press `Esc` | An accent-bordered field replaces the title in the row while keeping the date/draft line below; pressing `Esc` cancels without changing the file on disk. |
| J10 | Open the post menu again, click `Rename`, type `Harbor mist`, and press `Return` | The row updates to `Harbor mist`, only the `title:` line in `morning-on-the-headland.md` changes, and the filename stays `morning-on-the-headland.md`. |
| J11 | With `Harbor mist` selected in the drawer, press `Ctrl+D` (or click `Duplicate` in its menu) | `morning-on-the-headland-copy.md` is created beside it with `title: "Harbor mist copy"` and `draft: true`, opens immediately, and the drawer closes. |
| J12 | Press `Ctrl+O`, select `Harbor mist copy`, and press `Ctrl+Delete` (or choose `Delete…` in its menu) | A second step opens inside the drawer titled `Draft, never published`, with `Keep` (`Esc`) highlighted first and `Delete` in red. |
| J13 | Press `Return` on `Keep` (or press `Esc`) | The menu closes, the drawer stays open, and `morning-on-the-headland-copy.md` is untouched on disk. |
| J14 | Press `Ctrl+Delete`, press `Down` to `Delete`, and press `Return` | `morning-on-the-headland-copy.md` moves to `sites/app-slice/.rubric/trash/` (exact bytes, gone from `pages/posts/`), the newest other post opens automatically behind the drawer, and the drawer list refreshes without it. |
| J15 | Repeat Delete on a non-draft post (such as a copy with `Draft` unticked) | The Delete step is titled `Published` (no extra sentence), with `Keep` (`Esc`) first and `Delete` in red. |
| J16 | With enough posts to reach the bottom of the drawer (or a shorter window), right-click a post row near the bottom of the drawer (also check in Ink via `Ctrl+T`) | The post menu flips upward **above** that row and stays completely inside the 300-point drawer with no bleed onto the page. |
| J17 | Close the app, run `mkdir -p sites/app-slice/.rubric/unsaved/posts && cp sites/app-slice/pages/posts/long.md sites/app-slice/.rubric/unsaved/posts/long.md && echo "Rescued line." >> sites/app-slice/.rubric/unsaved/posts/long.md`, then start the app on `long.md` and click `Open` in the status line | Status line shows `Unsaved writing kept` with `Open` and `Discard`. Clicking `Open` loads the rescued text into the writing, marks it `Edited`, and removes `.rubric/unsaved/posts/long.md` once autosave (or `Ctrl+S`) succeeds. |
| J18 | Repeat J17's setup, start the app on `long.md`, and click `Discard` | `.rubric/unsaved/posts/long.md` is deleted immediately, the status line clears, and the open post's writing is untouched. |

**After section J, put the site back:** close the app, remove any posts you added under `sites/app-slice/pages/posts/` (keep `long.md`), remove `sites/app-slice/.rubric/trash` and `sites/app-slice/.rubric/unsaved`, and run `app/scripts/clean-test.sh`.

## K. The shell, sitting 6: Sites and cover (branch `shell-2`)

Before starting, build the release binary: `cargo build --release --manifest-path app/Cargo.toml`. To keep your own config clean while testing, you can run with a temporary `XDG_CONFIG_HOME` (e.g. `TMP_CFG=$(mktemp -d)` and `XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app ...`), and make a throwaway folder for new sites (e.g. `mkdir -p /tmp/rubric-k-test /tmp/rubric-k-empty`).

| # | Do | Expect |
|---|---|---|
| K1 | Run `XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app` with no arguments (empty config) | App opens straight onto the full-window Sites screen: `Sites` centered in the top bar, no back button on the left, and centered `New site` button + `Open folder…` link with no black web-view box. |
| K2 | Click `Open folder…` and pick `/tmp/rubric-k-empty` (an empty non-site folder) in the native folder chooser | Native folder picker opens cleanly on Hyprland; choosing `/tmp/rubric-k-empty` opens the `Not a Rubric site` sheet showing the path and `Make a site here`. |
| K3 | Click `Make a site here` | A new Rubric site is created in `/tmp/rubric-k-empty`, its first post opens in the editor with its live page on the right, and it is saved to `$TMP_CFG/rubric/sites.json`. |
| K4 | Close the app (`Ctrl+W`), then run `XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app` again with no arguments | Opens straight back into the last site (`/tmp/rubric-k-empty`) and its newest post, skipping the Sites screen. |
| K5 | Press `Ctrl+O` to open the drawer | The site header at the top of the drawer shows the site's name on the left and `Sites` with `Ctrl+Shift+O` on the right. |
| K6 | Click the site header (`Sites`) in the drawer | Drawer closes, the native page hides cleanly, and the Sites screen opens with `‹ <site name> [Esc]` on the top left, `Open folder…` top right, a dashed `+ New site` tile, and the site's tile colored in its theme with its newest post title and `Updated today`. |
| K7 | Press `Esc` (or click `‹ <site name>`), then press `Ctrl+Shift+O` | `Esc` returns cleanly to the open post and live page (no overlap, no blank page); `Ctrl+Shift+O` opens Sites again. |
| K8 | Click `+ New site`, type `Harbor Log` in `Name`, click `Change…` to pick `/tmp/rubric-k-test`, and click `Create` | Native folder picker opens for `Change…`; `Kept in` updates to `/tmp/rubric-k-test/harbor-log`; clicking `Create` makes `Harbor Log`, stops the previous site's server process within 1 second (`pgrep -f rubric-k-empty` finds nothing), and opens `Harbor Log` with its live page. |
| K9 | Press `Ctrl+Shift+O`, click `+ New site`, type `Harbor Log`, and point `Kept in` to `/tmp/rubric-k-test/harbor-log` | The sheet switches to `Already a site` (`This folder holds Harbor Log.`) with `Open Harbor Log` instead of `Create`. Press `Esc` to close the sheet. |
| K10 | Click `Open folder…` and pick `sites/app-slice` | Switches to `App Slice`, stops `Harbor Log`'s process within 1 second, opens `The long walk`, and draws its live page on the right. |
| K11 | Press `Ctrl+Shift+O`, use `Left` / `Right` arrow keys to move across tiles, then press `Return` on `Harbor Log` | Focus outline moves across tiles; `Return` saves the open post, stops `App Slice`'s server process, and switches cleanly to `Harbor Log`. |
| K12 | Press `Ctrl+Shift+O`, hover over `Harbor Log`'s tile, and click `···` | `···` appears on hover and opens the tile menu: `Rename`, `Show folder`, hairline, `Remove from list`. |
| K13 | Click `Rename`, type `North Harbor`, and press `Return` | Tile name edits in place and updates to `North Harbor`; both `pages/_index.md` (`title:`) and `hugo.toml` (`title =`) update while the folder name stays `harbor-log` and every other line stays untouched. |
| K14 | Open `···` on `North Harbor` and click `Show folder` | The folder opens in your desktop file manager. |
| K15 | Open `···` on `App Slice` and click `Remove from list` | `App Slice` disappears from the Sites grid and `$TMP_CFG/rubric/sites.json`, and every file inside `sites/app-slice` is untouched. |
| K16 | In a terminal, move `/tmp/rubric-k-empty` to `/tmp/rubric-k-moved`, then press `Esc` and `Ctrl+Shift+O` to refresh Sites | The moved site's tile turns muted/dashed with red `Folder missing` and `···`. |
| K17 | Click the `Folder missing` tile, click `Find folder…`, and pick `/tmp/rubric-k-moved` | The `Folder missing` menu shows the missing path, `Find folder…`, and `Remove from list`; picking `/tmp/rubric-k-moved` restores the site in the list and opens it. |
| K18 | Press `Ctrl+Shift+I` to open the Post panel on any managed post | `Cover` appears as the last row showing `None` (or the current cover filename) and a `Change…` chip. |
| K19 | Click `Change…` on `Cover` and pick an image file in the native file picker | Native image chooser opens; choosing an image outside `<site>/static/` copies it into `<site>/static/images/`, writes `cover: /images/<name>` into front matter, and updates both the `Cover` row and the quiet line under the title. |
| K20 | Switch to the Ink dark theme (`Ctrl+T`), press `Ctrl+Shift+O` to open Sites, and press `Esc` to return | Sites grid renders cleanly in Ink with each site tile keeping its own theme palette, and switching between post and Sites has no crossfade overlap or blank page. |

**After section K:** close the app, stop any temp site process (`bun src/cli.ts stop /tmp/rubric-k-moved` / `harbor-log`), remove `$TMP_CFG`, `/tmp/rubric-k-test`, and `/tmp/rubric-k-moved`, and run `app/scripts/clean-test.sh` if `sites/app-slice` was touched.

## L. The shell, sitting 7: zoom and the page's widths (branch `shell-2`)

Start the release build natively on `sites/app-slice` (stub, no Jev key needed): `cargo build --release --manifest-path app/Cargo.toml`, then `app/target/release/rubric-app sites/app-slice/pages/posts/long.md` (use a temporary `XDG_CONFIG_HOME` if you want to keep your own saved zoom untouched).

| # | Do | Expect |
|---|---|---|
| L1 | Click the View button | View popover shows `Both panes`, `Writing only`, `Page only`, hairline, `Writing` stepper (`−` `100%` `+` `Ctrl+0`), `Page` stepper (`−` `100%` `+` `Ctrl+Alt+0`), hairline, `Desktop width` (ticked), and `Phone width` (`Ctrl+Shift+M`). |
| L2 | Click `+` twice on `Writing` inside the View popover | Popover stays open; `Writing` reads **125%** in bold, the View button stays filled, and the title, quiet line, headings, body, and caret scale together while the page stays at 100%. |
| L3 | Keep clicking `+` on `Writing` until `200%`, then click the dimmed `+` one more time | Stops at `200%` and dims `+`; clicking the dimmed `+` does nothing and keeps the View popover open. |
| L4 | Press `Ctrl+0` (or click `Ctrl+0` on the `Writing` row) | Writing returns to `100%` (unbolded). |
| L5 | Press `Ctrl+-` repeatedly | Writing steps `90%` -> `80%`, dims `−` at `80%`, and clicking the dimmed `−` leaves View open. |
| L6 | Scroll midway down `long.md`, click inside a paragraph, and press `Ctrl+=` twice then `Ctrl+-` twice | The writing column widens/narrows cleanly while keeping the caret anchored at the same vertical spot in view instead of losing your place. |
| L7 | At `125%` writing zoom, type a few words on a `::: new: a brass clock` line and press `Ctrl+=` to `150%` | The draft edge bar on the left, `Not started` label on the right, caret, and pick ghost text stay aligned to the line with no frame at the old size. |
| L8 | Click `−` once on `Page` in the View popover (or press `Ctrl+Alt+-`) | Popover stays open; `Page` reads **Fit** in bold; the right pane shows the real `1200`-point desktop layout scaled cleanly to fit inside the split pane on the darker ground with left and right hairlines. |
| L9 | Click `−` on `Page` one more time (`50%`), then click the dimmed `−` again | `Page` reads **50%** in bold (`600`-point wide sheet of the `1200`-point desktop layout) with `−` dimmed; clicking the dimmed `−` leaves View open. |
| L10 | Step `Page` up to `Fit` and press `Ctrl+3` (Page only), then `Ctrl+1` (Both panes) | In Page only, `Fit` expands smoothly to the full `1200`-point desktop sheet at 100% centered on ground; `Ctrl+1` glides smoothly back to the fitted split-pane sheet with no blank frame. |
| L11 | Press `Ctrl+Alt+0` | Page returns to `100%` filling the pane cleanly with no ground border. |
| L12 | Press `Ctrl+Alt+=` repeatedly up to `150%` | Page steps `125%` -> `150%`, filling the pane at every step above `100%` and dimming `+` at `150%`. |
| L13 | Press `Ctrl+Alt+0`, then press `Ctrl+Shift+M` (or click `Phone width` in View) | Page narrows to a 390-point sheet centered on the ground with left and right hairlines; View button stays filled and `Phone width` is ticked in the View popover. |
| L14 | In Phone width, press `Ctrl+Alt+-` twice (`50%`), then `Ctrl+Alt+0`, then `Ctrl+Alt+=` (`125%`) | At `50%` the mobile sheet is 195 points wide (`390 × 0.5`) centered on the ground; at `125%` it scales cleanly to 488 points wide without reflowing. |
| L15 | Press `Ctrl+Alt+0`, click inside the live page, and press `Ctrl+Alt+=`, `Ctrl+Alt+-`, `Ctrl+=`, and `Ctrl+Shift+M` | Every shortcut reaches the app (changing Page zoom, Writing zoom, and Desktop/Phone width) instead of zooming WebKitGTK on its own. |
| L16 | Switch to the Ink theme (`Ctrl+T`), turn on `Phone width` (`Ctrl+Shift+M`), then press `Ctrl+3`, `Ctrl+O`, `Esc`, `Ctrl+1`, and `Ctrl+2` | Every view switch and drawer slide glides cleanly over `#0c0c0b` ground with no blank page frame, no stray floating hairlines, and no overlap onto the drawer. |
| L17 | Repeat `Ctrl+3` -> `Ctrl+1` in Ink with Desktop width and Page on `Fit` | The sheet glides smoothly between the full `1200`-point page-only desktop view and the fitted split-pane desktop sheet on `#0c0c0b` ground with no blank frame or stray hairline. |
| L18 | Set Writing to `125%`, Page to `Fit`, and `Phone width`, then close the app (`Ctrl+W`) and start it again | Writing opens at `125%` and Page opens on `Fit` (read from `$XDG_CONFIG_HOME/rubric/app.json`), while width resets to `Desktop width`. |

**After section L, put the site back:** close the app, press `Ctrl+0` / `Ctrl+Alt+0` (or remove the temporary `XDG_CONFIG_HOME`), and run `app/scripts/clean-test.sh`.

## M. The shell, sitting 8: Settings, a site's settings and the drawer's foot (branch `shell-2`)

Build the release app (`cargo build --release --manifest-path app/Cargo.toml`), make a fresh config (`TMP_CFG=$(mktemp -d)`), and start `XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app sites/app-slice/pages/posts/long.md` (the stub; no key needed) unless a row says otherwise. **M20–M22** need `--live` and start from a stopped site: `bun src/cli.ts stop sites/app-slice` first. **M21 and M22 use your real Jev key and are yours alone.**

| # | Do | Expect |
|---|---|---|
| M1 | Press `Ctrl+,` | A separate Settings window opens: App theme (System, Paper, Ink, Sepia, Fjord), Markdown, Drafting tool, Model, Effort, Jev key `Not set`, New sites in `~/Sites`. |
| M2 | Click `Ink` | Both windows turn Ink at once. |
| M3 | Click `System`, then switch Omarchy between a light and a dark theme | The app follows the system: light gives Paper, dark gives Ink. |
| M4 | Click `Plain` under Markdown | Headings drop to the writing's size and weight, with their marks in ink. `Styled` brings the sizes back. |
| M5 | Click `OpenCode` | The model list changes to OpenCode's models, with one checked and scrolled into view. |
| M6 | Pick another model and `Medium`, close Settings, then press Tab on a `::: new: a brass clock` line | The draft entry's chip names that model and `medium`. Press Esc without drafting. |
| M7 | Press `Esc` in Settings | Settings closes and the main window keeps working. |
| M8 | Press `Ctrl+T` | The quick theme list still opens. |
| M9 | In Settings, click Jev key `Change…`, type `test_1234567890_abcd`, press `Return` | The row shows `test••••••••abcd` with `Show`, `Change…`, `Remove…`. `stat -c %a "$TMP_CFG/rubric/jev.key"` prints `600`. |
| M10 | Click `Show`, then `Hide` | The whole key shows, then masks again. |
| M11 | Click `Remove…`, then `Keep` | A confirmation opens with `Keep` focused. After `Keep`, the key stays. |
| M12 | Click `Remove…`, then `Remove key` | The row reads `Not set` and `$TMP_CFG/rubric/jev.key` is gone. |
| M13 | Click New sites in `Change…` and pick a folder | The native folder chooser opens and the row shows the folder. `+ New site` on Sites (`Ctrl+Shift+O`) starts there. |
| M14 | Close the app (`Ctrl+W`) and start it again with the same `TMP_CFG` | Theme, Markdown, drafter and New sites in come back as set. |
| M15 | Close the app and start it with `TYPESAFE_API_KEY=anything` before the command, then open Settings | Jev key reads `Set outside the app`, with `Change…` only. |
| M16 | Press `Ctrl+O` | The drawer's foot is a hairline and one row, `Site settings`. |
| M17 | Click `Site settings` | A full-window screen with Name and Address (`baseURL` without `https://`), and `‹ The long walk` with `Esc` at the top left. No buttons until something changes. |
| M18 | Type in Address | `Cancel` and `Save` appear. `git diff sites/app-slice` shows nothing yet. |
| M18a | Click `Cancel` | Address goes back and the buttons go. Nothing is written. |
| M18b | Type in Address again, then press `Esc` | Address goes back and the screen stays. A second `Esc` returns to the post. Nothing is written. |
| M18c | Change Name and Address, then click `Save` (or press `Return`) | The buttons go. `git diff sites/app-slice` shows only `title` and `baseURL` changed in `hugo.toml`, plus the home page's `title:`. |
| M18d | Press `Esc`, then type a word in the post | The page header shows the new name, and the word appears on the page within a second. |
| M19 | Open Settings, then press `Ctrl+W` in the main window | Both windows close and the app exits. |
| M20 | With no `jev.key`, start `TYPESAFE_API_KEY= XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app --live sites/app-slice/pages/posts/long.md`, then type `::: a quote from the walk` | The status line reads `No Jev key` with `Settings`. Clicking it opens Settings. No call to Jev is made. |
| M21 | **David only, real key:** in that same run, Jev key `Change…`, paste your key, `Return` | The row shows its first and last four characters. |
| M22 | **David only, real key:** type a new line `::: a pull quote about the rain` | Jev's pick appears as ghost text without a restart: the server read the key from `jev.key`. |

**After section M:** close the app, `bun src/cli.ts stop sites/app-slice`, remove `$TMP_CFG` (it holds your key after M21), and run `app/scripts/clean-test.sh`.

## N. The shell, sitting 9: the review's fixes (branch `shell-2`)

Build the release app (`cargo build --release --manifest-path app/Cargo.toml`), make a fresh config (`TMP_CFG=$(mktemp -d)`), and start `XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app sites/app-slice/pages/posts/long.md` (the stub) unless a row says otherwise. N1–N6 are in the Post panel (`Ctrl+Shift+I`), on the Date row; watch `git diff sites/app-slice/pages/posts/long.md`.

| # | Do | Expect |
|---|---|---|
| N1 | Type `12 June 2026` in Date, press `Return` | `date: 2026-06-12`. |
| N2 | Type `6/14/2026`, press `Down` | `date: 2026-06-14`, written as Date is left, not while typing. |
| N3 | Type `06/15/2026`, press `Esc` | `date: 2026-06-15`. |
| N4 | Type `early summer`, press `Return` | The text stays in Date in the failed color; `date:` keeps its last value. |
| N5 | Type `13/40/2026`, press `Return` | As N4. |
| N6 | Type `6/1` and stop | Nothing is written while typing. |
| N7 | Put `date: 2026-06-15T08:30:00+01:00` in the file, reopen it, press `Return` in Date without changing it | The line keeps its time. |
| N8 | After 19:00 your time, `Ctrl+N` | The new post's `date:` is today, not tomorrow. |
|  N9 | Type a sentence in a post, then delete that post from the drawer at once | `.rubric/trash/<name>.md` holds the sentence. |
| N10 | Start with bun off the path: `PATH=/usr/bin:/bin XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app sites/app-slice`, then type | The status line says `Site not started` with `Retry`; nothing typed appears. `Retry` tries again. |
| N11 | Open `sites/app-slice/pages/posts/long.md` in Neovim, then switch the app to another site (`Ctrl+Shift+O`) | Neovim keeps its notes and picks; `pgrep -af 'cli.ts.*app-slice'` still lists the site's process. |
| N12 | Quit Neovim, open app-slice in the app, switch to another site | Within a second, `pgrep -af 'cli.ts.*app-slice'` and its Hugo are gone. |
| N13 | While the app runs on app-slice, `cp -r sites/app-slice /tmp/slice-copy` and open the copy from Sites (`Open folder…`) | The copy opens. Back on app-slice, its page still follows the writing. Remove `/tmp/slice-copy` after. |
| N14 | Copy a picture to `sites/app-slice/static/images/coast.jpg` and add `cover: /images/coast.jpg` to `long.md` (Paper) | The cover spans the wide column, cropped 21 by 9, as a `::: cover` line in `rubric.md` draws it. |
| N15 | Change `rubric.md` to `::: theme papermod` | Same crop and width as PaperMod's framed cover. Put `rubric.md` back after. |
| N16 | In `long.md`, click in the left margin beside a line halfway down | The caret goes to that line, not to the end. |
| N17 | Click below the last line | The caret goes to the end. |
| N18 | With a saved `jev.key`, start the app with `TYPESAFE_API_KEY=` set empty (so the repo's `.env` gives the server none), open Settings; close the app, start it with `TYPESAFE_API_KEY=anything`, open Settings | First the saved key's row, with eye, pencil and bin. Then Jev key reads `Set outside the app`, with no pencil. |
| N19 | In Jev key `Change…`, type a key | Dots, until `Show`. |
| N20 | Open the home page, type a word in it, then Site settings, change Name, `Save` | `pages/_index.md` holds the word and the new title. |
| N21 | `Ctrl+O` | The open post's title is bold; no accent bar. |
| N22 | In `long.md`, put the caret mid-post, press `Ctrl+=` three times, then `Ctrl+-` three times | The caret's line stays where it was on screen at every step. |

**After section N:** close the app, `bun src/cli.ts stop sites/app-slice`, remove `$TMP_CFG` and `sites/app-slice/static/images/coast.jpg`, and run `app/scripts/clean-test.sh`.

## O. The shell, sitting 10: fewer words (branch `shell-3`)

Build the release app (`cargo build --release --manifest-path app/Cargo.toml`), make a fresh config (`TMP_CFG=$(mktemp -d)`), and start `XDG_CONFIG_HOME="$TMP_CFG" app/target/release/rubric-app sites/app-slice/pages/posts/long.md` (the stub). A tip shows after resting the pointer on a control for about half a second. Watch `git diff sites/app-slice`.

| # | Do | Expect |
|---|---|---|
| O1 | `Ctrl+O` | The drawer's top is the site's name, and at its right the Sites icon (a globe). No `Sites` word, no key. |
| O2 | Rest on the Sites icon, then press it | Tip `Sites` with `Ctrl+Shift+O`, inside the drawer. Sites opens. |
| O3 | `Esc`, `Ctrl+O`, rest on `+` beside `Posts`, then press it | Tip `New post` with `Ctrl+N`. A new post opens with the caret in its title. No `New post` row. |
| O4 | `Ctrl+O`; the drawer's foot | One gear at the right, nothing else. Its tip: `Settings` with `Ctrl+,`. Pressing it opens Settings. |
| O5 | `Ctrl+O`, `Up` until the site's name is ringed, `Return` | The site's form opens under the name, over the rows (they do not move), caret in Name. |
| O6 | In the form, look at Save before typing | Dimmed; pressing it does nothing. |
| O7 | Add a word to Name | Save lights; `hugo.toml` is unchanged while typing. |
| O8 | `Cancel` | The form closes, nothing is written, the drawer stays open. Open the form again: the old name. |
| O9 | Change Name and Address, `Return` | `hugo.toml`'s `title` and `baseURL` and the home page's `title:` change; the form closes. |
| O10 | Open the form, type, `Esc` | Nothing written; the form closes, the drawer stays. |
| O11 | Change `title = "…"` in `hugo.toml` to `"title" = "…"`, open the form, change Name, `Return` | One sentence in the failed color in the form; nothing written; the form stays. Put the line back. |
| O12 | `Tab` while the drawer is open (no form) | The gear is ringed; `Return` opens Settings. `Tab` again goes back to the rows. |
| O13 | Toolbar | A gear left of close; tip `Settings` with `Ctrl+,`. It opens Settings. |
| O14 | Open Settings on Hyprland | It floats, centered over the main window, and keeps its size. If it tiles, run `hyprctl clients -j` and note what it says of the `Settings` window. |
| O15 | Start the app with `TYPESAFE_API_KEY=` set empty and a key in `jev.key`. In Settings, Jev key Remove (bin), then Keep | The window does not change size. |
| O16 | Settings: the Tool row | A list like Model, `Claude Code` and `OpenCode`, the chosen one ticked. A tool not installed is dim and takes no press. |
| O17 | Start the app with `TYPESAFE_API_KEY=` set empty and a key in `jev.key`: rest on each icon beside the key, and on the folder | Tips `Show key`, `Change key`, `Remove key`, `Change folder`. Eye shows the key; pencil opens the field; bin opens the Remove step. |
| O18 | Labels in Settings | `Tool` and `New sites`. The Remove step has its title only. |
| O19 | Type `::: new: a tide clock`, `Tab` | The row reads `Draft` and, quiet at its right, `Test`, with no border. |
| O20 | Rest on that row | Tip `Test`. With a real drafter (not to run now): `Claude Code · Opus · low`. |
| O21 | Press `Test` | The drafter's panel opens beside the menu. |
| O22 | `Ctrl+Enter`, wait for Ready | The status line's Keep is a tick; its tip `Keep` with `Ctrl+Enter`, inside the status line, left of the tick. |
| O23 | Menus: Reroll with changes…, Takes, Similar parts, Change…, a part's menu, a group in Insert part… | No head row repeats the row or line that opened it. |
| O24 | `Ctrl+Shift+I` | The Post panel has no `Post` head. Rest on the quiet line under the title: tip `Post details` with `Ctrl+Shift+I`. |
| O25 | View | Panes are three icons in one row, widths two icons in another; each tip has its name and key. No keys beside the steppers. |
| O26 | Rest on Writing's `−` | Tip `Zoom out` `Ctrl+-` and under it `Actual size` `Ctrl+0`. |
| O27 | `chmod 555 sites/app-slice/pages/posts`, type, wait 2 s, `Ctrl+3` | Status line: `Not saved` / `The folder can't be written.` Retry is an icon; its tip (`Retry` `Ctrl+S`) is inside the strip, not hidden under the page. `chmod 755` it after. |
| O28 | `Ctrl+Shift+O` | `Open folder` is a folder icon at the top right with its tip. The `+` tile has no word under it. Tiles have no `Updated …`; a missing folder still says `Folder missing`. A tile's `···` has no Rename. The back button has no `Esc` drawn; its tip has it. |

**After section O:** close the app, `bun src/cli.ts stop sites/app-slice`, remove `$TMP_CFG`, and run `app/scripts/clean-test.sh`.

## P. The shell, sitting 11, step 0: Lucide icons and tips (branch `shell-3`)

Start as for section O (release app, fresh `$TMP_CFG`, the stub). Every icon is Lucide's; `docs/app-slice-findings.md`, "Sitting 11, step 0", lists each with its Lucide name. Check each at your display's scale, in Paper and in Ink (`Ctrl+T`).

| # | Do | Expect |
|---|---|---|
| P1 | Look along the toolbar | Drawer (a panel at the left), View (two columns and a chevron), Open in browser (a box with an arrow out), gear, close (an x). All one stroke width, sharp, centered in their buttons. The gear has teeth and does not read as brightness. |
| P2 | Rest on the drawer button | Tip `Posts and pages` with `Ctrl+O`, to its right. The key cap's middle is level with the middle of the lowercase letters, with the same space above and below both. |
| P3 | Rest on each toolbar control in turn | Each tip sits beside its control inside the toolbar, never over the page. Moving the pointer away, or pressing anywhere, hides it. |
| P4 | Type a letter | A small gray dot beside the title, at the height of its lowercase letters. A second later, saved: the dot goes, and nothing is written there. |
| P5 | `chmod 555 sites/app-slice/pages/posts`, type, wait 2 s | Beside the title, `Not saved` in words. The status line's Retry is a circular arrow. `chmod 755` it, `Ctrl+S`. |
| P6 | View | Panes: two columns, a page of lines (writing only), a browser window (page only). Beside each stepper, the icon of its pane in place of `Writing` and `Page`; the steppers' `−` and `+` are drawn as icons. Widths: a monitor and a phone. |
| P7 | Rest on the writing stepper's icon, and on a `−` | Tip `Writing` under the icon. `Zoom out` and `Actual size` on two rows, each cap level with its words. |
| P8 | `Ctrl+Shift+I` | Cover's change is an image icon, no `Change…`. Its tip is `Change cover`; pressing it opens the file chooser. |
| P9 | `Ctrl+O` | Sites is a globe (not two squares). `+` beside `Posts`, the gear at the foot, a post row's `···` when hovered. |
| P10 | `Ctrl+Shift+O` | Back is a left chevron; Open folder a folder; the New site tile a `+`; a tile's `···`. Rest on each: tips `Back` `Esc`, `Open folder`, `New site`. |
| P11 | `Ctrl+,` | Close is an x in its circle; the folder and the pencil (and eye and bin with a key kept in `jev.key`) are Lucide's. Each has its tip, under it, inside the window. |
| P12 | Open any menu (`Tab` on a `:::` line, a post's `···`) | Rows are words only: no icon beside a row's words. The tick on a chosen row and the `›` on a row that opens another stay. |

**After section P:** as after section O.

## Q. The server after the app closes (branch `shell-3`)

Start as for section O, with no Neovim open on `sites/app-slice`. Each row starts the app again after the last.

| # | Do | Expect |
|---|---|---|
| Q1 | Close the app with its close button, then run `pgrep -af "src/cli.ts"` | Nothing printed, within a second of closing. `pgrep -af "hugo server.*app-slice"` prints nothing either. |
| Q2 | As Q1, closing with `Ctrl+W` | As Q1. |
| Q3 | As Q1, closing with Hyprland's close-window key | As Q1. |
| Q4 | Type a word, and at once `kill <the app's pid>` from a terminal | As Q1, and the word is in `long.md`. |
| Q5 | Open `sites/app-slice/pages/posts/long.md` in Neovim too, then close the app | `pgrep -af "src/cli.ts"` still shows the site's process; Neovim's page still follows its writing. Quit Neovim: the process goes within a minute. |
| Q6 | `grep '^rubric: ' sites/app-slice/.rubric/logs/site.log \| tail` | One line each for the process starting, an editor attaching, an editor leaving and the process stopping, each with its time and the number of editors attached. |

**After section Q:** run `app/scripts/clean-test.sh`.

## R. Tips level with their controls, and models while a tool is chosen (branch `shell-3`)

Start as for section O (release app, fresh `$TMP_CFG`, the stub). Check R1–R4 in Paper and in Ink.

| # | Do | Expect |
|---|---|---|
| R1 | Type `::: new: a tide clock`, `Ctrl+Enter`, wait for Ready, rest on the status line's tick | Tip `Keep` with `Ctrl+Enter` to its left, its middle level with the tick's: as much of it above the tick as below. |
| R2 | Rest on the drawer button, then on the gear and on close | Each tip level with its control. |
| R3 | `Ctrl+O`, rest on `+` beside `Posts`, then on the gear at the drawer's foot | Each tip level with its control, the gear's too, though it is near the window's bottom. |
| R4 | `Tab` on the `new:` line, rest on `Reroll` | The tip `Test` to the menu's left, level with the row. |
| R5 | `Ctrl+,`; Tool: choose `OpenCode` | The Model list shows only OpenCode's models, or a quiet `Loading` until they come. Claude Code's models never show under OpenCode. |
| R6 | Choose `Claude Code` again | Its models show at once. |
| R7 | Close Settings. `Tab` on the `new:` line, open the drafter's panel (`Right` on its row), choose `OpenCode` | As R5: OpenCode's models or `Loading`, never Claude Code's; Effort comes back with OpenCode's models. |

**After section R:** as after section O.

## S. Nothing waits on an animation, fields, the Model list, a press outside (branch `shell-3`)

Start as for section O (release app, fresh `$TMP_CFG`, the stub), on a post with a `::: new: a tide clock` line. Check S1–S4 in Paper and in Ink.

| # | Do | Expect |
|---|---|---|
| S1 | Open View, `Esc`; `Tab` on the `new:` line, `Right`, `Esc`, `Esc` | Each menu is whole in the frame it opens: no fade, no shrink, no icons sharpening. Each is gone at once. |
| S2 | `Ctrl+O`, right-click a post, choose `Delete…`, `Esc`; press the site's name, `Esc`; rest on a toolbar button | The post's menu, the Delete step, the site's form and the tip each appear whole at once and go at once. |
| S3 | `Ctrl+,` | Settings is whole in its first frame. |
| S4 | In Settings, the key's pencil; type a few letters; `Esc` | The field takes the row's place: the rows under it do not move. A gray hairline, no colored outline; the caret shows where keys go. |
| S5 | `Ctrl+O`, right-click a post, `Rename`; `Esc`. Then `Ctrl+Shift+I` and press the Title field | The title becomes a field where it was: the row keeps its height. Every field has a gray hairline, none a colored outline. |
| S6 | Open View and move with `Up` and `Down` | The row with the keys is shaded, as a menu's row is; no colored ring. |
| S7 | `Ctrl+,`. Tool: `OpenCode`, wait for its models; `Claude Code`; then switch between them several times | Each switch changes the list once: models, tick and Effort together, the ticked model in view. Nothing changes after. |
| S8 | `Tab` on the `new:` line, `Right`, then as S7 with the drafter's panel's tools | As S7. |
| S9 | `Ctrl+,`, then press on a word of the writing; press again | The first press closes Settings and the caret stays; the second puts the caret there. |
| S10 | `Ctrl+,`, then press on the page (a link, if one shows) | Settings closes; the page does not follow the link. |
| S11 | `Ctrl+,`, type part of a key, then press the main window | Settings closes; opened again, the key's field is closed and the letters are gone. |
| S12 | `Ctrl+,`, move the pointer over the main window without pressing | Settings stays open. |
| S13 | `Tab` on the `new:` line; press another line. Again; press the drawer button. Again; press a link in the page | Each press closes the menu and does nothing else: the caret stays, the drawer stays closed, the page stays. |
| S14 | `Tab`, `Right` to the drafter's panel; press the writing | Both close; the caret stays. |
| S15 | Open View; press the drawer button. Again; press a link in the page | View closes; the drawer stays closed; the page stays. |
| S16 | `Ctrl+Shift+I`; press the writing | Post details close; the caret stays. |
| S17 | `Ctrl+O`, right-click a post; press the View button. Again; press another post | The menu closes (with the drawer, for View); View does not open; the other post does not open. |
| S18 | `Ctrl+O`, `Ctrl+Delete` on a post; press the writing | The Delete step closes; the post is still there. |
| S19 | `Ctrl+O`, press the site's name; press the View button | The form closes; View does not open. |
| S20 | `Ctrl+Shift+O`; open `New site`, press a tile. Open a tile's `···`, press another tile | Each closes; no site opens. |

**After section S:** as after section O.

## U. The shell, sitting 11: no colored rings, the key's buttons, the date's picker, a stepper's end (branch `shell-3`)

Start as for section O (release app, fresh `$TMP_CFG`, the stub), on `sites/app-slice/pages/posts/first-post.md`. Check U1–U4, U9 and U20–U25 in Paper and in Ink (`Ctrl+T`).

| # | Do | Expect |
|---|---|---|
| U1 | `Ctrl+O`, then `Up`, `Up` | The row the keys are on is shaded, as a hovered row is; the open post is bold and not shaded. On the site's name: the name is shaded. No blue ring anywhere. |
| U2 | `Tab` | The gear at the drawer's foot is shaded; no ring. |
| U3 | `Ctrl+Shift+O` | The open site's tile has a thin ink line a little outside it, and a check in ink after its name. No blue ring. |
| U4 | `Left` | The line moves to the `+` tile; the open site keeps its check. In Ink the line shows light on the dark ground. |
| U5 | `Ctrl+,`, the key's pencil | Beside the field: Cancel, then `Save`, dimmed while the field is empty. Field, Cancel and Save are one height. |
| U6 | Press the dimmed `Save`, then type a few letters | Nothing happens; the caret stays in the field and the letters go in. Save lights, still the same height. `Esc`. |
| U7 | With a key in `jev.key`: the bin | The eye, pencil and bin give way to `Keep` and `Remove` at the row's right, regular weight, no sentence. Nothing under the row moves. `Keep` puts the icons back. |
| U8 | `Tab` on a `::: new: a tide clock` line, rest on `Draft` | No tip. |
| U9 | `Ctrl+Shift+I` | The Date field ends with a calendar icon; resting on it shows `Choose a date` with `Alt+Down`. |
| U10 | Press the calendar | A month opens under the field, as wide as it, the post's day filled in ink with its numeral in the page's color, regular weight, no blue. The week starts on your system's first day (`locale first_weekday`: 1 is Sunday, 2 is Monday). |
| U11 | Press `›`, then a day | The next month shows. The day pressed is the date: the month closes, the field and the quiet line show it. |
| U12 | `Down` to Date, `Alt+Down`; arrows, `Page Down`, `Return` | The shaded day moves by a day and by a week, `Page Down` goes a month on; `Return` writes the shaded day. |
| U13 | Open the month, `Esc` | The month closes; the details stay open. |
| U14 | Open the month, press the Title row; open it again, press the page | Each press closes the month alone: the Title field does not take it, the page does not follow a link. |
| U15 | In Date, type `6/20/2026`, then `06/20/26`, `20.06.26`, `June 20`, `jun 20, 26`, `20th June` | At the field's right, quiet, each time: `20 June`. |
| U15a | Type `tomorrow`, `Return` | Tomorrow's date is written. |
| U15b | Type `06/07/26` | Read in your system's order (`locale d_fmt`: `%m/%d/%y` gives `7 June`, `%d/%m/%Y` gives `6 July`). |
| U16 | Type `next tuesdya`, `Return` | The text in red; under it `Not a date` and one button, `Use <today>`. |
| U17 | Press `Use <today>` | Today's date is written; the warning goes. |
| U18 | Type in Date again | The warning goes while you type. |
| U19 | View; `Ctrl+-` until 80% | The writing stepper's `−` stays where it was, outlined in a gray line, dimmed. Pressing it does nothing and View stays open. Same for `+` at 200%, and the page's at 50% and 150%. |
| U20 | Look at the page (`first-post.md` is a draft) | A strip reading `Draft` across the page's top, a hairline under it; the page starts under it. |
| U21 | `Ctrl+Shift+I`, press `Draft` | The strip goes in the same instant and the page takes its height back. The page does not reload. |
| U22 | Press `Draft` again | The strip is back at once. |
| U23 | `Ctrl+3`, then `Ctrl+1` | The strip spans the page pane in page-only view and in both panes, and moves with the page while the panes slide. |
| U24 | View: `Fit`, then Phone width, then `100%` | The strip keeps its height and its text's size at every zoom and width; the narrow page sits under it, its side lines starting under the strip. |
| U25 | `Ctrl+O`, open `The long walk` | No strip. |
| U26 | `Ctrl+,`, Drafting | The check after the chosen tool and the chosen model is ink, not blue. |

**After section U:** as after section O.

## V. The page holds still on a post's details (branch `shell-3`)

Start as for section U, on `sites/app-slice/pages/posts/long.md`, caret on its first heading, the page following it. `Ctrl+Shift+I`. Watch the page for 3 s after each step.

| # | Do | Expect |
|---|---|---|
| V1 | Press `Draft` (on) | The strip comes and the page moves down by its height, once. No scroll after. |
| V2 | Press `Draft` (off) | The strip goes and the page moves up by its height, once. It never goes to its top. |
| V3 | Caret in the middle of the post; `Draft` on, then off | Each press: the strip, and nothing else moves. |
| V4 | Type a few letters at the end of Title | The page's title changes in place; no scroll. |
| V5 | Date: a new date, `Return` | The page's date changes in place; no scroll. |
| V6 | Tags on a post with none: type two, `Return` | No scroll. |
| V7 | Cover: choose another picture | The page's cover changes in place; no scroll. |
| V8 | In Neovim on `testing/`, caret mid-page: `O` and Enter a few times, then `dd` a few lines above the caret | The page follows a moment later, without a jump to another block or to its top first. |
| V9 | In Neovim, scroll the browser's page away from the caret, then type in the caret's line | The page comes back to the caret's block. Typing with the block in view does not move the page. |
| V10 | In Neovim, at the end of a long page, type several paragraphs | The page stays put while the caret's block is in view, and moves when it would leave it. |

## W. The drafter's chooser, sittings 12 and 13 (branch `shell-3`)

Start as for section O (release app, fresh `$TMP_CFG`, the stub), on a post with a `::: new:` line near its top and one at its foot. With the stub the Draft row names the stand-in until a drafter is chosen for the line. Check W1, W2, W7, W14, W16 and W20 in Paper and in Ink (`Ctrl+T`).

| # | Do | Expect |
|---|---|---|
| W1 | Caret on the top `::: new:` line, `Tab` | The Draft row ends with a flask, `Test` and the sliders icon. No key cap on any row. Resting on it shows no tip. |
| W2 | `Right` (or press the note) | The chooser opens in the menu's place, whole in its first frame: `‹ Draft`; Claude Code and OpenCode at the left, each with its mark, Claude Code shaded and ending with a check; the models at the right, the chosen one ticked; under them `Effort`, the bars and the step's name. |
| W3 | `Down`, `Return` | Sonnet is ticked. The chooser stays. |
| W4 | `Tab` until the bars are shaded, `Right` twice, then `Left` | Each press fills or empties one bar, and the name beside them follows. |
| W5 | Rest the pointer on a bar, then press just inside its edge and near the row's foot | Its tip names its step. The press chooses it. |
| W6 | `Esc` | Back to the menu. The Draft row shows Claude Code's mark, `Sonnet`, its bars and the sliders. |
| W7 | Open the chooser again; press OpenCode | `Loading` in the models' place, no bars. Then its models with a filter, the model it offers first in view, none ticked, no bars. Claude Code keeps its check; OpenCode is shaded. |
| W8 | `Esc` | Back to the menu. The Draft row still names `Sonnet`. |
| W9 | Open the chooser; press OpenCode; type `luna` | The typing goes to the filter, not the writing. Only matching models are left; the first is shaded. `Return` chooses it: OpenCode now has the check, the model is ticked, its bars show the effort nearest the one held. |
| W10 | Type letters that match nothing | One quiet row. |
| W11 | Press Claude Code | Its models at once, whole, none ticked, no bars. OpenCode keeps its check. |
| W12 | Press Sonnet, then OpenCode | Claude Code has the check again. OpenCode's list starts on the `luna` model chosen in W9, in view. |
| W13 | Clear the filter, type `pickle`, `Return` | A model with no effort: no bars under the models, none on the Draft row. |
| W14 | Press anywhere outside the chooser | It closes, as `Esc` twice would. Nothing else happens. |
| W15 | Caret on the `::: new:` line at the foot, `Tab`, `Right` | The chooser opens upward, whole, ending above the line. |
| W16 | Narrow the window until the writing pane is under about 450 points; open the chooser; `Up` until the marks are shaded, then `Right` | The tools are a row of marks above the models. The chosen tool's mark is ink, the other gray; the one looked at is shaded and its models show. Resting on a mark names it. The chooser stays inside the pane. |
| W17 | Choose a model whose name is long (OpenCode, filter `lightning`), `Esc` | The Draft row shows the whole name; the menu widens to hold it. |
| W18 | `Ctrl+,` | Under `Drafting`, the same chooser. Settings keeps its size. The chosen tool has the check. |
| W19 | In Settings press OpenCode, then Claude Code; close and reopen Settings | Nothing changed: Claude Code has the check, its model ticked, its effort as before. `app.json` is as it was. |
| W20 | In Settings press OpenCode, then one of its models | OpenCode has the check; the model is ticked; the effort is the step nearest the one held. Reopened, Settings shows it. |
| W21 | In Settings with OpenCode, type a filter, `Down`, `Return` | The filter takes the typing; the arrows move in the list; `Return` chooses. |
| W22 | At the caret, choose a drafter for the line; open Settings | Settings still shows its own drafter: a choice at the caret is for that line only. |
| W23 | At the caret, in the chooser: `Left` until the tools are shaded, then `Left` again | Back to the menu. The caret has not moved. |
| W24 | With OpenCode the drafter, open Settings and press `Return` | Only OpenCode is shaded among the tools; `Return` changes nothing. |
| W25 | Open a part's menu, Insert part…, View, and a failed save's status line | No key caps in any row. Each key still acts. |

## X. The page pulled back, sitting 14 (branch `shell-3`)

Release app on `sites/app-slice/pages/posts/long.md`, the stub. David tried the steps, scrolling and `Fit` on 2026-11-29; these are what is left.

| # | Do | Expect |
|---|---|---|
| X1 | Page at 100%, both panes | The page's text is about the writing's size, not twice it. |
| X2 | Hold `Ctrl` and scroll over a word in the page | The page pulls back and comes forward with that word staying under the pointer. |
| X3 | At 33%, type in the writing, then add a line to the post's details | The page follows the caret and holds still, as at 100%. |
| X4 | At `Fit`, go to page only and back; open and close the drawer | No frame with the page at a wrong size, no blank frame. |
| X5 | At 50%, `Ctrl+T` through the app themes | The ground around the sheet follows the theme. |
| X6 | Phone width at 50% and at 150% | A 390-point page, centered, scaled, not reflowed. |

## Y. A click in the page, sitting 15 (branch `shell-3`)

As section X. David tried a click, a scrolled click and typing after one on 2026-11-29; these are what is left.

| # | Do | Expect |
|---|---|---|
| Y1 | Open a part's menu in the writing, then click a paragraph in the page | The menu closes. Nothing else happens on that press, as for any press outside. |
| Y2 | At 33% and at Phone width, click a paragraph | The caret goes to that paragraph's line. |
| Y3 | Click a tab of a tabs part, a picture in a gallery, a link | Each does its own thing. The caret does not move. |
| Y4 | Click inside a part that holds other parts | The caret goes to the outer part's first line. |
| Y5 | Page only view, click a paragraph, then go to both panes | The caret is on that line and in view. |

## Z. The motion and the behavior, sitting 17 (branch `shell-3`)

As section X. David tried the drawer, the right-click, the scroll bar and a hidden page on 2026-11-30; these are what is left.

| # | Do | Expect |
|---|---|---|
| Z1 | Open Settings and choose another model at once, before its list has filled | The choice stays as made: name, model and effort. |
| Z2 | Open the drawer, open a post's `···` menu, click in the page | The drawer closes. The caret and the page do not move. |
| Z3 | Kill the page's web process (`pkill -f WebKitWebProcess` with only the app open) | The page comes back at the same step and width, with a line in the status. |

## AA. The site's theme picker, sittings 18 to 21 (branch `theme`)

Release app, the stub. David tried walking, choosing, `Colors`, the narrow rows, a new site and page only on 2026-11-30; these are what is left.

| # | Do | Expect |
|---|---|---|
| AA1 | Walk to a theme without choosing, then Esc | The page is back in the site's theme. `rubric.md` is unchanged. |
| AA2 | Put notes, a code fence holding `::: theme x`, and front matter in `rubric.md`; choose a theme | Only the real theme line changes. Every other byte is as it was. |
| AA3 | Choose a palette, then the theme's own palette (top row) | `palette=` appears on the line, then goes. |
| AA4 | With a palette swapped, choose another theme | The line names the new theme alone. |
| AA5 | Type words that match no name and pause (`warm and bookish`) | The whole list reorders and the field's icon changes. |
| AA6 | On a post with real writing, press the `file-text` icon, walk, press it again | The sample shows with `Sample` above it and restyles; then the post is back. |
| AA7 | With the picker open, click a link in the page, then press Esc | The link is not followed. Esc closes the picker. |
| AA8 | Open the same site in Neovim, open the picker in the app on the sample, move Neovim's cursor | The sample stays. |
| AA9 | Close the app on a site, then `rubric build` it | No `rubric-sample` in `public/`. |

## AB. Real by default (branch `main`)

Release app with no flag, so the real Jev; drafts on the cheapest model and effort. This is the first ordinary writing session against the real thing: write for a while and note anything that feels wrong.

| # | Do | Expect |
|---|---|---|
| AB1 | Start the app with no flag. Open the Draft chooser | No flask, no `Test`. A real tool and model. |
| AB2 | Type a `:::` line of plain words and wait | A pick as ghost text while still looking at the line. Tab places it. |
| AB3 | Write ten or so `:::` lines for different parts | Note every wrong pick with its words. |
| AB4 | Type a `:::` line as the last line of a full window | The line and its ghost text are in view, not under the status line. |
| AB5 | Theme picker: type `warm and bookish` and pause | The list reorders by the real Jev. Note whether the top few fit. |
| AB6 | `::: new:` with a small request, the cheapest model, lowest effort | A real draft runs and can be kept or canceled. |
| AB7 | Start with `--stub` | The flask and `Test` are back. Nothing is spent. |
| AB8 | Start with `RUBRIC_STUB=1` and no flag | The same. |

## AC. More drafting tools (branch `main`)

Release app with no flag. Codex, Antigravity and Pi each installed and signed in; cheapest model, lowest effort.

| # | Do | Expect |
|---|---|---|
| AC1 | Settings, the drafter's tool list | Five tools, each with its mark; one not installed says so. |
| AC2 | Choose Codex, then a model | Its models and efforts. No choice of tools: it drafts fast only. |
| AC3 | `::: new:` with Codex | A draft, with tokens and no cost. |
| AC4 | `::: new:` with Pi | A draft, with a cost. |
| AC5 | `::: new:` with Antigravity, fast | A draft. |
| AC6 | Antigravity with tools chosen, `::: new:` | A draft; its log shows files read and written in its own folder only. |
| AC7 | Pi with `openai/gpt-4o` on a ChatGPT sign-in | One plain sentence; the model is gone from the list afterwards. |
| AC8 | After a Pi draft, `pi auth check --provider openai` in a terminal | `ready`. |
| AC9 | Neovim: choose Codex as the drafter, restart Neovim | Codex is still the drafter, under its label. |

## AD. First run: what is missing is said, sitting 24 (branch `real`)

Release app with `--stub`, `TYPESAFE_API_KEY=` (empty) and a new temp `XDG_CONFIG_HOME` for each start unless a row says otherwise. The stub refuses a key `bad-…` and cannot reach Jev with `offline`; any other key is good.

| # | Do | Expect |
|---|---|---|
| AD1 | Open a site | The `Jev key` sheet over the site, the caret in its field. |
| AD2 | Press `Get a key` | The browser opens TypeSafe's key page. |
| AD3 | Type `bad-key`, press `Save` | `Key refused` under the field. The key stays in it. |
| AD4 | Press `Later`, type a `:::` line, move to another line | `No Jev key` with `Settings` on every line. |
| AD5 | Quit, start again with the same config folder | No sheet. |
| AD6 | Settings, type `offline` as the key, `Save` | Saved, with `Could not reach Jev.` |
| AD7 | In the sheet, type a good key, `Save` | The sheet closes. `ls $XDG_CONFIG_HOME/rubric/` shows `jev.key`. |
| AD8 | With a key, type `::: refused tide clock` | `Jev key refused` with `Settings`, on every line. |
| AD9 | Without `--stub` (the key empty, so nothing is spent), start with only Codex on `PATH` of the five tools | The Draft chooser names Codex. With none of the five on `PATH`: `::: new: a tide clock` says `No drafting tool`, and Settings' Drafting row lists the five. |
| AD10 | Kill the site's Hugo (`pgrep -af 'hugo server'`), then press `Retry` in the page's pane | The pane says the page is unavailable, then the page is back. |

## AE. Problems in the writing, sitting 25 (branch `real`)

On a copy of the site, with the stand-in and a blank settings folder:
`cargo build --release --manifest-path app/Cargo.toml`, `rm -rf /tmp/rubric-try && cp -r sites/app-slice /tmp/rubric-try`, then `XDG_CONFIG_HOME=$(mktemp -d) app/target/release/rubric-app /tmp/rubric-try --stub`. Ctrl+N for a post to write in. David tried 1 to 5 on 2026-11-30.

| # | Do | Expect |
|---|---|---|
| AE1 | Type `::: quote size=huge`, leave the line, come back | `huge` underlined. The status line says what `size` takes, with `Use normal`. |
| AE2 | Tab | `normal`. The underline goes. |
| AE3 | Ctrl+Z | `huge` is back, in one undo. |
| AE4 | `::: callout` and a line of words, no closing `:::`; Tab on the `callout` line | `:::` under the words. |
| AE5 | `::: quote colr=red` | `Use color`. |
| AE6 | Type fast on an underlined line, then stop | No underline while typing; back in the right place after. |
| AE7 | Add lines above a problem line, then at once Tab on it | The fix lands on that line, nowhere else. |
| AE8 | A `:::` line on its own, under no block | `No open block for :::`, with `Remove :::`. |
| AE9 | Open `/tmp/rubric-try/rubric.md` in the app; add a second `::: theme` line | `Theme already set above`, with `Remove line`. |
| AE10 | Neovim on the same post, the caret on `huge`: `gra` | Its fixes listed; choosing one changes the line. |

## Notes
App starts well
A2 - so there is a bit of a delay in the typing, and if we can get it instant or as close to that woudl be a priority.

The rest is fine, i didnt complete it, but its too early to really test

C10 - didnt see an error either in the app or in the rust cli. ALTHOUGH i do see this error

```sh
(rubric-app:3080967): Gdk-CRITICAL **: 20:36:46.561: _gdk_frame_clock_freeze: assertion 'GDK_IS_FRAME_CLOCK (clock)' failed
page loaded http://127.0.0.1:1415/ 265 ms
page loaded http://127.0.0.1:1415/posts/long/ 321 ms
```


C19 - Tab doesnt traverse the menu, only up/down/ for the rows, and left/right for the values
***NOTES***  the menu is attached to the cursor, so when a new value comes up ie `cite="A. Keeper`, the menu jumps right. I think the menu should render above the cursor but stick there? maybe? or maybe not, i am not sure. do you have a better idea? 

Ok I have to stop because the app stopped recognizing my keyboard inputs. The mouse still works. I was C21 when it happened, i did some of it wrong tbh, so i cant tell you exactly what i did. Also for the table, have all the instructions on the left and what we should expect on the right, its messing me up that there are more instrctions on the right. 

BUT! This is BEAUTIFUL! it works mostly incredibly well holy smokes. Great job so far!

Here are the logs from the rust cli:

```sh
(rubric-app:3080967): Gdk-CRITICAL **: 20:36:46.561: _gdk_frame_clock_freeze: assertion 'GDK_IS_FRAME_CLOCK (clock)' failed
page loaded http://127.0.0.1:1415/ 265 ms
page loaded http://127.0.0.1:1415/posts/long/ 321 ms
^T^[[menu drawn 1.7 ms
menu drawn 1.2 ms
menu drawn 1.3 ms
menu drawn 1.3 ms
menu drawn 52.5 ms
menu drawn 1.1 ms
menu drawn 0.9 ms
menu drawn 1.6 ms
menu drawn 1.2 ms
menu drawn 53.0 ms
menu drawn 1.5 ms
menu drawn 1.6 ms
menu drawn 1.1 ms
menu drawn 2.3 ms
menu drawn 2.7 ms
menu drawn 1.2 ms
menu drawn 1.1 ms
menu drawn 2.0 ms
menu drawn 1.5 ms
menu drawn 2.3 ms
menu drawn 1.3 ms
menu drawn 1.6 ms
menu drawn 1.3 ms
menu drawn 1.5 ms
menu drawn 2.1 ms
menu drawn 1.7 ms
menu drawn 1.9 ms
```


Ok i recreated the behavior, i restarted the app, when to `C17` saw the menu, and use the arrows to go down until i got to the text box where it says `in words: bigger, cenetered`

And i lost the keyboard strokes again!

## pre move revision of rune to current

do we have dark/light mode for every theme? it doesnt seem like we do. Paper and speia only have light and ink only has dark i didnt test more. i am just making sure this is by design. if a theme does not have a built in dark/light mode, depending on the `mode` grey out and skip the themes that dont have that mode ie if dark paper is not selectable


for theme menus make it so if you click down on the last item it goes back to the top and up on the top it goes to do the bottom. this behavior MAYBE for all menus, so dont make it too specific yet, just do it for theme menu first

C49 when i hit return, it instantly said ready (probably a test thing), and created the take, i was able to go back to the menu and `go back to quote`

also rewrite the `go back to <component>` for originals, and just say `revert to original` or something like that? lets discuss this.

Same with `Own` on drafted components.  its not clear what `own` means. maybe `custom`? i dunno, not `own`. again lets discuss

Insert part works great, the menu can be a bit more clear, i am not sure how tho, i like the vertial menu, but `writing 7` and then 7 options is ok, but i wonder if there is a better way? lets discuss. 

Also, so some components show prefilled template stuff like `lead` and `glossary` and some dont like `quote` and some others but as i was testing it crashed:


```sh 
A process crashed on this Omarchy machine and I want to know why.

What systemd-coredump recorded:
  process:  WebKitWebProcess
  PID:      3169970
  binary:   /usr/lib/webkit2gtk-4.1/WebKitWebProcess
  signal:   SIGABRT
  time:     Wed 2026-11-25 23:04:14 EST

Use the diagnose-crash skill: it covers how to investigate, what to report, and
when a crash is worth reporting upstream to Omarchy. If your harness has no skill
mechanism, read the skill files directly and follow them instead:

  /usr/share/omarchy/default/agents/skills/diagnose-crash/SKILL.md
```

and from the rust cli:

```sh
(rubric-app:3169868): Gdk-CRITICAL **: 22:38:25.077: _gdk_frame_clock_freeze: assertion 'GDK_IS_FRAME_CLOCK (clock)' failed
page loaded http://127.0.0.1:1415/ 254 ms
page loaded http://127.0.0.1:1415/posts/long/ 308 ms
menu drawn 3.1 ms: draft, server 1.8 ms
menu drawn 1.8 ms: draft, server 0.9 ms
menu drawn 1.3 ms: draft, server 0.9 ms
menu drawn 1.0 ms: draft, server 0.6 ms
menu drawn 1.1 ms: draft, server 0.7 ms
menu drawn 53.0 ms: draft, server 52.0 ms
menu drawn 1.5 ms: draft, server 0.7 ms
menu drawn 3.3 ms: part, server 2.0 ms
menu drawn 1.7 ms: part, server 1.2 ms
menu drawn 1.6 ms: part, server 1.2 ms
menu drawn 2.0 ms: part, server 1.5 ms
menu drawn 2.1 ms: part, server 1.2 ms
menu drawn 1.9 ms: part, server 1.2 ms
menu drawn 1.9 ms: part, server 1.0 ms
menu drawn 1.9 ms: part, server 1.2 ms
menu drawn 1.9 ms: part, server 1.4 ms
menu drawn 1.9 ms: part, server 1.1 ms
menu drawn 1.8 ms: part, server 1.2 ms
menu drawn 53.3 ms: words-menu, server 52.4 ms
GStreamer element autoaudiosink not found. Please install it

(WebKitWebProcess:3169970): GLib-GObject-CRITICAL **: 23:04:12.544: invalid (NULL) pointer instance

(WebKitWebProcess:3169970): GLib-GObject-CRITICAL **: 23:04:12.544: g_signal_connect_data: assertion 'G_TYPE_CHECK_INSTANCE (instance)' failed
```
```
```

So we got pretty far, but found another crash. most of this is ExCELLENT. 


# NEW NOTES
C61/62 So for this search parts input box, we should hook up jev to this as well, potentially. pattern match first -> if nothing after n ms (to ensure its not just a typo) it shows the suggestions. if its in multiple categories, we have to think of how to render that for the user.

C64 - insert step prefill preview malformed in app. look at `reference/screenshots/instert-steps-malformed.png` to see. It probably should be placed in between the fences `:::`, very similar to how we do it in neovim.

Otherwise things look fantastic!


## D Notes
D9 - right click does not show menu.

## E Notes
E15 i wrote text on the line of the new failed bell but the failed bar is now misplaced. please seee `reference/screenshots/failed-bar-misplaced.png`

## I notes

I13 I changed the date to early summer and it sticks in the front matter, but the app doesnt render and i get the following error in the page:

```sh
the "date" front matter field is not a parsable date: see /home/david/Projects/github/rubric/sites/app-slice/content/posts/coast.md
 logged 1 error(s)
hugo v0.169.0-1da10fc44701c566b1669cdb2d12638f155138bd linux/amd64 BuildDate=2026-10-27T14:52:20Z VendorInfo=gohugoio

Reload Page
```


TBH, the date function is a bit odd, i feel like it should either be a picker so i dont have to knwo the format, or it should be able to accep any type of format and just work. Right now i tried 06/12/2026 and it didnt work either... but i am not sure how to deal with this. early summer should work, but i am guessing we will have other ways of having time sorting. We will need to discuss

Draft is interesting. I think i understand the purpose, ie sorting drafts, finished published posts etc.  There should be some signifier on the rendered page that it is in draft, more than just the quiet line underneath the writing page. lets discuss.


## J notes
Working well, just noticed the hairline vertical line next to i believe an opened post in the drawer. I hate those things, lets get rid of it. There must be a better way to show selected than that kind of decoration. I really dont know design, so ill let you think of it for now.

## K notes
K13 - renamed from harbor log to north harbor, but folder named stayed `harbor log`. 

K16 - after moving the folder, and finding it in the sites, the writing panel opens but nothing is rendered and ctrl-o doesnt show the actual files, nor title of the site. Solved by pressing ctrl-shift-o and seleting the folder north harbor site again, then it renders. So just on that first find folder option into the editor is it missing and not rendering.

K19 - seleted a png as cover, shows as selected, cover not rendered, no image on page.

Random - on a blank page, if i click low down in the page the cursor dissapears, and typing doesnt bring it back. i have to find the line below the title where the cursor changes to an inster text cursor and click and then i am able to type. If the user clicks onto a blank page, the cursor should appear at the place where it can right, not necessarly where the cursor clicked. Like i would expect the cursor to be where the line that is available to write is.

## L notes

L3 - kept clicking until 200, but once the plus disappears, clicking again makes the view panel dissapear, which it shouldnt.

Zooming with keys ie ctrl-+, i am not sure what direction it is zooming in, but i zooms somewhere and is not focused on the cursor, so i lose my spot when i zoom in or out. the zoom should keep the view cenetered, right? either on the cursor or whatever.


L9 - i am not sure what "whole" means, but the view on page is not representative of the page. It doesnt show the whole page, and I wonder if it would make sense for the zoom in out to look more like mural or figma ect, so zooming out isnt reducing or increasing the font size once we get below 100% but rather zooms out on the page itself... does that make sense?

I am skipping L10 because it is def not representative of what should be shown, so seeing paragraphs wont help

I think view / zoom for the page needs to be reworked. 

## L Notes fix

I think we have to still work on view of the page, there are issues with it, the way it looks, the differences between in the app and in the borwser itself, the way zoom out feels etc. I think this will have to be done later, in its own slice. For now i will commit.


## M notes fix

Settings only accessible via ctrl-, is not correct. the drawer having a footer that says "site settings", also not great, especially when it has very little functionality, even in the future. I feel like there must be a better way to do all of this. I had to update the site settings behavior because ever keystroke was written to hugo.toml which restarted hugo config each time, which is not great. 

There are many stylistic choices that will be decided once we have this done, about where things live, how they feel etc. but these are my notes for M

## O/P notes

Tried to set jev key in settings, it says "set outside the app" add key, doesnt work.

O15 can't dcontinue. stop until fixed.

O18 - When switching between harnesses, ie claude and opencode, there should be some kind of loading for the avialble models, opencode has a significant dealy >1s so i click opencode and see opus, sonnet etc, and then it shows the actual opencode stuff. 

I imagine this will be similar with othe r harnesses.

O20 - I see `test` when i hover i see a tool tip appear to the left of the the drafting menu that says `Test` have no idea what that is. the tool drop down is pretty good, with claude coed and opencode, but we have to prepare for more than 2, maybe a slick drop down? When i move to opencode the menu extends to the bottom of the page, which can be solved with a better design. drop down with scroll and set height might be better, maybe with a filter at the top (blazingly fast though), for things like opencode having a ton fo model ooptions.

same issue with effort. its messy, in one row, maybe a drop down? is this something we bring to claude design?

Also, i see what `test` is supposed to mean now. It says the model that that draft will use. We should also have gorgeous harness specific icons (claude, opencode, pi, codex etc) to the left of the model. so it would look like <claude icon> sonnet and maybe a energy meter? elegant simple etc, for low, mdedium high xhigh effort? dynamic of course. energy meter being clear and intuitive and elegant. we will discuss this.

The keep tool tip after draft next to the check, its not aligned with teh check box, it is lsightly higher, so that needs to be fixed.

## R and S notes
R4 I do not see the value of the tool tip for `test` when moved to opencode it just says what i have? Get rid of it. Not necessary.


S4 - jev key in settings is better. Save Key is too tall compared to rest when lit up. Also. Just `Save` always less is more.

General. Always err to white/black border outlines never glowing blue, for all menus, including the drawer where we see the pages. a selected page has that blue border. make rule, no glowing borders, err to white or black hairline.

## U Notes

U7 - i dont love the bold lettering that i see, anywhere tbh I want less bold everywhere, we can do the rest of the app on polish, but for the delete jev key, no bold and also `Parts stop being suggested` get rid of that. just have `confrim remove whatever` or whatever is standard. If you can articulate, and define what about this type of writing in UIs that i hate, over explanation, etc, somehow, get it to my global config so Less is more, less wordy, etc is unified. i dunno, i just hate it.


For the date picker... the calendar is good. lets ensure that the selected date is erred to white or black box with opposite color, its colored right now, like the rest, i think also the tool choices ie claude or opencode have a blue checkmark same with save button. might be ok if its limited to only very important things? ok i digress.

So for the date picker. We can't just have a particular format of date and also allow people to write the date. it will be too confusing.

i tried 06/20/26 which didnt work. you know? So either we have a catch for all potential dates (i am unsure rust has an equivalent date package like node, but there was one that could guess all reasonable dates based on input), or we do something different.

Pressing drraft makes the rendered page jump and and down like its trying to scroll up or down and then stop. removing it same thing. Dunno whats going on there. 

## W notes

Make the draft menu over the caret after tab wider, for opencode openai/got-6-s.... its all cut off. I feel like the hot key is not necessary... but we may have to rework what feels comfortable for a user. The hot key is def not necessary, almost anywhere tbh, other than a tool tip. i want to get rid of all of them, and if i am missing them, we can put them back. Its also not immediately clear that a user can click on the `test` to change the harness/model/effort. Maybe that is where we have some kind of lucide `sliders-horizontal` icon to say hey you can click this if you want to change this.

I just realized you can press `right` and it opens that settings, which is clever, but is it obvious? we will have to discuss this, but i like the behavior if not the key itself, and the fact i didnt know i could do it

W16 - in settings, when i select a claude - sonnet - xhigh and then click opencode and go back, claude is back to opus, but effort stays. same with opencode. I think because this is a setting that can cost money, we should have a confirm in the settings when changed. 

When i change the drafter from the caret via tab <right>, and i select opencode, it isnt transfered to settings, but i am wondering if thats how it should be? shoudl it be just for this draft? and our global settings should be consistent? this is ux stuff i guess. I am not sure. 


## W notes

takes from caret drafter. When there are three, the checkk mark doesnt stay on the selected compon3ent. if it is the last take, i move the selector up one, then two and the check goes to the second one instead of the staying on the 3rd one. Bug



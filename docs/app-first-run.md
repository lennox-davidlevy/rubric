# First run

Roadmap step 4 ([roadmap.md](roadmap.md)). Planned 2026-11-30. Done when a stranger's first five minutes need no help. Planned from the shell's existing look: a full pass over the interface comes after this step and before the Mac (David, 2026-11-30), so nothing here is drawn new that an existing sheet, row or status line can carry. Worked as "How the work is done" in [app-shell.md](app-shell.md) says.

## What a stranger meets today, read from the code 2026-11-30

| Moment | Today |
|---|---|
| First launch | The Sites screen with `New site` and `Open folder…`. Good. |
| A site made | `rubric new` writes an empty first post; the theme picker opens. Good. |
| No Jev key | Nothing, until a `:::` line is typed and its answer fails; then the status line, on that line only: `No Jev key`, `No parts are suggested without it.`, `Settings` (`app/src/draft.rs:704`). |
| A key saved | Never checked. A wrong key is found out a line later. |
| A key Jev refuses | `Could not reach Jev` and `HTTP 401 …`, no action (`draft.rs:717`). |
| No drafting tool installed | Nothing. The rows are dimmed in the chooser. A `new:` line still says the accept key drafts it. |
| The chosen tool missing | The draft fails: `claude is not installed, or not on the PATH`. The default is Claude Code whatever is installed. |
| A tool not signed in | Said for Codex, Antigravity and Pi. Claude Code and OpenCode have no check; their own text comes through. |
| Hugo cannot be fetched | The page stays empty. The reason is printed to the terminal only (`app/src/state.rs:1893`). |
| A problem in the writing | Nothing. The server sends fifteen kinds (`src/core/diagnostic.ts`) and the app draws none: no underline, no message, no fix. Neovim shows them all. |

The last row is the largest piece of this step.

## Decisions, made here (David may overrule any)

| What | Decision | Why |
|---|---|---|
| A welcome screen or a tour | None | The Sites screen and the theme picker already are the first two minutes |
| The key, asked for | A sheet over a site the first time one opens with no key: what the key is for in one line, a field, `Get a key` (opens TypeSafe's page in the browser), `Save`, `Later`. `Later` is remembered; the status line then says `No Jev key` on every line, not only an asked one | An introduction, not an error (David, 2026-11-25) |
| "Shown moving" (a `:::` line becoming a part, in the sheet) | Left for the interface pass | It is a drawing job, and the sheet works without it |
| A key, checked | `Save`, in the sheet and in Settings, asks Jev one small question with the key before keeping it. Refused: the field stays, with `Key refused`. No answer: kept, and said | A wrong key should be met where it is typed |
| A refused key later | Status line `Jev key refused`, action `Settings` | The fix is one press away |
| No drafting tool at all | A `new:` line's note and the status line say `No drafting tool`, action `Settings`; Settings' Drafting row says which five it can use | Drafting is optional; it is said where it is asked for |
| The default drafter | The first installed of Claude Code, Codex, OpenCode, Antigravity, Pi, until the writer chooses one; the model and effort its own suggested ones | A writer with only Codex should not meet "claude is not installed" |
| Not signed in | One sentence a tool, as the three new ones have. Claude Code and OpenCode get a check if one exists that reaches no model; else their failure is read into the same sentence | Find-out |
| Hugo not fetched | The page's pane says so with `Retry`. No progress bar | Step 8 puts Hugo in the package; this only stops the silence |
| Problems in the writing | The line's own words underlined in ink (dotted; no color); with the caret on the line the status line holds the message, and the fix as its action when the server has one | The underline, the message, its one fix (roadmap) |
| The messages' words | The server's, one set for both editors. Each is read again and cut to the rule for text a writer sees; none names a Neovim command | Two sets would drift |
| `jev-error` and the other codes outside the union | Added to `Code` | CLAUDE.md's rule |
| Left alone | The Sites screen's two actions; `rubric new` needing the repo (step 8); Pi's models a sign-in cannot use | Not this step |

## Sitting 24: what is missing is said

Find out first, each reported before it is built on:
1. Which of Jev's calls is the cheapest that proves a key (`warm` in `src/jev.ts`, or a one-option question), and what a refused key answers (status and body), with a key that is wrong on purpose. Never read `.env`; the wrong key is made up.
2. Whether Claude Code and OpenCode can say they are signed in without reaching a model.
3. Whether Hugo's fetch can outlast the app's 30 s wait for the server (`app/src/lsp.rs:145`), and what the app shows then.

Build:
4. The server: `rubric/checkKey { key }` answering ok, refused or no answer; a refused key in a `jev-error` told apart from an unreachable Jev; the default drafter as the first installed tool when none is chosen; `no drafting tool` on a `new:` line when none is installed; the codes outside the union added to it.
5. The app: the key sheet with `Later` remembered in `app.json`; `Save` checking in the sheet and in Settings; the status line's three states (`No Jev key`, `Jev key refused`, `Could not reach Jev`) with `Settings` where it helps; `No drafting tool` with `Settings`; the page's pane saying Hugo was not fetched, with `Retry`.
6. Tests: the check's three answers against the stub; the default drafter with each set of tools installed; the sheet shown once, not after `Later`, not with a key; headless pictures of each state.

Money: the key check is tried live at most six times, counted, three of them with the made-up key. No draft.

## Sitting 24, as built

Commit `666bb5d`; David tried it on 2026-11-30 and keeps it. Rows: section AD of `testing/TESTING.md`.

The find-outs, as the code answers them:
1. **The key check** is `GET https://api.typesafe.ai/v1/models` with the key (`checkKey`, `src/jev.ts`): 200 is ok, 401 or 403 refused, anything else or no answer unreachable. It asks Jev nothing. A refused key on an ordinary question is now `Jev refused the key`, its own kind (`JevErrorKind`, `src/core/resolve.ts`).
2. **Signed in, without a model:** Claude Code by `claude auth status --json` (`loggedIn`), OpenCode by `opencode --standalone auth list --format json` (an empty list is signed out); both as each tool's `ready()` in `src/server/harness.ts`. Their failures that read as a sign-in are said as `… is not signed in`.
3. **Hugo's fetch** no longer holds the server's start: editors attach first, and Hugo is fetched and started after, with a 120 s limit on the download (`startHugo`, `src/server/site-process.ts`). Every editor is told when it serves or fails.

Built:
- **The server.** `rubric/checkKey { key }` answers `ok`, `refused` or `unreachable` (the stub: `bad-…` or `invalid-…` refused, `offline…` unreachable). `rubric/jevKey { refresh }` drops Jev errors kept for open pages so they are asked again. `rubric/retryHugo` starts Hugo again when it is not serving. With no drafter chosen the default is the first installed of Claude Code, Codex, OpenCode, Antigravity, Pi (`defaultDrafter`); with none installed a `new:` line says so and offers no draft. The eleven codes outside the union are in `Code`.
- **The app.** The sheet (`key_sheet_view`, `app/src/lib.rs`; `maybe_open_key_sheet`, `app/src/state.rs`): `Jev key`, `Picks parts from ::: lines.`, the field with show and hide, `Get a key`, `Later`, `Save`. It opens once, over a site, when the server says there is no key, and waits for the theme picker, Sites and Settings to close. `Later` or Esc is kept in `app.json` (`jev_key_later`). `Save` checks first, in the sheet and in Settings: refused keeps the field with `Key refused`; unreachable saves and says `Could not reach Jev.` The status line says `No Jev key` (after `Later`) or `Jev key refused` on every line, `Could not reach Jev` on the asked line, each with `Settings`. `No drafting tool` on a `new:` line with `Settings`; Settings' Drafting row names the five. The page's pane says `Hugo not downloaded` or `Page unavailable` with `Retry`.
- **Tests.** Five headless (`key_sheet_…`, `settings_key_save_…`, `no_drafting_tool_…`, `hugo_not_fetched_…`) and six in `bun test` (the check's three answers against the stub and against a fake server, the default drafter, the two sign-in readers, `no drafting tool`, refused against unreachable).

Left: `Get a key` opens `https://typesafe.ai/keys`, which is a guess until David gives the address. `Picks parts from ::: lines.` and `Parts are not suggested.` are for the interface pass to cut or keep.

## Sitting 25: problems in the writing

Find out first:
1. What the server sends the app for each of the fifteen codes today (the range, the message, any code action Neovim is offered), on a page that holds one of each. The page becomes a fixture.
2. Which have a fix the server can make in one edit (a missing closing `:::`, a setting's value among the allowed ones, a stray closer), and which have none.

Build:
3. The underline under each range, drawn with the text, moving with edits as `post.rs:1022` already shifts ranges; nothing under a line being typed until its answer is back.
4. The status line: the message when the caret is on a line with a problem, the fix as its action and on the accept key; the first of two problems on a line, the other after it is fixed.
5. The fifteen messages read again and cut (a table of before and after in the report, for David to read before they are kept); a catalog value's spelling is not touched.
6. Tests: each code underlined at its range; a fix applied and the problem gone; typing through a problem line keeps the frame time (`type_mid`, before and after).

## Sitting 25, as built

Not yet committed when written; David tried it on 2026-11-30 and keeps it. Rows: section AE of `testing/TESTING.md`.

The find-outs:
1. **What was sent.** Each code's range and message, with no `version` and no code actions: the server offered Neovim no fixes. Some codes fire only in one place: `theme-unpicked` and `second-theme` in `rubric.md`, `bad-front-matter` in a page; `no-children`, `other-skin` and `unknown-part` need a site part, a skin or a draft the universal catalog does not have. The fixture is `test/fixtures/problems/`.
2. **Eight codes have one fix:** `unclosed-block` (`Add :::`), `stray-closer` (`Remove :::`), `second-theme` (`Remove line`), `value-not-allowed` (`Use <value>`: the nearest allowed, else the default), `duplicate-setting`, `unknown-setting` (`Use <key>` for a typo, else `Remove <key>`), `gone-variant`, `unfinished-part` (`Use <part>` when one part starts so). The other seven have none.

Built:
- **The server.** `fixesFor` (`src/core/fix.ts`), one function for both editors: the preferred fix rides on each diagnostic as `data.fix`, and Neovim gets every fix as a code action (`codeActionProvider`). Diagnostics carry the version of the text they were drawn from. The fifteen messages are cut (the report's table; "Unknown part", "No closing :::", "size takes normal, large", "Theme belongs in rubric.md").
- **The app** (`app/src/problems.rs`): the underline, solid ink at 55%, drawn with the text in both Styled and Plain; ranges moved with edits, and none on a line being typed until the next answer; the first problem on the caret's line in the status line, its fix as the action and on Tab after a pick; a fix is one undo.
- **Tests.** `test/diagnostics.test.ts` (all fifteen codes and every fix), a version test in `test/workspace.test.ts`, five unit and three headless tests in the app, and one end-to-end against the stub server (ignored).

Decided in the build: a solid underline, since Rune at the pin draws no dotted one. Found in review and fixed: an answer was labeled with the newest version rather than its own, so typing during the server's write could put a Tab fix on the wrong bytes. Left: "Add :::" closes a block at its first blank line; "Cached pick … no longer fits" and "Incomplete setting (key=value)" for the interface pass.

## Rules for these sittings

Those of `docs/app-shell.md`, "Rules for every sitting", as amended: the app is started with `--stub` or `RUBRIC_STUB=1` except for the counted key checks; never read `.env`; no draft; no window on David's display.

## Open, David's to give

The address `Get a key` opens.

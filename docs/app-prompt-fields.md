# Panel fields and the drafting prompt

One builder sitting. Panel text fields stop overflowing their boxes, and the four prompts that ask a drafter for something get a box that grows with their words.

Decisions are David's (2026-12-05) and listed under Decisions. Build only after the Vim work on `vim-functionality` is committed, on a branch `prompt-fields` from `main`.

## The bug

`app/src/lib.rs`, `row_view`, the live `Row::Field` arm (`text_input(&s.field, …).key("panel-field")`):

- The input has no `.single_line()`. Rune fields are multi-line by default (`rune/src/el/text.rs`, `single_line`), so long text wraps. `chooser.rs`, `parts.rs`, `site_window.rs`, `settings.rs` and `key-sheet-input` all call `.single_line()`. This one does not.
- It sits in `row().h(30.0).center_y()` inside a row of fixed `panel::FIELD` (36 pt), with no clip and no scroll. Wrapped lines spill above and below the box, over the next row (`reference/screenshots/change-malformed.png`: the Change words drawn over `Draft variant`).
- The not-live arm (the field's row has the focus but not the keys, or another panel is open over it) draws the value as one truncated `text`. This is why the panel looks fine until it is typed in.

## Decisions (David, 2026-12-05)

1. **No newlines in a prompt.** Every prompt lands on one line: Change words go after the directive's `:` (`part.rs`, `CHANGE` submit), Draft new words become `::: new: words` (`insert::new_line`, `parts::new_part`), and Reroll words come back as a one-line note in Takes. The box wraps and grows, Shift+Return does nothing, and pasted line breaks become one space.
2. **Up and Down move the caret inside a live prompt.** Tab and Shift+Tab move to the action row and back. On a prompt row without the keys, Up and Down move between rows as now.
3. **Typed words survive the drafter chooser.** Today `draft::open_drafter` does `s.panels.truncate(1)`: the chooser replaces the prompt panel and the words are lost. Opened from a prompt, the chooser returns to that prompt with its words and the updated drafter note on its action row when it is left by its back row or Esc, **or when a pick is confirmed** (below).
4. **`In words: bigger, centered` stays single-line**, so the part menu stays compact.
5. **340 pt** for all four prompt panels (now 250 for Change, 280 for the others).
6. **Branch:** Vim work committed first; this plan and its build go on `prompt-fields` from `main`, with no Vim diff mixed in.

## Build

### 1. Single-line fields (every `Row::Field` that is not a prompt)

These are Post details (Title, Date, Tags, text settings), part text settings (`part.rs`, `Setting::row`), the part menu's `In words`, Insert's `Search parts` (`insert.rs`, `LIST`), and `panel.rs` test panels.

- Add `.single_line()` to `panel-field`. The box stays 30 pt, and long text scrolls under the caret.
- Paste: Rune's single-line mode *drops* control characters (`rune-edit/src/replace.rs`, `sanitize`), so a pasted `a\nb` becomes `ab`. Add `.on_input_paste` that inserts `post::sanitize_single_line(text)` when the paste holds `\n` or `\r`, as `post-title` already does (`lib.rs`, `writing`).
- The not-live arm does not change: one truncated line.

### 2. The prompt row

- **Data.** Add `prompt: bool` to `Row::Field`, false everywhere except the four prompts. A flag rather than a new variant keeps all the field plumbing as it is: `look::sync_field`, `give_field`, `wake_field`, `typed_on_field`, the `held` input-method copy, and `Taken::Submitted`. Set it in:
  - `part.rs`, `open_change` (`CHANGE`, "What to change")
  - `draft.rs`, `"notes"` (`NOTES`, "What to change")
  - `insert.rs`, `"new"` (`NEW`, "What it is")
  - `parts.rs`, `open_new` (`NEW`, "What it is")
- **Width.** Put the four widths in one `panel::PROMPT_WIDTH = 340.0`.
- **Height in the data.** `panel::row_height` gives a prompt row the height of its words wrapped at the box's inner width: panel width − 2·(PAD+BORDER) − 2·2 (row px) − 2·9 (box px) − 2 (box border).
  - Measure with `rune::text::measure(text, &[], fonts::ui(400.0), Some(inner))`, cached like `draft::caption_width`.
  - Clamp the result to between **3 and 6 lines** of `fonts::ui(400.0).line_px()`, then add 2·7 pt vertical padding and the row's 2·3. That comes to about 66–72 pt at the minimum and about 120–126 pt at the cap, close to the asked ~72 and ~130–140. Use whole lines, not the asked point figures.
  - The text measured is the row's `value`. Keep `value` in step with `s.field.text` on every input change of a prompt (one helper, `look::prompt_typed`, called from `panel-field`'s `on_input_change` next to `insert::typed` and `post::typed`).
  - With this, `Panel::height`, `row_top` and `place` grow with the words and need no other change. `place` already keeps both panels inside the pane, so the action row is never pushed out.
- **View, live** (`lib.rs`, `row_view`):
  - Box: `col()` with `px(9.0)`, `py(7.0)`, radius 6, `c.pane` fill, `c.line` border, height from `row_height`. Top-aligned, never `center_y()`.
  - Inside: the input in its own viewport, `col().key("panel-prompt-scroll").w_full().min_h(3.0 * line).max_h(6.0 * line).scroll(ScrollSpec { stick_bottom: false }).instant_changes()`, with `line = fonts::ui(400.0).line_px()`. Not `rune::auto_grow`: that one keys its viewport a generic `"scroll"` and sets `animate_edit_layout`, which springs the height against the UI rules. A ~15 ms frame pair in Ink must show no tween.
  - `.reveal_caret_on_focus(true)` on the input, `.clip_rounded(6.0)` on the box.
- **View, not live.** The same box at the same height, with the value (or the placeholder in `ink3`) as wrapped `text` in a clipped column that shows its first lines. The panel never drops to 30 pt when Tab moves to `Draft variant`, and it does not jump when the prompt gets the keys again.
- **Words across the chooser (decision 3).**
  - Before `open_drafter` truncates, stash on `State` which prompt was open (its panel id) and `s.field.text`. Opening the chooser from the draft menu itself (no prompt open) stashes nothing and behaves as today.
  - Returning rebuilds the prompt panel through the same builder that opened it (`part::open_change`, the `"notes"` arm in `draft::act`), with the stashed words as `value`, so its action row carries the drafter just chosen (`draft::chip`). The prompt row has the focus, without the keys (`field_live` false), caret at the end.
  - It returns on: the chooser's back row and Esc (`Act::Back`, `(DRAFTER, Taken::Back)`); Return or a press on a model (`Act::Model`); Return in the effort strip and a press on an effort step. Left and Right in the effort strip still step effort without leaving, and choosing a tool (`Act::Tool`) stays in the chooser.
  - Closed or Passed clears the stash.

### 3. Keys (`panel.rs`, `key`; `look.rs`)

- **Return** (no Shift) submits as now: `Taken::Submitted`, or `Draft variant` / `Reroll` when that row has the focus. All four submit handlers also send `sanitize_single_line(words).trim()`, so no break can reach a directive line.
- **Shift+Return** on a prompt does nothing (`Taken::Moved`), live or not. Today it falls through: into the input when live (Rune would type a newline) and to `_ => stack.clear(); Passed` when not (closing the panels).
- **Paste** into a prompt goes through `.on_input_paste` with `sanitize_single_line`, as in §1, so no line break enters the box.
- **Up and Down:** in `key`, `Key::Up | Key::Down` returns `Taken::Typing` when `in_field` and the row is a prompt. Tab and Shift+Tab still step rows.
- **Left and Right:** already the field's while `in_field`.
- **Ctrl+A, C, V, X, Z:** already `Taken::Typing` in a field (`key`, `ev.mods.cmd` branch). Paste is handled as above and in §1.

### 4. Tests (`app/tests/headless.rs`, plus `panel.rs` units)

Assert rects and state, never wording. Reuse `with_menu`, `top`, `field_focused`, and the `rt.elements()` rect helpers.

- **Unit (`panel.rs`):**
  - `row_height` of a prompt: 3 lines when empty, more as `value` grows, never past 6.
  - A single-line field stays `FIELD` with any value.
  - `place` with a 6-line prompt keeps both rects inside the pane.
- **Change, long words.** Commit a long sentence via `rt.ime`. Then:
  - the `panel-field` rect is inside its box and the box is inside `panel-1`;
  - the box's bottom is above the top of the `Draft variant` row;
  - Return still sends the variant with the words on one line.
- **Reroll, long words.** The same checks against the `Reroll` row.
- **Cap.** Words that run past 6 lines leave the box at its cap height, and the viewport scrolls with the caret visible at the end.
- **Same height without the keys.** Tab to the action row: the box height is unchanged and the field no longer has focus.
- **Words across the chooser.** From Change with words typed, open the chooser from `Draft variant`; then (a) Esc, (b) Return on another model: each time the prompt is on top with the same words, and after (b) a Return on `Draft variant` sends that model as the drafter. The same for Reroll once. Opened from the draft menu, Return on a model still leaves the chooser open.
- **Single-line.** In Post details Title with 200 characters, the box stays 30 pt. Pasting `a\nb` gives `a b`.
- **Keys.** Shift+Return in a prompt leaves its text and the panels as they were. Up and Down in a live prompt leave `active` unchanged.

### 5. Snaps

Add debug `--snap` scenes built on `ready_scene(s, true)` + `open_change`, with `s.field` set and `field_live` true:

- `prompt-empty`: the 3-line box.
- `prompt-grown`: the kitten sentence from `change-malformed.png`, about 4–5 lines over `Draft variant` and its drafter note.
- `prompt-capped`: 8 or more lines, capped and scrolled.

Render each in Paper and Ink headless and look at all six. No window on David's display.

### 6. Run

`cargo test` in `app/` (plus `cargo test -- --ignored`, because the prompts reach the stub server), `bun run typecheck`, `bun test`. No real drafts. The app runs only with `--stub` or `RUBRIC_STUB=1` if at all.

## Not in this sitting

- New writer-facing text. The placeholders stay "What to change" and "What it is".
- Chooser layout and the menu's other rows.
- A multi-line directive syntax.

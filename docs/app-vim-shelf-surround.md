# Vim: shelf, WORD motions, text objects, surround

One builder sitting on branch `vim-functionality`. Four parts: a bottom shelf that shows the mode, the missing core commands (`C D s S X ,` and `W E B`), text objects, and `vim-surround` (`ys yss ds cs`, Visual `S`). `app/src/vim.rs` stays pure over `TextEdit`; nothing in it learns about the app.

Files: `app/src/vim.rs`, `app/src/lib.rs` (`writing()`, the bottom overlays in `view`), `app/src/main.rs` (snap scenes), `app/tests/headless.rs`. No server, saving, catalog or Rune changes.

## Decisions

David decided all four on 2026-12-04, each the recommended option: **1A trimmed inline, 2 classic spacing, 3 show pending keys, 4 shelf above status.** The alternatives stay below for the record.

1. **`V` then `S<char>` (and any linewise `ys` target such as `ysip"`, `ysj)`).**
   - **A (recommended): trimmed inline.** Wrap from the first line's first non-blank to the last line's last non-blank, in place: `Vip` + `S"` on a paragraph gives `"First line\nlast line"`. Indentation and newlines are untouched; no line is added. Same result as `yss"` on a one-line selection, so `V S"` and `yss"` never disagree. Fits Markdown, where a delimiter alone on a line means nothing (a lone `` ` `` is not a fence, a lone `*` is a list item).
   - B: `vim-surround`'s own form. The delimiters go on lines of their own above and below the selection (`"\nFirst line\nlast line\n"`), with no reindent (Rubric has no indent engine). Familiar to `vim-surround` users; in Markdown it turns `*` into a list bullet and `"` into a stray paragraph.
2. **Opening-bracket spacing.**
   - **Recommended: classic `vim-surround`.** `(` `[` `{` add one space inside (`( word )`), `)` `]` `}` and `b` `r` `B` stay tight (`(word)`). `ds(` / `cs(…` also remove the blanks just inside the old pair; `ds)` keeps them. Vim users bring this habit, and the tight form is one key over.
   - Alternative: tight for both forms; `(` and `)` mean the same.
3. **Pending keys on the shelf.**
   - **Recommended: show them.** The command typed so far (`2`, `d`, `ys`, `ysi`, `cs"`, a held `vimrc` key such as `,`), at the shelf's right end in `ink3`, gone as soon as the command ends or `Esc` cancels it. No key caps, no pill, nothing in Insert. Without it, a half-typed `ys` or a stray count is invisible until the next key does something unexpected.
   - Alternative: the mode word only.
4. **Shelf and status line order** when both show.
   - **Recommended: shelf above status.** Pane, top to bottom: writing (scrolls), Vim shelf (28), status line (40). The shelf belongs to the writing; the status line stays the pane's last line, as it is when it spans the window in page-only view.
   - Alternative: status above shelf, shelf last (Vim's own order: mode in the bottom-most line).

Smaller choices the plan makes, flagged so they can be overruled:

- The mode words follow Vim's mode names in sentence case: `Normal`, `Insert`, `Visual`, `Visual line` (David, 2026-12-04).
- `quoted()` follows Vim's rule as written, including its quirk between two quoted strings (`ci"` on `and` in `"foo" and "bar"` takes ` and `) (David, 2026-12-04).
- `<` and `>` both wrap tight `<…>`. `vim-surround`'s `<` opens a tag prompt (`<em>…</em>`); no tag prompt this sitting.
- Surround leaves the unnamed register alone (`vim-surround` restores it too), so `ds"` then `p` pastes what was yanked before.
- Visual `S` is not repeatable with `.` (it does not replace the last change). Normal `ys yss ds cs` are.
- `a"` / `aw` take trailing blanks (leading when there are none), as Vim does.
- Characters outside the pair list below are a clean no-op for `ys` / `S` / `ds` / `cs`.
- The shelf hides wherever the writing field is not in the column: Rubric List and Rubric's header links view, besides Vim off.

## 1. The Vim shelf

Replaces the pinned `vim-mode` text in `writing()` (`app/src/lib.rs`, the `pin(Some(20.0), None, None, Some(12.0 + status_h))` child).

- **When:** `s.vim_on && !s.rubric.open && s.rubric.links_from.is_none()`. Every mode, Insert included.
- **Where:** a child of `writing-pane` in flow, right after the `writing` scroll (which keeps `grow(1.0)`), before the status line (decision 4). Scrolled text can never sit behind it.
- **Look**, matched to `band::view`:
  - `row().key("vim-shelf").w_full().h(band::HEIGHT).px(band::PAD).center_y()`
  - `.fill(p.ground).border_sides([1.0, 0.0, 0.0, 0.0], p.line).pt(1.0)` (the band's hairline is at its bottom with `pb(1.0)`; the shelf's is at its top, so the 1 pt goes on top and the text centers in the same 27 pt).
  - `.transition(Transition::none()).instant_changes()`
  - Mode word: `text(word).key("vim-mode").font(fonts::ui(400.0)).color(p.ink2)`, the band's `Sample` size and color. `ui` (13) over `caption` (12) because it is the band's label size; the builder compares both in Paper and Ink snaps and keeps `ui` unless `caption` is visibly crisper, and says which.
  - Pending keys (decision 3): `el().grow(1.0)` then `text(pending).key("vim-pending").font(fonts::ui(400.0)).color(p.ink3)`, only when non-empty.
  - No icon, no bold, no caps, no border other than the hairline.
- **Shared constant:** add `pub const SHELF: f32 = band::HEIGHT;` in `lib.rs` (or use `band::HEIGHT` directly) so the two can never drift.
- **Bottom of the writing's view.** Four overlays compute `pane_bottom` as pane bottom minus `STATUS` when `draft::line(s)` shows: the draft line edges, Rubric scope marks, the starter overlay and `vim-block`. Add one helper, `fn writing_bottom(s: &State) -> f32` (pane bottom, minus `STATUS` when the status line is in the pane, minus `SHELF` when the shelf shows), and use it in all four, so nothing draws over the shelf.
- **`writing-body` min height** is `s.pane[3]`, so the body is taller than the scroll view whenever the status line shows. Check whether the shelf makes a short post scroll; if it does, subtract the shelf (and status) from `inner_h`. Report what was found either way.
- **Engine side:** `Mode::word()` returns `&'static str` for every mode (`Insert` → `"Insert"`, `VisualLine` → `"Visual line"`). Add `pub fn pending(&self) -> String`: the count, then the command's keys so far (`keys`, the Visual wait's keys, and `held`), characters only; empty when nothing is pending or in Insert. Cheap: it runs once per view.

## 2. Core commands and WORD motions

**WORD motions.** Give `word_forward`, `word_end`, `word_back` a `big: bool` and a `kind(c, big)` that returns blank / non-blank when `big` (else today's `class`). `W E B` call them with `big = true`; `w e b` stay byte-for-byte as now. Empty lines are words for `W` and `B` as for `w` and `b`. The `cw` → `ce` branch takes `cW` → `cE` the same way (same first-step rule on a WORD's last character), and the "operator's last word stops at its line's end" rule covers `dW` / `yW`.

**Commands**, each as its operator over a motion so counts, the register, single-step undo and `.` come from the existing paths (`.` replays the one key, e.g. `C`):

| Key | Same as | Notes |
|---|---|---|
| `C` | `c$` | `2C` changes to the end of the next line. |
| `D` | `d$` | `2D` likewise. |
| `s` | `cl` | `3s` takes 3 characters. On an empty line it enters Insert with nothing taken (Vim does; `cl` alone would no-op). |
| `S` | `cc` | Normal only; Visual `S` is surround. |
| `X` | `dh` | At a line's start, nothing. |
| `,` | `;` reversed | `F`↔`f`, `T`↔`t`, with `;`'s "past the character beside it" rule. A motion, so `d,` and `v,` work. |

Implementation: `C D s X` set `self.op` from the count, then run the `$` / `l` / `h` motion; `S` runs the doubled-`c` path. Not added: `Y`, Visual `D X C`, `gu`/`gU`, `~` (ask before adding).

**Visual allowlist.** `Vim::visual()` forwards `"hjklwbe0^$G%;gfFtT123456789 "`. Add `W E B ,`. Add Visual's own `i` / `a` (text objects) and `S` (surround), handled in `visual()` itself, not forwarded to `normal()`.

## 3. Text objects and surround

### Shared helpers (pure, in `vim.rs`)

- `fn pair_of(c: char) -> Option<Pair>` where `Pair { open: char, close: char, spaced: bool }`: `( ) b`, `[ ] r`, `{ } B`, `< >`, and the symmetric `" ' ` * _ ~`. `spaced` is true for `( [ {` under decision 2.
- `fn enclosing(t, at, open, close, level) -> Option<(usize, usize)>`: the `level`th bracket pair around `at`, nested-aware, across lines; the caret on either bracket counts as inside. Shares the depth walk with `matching` (`%`).
- `fn quoted(t, at, q) -> Option<(usize, usize)>`: a symmetric pair on `at`'s line. On the character itself: pairs by parity from the line's start. Elsewhere: the nearest `q` before and after on the line; if none before, the first pair after the caret on the line (Vim's `i"` rule). `**bold**` with the caret in `bold` finds the inner `*`s.
- All return byte offsets on `char` boundaries; any miss is `None`.

### Text objects

After an operator (`d c y` and surround's `ys`) or in Visual, `i` / `a` sets `Wait::Object { around: bool }`; the next character picks the object.

| Object | `i` | `a` |
|---|---|---|
| `w` / `W` | the word (or blank run) under the caret; count = that many | plus trailing blanks, else leading |
| `" ' `` ` `` | inside the quotes, on the line | with the quotes, plus trailing blanks, else leading |
| `( ) b`, `[ ]`, `{ } B`, `< >` | inside the pair; count = outer level | with the brackets |
| `p` | the run of non-blank lines (or of blank lines), linewise | plus the blank lines after, else before |

- Brackets across lines: when `(` ends its line and `)` is preceded only by blanks on its line, `i(` covers the whole lines between (Vim's rule), so `ci{` on a block does not join lines.
- `iw` on an empty line, a missing pair, an unknown character, or `Esc`: reset, no change, nothing in the register.
- Visual: `viw` / `vi"` / `va)` set anchor and cursor to the object; `ip` / `ap` switch to Visual Line. When the selection already is that bracket or quote object, `i(` / `a(` grow one level out.

### Surround (Normal)

| Keys | Does |
|---|---|
| `ys<motion or object><c>` | wrap the range in `c`'s pair |
| `yss<c>` | wrap the line from its first to its last non-blank; `2yss` takes two lines; a blank line is a no-op |
| `ds<c>` | remove the nearest pair of `c` around the caret (brackets: `enclosing`, count = level; symmetric: `quoted`) |
| `cs<old><new>` | replace that pair with `<new>`'s |

- States: `y` then `s` makes the pending operator `Op::Surround` (doubled `s` → `yss`); after its motion or object the engine waits in `Wait::SurroundWith { lo, hi, linewise }`. `d` / `c` then `s` waits in `Wait::SurroundOld(Op, count)`; `cs` then waits in `Wait::SurroundNew(old, count)`. The count is `take_count()` at the moment `s` arrives (the operator's count times any count typed after it), because `d` / `c` moved the count into `self.op` and cleared `self.count`: `2ds(` and `d2s(` both reach the second level. Unit tests cover both spellings.
- Linewise ranges (`ysip`, `ysj`, `yss`) follow decision 1.
- Spacing follows decision 2 for both adding (`( ` … ` )`) and removing (blanks inside trimmed when the target is the opening form).
- Every surround edit is one `replace()` over the outer range with the rebuilt text: one `undo_group`, one `u`.
- Caret after: on the opening delimiter's first character (`ys`, `yss`, `cs`), or where it was (`ds`), clamped; mode Normal.
- `.`: each ends in `done(true)`, so `self.keys` (`y s i w "`, `c s " '`) replays through `live()`. `ds*` on `**bold**` gives `*bold*`; `.` takes the second layer.
- Register untouched.

### Surround (Visual)

`S` sets `Wait::SurroundVisual`; the next character wraps `visual_range`: charwise exactly the selection (`vE` + `S"` → `"selection"`), linewise per decision 1. Ends in Normal on the opening delimiter. Not a `.` change: it resets without calling `done`, so `last` keeps the previous change.

### `vimrc` maps never take these keys

- Every new state is a `Wait` variant, so `command_key()`'s existing `self.wait != Wait::None` check already sends its next key to `live()` (the surround character, the object's character, `cs`'s second character).
- New explicit guard in `command_key()`: with an operator pending, `i`, `a` and `s` are never mapped. This matches Vim, where `nnoremap` maps do not apply in operator-pending (here they do, on purpose for motions such as `dL`; only these three are exempt).
- In Visual, `i` / `a` / `S` still follow `vnoremap`, as Vim's do.

### Safety

Byte offsets only through `next` / `prev` / `char_indices`; no slicing at computed offsets that are not char boundaries; no `unwrap` on a search. Empty text, empty lines, the text's last line without `\n`, nested and unmatched brackets, and a caret at the text's end are all covered by tests below.

## 4. Verification

### Unit tests in `vim.rs` (same `run(text, keys)` form as today)

- `C D s S X ,`: each at mid-line, at the line's end, on an empty line, with a count; `C` + text + `Esc` is one `u`; `.` after each.
- `W E B` and `w e b` side by side on `a.b c-d` (they differ), empty lines, multibyte; `dW dE yB cW` (`cW` like `cE`); `vE vB vW` then `d`.
- Text objects: `diw daw ciw` on word / blank run / empty line; `di" da" ci'` including the caret before the first quote and on a quote; `di( da) dib` nested, multi-line, caret on a bracket, `2di(`; `di[ di{ diB di<`; `dip dap`; `vi" va) vip` and growing `vi(` + `i(`; missing pair is no change, register untouched.
- Surround: `ysiw" ysE) ys$" ysiw( ysiw)` (spacing), `yss* 2yss"`, blank-line `yss"` no-op; `ds" ds) ds( ds*` (one layer), `cs"' cs)] cs([ ` cs`* `, unmatched `ds"` no-op; `vE` + `S"`; `Vj` + `S"` per decision 1; each one `u`; `.` after `ysiw"`, `ds"`, `cs"'`; `.` after Visual `S` repeats the change before it.
- UTF-8: `ysiw"` on `café`, `ds(` around `世界`, `ci"` with an emoji inside.
- Maps: with `nnoremap s x`, `nnoremap i ^`, `nnoremap a $`, `vnoremap " x`, the keys `ds"`, `ysiw"`, `diw`, `ci(` behave as unmapped, and plain `s` still plays its map.
- `pending()`: `2d`, `ys`, `ysi`, `cs"` while typing; empty after the command ends, after `Esc`, and in Insert.

### Headless tests in `app/tests/headless.rs`

- The shelf shows in Normal, Insert, Visual and Visual Line with the mode's word (compare against `Mode::word()`, not a string literal); its height equals `band::HEIGHT`.
- Hidden with Vim off, in Rubric List, and in Rubric's header links view.
- With the status line showing: the writing's bottom meets the shelf's top and the shelf's bottom meets the status line's top (decision 4's order).
- A draft edge on a line behind the shelf is not drawn (guards `writing_bottom`).
- Rewrite `i_a_letter_and_esc_leave_the_letter_and_normal`'s "nothing shows in Insert" to assert the shelf shows `Insert`; the other `vim-mode` checks keep their meaning.

### Visual checks (headless `--snap`, Paper and Ink)

Scenes `vim-normal`, `vim-visual`, plus new `vim-insert` (keys `i`), `vim-visual-line` (keys `Vj`) and `vim-pending` (keys `ys`, under decision 3). Check: the shelf is 28 pt like the page's `Draft` band in the same shot, the hairline is 1 pt and on top, the word centers vertically, nothing of the writing shows under it, and it stacks cleanly with the status line (use a scene with a status line, e.g. `vim-normal-new`).

### Suites and measure

- `cargo test` in `app/`, `bun run typecheck`, `bun test`. No `--ignored` run needed (no server or wiring change).
- Typing measure: `cargo run --release --features bench --bin typing` on `main` first, then on the branch; compare `type_vim_insert` and `vim_normal_motion` medians and p95. A rise of more than 10% in either is a finding to fix before stopping.
- Stop every process started; verify none is left.

## Done when

The four decisions are recorded above, the shelf matches the band in both palettes, every key in the tables works in Normal, operator-pending and Visual as listed, all suites pass, the typing numbers hold, and the builder reports how to try it (with `--stub`).

# Spellcheck in the writing

One builder sitting. Misspelled words in the writing get a quiet underline. With the caret on one, a tip under it offers suggestions and `Add word`; `Tab` moves through them and `Enter` takes one. Everything runs in the app, in Rust, offline. It makes no server round-trip and works with `--stub`. A `Spellcheck` switch in Settings turns it off.

This is not a roadmap step. Every decision below is settled; the plan is ready to build.

## Decisions (settled by David, 2026-12-05)

1. **Engine: `spellbook` 0.4.2 with a vendored, gzipped Hunspell English dictionary.** Not `harper-core`: it would add about 108 MB of resident memory that is never freed and about 7.9 MB of binary. `spellbook` 0.4.2 and `flate2` 1.1.11 are already in `app/Cargo.lock`, so no new crate is added. The results are the same on Linux and macOS, because the app does not use the system speller (`rune::spell` / `NSSpellChecker`). Turning Spellcheck off frees the dictionary.
2. Accept both US and UK spellings (`color` and `colour`).
3. Check the body only (`s.edit`), not `Title`, this sitting.
4. Check `rubric.md` prose like any post, with `:::` lines masked. Never check the `vimrc`.
5. Keys at the tip:
   - `Tab` and `Ctrl+J` move to the next row, `Shift+Tab` and `Ctrl+K` to the one before; both wrap between the first suggestion and `Add word`. `Ctrl+N` is not used (it is New post).
   - `Enter` takes the active row (a suggestion, as one undo step, or `Add word`).
   - `Up`, `Down`, `j`, `k` and typing stay the editor's (or Vim's).
   - A click picks another suggestion or `Add word`.
   - `Esc` closes the tip in the plain editor and in Vim Normal. In Vim Insert, `Esc` goes to Vim and leaves Insert.
   - `spell::apply` clamps the caret in Vim Normal (`state::vim_command(s)`), so `Enter` on a misspelling at the end of a line never leaves the block caret on the `\n`.
6. Underline: `ink` at about 0.3 alpha, tuned in Paper and Ink snaps. Problems stay at 0.55, so they read as stronger.
7. Branch `spellcheck` from `main`, one commit.

## From the spellbook audit (settled by David, 2026-12-05)

A. **Accented words.** SCOWL's size-60 lists have no `café`, `naïve`, `résumé`, `fiancée` or `jalapeño`. **Accept a word whose accent-free form is in the dictionary** (`café` is accepted because `cafe` is). This takes a fixed table of about 60 Latin-1 letters in `spell.rs` and adds no data. `déjà` is still flagged, because `deja` is not a word, and `Add word` takes it.

B. **Suggestions on demand.** A spellbook suggestion takes 4–11 ms, against harper's 0.8 ms. Checking every word in `long.md` takes 0.4 ms. **The worker returns misses without suggestions, and suggests for the miss under the caret only**, through a `Suggest` job, with results cached per word. The tip opens when its suggestions arrive, about 10 ms later, so it never opens with only `Add word` and then fills in.

C. **Frequency tie-breaker, included.** It adds 12 KB gzipped: the 4,453 words of SCOWL level 10, which is the same source and license as the dictionary. Among spellbook's first five suggestions, it reorders only suggestions at the same edit distance from the typo, so the more common word comes first. This fixed 5 of 50 typos (`writting`, `adress`, `speling`, `wich`, `wiht`) and broke none. A plain frequency sort broke two (`mispelled` → `spelled`, `alot` → `lot`).

D. **User words through `Dictionary::add`, not a `HashSet` beside it.** `add` is O(1) (it measured as 0.000 ms) and needs no rebuild. The added word is then offered as a suggestion, and it follows Hunspell's casing rules: adding `Jev` accepts `Jev` and `JEV` but not `jev`. The only drawback is that `add` reads `/` as the start of flags. A tokenizer word never contains `/`, and `add_word` refuses one anyway.

## Audit: spellbook 0.4.2 (2026-12-05)

The figures come from a throwaway release probe on this machine (32 cores, rustc 1.100). It was a separate crate in the scratchpad, using `spellbook =0.4.2` and `flate2 =1.1.11` built offline from the registry cache. It has been deleted. The builder takes the real figures in the app.

| What | Measured |
|---|---|
| Stripped binary, probe | 0.34 MB → 1.10 MB (**+0.76 MB**). That includes `flate2` (already in the app through `png`), spellbook's code, the 197 KB dictionary, the 1 KB affix file and the 12 KB frequency list. The app's real delta should be below this. |
| Gunzip both files | 1.2–1.5 ms |
| Gunzip + `Dictionary::new_with_hasher` | **5–7 ms** |
| Resident memory after loading | **+2.7–3.4 MB**, against harper's +108 MB |
| After `drop(Dictionary)` | Returned to the allocator. glibc keeps up to 3.3 MB mapped for reuse; `malloc_trim(0)` brings RSS back to within 0.4 MB of where it started. |
| Full check of `sites/app-slice/pages/posts/long.md` | 20,060 bytes, 3,705 words: tokenize 0.18 ms, tokenize + check **0.4 ms**. The same text three times over (60 KB, 11,131 words): 1.0 ms. The brief's "~6,400 words" figure came from harper's 53 KB test text; `long.md` itself has 3,950 words by `wc`. |
| Misses in `long.md` | `knwo` (a real typo) and `tellings` (a real word missing from size 60) |
| One suggestion | 4–11 ms; about double for a capitalized word, which is suggested twice (see below) |
| `Dictionary::add` | under 1 µs |
| Frequency list load | 0.4 ms (4,453 words into a `HashMap`) |
| Cold compile | about 2 s for spellbook and the probe |

**Determinism (required).** With the default hasher (`foldhash`, seeded at random per process), near-tied suggestions came back in a different order from run to run. In 6 runs, `beggining` gave `begging` first in two and `beginning` first in four, and the output hash differed every time. **Build with `Dictionary::new_with_hasher(aff, dic, BuildHasherDefault::<std::hash::DefaultHasher>::default())`**: SipHash with fixed keys, from std, with no crate. With it, 6 runs gave byte-identical output, and load and check times did not change. Take spellbook with `default-features = false`: the app does not need the `default-hasher` feature, and Rune still enables it on Linux.

**Check behavior seen:**

- Accepted: `It's`, `writer's`, `writer’s`, `doesn’t` (the affix file's `ICONV ’ '` handles the curly apostrophe), `colour`, `color`, `organise`, `organize`, `theatre`, `well-known`, `one-click`, `Rubric`, `Hugo`, `Markdown`, `email`, `website`, `online`, `OK`.
- Accepted as real words, so never flagged: `wit`, `cant` and `its`. No spell checker catches these.
- Flagged until rule A is added: `café`, `naïve`, `résumé`.

**Suggestions for the 25 typos in the brief.** The rows show spellbook's raw top 3, then the result after the rules below (capitalized retry, split filter, tie-breaker).

| Typo | Raw spellbook | After the rules |
|---|---|---|
| `Teh` | Eh, Th, Te | **The**, Tea, Eh |
| `teh` | the, eh, tech | the, tea, eh |
| `recieve` | receive, relieve, reverie | receive, relieve, reverie |
| `jumpd` | jump, jumped, jumps | jump, jumps, jumped |
| `definately` | definitely, effeminately, definitively | definitely, definitively, effeminately |
| `seperate` | separate, desperate, temperate | separate, desperate, temperate |
| `thier` | their, tier, shier | their, tier, shier |
| `occured` | occurred, occur ed, occur-ed | occurred, occur, cured |
| `wit` | (a word) | |
| `becuase` | because, barbecue | because, barbecue |
| `writting` | witting, writing, gritting | **writing**, witting, gritting |
| `untill` | until, until l, untimely | until, untimely |
| `wierd` | weird, wired, wider | weird, wired, wield |
| `freind` | friend | friend |
| `goverment` | government | government |
| `togehter` | together | together |
| `accomodate` | accommodate, accommodation | accommodate, accommodation |
| `doesnt` | doesn't, doeskin | doesn't, doeskin |
| `cant` | (a word) | |
| `linkk` | link, links, link k | link, links |
| `exampel` | example | example |
| `mispelled` | misspelled, dispelled, mi spelled | misspelled, dispelled, impelled |
| `calender` | calendar, ca lender, ca-lender | calendar, lender, Calder |
| `adress` | dress, address, a dress | **address**, dress, cadres |
| `enviroment` | environment | environment |

Raw spellbook puts the right word first for 20 of the 23 flagged typos. With the rules it does so for **23 of 23**. In 25 more common typos (`speling`, `wich`, `wiht`, `beggining`, `alot`, `hte`, `adn`, `waht`, `jsut`, …), only `publically` still gets a wrong first suggestion (`public ally`, then `publicly`). That is accepted.

**The rules (in `spell::suggest`, on the worker):**

1. **Capitalized retry.** For a word written `Xxxx`, suggest for the lowercased word first and capitalize the results, then add the raw results. This fixes `Teh` → `The`.
2. **Split filter.** Drop a suggestion containing a space or `-` unless it is first. This removes `until l`, `occur ed` and `link k`, and keeps `alot` → `a lot`.
3. **Deduplicate** case-insensitively and keep the first five.
4. **Tie-breaker (C).** Stable sort by (Damerau edit distance to the typo, SCOWL level 10 or not, spellbook's order), then keep three. A split suggestion counts as common when each of its parts is.
5. **Apostrophes.** When the typo used `’`, put `’` back in a suggestion's `'`.

## Dictionary (`app/dict/`)

**Source.** The [wooorm/dictionaries](https://github.com/wooorm/dictionaries) packages `dictionary-en` 4.0.0 (en_US) and `dictionary-en-gb` 3.0.0 (en_GB-ise). Both are generated from [SCOWL](http://wordlist.aspell.net) 2020.12.07, size 60, and pinned at commit `8cfea406b505e4d7df52d5a19bce525df98c54ab`:

- `dictionaries/en/index.aff`: sha256 `8ae1f19d4840d957728ad90555d5a8dff6cc5c046279c95ff0c00fc0a0136c7b`
- `dictionaries/en/index.dic`: sha256 `f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647`
- `dictionaries/en-GB/index.dic`: sha256 `869fe17ba4ee4b5401c60a666ee2d6a3dcc237f460b7294435df1cc6a799aa57`
- The frequency list comes from SCOWL 2020.12.07 `final/english-words.10`, `american-words.10` and `british-words.10`, converted from Latin-1 to UTF-8. Tarball `scowl-2020.12.07.tar.gz` from `downloads.sourceforge.net/wordlist`, sha256 `5587667caa20c4891390c2d42dbb4d5c4c3f41bee77af1457ece3ba23fb859cc`.

**License.** The SCOWL license is permissive, MIT- and BSD-style; the npm packages list it as `(MIT AND BSD)`. It includes the WordNet 1.6 notice, which is also permissive. Ship the package's `license` file unchanged as `app/dict/LICENSE`.

**US + UK in one dictionary.** `en/index.aff` and `en-GB/index.aff` are byte-identical (same sha256), so one affix file serves both. The merged `.dic` is the en_US lines plus every en_GB line that is not already there: 49,568 + 1,330 = 50,898 entries. 145 stems then appear twice with different flags (Hunspell homonyms, which spellbook stores as a multimap), so no affixes are duplicated. A load test accepts both `color` and `colour`.

**Files:**

| File | Holds | Size |
|---|---|---|
| `app/dict/en.aff.gz` | `en/index.aff`, gzip -9 | 1.0 KB |
| `app/dict/en.dic.gz` | merged `.dic`, gzip -9 | 197 KB (569 KB raw) |
| `app/dict/common.txt.gz` | SCOWL level-10 words, sorted and unique, one a line | 12 KB |
| `app/dict/SOURCES.md` | URLs, commit, the sha256 of each input, the merge and gzip commands | |
| `app/dict/LICENSE` | SCOWL's license, as shipped | |

`SOURCES.md` follows `app/marks/SOURCES.md`: one line a file, with source, license and what was changed here. Its commands rebuild the `.gz` files byte for byte with `gzip -9 -n`, which leaves out the name and timestamp. `spell.rs` embeds them with `include_bytes!` and decompresses them once, on the worker, with `flate2::read::GzDecoder`.

**Cargo.** `spellbook = { version = "=0.4.2", default-features = false }` and `flate2 = "1.1.11"`. The builder confirms that `Cargo.lock` changes only in `rubric-app`'s own dependency list, with no new `[[package]]` entry. On macOS, Rune compiles spellbook only on Linux and wasm, so this adds it to the Mac build. It is still in the lock.

## Build

### 1. `app/src/spell.rs`

**The tokenizer (pure, unit-tested, no dictionary).** `words(text: &str) -> Vec<Range<usize>>` returns exact byte ranges into `s.edit.text`, so no mask string and no char-to-byte table are needed. It splits on `\n` and skips whole lines:

- a leading front-matter block that opens on line 0 with `---` or `+++` and closes at the matching line;
- fenced code, opened and closed by `markdown::fence_of`'s rule. Make `fence_of` `pub(crate)` and reuse it, so the styling and the check never disagree;
- every line whose trimmed start is `:::`: openers, closers, `::: theme …`, `::: new: …`, and refine words after ` : `.

Within a prose line it skips:

- inline code, from a backtick run to the next run of the same length (an unclosed run is plain text);
- an HTML tag or autolink, from `<` followed by a letter, `/` or `!`, to the next `>`. The text between tags is checked;
- a link or image destination: from `](` to `)`. `[text]` is checked;
- a reference definition `[id]: url`, after the `]:`;
- a whitespace-delimited token starting with `http://`, `https://`, `mailto:`, `ftp://` or `www.`, or containing `@`.

A word is a run of alphanumerics. `'` or `’` between two letters joins it, and so do `_`, `.` and `/` between two alphanumerics. It is checked unless:

- it has a digit (`v4`, `300ms`);
- it has `_` (`snake_case`), `.` or `/` inside it (`file.rs`, `e.g`, `exampel.com`);
- it has fewer than two letters;
- every letter is a capital (`LSP`, `API`, `URL`);
- a capital follows a lowercase letter (`camelCase`, `PascalCase` with an inner capital).

So `well-known` gives `well` and `known`, `'quoted'` gives `quoted`, and `writers'` gives `writers`. `_emph_` and `**bold**` give the word. Emoji and other symbols are never words.

The probe ran this tokenizer over a fixture that held all of these cases, front matter, two fence styles, `::: quote cite=Grandmaa` and `::: new: mapp`. It returned only the prose words, and every range was on a char boundary.

**The speller.** `Speller { dict: spellbook::Dictionary<Fixed>, common: HashSet<String>, cache: HashMap<String, Vec<String>> }`, where `type Fixed = BuildHasherDefault<DefaultHasher>`.

- `load(user: &[String])` gunzips the files, builds the dictionary with `Fixed`, and adds each user word.
- `ok(w)` is true when `dict.check(w)` is, or when rule A's fold of `w` checks.
- `suggest(w)` applies the rules above and caches the result per word.

**`check(sp, text) -> Vec<Miss>`** is `words(text)` filtered by `!sp.ok`. `Miss { start, end }` is a byte range into `s.edit.text`; the word is `text[start..end]`.

**The user dictionary** is `<config>/dictionary.txt`: one word a line, trimmed and deduplicated. It is loaded by the worker. `add_word` refuses a word containing `/` or whitespace, appends it, writes the whole file (temp file, then rename), and sends `AddWord`. A missing or unreadable file is an empty list.

**The worker** is one thread named `spell`, which owns the `Speller`.

- It starts from the first `on_frame_drawn` (`main.rs`) when Spellcheck is on, or when Spellcheck is turned on. Loading takes about 6 ms, but the first frame still never waits for it.
- Jobs come over an `mpsc` channel:
  - `Check { version, text }`;
  - `Suggest { word }`, answered through `handle.update_if(|s, _| spell::suggested(s, word, list))`;
  - `AddWord(word)`, which runs `dict.add(word)`, clears the cache, and re-checks the last text.

  The loop waits for a job, then keeps taking newer ones until 150 ms pass with none, so the debounce runs *on the worker*. It checks only the last text and answers through `handle.update_if(|s, _| spell::answered(s, version, misses))`. A `Suggest` is answered at once, never debounced.
- Dropping the `Sender` ends the thread and drops the dictionary. Then, on Linux only, it calls `libc::malloc_trim(0)` (`libc` is already a dependency) so the about 3 MB goes back to the system, not just the allocator.

**On the UI thread** the work is one `String` clone and a channel send per edit, plus range shifting.

- `s.spell: Spell` holds:
  - `on`, `tx: Option<Sender<Job>>`;
  - `misses`, `misses_len`;
  - `suggestions: HashMap<String, Vec<String>>`, filled by `suggested`;
  - `suggesting: Option<String>`, the word whose `Suggest` is in flight;
  - `typing: Option<usize>`, `dismissed: Option<(i32, usize)>`.
- `state::sent` calls `spell::on_edit(s)` next to `problems::on_edit`. Misses after the edit shift by the delta, and misses overlapping the edit are dropped. `on_edit` then sends `Check { version: s.version, text }`.
- `answered` drops any answer whose `version < s.version` (stale), sets `misses`, and rebuilds `s.spans`. Then it calls `inline::changed`.
- When the caret rests on a visible miss whose word has no suggestions yet, and `suggesting` is not that word, `inline::sync` sets `suggesting` and sends `Suggest`. Moving the caret within the same word (`r|ecieve` → `re|cieve`) before the reply lands sends nothing more. `suggested` stores the list, clears `suggesting`, and calls `inline::changed`, which then opens the tip.
- Document switches (every `problems::clear` call site) call `spell::clear` and send the new text.

**The word being typed is never marked.**

- `on_edit` sets `typing = Some(word_start)` when the edit is a collapsed insert or delete and the character before the caret is a word character (a letter, `'` or `’`). A separator clears it.
- `moved()` clears it when the caret leaves that word.
- While it is set, a miss whose range touches the caret's word is not underlined and opens no tip. This also covers answers that arrive mid-word.

**Off** means none of this runs: Spellcheck off, the `vimrc`, or no dictionary yet. `spans()` already returns early for the `vimrc`, and no job is sent for it.

### 2. Underline and tip (`state.rs`, `inline.rs`, `lib.rs`)

**Underline.** `state::spans` appends `spell::underline_spans` after the problems' underlines, in `ink` at about 0.3 alpha. A miss that overlaps a problem's range is skipped: problems win.

**The tip** is a new panel id, `inline::SPELL`, added to `owns`.

- `inline::sync` keeps its order: a setting being typed, then a problem's tip, then **a spelling tip** for a visible miss that holds the caret (`start <= caret <= end`, as `caret_problem`) and whose suggestions have arrived. Masked `:::` lines never have misses, so completion and problems keep those lines.
- Rows, about 200 pt wide:
  - one `Item` per suggestion (`use:0`, `use:1`, `use:2`), with the first focused;
  - `Sep`, then `Item("add", "Add word")`.

  It has no message row, no title text, no key caps, regular weight, and no caps. With no suggestions it shows only `Add word`.
- `inline::word_x` anchors the tip at the start of the problem's word or the miss's word.

**Keys** (`inline::key`, `top == SPELL`):

| Key | Does |
|---|---|
| `Tab`, `Ctrl+J` | the next row, wrapping from `Add word` to the first suggestion |
| `Shift+Tab`, `Ctrl+K` | the row before, wrapping from the first suggestion to `Add word` |
| `Enter` (no Shift) | `act` on the active row (`use:N` or `add`) |
| `Esc` | `dismiss`, except in Vim Insert, where it is `Passed` (decision 5) |
| Anything else | `Passed`; `Up`, `Down`, `j`, `k` and typing go to the editor, and the tip is rebuilt for the new caret |

The panel wraps (`p.wraps = true`). `Ctrl+J` and `Ctrl+K` are read before the check that passes every other modified key. The tip's rows keep the writing's focus when pressed, and the tip keeps its word's last drawn place for a frame with no caret, so it never jumps while a row is pressed.

**Actions** (`inline::act`, `SPELL`):

- `use:N` calls `spell::apply(s, n)`:
  - one `undo_group` replaces the miss's range with the suggestion and puts the caret at its end;
  - in Vim Normal (`state::vim_command(s)`), it then clamps the caret with Vim's own rule (make `vim::clamp` `pub(crate)`), so a word at the end of a line leaves the block on its last letter, not on the `\n`;
  - the miss is dropped at once, then `state::changed`, then `schedule_save`.
- `add` calls `spell::add_word(s)`:
  - appends to `dictionary.txt`;
  - drops every miss of that exact word so the underline goes at once, which matches Hunspell's casing for an added word (D);
  - clears `s.spell.suggestions` and `suggesting`, as the worker clears its cache, so the new word can be suggested for nearby typos at once;
  - sends `AddWord` so the worker adds the word and re-checks.

**Precedence.** `state::tab` is **not** changed. Tab reaches the tip through `look::key`, which `editor::key` runs before Vim and before `state::tab`.

- On `:::` lines and empty lines, Tab works as it does today (picks, starters, fixes, line menus).
- On a prose line with no tip (dismissed, or no suggestion), Tab still does nothing, as today.

**Vim.** `look::key` comes before `vim_key`, so the tip's `Tab`, `Ctrl+J`, `Ctrl+K` and `Enter` work in Insert and Normal. `apply` is one `undo_group`, so `u`, `Ctrl+Z` and `Ctrl+r` treat it as one step. A test proves this in Vim.

### 3. Settings (`settings.rs`, `state.rs`, `main.rs`)

- `AppSettings.spellcheck: bool` defaults to `true` and is read from `app.json` `"spellcheck"`. Add `save_spellcheck`, mirroring `save_vim`. Add `Snapshot.spellcheck`, `SettingsState.spellcheck`, and `pick_spellcheck`. Wire `on_spellcheck` in `main.rs` like `on_vim` (`main.rs:869`).
- The row `Spellcheck` gets an `Off | On` segment (`settings-spellcheck`) beside `Vim keys`.
- `state::set_spellcheck(s, on)`:
  - Off clears misses and suggestions, closes a spelling tip, rebuilds spans, and drops the worker's sender.
  - On starts the worker and sends the text.

  Either takes effect at once. `load_saved_settings` sets `s.spell.on`.
- The text shown to the writer is `Spellcheck`, `Off`, `On`, `Add word` and the suggestions. Nothing else.

### 4. Snap scene

Add `inline-spell` to `main.rs`'s scene list, beside `inline-problem`. It shows a paragraph with `recieve` and the caret on it. The check and the suggestion run synchronously, so the underline and the tip (three suggestions and `Add word`) show.

## Tests

The check is synchronous for tests: `spell::check_now(s)` and `spell::suggest_now(s)` run on the UI thread against one shared test `Speller` (`LazyLock`). Headless tests never wait on the thread. The worker's debounce loop is a pure function over a list of jobs and is unit-tested.

Loading the dictionary costs about 6 ms once per test binary. The tokenizer tests need no dictionary and stay under 100 ms. Suggestion tests cost about 10 ms a word, so they cover only the few words that guard a rule.

**`app/src/spell.rs` (unit):**

- `recieve` → `receive` first. `Teh` → `The` first (capitalized retry). `writting` → `writing` and `adress` → `address` first (tie-breaker). `untill` has no `until l` (split filter). Two loads give the same order (fixed hasher).
- `color`, `colour`, contractions, possessives, `’`, and accented words (rule A) are not flagged. `déjà` is.
- Tokenizer: UTF-8 ranges are exact. A miss after `café 🙂` and before `résumé` slices `text[start..end]` to the word, including below a `:::` line that holds a multibyte value.
- Tokenizer: skipped lines produce no word, and the prose below them is checked. This covers front matter, `:::` openers and closers, `::: theme`, `::: new: mapp`, `::: quote : biger`, and both fence styles.
- Tokenizer: inline code, link destinations (the link text is checked), HTML tags (the text between them is checked), bare URLs, emails, acronyms, digits, `snake_case`, `camelCase`, `file.rs`, hyphens and edge apostrophes.
- The user dictionary round-trips: load, add, save, reload, deduplicated. An added word is no longer a miss. A word with `/` is refused.
- Active-word suppression: a miss touching the caret's word is hidden while it is being typed, and shown after a separator or a caret move.
- On-edit shifting: a miss after an edit keeps its exact word, and one overlapping the edit is dropped. A stale answer (`version < s.version`) is ignored.
- The debounce loop keeps only the last `Check`, and answers a `Suggest` without waiting.
- Moving the caret within a misspelled word before its suggestions arrive sends one `Suggest`, not one a move.
- After `Add word`, a nearby typo of the added word gets it as a suggestion.

**`app/tests/inline.rs` (headless; the problem tip's tests live here):**

- A misspelled word in prose gets an underline span, and the word being typed does not.
- With the caret moved onto the word, the `spell` tip opens with suggestion rows and `add`.
- `Tab` and `Shift+Tab` (and `Ctrl+J`/`Ctrl+K` in Vim) cycle the rows and wrap. `Enter` replaces the word with the active suggestion, or adds the word. One undo restores a replacement, both with Vim off and in Vim Insert and Normal (`u`).
- Pressing a row leaves the tip where it is until the press ends.
- In Vim Normal, `Enter` on a misspelled last word of a line leaves the caret on that line's last character, not on the `\n`.
- `Up` and `Down` with the tip open move the caret, and the text is unchanged.
- `Esc` closes it at that caret. In Vim Insert, `Esc` leaves Insert.
- `Tab` on a `:::` line still opens the settings or the part's menu. On an empty line it opens Insert. A problem's tip wins over a miss on the same word.

**`app/tests/headless.rs` (config):**

- `Add word` removes the underline at once and writes the word to `dictionary.txt` under a temp config dir.
- Spellcheck off in Settings clears every underline and tip and saves `"spellcheck": false` in `app.json`. Turning it back on marks the word again.
- The `vimrc` is never checked.

**Run before reporting:**

- `cargo test` and `cargo test -- --ignored` in `app/`, plus `bun run typecheck` and `bun test`.
- `cargo run --release --features bench --bin typing` before and after (and `-- --server`), with spellcheck on and the dictionary loaded in the bench's state. Per-keystroke CPU (median, p95, max) stays flat.
- Report:
  - the stripped release binary size before and after;
  - the worker's dictionary load time, and the resident memory after loading and after turning Spellcheck off;
  - the time of a full check of `sites/app-slice/pages/posts/long.md`;
  - that `Cargo.lock` gained no `[[package]]`.
- Inspect the `inline-spell` snaps in Paper and Ink: underline tone, tip rows, `Add word`. Stop every process you start and verify that it is gone.

## Left out

- The title field (decision 3).
- Removing a word from the dictionary in the app (`dictionary.txt` can be edited by hand; `remove_stem` exists for later).
- Languages other than English, and the system speller.
- A right-click spelling menu.
- An `Edit…` for `dictionary.txt` beside the switch.
- SCOWL's larger lists (size 70 and up). Its own readme warns they accept rare words that are usually typos, such as `calender`.

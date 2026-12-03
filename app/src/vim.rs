//! Vim keys over the writing: Normal, Insert and Visual (by character and by line), the core
//! motions and operators, counts, one unnamed register, undo and `.`. Pure over a `TextEdit`:
//! a key in, the text, caret, mode and register changed in place; nothing here knows the app.
//!
//! Keys can be remapped from a `vimrc` (`parse_vimrc`): `inoremap`, `nnoremap`, `vnoremap` and
//! `timeoutlen`, every map non-recursive.
//!
//! Positions are byte offsets on `char` boundaries. In Normal the caret sits on a character
//! (the one after Rune's caret), never on a line's `\n` unless the line is empty.

use rune::TextEdit;

/// Rune's history keeps this many steps; at the bound, how many steps an insert made is unknown.
const HISTORY_STEPS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}

impl Mode {
    /// The word shown at the writing's bottom left; none in Insert.
    pub fn word(self) -> Option<&'static str> {
        match self {
            Mode::Normal => Some("Normal"),
            Mode::Visual | Mode::VisualLine => Some("Visual"),
            Mode::Insert => None,
        }
    }
}

/// A key as the engine reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Char(char),
    Esc,
    /// Ctrl (Cmd on the Mac) with a letter.
    Ctrl(char),
    Backspace,
    Enter,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    /// Taken only when a map's left side has it; else it keeps its own meaning.
    Tab,
}

/// One `vimrc` map: keys typed, keys played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    pub lhs: Vec<Input>,
    pub rhs: Vec<Input>,
}

/// The maps a `vimrc` sets, by mode, and how long a map's keys wait for the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    pub insert: Vec<Map>,
    pub normal: Vec<Map>,
    pub visual: Vec<Map>,
    pub timeout_ms: u64,
}

pub const TIMEOUT_DEFAULT: u64 = 200;

impl Default for Keymap {
    fn default() -> Self {
        Keymap { insert: Vec::new(), normal: Vec::new(), visual: Vec::new(), timeout_ms: TIMEOUT_DEFAULT }
    }
}

impl Keymap {
    pub fn is_empty(&self) -> bool {
        self.insert.is_empty() && self.normal.is_empty() && self.visual.is_empty()
    }
}

/// The maps and `timeoutlen` of a `vimrc`. Comments, blank lines and anything else (options,
/// `let`, plugins, maps with keys this engine has no name for) are left out without a word.
pub fn parse_vimrc(text: &str) -> Keymap {
    let mut km = Keymap::default();
    for line in text.lines() {
        let line = line.trim_start().trim_start_matches(':').trim_start();
        if line.is_empty() || line.starts_with('"') {
            continue;
        }
        let (cmd, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if cmd == "set" || cmd == "se" {
            for opt in rest.split_whitespace() {
                if let Some(ms) = opt.strip_prefix("timeoutlen=").or_else(|| opt.strip_prefix("tm=")).and_then(|v| v.parse::<u64>().ok()) {
                    km.timeout_ms = ms.clamp(50, 2000);
                }
            }
            continue;
        }
        let list = match cmd {
            "inoremap" | "imap" => &mut km.insert,
            "nnoremap" | "nmap" => &mut km.normal,
            "vnoremap" | "vmap" => &mut km.visual,
            _ => continue,
        };
        let Some((lhs, rhs)) = map_sides(rest) else { continue };
        list.retain(|m| m.lhs != lhs);
        list.push(Map { lhs, rhs });
    }
    km
}

/// A map line's keys: after `<silent>` and the like, the left side, and the rest of the line.
fn map_sides(rest: &str) -> Option<(Vec<Input>, Vec<Input>)> {
    let mut rest = rest.trim_start();
    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(arg) = ["<silent>", "<nowait>", "<unique>", "<buffer>", "<special>"].iter().find(|a| lower.starts_with(*a)) else { break };
        rest = rest[arg.len()..].trim_start();
    }
    // `<expr>` and `<script>` maps are Vimscript.
    if rest.to_ascii_lowercase().starts_with("<expr>") || rest.to_ascii_lowercase().starts_with("<script>") {
        return None;
    }
    let (lhs, rhs) = rest.split_once(char::is_whitespace)?;
    let (lhs, rhs) = (keys_of(lhs)?, keys_of(rhs.trim())?);
    (!lhs.is_empty()).then_some((lhs, rhs))
}

/// Keys in Vim's notation (`jk`, `<Esc>`, `<C-r>`); `None` for a name this engine lacks.
fn keys_of(text: &str) -> Option<Vec<Input>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '<'
            && let Some(end) = rest[1..].find('>')
            && !rest[1..1 + end].is_empty()
            && !rest[1..1 + end].contains(['<', ' '])
        {
            let name = rest[1..1 + end].to_ascii_lowercase();
            rest = &rest[end + 2..];
            match name.as_str() {
                "nop" => {}
                _ => out.push(named_key(&name)?),
            }
            continue;
        }
        out.push(Input::Char(c));
        rest = &rest[c.len_utf8()..];
    }
    Some(out)
}

fn named_key(name: &str) -> Option<Input> {
    Some(match name {
        "esc" => Input::Esc,
        "cr" | "enter" | "return" => Input::Enter,
        "bs" | "backspace" => Input::Backspace,
        "del" => Input::Delete,
        "space" => Input::Char(' '),
        "tab" => Input::Tab,
        "up" => Input::Up,
        "down" => Input::Down,
        "left" => Input::Left,
        "right" => Input::Right,
        "home" => Input::Home,
        "end" => Input::End,
        "lt" => Input::Char('<'),
        _ => {
            let c = name.strip_prefix("c-")?;
            let mut cs = c.chars();
            match (cs.next(), cs.next()) {
                (Some(l @ 'a'..='z'), None) => Input::Ctrl(l),
                _ => return None,
            }
        }
    })
}

fn exact<'a>(maps: &'a [Map], keys: &[Input]) -> Option<&'a [Input]> {
    maps.iter().find(|m| m.lhs == keys).map(|m| m.rhs.as_slice())
}

/// Whether a map's left side starts with `keys` and goes on past them.
fn longer(maps: &[Map], keys: &[Input]) -> bool {
    maps.iter().any(|m| m.lhs.len() > keys.len() && m.lhs.starts_with(keys))
}

/// The unnamed register: what `d`, `c`, `y` and `x` took, and whether it is whole lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Register {
    pub text: String,
    pub linewise: bool,
}

/// What a key did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Out {
    /// The engine used the key; the field must not.
    pub took: bool,
    /// The text changed (else at most the caret moved).
    pub changed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Delete,
    Change,
    Yank,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Find {
    F,
    T,
    BackF,
    BackT,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Wait {
    #[default]
    None,
    G,
    Find(Find),
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Exclusive,
    Inclusive,
    Linewise,
}

#[derive(Clone, Copy, Debug)]
struct Motion {
    to: usize,
    kind: Kind,
    /// The column `j` and `k` keep after this motion (`usize::MAX` after `$`); `None` resets it.
    col: Option<usize>,
}

/// An insert in progress, for one undo step and `.`.
#[derive(Clone, Debug)]
struct InsertRun {
    undo_before: usize,
    pre: String,
    at: usize,
    len: usize,
}

/// Insert keys typed into the text that may start a map (`j` of `jk`): taken back if the map
/// completes in time with the caret still after them.
#[derive(Clone, Debug)]
struct Typed {
    start: usize,
    end: usize,
    text: String,
    keys: Vec<Input>,
    at: u64,
    /// The history as the insert found it, when it had changed nothing yet: a map that ends the
    /// insert there leaves no step behind (`None` inside: there was no history).
    history: Option<Option<serde_json::Value>>,
}

/// The last change, for `.`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Repeat {
    keys: Vec<Input>,
    count: usize,
    typed: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Vim {
    pub mode: Mode,
    pub register: Option<Register>,
    count: usize,
    op: Option<(Op, usize)>,
    wait: Wait,
    last_find: Option<(Find, char)>,
    want_col: Option<usize>,
    anchor: usize,
    cursor: usize,
    insert: Option<InsertRun>,
    keys: Vec<Input>,
    /// The count typed before the command's first key.
    lead: usize,
    pending_repeat: Option<Repeat>,
    last: Option<Repeat>,
    pub keymap: Keymap,
    /// Normal or Visual keys that may start a map, held until it completes, fails or times out.
    held: Vec<Input>,
    held_at: u64,
    typed: Option<Typed>,
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

fn ch(t: &str, i: usize) -> Option<char> {
    t[i..].chars().next()
}

fn next(t: &str, i: usize) -> usize {
    ch(t, i).map_or(t.len(), |c| i + c.len_utf8())
}

fn prev(t: &str, i: usize) -> usize {
    t[..i].chars().next_back().map_or(0, |c| i - c.len_utf8())
}

/// The start of `i`'s line.
fn bol(t: &str, i: usize) -> usize {
    t[..i].rfind('\n').map_or(0, |n| n + 1)
}

/// The end of `i`'s line: its `\n`, or the text's end.
fn eol(t: &str, i: usize) -> usize {
    t[i..].find('\n').map_or(t.len(), |n| i + n)
}

/// Where Normal's caret may be on `i`'s line: on its last character, at most.
fn clamp(t: &str, i: usize) -> usize {
    let i = i.min(t.len());
    let (b, e) = (bol(t, i), eol(t, i));
    if i >= e && e > b { prev(t, e) } else { i }
}

fn first_blank_not(t: &str, i: usize) -> usize {
    let b = bol(t, i);
    let e = eol(t, i);
    let n = t[b..e].find(|c: char| c != ' ' && c != '\t').map_or(e, |n| b + n);
    clamp(t, n)
}

fn column(t: &str, i: usize) -> usize {
    t[bol(t, i)..i].chars().count()
}

/// The byte on line starting at `b` at column `col`, no further than its last character.
fn at_column(t: &str, b: usize, col: usize) -> usize {
    let e = eol(t, b);
    let i = t[b..e].char_indices().nth(col).map_or(e, |(n, _)| b + n);
    clamp(t, i)
}

/// 0 blank, 1 word character, 2 anything else.
fn class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

fn is_empty_line(t: &str, i: usize) -> bool {
    i < t.len() && t.as_bytes()[i] == b'\n' && (i == 0 || t.as_bytes()[i - 1] == b'\n')
        || i == t.len() && (i == 0 || t.as_bytes()[i - 1] == b'\n')
}

/// The next word's start after `i`; an empty line is a word.
fn word_forward(t: &str, i: usize) -> usize {
    let len = t.len();
    let mut j = i;
    if let Some(c) = ch(t, j) {
        let k = class(c);
        if k != 0 {
            while let Some(c) = ch(t, j) {
                if class(c) != k {
                    break;
                }
                j = next(t, j);
            }
        }
    }
    while let Some(c) = ch(t, j) {
        if !c.is_whitespace() {
            break;
        }
        if c == '\n' {
            let n = j + 1;
            if n < len && t.as_bytes()[n] == b'\n' {
                return n;
            }
        }
        j = next(t, j);
    }
    j
}

/// The end of the word at or after `i`, moving at least one character.
fn word_end(t: &str, i: usize) -> usize {
    let mut j = next(t, i);
    while let Some(c) = ch(t, j) {
        if !c.is_whitespace() {
            break;
        }
        j = next(t, j);
    }
    let Some(c) = ch(t, j) else { return prev(t, t.len()).max(i) };
    let k = class(c);
    loop {
        let n = next(t, j);
        match ch(t, n) {
            Some(c) if class(c) == k => j = n,
            _ => return j,
        }
    }
}

/// The start of the word before `i`; an empty line is a word.
fn word_back(t: &str, i: usize) -> usize {
    if i == 0 {
        return 0;
    }
    let mut j = prev(t, i);
    loop {
        if is_empty_line(t, j) {
            return j;
        }
        match ch(t, j) {
            Some(c) if c.is_whitespace() && j > 0 => j = prev(t, j),
            _ => break,
        }
    }
    let Some(c) = ch(t, j) else { return j };
    let k = class(c);
    while j > 0 {
        let p = prev(t, j);
        match ch(t, p) {
            Some(c) if class(c) == k && k != 0 => j = p,
            _ => break,
        }
    }
    j
}

/// The bracket matching the first bracket at or after `i` on its line.
fn matching(t: &str, i: usize) -> Option<usize> {
    let e = eol(t, i);
    let (at, open) = t[i..e].char_indices().find(|(_, c)| "()[]{}".contains(*c)).map(|(n, c)| (i + n, c))?;
    let (want, forward) = match open {
        '(' => (')', true),
        '[' => (']', true),
        '{' => ('}', true),
        ')' => ('(', false),
        ']' => ('[', false),
        _ => ('{', false),
    };
    let mut depth = 0usize;
    if forward {
        for (n, c) in t[at..].char_indices() {
            if c == open {
                depth += 1;
            } else if c == want {
                depth -= 1;
                if depth == 0 {
                    return Some(at + n);
                }
            }
        }
    } else {
        for (n, c) in t[..=at].char_indices().rev() {
            if c == open {
                depth += 1;
            } else if c == want {
                depth -= 1;
                if depth == 0 {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Bytes `a..` of `old` became `a..` of `new`: (`a`, end in old, end in new).
fn diff(old: &str, new: &str) -> (usize, usize, usize) {
    let mut a = old.bytes().zip(new.bytes()).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(a) || !new.is_char_boundary(a) {
        a -= 1;
    }
    let max = old.len().min(new.len()) - a;
    let mut s = old.bytes().rev().zip(new.bytes().rev()).take(max).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(old.len() - s) || !new.is_char_boundary(new.len() - s) {
        s -= 1;
    }
    (a, old.len() - s, new.len() - s)
}

/// Replace `a..b` with `with` as one undo step, the caret at `caret` after.
fn replace(e: &mut TextEdit, a: usize, b: usize, with: &str, caret: usize) {
    e.undo_group(|e| {
        e.set_selection(a, b);
        e.insert(with);
    });
    e.set_caret(caret.min(e.text.len()));
}

// ---------------------------------------------------------------------------
// The engine
// ---------------------------------------------------------------------------

impl Vim {
    /// Vim turned on: Normal, nothing pending, the caret on a character.
    pub fn start(e: &mut TextEdit) -> Vim {
        let at = clamp(&e.text, e.range().1);
        e.set_caret(at);
        Vim::default()
    }

    /// Another text opened under the engine: Normal with nothing pending, the caret on a
    /// character. The register and `.` are kept, so a line yanked in one post pastes in another.
    pub fn open_document(&mut self, e: &mut TextEdit) {
        let (register, last, keymap) = (self.register.take(), self.last.take(), std::mem::take(&mut self.keymap));
        *self = Vim { register, last, keymap, ..Vim::default() };
        let at = clamp(&e.text, e.range().1);
        e.set_caret(at);
    }

    /// The caret moved without the engine (a press in the writing): Visual, its selection no
    /// longer its own, ends in Normal at the caret. Whether it ended.
    pub fn moved_elsewhere(&mut self, e: &mut TextEdit) -> bool {
        if !matches!(self.mode, Mode::Visual | Mode::VisualLine) {
            return false;
        }
        if self.visual_fits(e) && e.range() == self.visual_selection(&e.text) {
            return false;
        }
        self.mode = Mode::Normal;
        self.reset();
        self.want_col = None;
        let at = clamp(&e.text, e.range().1);
        e.set_caret(at);
        true
    }

    /// Where the block caret sits: the Visual cursor, else the caret.
    pub fn block_at(&self, e: &TextEdit) -> usize {
        match self.mode {
            Mode::Visual | Mode::VisualLine if self.visual_fits(e) => self.cursor,
            _ => e.range().1,
        }
    }

    /// Whether the Visual anchor and cursor are still places in this text (another document
    /// may have been opened under them).
    fn visual_fits(&self, e: &TextEdit) -> bool {
        e.text.is_char_boundary(self.anchor) && e.text.is_char_boundary(self.cursor)
    }

    /// Whether typed text goes into the writing as it is (Insert).
    pub fn inserting(&self) -> bool {
        self.mode == Mode::Insert
    }

    /// A key at `now` (milliseconds, for `timeoutlen`), through the `vimrc`'s maps.
    pub fn key(&mut self, e: &mut TextEdit, k: Input, now: u64) -> Out {
        if self.keymap.is_empty() {
            return self.live(e, k);
        }
        match self.mode {
            Mode::Insert => self.insert_key(e, k, now),
            _ => self.command_key(e, k, now),
        }
    }

    /// When held keys time out, if any are held.
    pub fn due(&self) -> Option<u64> {
        (!self.held.is_empty()).then(|| self.held_at + self.keymap.timeout_ms)
    }

    /// Held keys whose map did not come in time: played as they are (or as the map they
    /// already complete).
    pub fn tick(&mut self, e: &mut TextEdit, now: u64) -> Out {
        if self.due().is_some_and(|d| now >= d) {
            return self.release(e);
        }
        Out::default()
    }

    fn insert_key(&mut self, e: &mut TextEdit, k: Input, now: u64) -> Out {
        if self.keymap.insert.is_empty() {
            return self.live(e, k);
        }
        if let Some(t) = self.typed.take() {
            let fits = e.range() == (t.end, t.end) && e.text.get(t.start..t.end) == Some(t.text.as_str());
            if fits && now.saturating_sub(t.at) <= self.keymap.timeout_ms {
                let mut keys = t.keys.clone();
                keys.push(k.clone());
                if let Some(rhs) = exact(&self.keymap.insert, &keys).map(<[Input]>::to_vec) {
                    self.take_back(e, &t);
                    self.play_all(e, &rhs);
                    return Out { took: true, changed: true };
                }
                if let Input::Char(c) = k
                    && longer(&self.keymap.insert, &keys)
                {
                    let mut text = t.text.clone();
                    text.push(c);
                    self.typed = Some(Typed { end: t.end + c.len_utf8(), text, keys, at: now, ..t });
                    return Out::default();
                }
            }
        }
        let one = [k.clone()];
        if let Some(rhs) = exact(&self.keymap.insert, &one).map(<[Input]>::to_vec) {
            let before = e.text.len();
            let out = self.play_all(e, &rhs);
            return Out { took: true, changed: out.changed || e.text.len() != before };
        }
        let (a, b) = e.range();
        if let Input::Char(c) = k
            && a == b
            && longer(&self.keymap.insert, &one)
        {
            // Typed now (no wait for the map), and taken back if the map completes.
            let history = self.insert.as_ref().filter(|r| e.text == r.pre).map(|_| e.history_json(usize::MAX, usize::MAX));
            self.typed = Some(Typed { start: a, end: a + c.len_utf8(), text: c.to_string(), keys: one.to_vec(), at: now, history });
            return Out::default();
        }
        self.live(e, k)
    }

    /// Takes back an Insert map's typed keys: no trace in the text, and none in the history when
    /// the insert had changed nothing before them.
    fn take_back(&mut self, e: &mut TextEdit, t: &Typed) {
        replace(e, t.start, t.end, "", t.start);
        if let (Some(history), Some(run)) = (&t.history, &mut self.insert)
            && e.text == run.pre
        {
            match history {
                Some(h) if e.restore_history_json(h) => {}
                _ => e.clear_history(),
            }
            run.undo_before = e.history_len().0;
        }
        e.set_caret(t.start);
    }

    fn command_key(&mut self, e: &mut TextEdit, k: Input, now: u64) -> Out {
        let normal = self.mode == Mode::Normal;
        let empty = if normal { self.keymap.normal.is_empty() } else { self.keymap.visual.is_empty() };
        // A count's digits, and a key that `f t r g` wait for, are never mapped.
        let counting = self.count > 0 && matches!(k, Input::Char('0'..='9'));
        if empty || (self.held.is_empty() && (self.wait != Wait::None || counting)) {
            return self.live(e, k);
        }
        let mut out = Out::default();
        if self.due().is_some_and(|d| now >= d) {
            out = self.release(e);
            if self.mode == Mode::Insert {
                let o = self.key(e, k, now);
                return Out { took: o.took, changed: o.changed || out.changed };
            }
        }
        let maps = if self.mode == Mode::Normal { &self.keymap.normal } else { &self.keymap.visual };
        let mut keys = self.held.clone();
        keys.push(k.clone());
        if longer(maps, &keys) {
            self.held = keys;
            self.held_at = now;
            return Out { took: true, changed: out.changed };
        }
        if let Some(rhs) = exact(maps, &keys).map(<[Input]>::to_vec) {
            self.held.clear();
            let o = self.play_all(e, &rhs);
            return Out { took: true, changed: o.changed || out.changed };
        }
        if !self.held.is_empty() {
            let o = self.release(e);
            let n = self.key(e, k, now);
            return Out { took: n.took, changed: out.changed || o.changed || n.changed };
        }
        let o = self.live(e, k);
        Out { took: o.took, changed: o.changed || out.changed }
    }

    /// Held keys played: the map they complete, else each as it is.
    fn release(&mut self, e: &mut TextEdit) -> Out {
        let held = std::mem::take(&mut self.held);
        let maps = if self.mode == Mode::Normal { &self.keymap.normal } else { &self.keymap.visual };
        let keys = exact(maps, &held).map_or(held.clone(), <[Input]>::to_vec);
        let o = self.play_all(e, &keys);
        Out { took: true, changed: o.changed }
    }

    /// Keys played as typed, without maps; in Insert the engine types them itself.
    fn play_all(&mut self, e: &mut TextEdit, keys: &[Input]) -> Out {
        let mut out = Out { took: true, changed: false };
        for k in keys {
            let o = if self.mode == Mode::Insert && *k != Input::Esc { insert_raw(e, k) } else { self.live(e, k.clone()) };
            out.changed |= o.changed;
        }
        out
    }

    /// A key as Vim reads it, no map applied. Tab and Ctrl chords other than `Ctrl+r` stay the
    /// app's and the field's.
    fn live(&mut self, e: &mut TextEdit, k: Input) -> Out {
        if k == Input::Tab || matches!(k, Input::Ctrl(c) if c != 'r') {
            return Out::default();
        }
        match self.mode {
            Mode::Insert => {
                if k == Input::Esc {
                    self.leave_insert(e);
                    Out { took: true, changed: false }
                } else {
                    Out::default()
                }
            }
            Mode::Visual | Mode::VisualLine => self.visual(e, k),
            Mode::Normal => self.normal(e, k),
        }
    }

    fn reset(&mut self) {
        self.count = 0;
        self.op = None;
        self.wait = Wait::None;
        self.keys.clear();
        self.lead = 0;
    }

    fn take_count(&self) -> usize {
        self.count.max(1) * self.op.map_or(1, |(_, c)| c.max(1))
    }

    // -- Normal -------------------------------------------------------------

    fn normal(&mut self, e: &mut TextEdit, k: Input) -> Out {
        let took = Out { took: true, changed: false };
        let digit = self.wait == Wait::None && matches!(k, Input::Char('1'..='9')) || k == Input::Char('0') && self.count > 0 && self.wait == Wait::None;
        // Keys of a command so far, for `.`; a count before it is kept apart.
        if !(digit && self.keys.is_empty()) && k != Input::Char('.') {
            if self.keys.is_empty() {
                self.lead = self.count;
            }
            self.keys.push(k.clone());
        }
        if digit {
            if let Input::Char(d) = k {
                self.count = self.count.saturating_mul(10).saturating_add(d as usize - '0' as usize).min(100_000);
            }
            return took;
        }
        let at = e.range().1;
        let t = e.text.clone();
        match self.wait {
            Wait::Find(f) => {
                self.wait = Wait::None;
                if let Input::Char(c) = k {
                    self.last_find = Some((f, c));
                    let n = self.take_count();
                    let m = find(&t, at, f, c, n, false);
                    return self.motion(e, m);
                }
                self.reset();
                return took;
            }
            Wait::Replace => {
                self.wait = Wait::None;
                if let Input::Char(c) = k {
                    let n = self.take_count();
                    let end = eol(&t, at);
                    let chars: Vec<usize> = t[at..end].char_indices().map(|(i, _)| at + i).take(n).collect();
                    if chars.len() == n && n > 0 {
                        let stop = next(&t, *chars.last().unwrap());
                        let with: String = std::iter::repeat_n(c, n).collect();
                        let last = at + with.len() - c.len_utf8();
                        replace(e, at, stop, &with, last);
                        return self.done(true);
                    }
                }
                self.reset();
                return took;
            }
            Wait::G => {
                self.wait = Wait::None;
                if k == Input::Char('g') {
                    let line = if self.count > 0 { Some(self.count) } else { Some(1) };
                    let m = goto_line(&t, line);
                    return self.motion(e, m);
                }
                self.reset();
                return took;
            }
            Wait::None => {}
        }
        let n = self.count.max(1);
        let motion = |this: &mut Vim, k: &Input| -> Option<Option<Motion>> {
            let t = &t;
            let c = this.take_count();
            let op = this.op.map(|(o, _)| o);
            Some(match k {
                Input::Char('h') | Input::Left | Input::Backspace => {
                    let b = bol(t, at);
                    let mut j = at;
                    for _ in 0..c {
                        if j > b {
                            j = prev(t, j);
                        }
                    }
                    (j != at).then_some(Motion { to: j, kind: Kind::Exclusive, col: None })
                }
                Input::Char('l') | Input::Right | Input::Char(' ') => {
                    let end = eol(t, at);
                    let mut j = at;
                    for _ in 0..c {
                        if j < end {
                            j = next(t, j);
                        }
                    }
                    if op.is_none() {
                        j = clamp(t, j);
                    }
                    (j != at).then_some(Motion { to: j, kind: Kind::Exclusive, col: None })
                }
                Input::Char('j') | Input::Down | Input::Enter => {
                    let enter = *k == Input::Enter;
                    let mut b = bol(t, at);
                    let mut moved = 0;
                    for _ in 0..c {
                        let e = eol(t, b);
                        if e >= t.len() {
                            break;
                        }
                        b = e + 1;
                        moved += 1;
                    }
                    (moved > 0).then(|| {
                        let col = this.want_col.unwrap_or_else(|| column(t, at));
                        let to = if enter { first_blank_not(t, b) } else { at_column(t, b, col) };
                        Motion { to, kind: Kind::Linewise, col: (!enter).then_some(col) }
                    })
                }
                Input::Char('k') | Input::Up => {
                    let mut b = bol(t, at);
                    let mut moved = 0;
                    for _ in 0..c {
                        if b == 0 {
                            break;
                        }
                        b = bol(t, b - 1);
                        moved += 1;
                    }
                    (moved > 0).then(|| {
                        let col = this.want_col.unwrap_or_else(|| column(t, at));
                        Motion { to: at_column(t, b, col), kind: Kind::Linewise, col: Some(col) }
                    })
                }
                Input::Char('w') => {
                    // `cw` on a word is `ce`.
                    if op == Some(Op::Change) && ch(t, at).is_some_and(|x| !x.is_whitespace()) {
                        // On a word's last character the first step stays put, as Vim's `cw` does.
                        let mut j = at;
                        for i in 0..c {
                            let here = ch(t, j).unwrap_or(' ');
                            let same = ch(t, next(t, j)).is_some_and(|x| x != '\n' && class(x) == class(here));
                            j = if i == 0 && !same { j } else { word_end(t, j) };
                        }
                        Some(Motion { to: j, kind: Kind::Inclusive, col: None })
                    } else {
                        let mut j = at;
                        for i in 0..c {
                            let w = word_forward(t, j);
                            // An operator's last word stops at its line's end.
                            if op.is_some() && i + 1 == c && eol(t, j) < w {
                                j = eol(t, j).max(j);
                                if j == at {
                                    j = w;
                                }
                            } else {
                                j = w;
                            }
                        }
                        if op.is_none() {
                            j = clamp(t, j);
                        }
                        (j != at).then_some(Motion { to: j, kind: Kind::Exclusive, col: None })
                    }
                }
                Input::Char('b') => {
                    let mut j = at;
                    for _ in 0..c {
                        j = word_back(t, j);
                    }
                    (j != at).then_some(Motion { to: j, kind: Kind::Exclusive, col: None })
                }
                Input::Char('e') => {
                    let mut j = at;
                    for _ in 0..c {
                        j = word_end(t, j);
                    }
                    (j != at).then_some(Motion { to: j, kind: Kind::Inclusive, col: None })
                }
                Input::Char('0') | Input::Home => Some(Motion { to: bol(t, at), kind: Kind::Exclusive, col: None }),
                Input::Char('^') => Some(Motion { to: first_blank_not(t, at), kind: Kind::Exclusive, col: None }),
                Input::Char('$') | Input::End => {
                    let mut b = bol(t, at);
                    for _ in 1..c {
                        let e = eol(t, b);
                        if e < t.len() {
                            b = e + 1;
                        }
                    }
                    let end = eol(t, b);
                    let to = if op.is_some() { end } else { clamp(t, end) };
                    Some(Motion { to, kind: if op.is_some() { Kind::Exclusive } else { Kind::Inclusive }, col: Some(usize::MAX) })
                }
                Input::Char('G') => Some(goto_line(t, (this.count > 0).then_some(this.count)).unwrap()),
                Input::Char('%') => matching(t, at).map(|to| Motion { to, kind: Kind::Inclusive, col: None }),
                Input::Char(';') => match this.last_find {
                    Some((f, x)) => find(t, at, f, x, c, true),
                    None => None,
                },
                _ => return None,
            })
        };
        if let Some(m) = motion(self, &k) {
            return self.motion(e, m);
        }
        match k {
            Input::Esc => {
                self.reset();
                took
            }
            Input::Char('g') => {
                self.wait = Wait::G;
                took
            }
            Input::Char(c @ ('f' | 't' | 'F' | 'T')) => {
                self.wait = Wait::Find(match c {
                    'f' => Find::F,
                    't' => Find::T,
                    'F' => Find::BackF,
                    _ => Find::BackT,
                });
                took
            }
            Input::Char(c @ ('d' | 'c' | 'y')) => {
                let op = match c {
                    'd' => Op::Delete,
                    'c' => Op::Change,
                    _ => Op::Yank,
                };
                match self.op {
                    Some((o, _)) if o == op => {
                        // Doubled: whole lines.
                        let lines = self.take_count();
                        let mut b = bol(&t, at);
                        for _ in 1..lines {
                            let e = eol(&t, b);
                            if e < t.len() {
                                b = e + 1;
                            }
                        }
                        let m = Motion { to: b, kind: Kind::Linewise, col: None };
                        self.apply(e, op, at, m)
                    }
                    Some(_) => {
                        self.reset();
                        took
                    }
                    None => {
                        self.op = Some((op, self.count));
                        self.count = 0;
                        took
                    }
                }
            }
            _ if self.op.is_some() => {
                self.reset();
                took
            }
            Input::Char('x') | Input::Delete => {
                let end = eol(&t, at);
                if at >= end {
                    self.reset();
                    return took;
                }
                let mut j = at;
                for _ in 0..n {
                    if j < end {
                        j = next(&t, j);
                    }
                }
                self.apply(e, Op::Delete, at, Motion { to: j, kind: Kind::Exclusive, col: None })
            }
            Input::Char('r') => {
                self.wait = Wait::Replace;
                took
            }
            Input::Char(c @ ('p' | 'P')) => {
                let Some(reg) = self.register.clone() else {
                    self.reset();
                    return took;
                };
                let body = reg.text.repeat(n);
                if reg.linewise {
                    if c == 'p' {
                        let end = eol(&t, at);
                        if end >= t.len() {
                            let with = format!("\n{}", body.strip_suffix('\n').unwrap_or(&body));
                            replace(e, end, end, &with, end + 1);
                            let b = end + 1;
                            e.set_caret(first_blank_not(&e.text, b));
                        } else {
                            replace(e, end + 1, end + 1, &body, end + 1);
                            e.set_caret(first_blank_not(&e.text, end + 1));
                        }
                    } else {
                        let b = bol(&t, at);
                        replace(e, b, b, &body, b);
                        e.set_caret(first_blank_not(&e.text, b));
                    }
                } else {
                    let to = if c == 'p' && at < eol(&t, at) { next(&t, at) } else { at };
                    let last = to + body.len() - body.chars().next_back().map_or(0, char::len_utf8);
                    replace(e, to, to, &body, last);
                }
                self.done(true)
            }
            Input::Char(c @ ('o' | 'O')) => {
                self.begin_insert(e);
                let at = if c == 'o' { eol(&t, at) } else { bol(&t, at) };
                let caret = if c == 'o' { at + 1 } else { at };
                e.set_caret(at);
                e.insert("\n");
                e.set_caret(caret);
                self.mark_insert_start(e);
                Out { took: true, changed: true }
            }
            Input::Char(c @ ('a' | 'A' | 'i' | 'I')) => {
                let to = match c {
                    'a' => if at < eol(&t, at) { next(&t, at) } else { at },
                    'A' => eol(&t, at),
                    'i' => at,
                    _ => first_blank_not(&t, at),
                };
                self.begin_insert(e);
                e.set_caret(to);
                self.mark_insert_start(e);
                took
            }
            Input::Char('u') => {
                for _ in 0..n {
                    e.undo();
                }
                let a = e.range().0;
                e.set_caret(clamp(&e.text, a));
                self.reset();
                Out { took: true, changed: e.text != t }
            }
            Input::Ctrl('r') => {
                for _ in 0..n {
                    e.redo();
                }
                let a = e.range().0;
                e.set_caret(clamp(&e.text, a));
                self.reset();
                Out { took: true, changed: e.text != t }
            }
            Input::Char('.') => {
                let Some(mut r) = self.last.clone() else {
                    self.reset();
                    return took;
                };
                if self.count > 0 {
                    r.count = self.count;
                }
                self.reset();
                self.replay(e, &r);
                Out { took: true, changed: e.text != t }
            }
            Input::Char(c @ ('v' | 'V')) => {
                self.reset();
                self.mode = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                self.anchor = at;
                self.cursor = at;
                self.show_visual(e);
                took
            }
            // Every other typed key is Normal's and reaches no text.
            _ => {
                self.reset();
                took
            }
        }
    }

    /// A motion: moves the caret, or ends the pending operator over it.
    fn motion(&mut self, e: &mut TextEdit, m: Option<Motion>) -> Out {
        let Some(m) = m else {
            self.reset();
            return Out { took: true, changed: false };
        };
        let at = e.range().1;
        if let Some((op, _)) = self.op {
            return self.apply(e, op, at, m);
        }
        self.want_col = m.col;
        e.set_caret(clamp(&e.text, m.to));
        self.reset();
        Out { took: true, changed: false }
    }

    /// `op` over `at` to the motion's end.
    fn apply(&mut self, e: &mut TextEdit, op: Op, at: usize, m: Motion) -> Out {
        let t = e.text.clone();
        let (mut lo, mut hi) = if m.to < at { (m.to, at) } else { (at, m.to) };
        let linewise = m.kind == Kind::Linewise;
        match m.kind {
            Kind::Inclusive => hi = next(&t, hi),
            Kind::Linewise => {
                lo = bol(&t, lo);
                hi = eol(&t, hi);
            }
            Kind::Exclusive => {}
        }
        self.op = None;
        self.want_col = None;
        self.range_op(e, op, lo, hi, linewise, at)
    }

    /// `op` over `lo..hi` (for lines, from the first's start to the last's end, its `\n` not
    /// included); `at` the caret before.
    fn range_op(&mut self, e: &mut TextEdit, op: Op, lo: usize, hi: usize, linewise: bool, at: usize) -> Out {
        let t = e.text.clone();
        let taken = if linewise { format!("{}\n", &t[lo..hi]) } else { t[lo..hi].to_string() };
        self.register = Some(Register { text: taken, linewise });
        match op {
            Op::Yank => {
                e.set_caret(clamp(&t, if linewise { at } else { lo }));
                self.reset();
                Out { took: true, changed: false }
            }
            Op::Delete => {
                if linewise {
                    let (a, b) = if hi < t.len() { (lo, hi + 1) } else if lo > 0 { (lo - 1, hi) } else { (lo, hi) };
                    replace(e, a, b, "", a);
                    let start = if a < lo { bol(&e.text, a) } else { a.min(e.text.len()) };
                    e.set_caret(first_blank_not(&e.text, start));
                } else {
                    replace(e, lo, hi, "", lo);
                    e.set_caret(clamp(&e.text, lo));
                }
                self.done(true)
            }
            Op::Change => {
                self.begin_insert(e);
                replace(e, lo, hi, "", lo);
                self.mark_insert_start(e);
                Out { took: true, changed: true }
            }
        }
    }

    /// A finished change: kept for `.`.
    fn done(&mut self, changed: bool) -> Out {
        if changed {
            self.last = Some(Repeat { keys: std::mem::take(&mut self.keys), count: self.lead, typed: None });
        }
        self.reset();
        Out { took: true, changed }
    }

    fn begin_insert(&mut self, e: &TextEdit) {
        self.typed = None;
        self.insert = Some(InsertRun { undo_before: e.history_len().0, pre: e.text.clone(), at: 0, len: 0 });
        self.pending_repeat = Some(Repeat { keys: std::mem::take(&mut self.keys), count: self.lead, typed: None });
        self.count = 0;
        self.op = None;
        self.wait = Wait::None;
        self.want_col = None;
        self.mode = Mode::Insert;
    }

    fn mark_insert_start(&mut self, e: &TextEdit) {
        if let Some(run) = &mut self.insert {
            run.at = e.range().1;
            run.len = e.text.len();
        }
    }

    /// Esc in Insert: what the insert did is one undo step, kept for `.`; the caret steps back.
    fn leave_insert(&mut self, e: &mut TextEdit) {
        self.mode = Mode::Normal;
        self.typed = None;
        if let Some(run) = self.insert.take() {
            // An insert that changed nothing is no change for `.`.
            let nothing = e.text == run.pre;
            let caret = e.range().1;
            let typed = (caret >= run.at && e.text.len() >= run.len && caret - run.at == e.text.len() - run.len)
                .then(|| e.text.get(run.at..caret).map(str::to_string))
                .flatten();
            merge(e, &run);
            if let Some(mut r) = self.pending_repeat.take()
                && !nothing
            {
                r.typed = typed;
                self.last = Some(r);
            }
        }
        let at = e.range().1;
        let b = bol(&e.text, at);
        let at = if at > b { prev(&e.text, at) } else { at };
        e.set_caret(clamp(&e.text, at));
        self.reset();
    }

    fn replay(&mut self, e: &mut TextEdit, r: &Repeat) {
        self.count = r.count;
        for k in &r.keys {
            self.live(e, k.clone());
        }
        if self.mode == Mode::Insert {
            if let Some(typed) = &r.typed {
                e.insert(typed);
            }
            self.live(e, Input::Esc);
        }
        // The replay is the last change again, not a new one.
        self.last = Some(r.clone());
    }

    // -- Visual -------------------------------------------------------------

    /// The selection Rune draws for the Visual range: inclusive of the cursor's character, or
    /// whole lines.
    fn show_visual(&self, e: &mut TextEdit) {
        let (from, to) = self.visual_ends(&e.text);
        e.set_selection(from, to);
    }

    /// The Visual selection as ordered byte offsets, as `TextEdit::range` gives it.
    fn visual_selection(&self, t: &str) -> (usize, usize) {
        let (a, b) = self.visual_ends(t);
        (a.min(b), a.max(b))
    }

    /// The Visual selection's anchor and focus, the focus at the cursor's side.
    fn visual_ends(&self, t: &str) -> (usize, usize) {
        let (a, c) = (self.anchor.min(t.len()), self.cursor.min(t.len()));
        let (from, to) = if self.mode == Mode::VisualLine {
            if c >= a { (bol(t, a), eol(t, c)) } else { (eol(t, a), bol(t, c)) }
        } else if c >= a {
            (a, next(t, c))
        } else {
            (next(t, a), c)
        };
        (from, to)
    }

    fn visual_range(&self, t: &str) -> (usize, usize) {
        let (lo, hi) = if self.cursor < self.anchor { (self.cursor, self.anchor) } else { (self.anchor, self.cursor) };
        if self.mode == Mode::VisualLine { (bol(t, lo), eol(t, hi)) } else { (lo, next(t, hi)) }
    }

    fn visual(&mut self, e: &mut TextEdit, k: Input) -> Out {
        let took = Out { took: true, changed: false };
        if !self.visual_fits(e) {
            self.mode = Mode::Normal;
            self.reset();
            return self.normal(e, k);
        }
        let line = self.mode == Mode::VisualLine;
        let t = e.text.clone();
        match k {
            Input::Esc => {
                self.mode = Mode::Normal;
                e.set_caret(clamp(&t, self.cursor));
                self.reset();
                return took;
            }
            Input::Char(c @ ('v' | 'V')) => {
                let want = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                if self.mode == want {
                    self.mode = Mode::Normal;
                    e.set_caret(clamp(&t, self.cursor));
                } else {
                    self.mode = want;
                    self.show_visual(e);
                }
                self.reset();
                return took;
            }
            Input::Char(c @ ('d' | 'x' | 'y' | 'c')) if self.wait == Wait::None => {
                let (lo, hi) = self.visual_range(&t);
                let op = match c {
                    'y' => Op::Yank,
                    'c' => Op::Change,
                    _ => Op::Delete,
                };
                self.mode = Mode::Normal;
                self.reset();
                let at = lo;
                e.set_caret(at);
                return self.range_op(e, op, lo, hi, line, at);
            }
            _ => {}
        }
        // Motions move the cursor; everything else is swallowed.
        e.set_caret(self.cursor.min(t.len()));
        let mode = self.mode;
        self.mode = Mode::Normal;
        let before = self.keys.len();
        let out = match k {
            Input::Char(c) if "hjklwbe0^$G%;gfFtT123456789 ".contains(c) || (c == '0' && self.count > 0) => self.normal(e, k),
            Input::Left | Input::Right | Input::Up | Input::Down | Input::Home | Input::End | Input::Backspace | Input::Enter => self.normal(e, k),
            Input::Char(_) if self.wait != Wait::None => self.normal(e, k),
            _ => took,
        };
        self.keys.truncate(before);
        self.mode = mode;
        self.cursor = e.range().1;
        self.show_visual(e);
        out
    }
}

/// The `n`th `c` from `at` along its line, for `f t F T`; `again` for `;`, where `t` and `T`
/// look past the character right beside them.
fn find(t: &str, at: usize, f: Find, c: char, n: usize, again: bool) -> Option<Motion> {
    let (b, e) = (bol(t, at), eol(t, at));
    match f {
        Find::F | Find::T => {
            let mut from = next(t, at);
            if again && f == Find::T && ch(t, from) == Some(c) {
                from = next(t, from);
            }
            let mut hits = t[from.min(e)..e].char_indices().filter(|(_, x)| *x == c).map(|(i, _)| from + i);
            let hit = hits.nth(n - 1)?;
            let to = if f == Find::T { prev(t, hit) } else { hit };
            Some(Motion { to, kind: Kind::Inclusive, col: None })
        }
        Find::BackF | Find::BackT => {
            let mut to = at;
            if again && f == Find::BackT && at > b && ch(t, prev(t, at)) == Some(c) {
                to = prev(t, at);
            }
            let mut hits = t[b..to].char_indices().rev().filter(|(_, x)| *x == c).map(|(i, _)| b + i);
            let hit = hits.nth(n - 1)?;
            let to = if f == Find::BackT { next(t, hit) } else { hit };
            Some(Motion { to, kind: Kind::Exclusive, col: None })
        }
    }
}

/// Line `n` (1-based; the last when `None` or past the end), at its first non-blank.
fn goto_line(t: &str, n: Option<usize>) -> Option<Motion> {
    let mut b = 0;
    let mut line = 1;
    loop {
        if n == Some(line) {
            break;
        }
        let e = eol(t, b);
        if e >= t.len() {
            break;
        }
        b = e + 1;
        line += 1;
    }
    Some(Motion { to: first_blank_not(t, b), kind: Kind::Linewise, col: None })
}

/// A key typed by the engine in Insert (a map's right side).
fn insert_raw(e: &mut TextEdit, k: &Input) -> Out {
    let (a, b) = e.range();
    let t = &e.text;
    let edit = match k {
        Input::Char(c) => Some((a, b, c.to_string())),
        Input::Enter => Some((a, b, "\n".to_string())),
        Input::Backspace if a < b => Some((a, b, String::new())),
        Input::Backspace if a > 0 => Some((prev(t, a), a, String::new())),
        Input::Delete if a < b => Some((a, b, String::new())),
        Input::Delete if a < t.len() => Some((a, next(t, a), String::new())),
        Input::Left if a > 0 => {
            e.set_caret(prev(t, a));
            None
        }
        Input::Right if b < t.len() => {
            e.set_caret(next(t, b));
            None
        }
        Input::Home => {
            e.set_caret(bol(t, a));
            None
        }
        Input::End => {
            e.set_caret(eol(t, b));
            None
        }
        _ => None,
    };
    match edit {
        Some((x, y, with)) => {
            e.set_selection(x, y);
            e.insert(&with);
            Out { took: true, changed: true }
        }
        None => Out { took: true, changed: false },
    }
}

/// Fold the steps an insert made (its `c` or `o` and the typing) into one undo step.
fn merge(e: &mut TextEdit, run: &InsertRun) {
    let (now, _) = e.history_len();
    let n = now.saturating_sub(run.undo_before);
    if n <= 1 || now >= HISTORY_STEPS || e.text == run.pre {
        return;
    }
    let (text, caret) = (e.text.clone(), e.range().1);
    for _ in 0..n {
        e.undo();
    }
    if e.text != run.pre {
        for _ in 0..n {
            e.redo();
        }
        return;
    }
    let (a, b_old, b_new) = diff(&run.pre, &text);
    e.undo_group(|e| {
        e.set_selection(a, b_old);
        e.insert(&text[a..b_new]);
    });
    e.set_caret(caret.min(e.text.len()));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with `|` marking the caret, in Normal.
    fn at(text: &str) -> (Vim, TextEdit) {
        let i = text.find('|').expect("a caret");
        let mut e = TextEdit::new(text.replacen('|', "", 1));
        e.set_caret(i);
        (Vim::start(&mut e), e)
    }

    fn keys(v: &mut Vim, e: &mut TextEdit, ks: &str) {
        for c in ks.chars() {
            let k = match c {
                '\u{1b}' => Input::Esc,
                '\u{12}' => Input::Ctrl('r'),
                c => Input::Char(c),
            };
            let out = v.key(e, k, 0);
            // What Rune's field does with a key the engine leaves: types it.
            if !out.took {
                e.insert(&c.to_string());
            }
        }
    }

    /// The text with `|` at the caret.
    fn shown(e: &TextEdit) -> String {
        let mut t = e.text.clone();
        t.insert(e.range().1, '|');
        t
    }

    fn run(text: &str, ks: &str) -> String {
        let (mut v, mut e) = at(text);
        keys(&mut v, &mut e, ks);
        shown(&e)
    }

    #[test]
    fn h_and_l_stay_on_their_line() {
        assert_eq!(run("ab\nc|d\nef", "h"), "ab\n|cd\nef");
        assert_eq!(run("ab\n|cd\nef", "h"), "ab\n|cd\nef");
        assert_eq!(run("ab\n|cd\nef", "l"), "ab\nc|d\nef");
        assert_eq!(run("ab\nc|d\nef", "l"), "ab\nc|d\nef", "never onto the line's end");
        assert_eq!(run("|abcdef", "3l"), "abc|def");
        assert_eq!(run("|abc", "9l"), "ab|c");
    }

    #[test]
    fn j_and_k_keep_the_column_and_stop_at_the_ends() {
        assert_eq!(run("ab|cd\nx\nabcd", "j"), "abcd\n|x\nabcd");
        assert_eq!(run("ab|cd\nx\nabcd", "jj"), "abcd\nx\nab|cd", "the column is remembered");
        assert_eq!(run("ab|cd\nx\nabcd", "2j"), "abcd\nx\nab|cd");
        assert_eq!(run("abcd\nx\nab|cd", "k"), "abcd\n|x\nabcd");
        assert_eq!(run("ab|cd", "j"), "ab|cd");
        assert_eq!(run("ab|cd", "k"), "ab|cd");
        assert_eq!(run("a|bc\n\nabc", "j"), "abc\n|\nabc", "an empty line");
        assert_eq!(run("abc\n|\nabc", "j"), "abc\n\n|abc");
    }

    #[test]
    fn word_motions() {
        assert_eq!(run("|one two.three", "w"), "one |two.three");
        assert_eq!(run("|one two.three", "2w"), "one two|.three");
        assert_eq!(run("|one two.three", "3w"), "one two.|three");
        assert_eq!(run("one|\n\ntwo", "w"), "one\n|\ntwo", "an empty line is a word");
        assert_eq!(run("one two.th|ree", "b"), "one two.|three");
        assert_eq!(run("one two.th|ree", "3b"), "one |two.three");
        assert_eq!(run("|one two", "e"), "on|e two");
        assert_eq!(run("on|e two", "e"), "one tw|o");
        assert_eq!(run("|one two", "$w"), "one tw|o", "w at the text's end stays on it");
    }

    #[test]
    fn line_motions() {
        assert_eq!(run("  ab|cd", "0"), "|  abcd");
        assert_eq!(run("  ab|cd", "^"), "  |abcd");
        assert_eq!(run("|abcd\nef", "$"), "abc|d\nef");
        assert_eq!(run("|abcd\nef", "2$"), "abcd\ne|f");
        assert_eq!(run("a\n b\nc|", "gg"), "|a\n b\nc");
        assert_eq!(run("|a\n b\nc", "G"), "a\n b\n|c");
        assert_eq!(run("|a\n b\nc", "2G"), "a\n |b\nc");
        assert_eq!(run("a\n b\n|c", "2gg"), "a\n |b\nc");
    }

    #[test]
    fn find_motions_and_repeat() {
        assert_eq!(run("|a,b,c", "f,"), "a|,b,c");
        assert_eq!(run("|a,b,c", "f,;"), "a,b|,c");
        assert_eq!(run("|a,b,c", "2f,"), "a,b|,c");
        assert_eq!(run("|a,b,c", "t,"), "|a,b,c", "the character before is where it is");
        assert_eq!(run("|ab,b,c", "t,"), "a|b,b,c");
        assert_eq!(run("|ab,b,c", "t,;"), "ab,|b,c", "; moves past the character beside it");
        assert_eq!(run("a,b,|c", "F,"), "a,b|,c");
        assert_eq!(run("a,b,|c", "T,"), "a,b,|c");
        assert_eq!(run("a,bb,|c", "2T,"), "a,|bb,c");
        assert_eq!(run("|abc\n,", "f,"), "|abc\n,", "never past the line");
    }

    #[test]
    fn percent_jumps_between_brackets() {
        assert_eq!(run("|f(a[b]c)", "%"), "f(a[b]c|)");
        assert_eq!(run("f(a[b]c|)", "%"), "f|(a[b]c)");
        assert_eq!(run("x |{\n}", "%"), "x {\n|}");
    }

    #[test]
    fn delete_change_and_yank_with_motions() {
        assert_eq!(run("|one two three", "dw"), "|two three");
        assert_eq!(run("|one two three", "2dw"), "|three");
        assert_eq!(run("|one two three", "d2w"), "|three");
        assert_eq!(run("one |two\nthree", "dw"), "one| \nthree", "dw on a line's last word keeps the line");
        assert_eq!(run("one t|wo", "d$"), "one |t");
        assert_eq!(run("one t|wo", "d0"), "|wo");
        assert_eq!(run("|a,b,c", "df,"), "|b,c");
        assert_eq!(run("|a,b,c", "dt,"), "|,b,c");
        assert_eq!(run("one two.th|ree", "db"), "one two.|ree");
        assert_eq!(run("|one two", "de"), "| two");
        assert_eq!(run("|f(a)b", "d%"), "|b");
        assert_eq!(run("|one two", "cwX\u{1b}"), "|X two");
        assert_eq!(run("|one two", "yw$p"), "one twoone| ");
    }

    #[test]
    fn doubled_operators_take_whole_lines() {
        assert_eq!(run("a\nb|b\nc", "dd"), "a\n|c");
        assert_eq!(run("a\nb\n|c", "dd"), "a\n|b");
        assert_eq!(run("|a\nb\nc", "2dd"), "|c");
        assert_eq!(run("a\n  b|b\nc", "ccX\u{1b}"), "a\n|X\nc");
        assert_eq!(run("only|", "dd"), "|");
    }

    #[test]
    fn dd_then_p_puts_the_line_back_as_a_line() {
        assert_eq!(run("|one\ntwo\nthree", "ddp"), "two\n|one\nthree");
        assert_eq!(run("one\ntwo\n|three", "ddp"), "one\ntwo\n|three");
        assert_eq!(run("|one\ntwo", "yyP"), "|one\none\ntwo");
        assert_eq!(run("|one\ntwo", "yy2p"), "one\n|one\none\ntwo");
    }

    #[test]
    fn yw_then_capital_p_pastes_in_place() {
        assert_eq!(run("|one two", "ywwP"), "one one| two");
    }

    #[test]
    fn x_r_and_counts() {
        assert_eq!(run("a|bcd", "x"), "a|cd");
        assert_eq!(run("a|bcd", "2x"), "a|d");
        assert_eq!(run("ab|c", "x"), "a|b", "x at the line's end steps back");
        assert_eq!(run("a\n|\nb", "x"), "a\n|\nb", "nothing to take on an empty line");
        assert_eq!(run("a|bcd", "rZ"), "a|Zcd");
        assert_eq!(run("a|bcd", "3rZ"), "aZZ|Z");
        assert_eq!(run("a|bc", "5rZ"), "a|bc", "not enough characters");
    }

    #[test]
    fn insert_commands_land_where_vim_puts_them() {
        assert_eq!(run("a|bc", "iX\u{1b}"), "a|Xbc");
        assert_eq!(run("a|bc", "aX\u{1b}"), "ab|Xc");
        assert_eq!(run("a|bc", "AX\u{1b}"), "abc|X");
        assert_eq!(run("  a|bc", "IX\u{1b}"), "  |Xabc");
        assert_eq!(run("a|bc\nd", "oX\u{1b}"), "abc\n|X\nd");
        assert_eq!(run("a|bc\nd", "OX\u{1b}"), "|X\nabc\nd");
    }

    #[test]
    fn multibyte_characters_move_and_delete_whole() {
        assert_eq!(run("|héllo", "l"), "h|éllo");
        assert_eq!(run("|héllo", "2l"), "hé|llo");
        assert_eq!(run("h|éllo", "x"), "h|llo");
        assert_eq!(run("|世界 x", "w"), "世界 |x");
        assert_eq!(run("世|界", "x"), "|世");
        assert_eq!(run("|a😀b", "lrZ"), "a|Zb");
        assert_eq!(run("é|é\nab", "j"), "éé\na|b");
    }

    #[test]
    fn cw_and_typing_undo_in_one_step() {
        let (mut v, mut e) = at("|one two");
        keys(&mut v, &mut e, "cwnew words\u{1b}");
        assert_eq!(e.text, "new words two");
        keys(&mut v, &mut e, "u");
        assert_eq!(shown(&e), "|one two");
        keys(&mut v, &mut e, "\u{12}");
        assert_eq!(e.text, "new words two");
    }

    #[test]
    fn undo_and_redo_with_counts() {
        let (mut v, mut e) = at("|abc");
        keys(&mut v, &mut e, "xxx");
        assert_eq!(e.text, "");
        keys(&mut v, &mut e, "2u");
        assert_eq!(e.text, "bc");
        keys(&mut v, &mut e, "u\u{12}");
        assert_eq!(e.text, "bc");
    }

    #[test]
    fn dot_repeats_the_last_change() {
        assert_eq!(run("|a b c d", "dw."), "|c d");
        assert_eq!(run("|a b c d", "dw2."), "|d");
        assert_eq!(run("|one two", "cwX\u{1b}w."), "X |X");
        assert_eq!(run("|a\nb", "AZ\u{1b}j."), "aZ\nb|Z");
    }

    #[test]
    fn visual_by_character_and_by_line() {
        let (mut v, mut e) = at("a|bcd");
        keys(&mut v, &mut e, "vl");
        assert_eq!(v.mode, Mode::Visual);
        assert_eq!(e.range(), (1, 3), "the cursor's character is in it");
        keys(&mut v, &mut e, "d");
        assert_eq!((shown(&e), v.mode), ("a|d".into(), Mode::Normal));

        assert_eq!(run("a|bcd", "vlyP"), "ab|cbcd");
        assert_eq!(run("a\nb|b\nc\nd", "Vjd"), "a\n|d");
        assert_eq!(run("a\nb|b\nc", "VyP"), "a\n|bb\nbb\nc");
        assert_eq!(run("a|bc", "vhcX\u{1b}"), "|Xc");
        assert_eq!(run("a|bc", "v\u{1b}"), "a|bc");
    }

    #[test]
    fn visual_from_another_document_falls_back_to_normal() {
        let (mut v, mut e) = at("abcdef|gh");
        keys(&mut v, &mut e, "v");
        // Another document under the same engine: shorter, multi-byte where the cursor was.
        e = TextEdit::new("aé");
        e.set_caret(0);
        assert_eq!(v.block_at(&e), 0);
        keys(&mut v, &mut e, "l");
        assert_eq!((shown(&e), v.mode), ("a|é".into(), Mode::Normal));
    }

    #[test]
    fn a_new_document_starts_clean_in_normal_and_keeps_the_register() {
        let (mut v, mut e) = at("one\n|two");
        keys(&mut v, &mut e, "yyv");
        let mut b = TextEdit::new("x\n");
        b.set_caret(1);
        v.open_document(&mut b);
        assert_eq!((v.mode, shown(&b)), (Mode::Normal, "|x\n".into()), "on a character, nothing selected");
        keys(&mut v, &mut b, "p");
        assert_eq!(shown(&b), "x\n|two\n");
        // Leaving in Insert: the old insert does not fold the new document's undo.
        keys(&mut v, &mut e, "\u{1b}ifoo");
        assert_eq!(v.mode, Mode::Insert);
        v.open_document(&mut b);
        assert_eq!(v.mode, Mode::Normal);
        keys(&mut v, &mut b, "u");
        assert_eq!(b.text, "x\n", "u takes back the paste, one step");
    }

    #[test]
    fn a_press_elsewhere_ends_visual_at_the_caret() {
        let (mut v, mut e) = at("a|bcdef");
        keys(&mut v, &mut e, "vl");
        assert!(!v.moved_elsewhere(&mut e), "the engine's own selection stays");
        e.set_caret(5);
        assert!(v.moved_elsewhere(&mut e));
        assert_eq!((v.mode, shown(&e)), (Mode::Normal, "abcde|f".into()));
        keys(&mut v, &mut e, "x");
        assert_eq!(e.text, "abcde", "nothing of the old selection is used");
    }

    /// Keys at given times, each typed by the "field" when the engine leaves it.
    fn timed(v: &mut Vim, e: &mut TextEdit, ks: &[(char, u64)]) {
        for &(c, now) in ks {
            let k = match c {
                '\u{1b}' => Input::Esc,
                '\u{12}' => Input::Ctrl('r'),
                '\u{3}' => Input::Ctrl('c'),
                c => Input::Char(c),
            };
            if !v.key(e, k, now).took {
                e.insert(&c.to_string());
            }
        }
    }

    fn mapped(text: &str, vimrc: &str) -> (Vim, TextEdit) {
        let (mut v, e) = at(text);
        v.keymap = parse_vimrc(vimrc);
        (v, e)
    }

    #[test]
    fn a_vimrc_gives_maps_and_a_timeout_and_leaves_out_the_rest() {
        let km = parse_vimrc(
            "\" keys\n\nset number\nset timeoutlen=250\nlet mapleader = ','\ninoremap jk <Esc>\nnnoremap <silent> H ^\n\
             vnoremap L $\nnmap Y y$\nnnoremap <leader>w :w<CR>\nnnoremap <expr> n 'x'\ncall plug#begin()\nimap <C-c> <ESC>\n",
        );
        assert_eq!(km.timeout_ms, 250);
        assert_eq!(km.insert, vec![
            Map { lhs: vec![Input::Char('j'), Input::Char('k')], rhs: vec![Input::Esc] },
            Map { lhs: vec![Input::Ctrl('c')], rhs: vec![Input::Esc] },
        ]);
        assert_eq!(km.normal.len(), 2, "H and Y; the <leader> and <expr> maps are left out");
        assert_eq!(km.normal[0].rhs, vec![Input::Char('^')]);
        assert_eq!(km.visual, vec![Map { lhs: vec![Input::Char('L')], rhs: vec![Input::Char('$')] }]);
        assert_eq!(parse_vimrc("set tm=5").timeout_ms, 50, "clamped");
        assert_eq!(parse_vimrc("set tm=9000").timeout_ms, 2000);
        assert_eq!(parse_vimrc("").timeout_ms, TIMEOUT_DEFAULT);
    }

    #[test]
    fn jk_in_time_leaves_insert_with_no_trace_of_j() {
        let (mut v, mut e) = mapped("|x", "inoremap jk <Esc>");
        timed(&mut v, &mut e, &[('i', 0), ('h', 10), ('e', 20), ('l', 30), ('l', 40), ('o', 50), ('j', 60)]);
        assert_eq!(e.text, "hellojx", "j is typed at once");
        timed(&mut v, &mut e, &[('k', 100)]);
        assert_eq!((v.mode, shown(&e)), (Mode::Normal, "hell|ox".into()));
        timed(&mut v, &mut e, &[('u', 200)]);
        assert_eq!(e.text, "x", "one undo step");
        timed(&mut v, &mut e, &[('\u{12}', 300), ('$', 310), ('.', 320)]);
        assert_eq!(e.text, "hellohellox", ". types hello again, no j");
    }

    #[test]
    fn j_then_another_key_or_too_late_keeps_both() {
        let (mut v, mut e) = mapped("|", "inoremap jk <Esc>");
        timed(&mut v, &mut e, &[('i', 0), ('j', 10), ('u', 20)]);
        assert_eq!((e.text.as_str(), v.mode), ("ju", Mode::Insert));
        let (mut v, mut e) = mapped("|", "inoremap jk <Esc>\nset timeoutlen=200");
        timed(&mut v, &mut e, &[('i', 0), ('j', 10), ('k', 211)]);
        assert_eq!((e.text.as_str(), v.mode), ("jk", Mode::Insert));
        // The caret moved between them.
        let (mut v, mut e) = mapped("|ab", "inoremap jk <Esc>");
        timed(&mut v, &mut e, &[('i', 0), ('j', 10)]);
        e.set_caret(0);
        timed(&mut v, &mut e, &[('k', 20)]);
        assert_eq!((e.text.as_str(), v.mode), ("kjab", Mode::Insert));
    }

    #[test]
    fn jk_right_after_i_leaves_the_history_as_it_was() {
        let (mut v, mut e) = mapped("a|bc", "inoremap jk <Esc>");
        timed(&mut v, &mut e, &[('x', 0), ('i', 10), ('j', 20), ('k', 30)]);
        assert_eq!((e.text.as_str(), v.mode), ("ac", Mode::Normal));
        timed(&mut v, &mut e, &[('u', 40)]);
        assert_eq!(e.text, "abc", "u takes back the x");
        timed(&mut v, &mut e, &[('\u{12}', 50), ('\u{12}', 60)]);
        assert_eq!(e.text, "ac", "redo brings back the x and no j");
        timed(&mut v, &mut e, &[('0', 70), ('.', 80)]);
        assert_eq!(e.text, "c", ". is still x");
    }

    #[test]
    fn a_one_key_insert_map_plays_at_once() {
        let (mut v, mut e) = mapped("|", "inoremap <C-c> <Esc>");
        timed(&mut v, &mut e, &[('i', 0), ('a', 1), ('\u{3}', 2)]);
        assert_eq!((e.text.as_str(), v.mode), ("a", Mode::Normal));
        // Unmapped, a Ctrl chord stays the field's, in Insert and in Normal.
        let (mut v, mut e) = at("|");
        assert!(!v.key(&mut e, Input::Ctrl('c'), 0).took);
        assert!(!v.key(&mut e, Input::Tab, 0).took);
    }

    #[test]
    fn normal_and_visual_maps_play_their_keys_once() {
        let rc = "nnoremap H ^\nnnoremap L $\nnnoremap Y y$\nvnoremap L $\nnnoremap j k\nnnoremap k j";
        let (mut v, mut e) = mapped("  one tw|o\nthree", rc);
        timed(&mut v, &mut e, &[('H', 0)]);
        assert_eq!(shown(&e), "  |one two\nthree");
        timed(&mut v, &mut e, &[('d', 1), ('L', 2)]);
        assert_eq!(e.text, "  \nthree", "dL is d$");
        let (mut v, mut e) = mapped("one |two", rc);
        timed(&mut v, &mut e, &[('Y', 0), ('P', 1)]);
        assert_eq!(e.text, "one twotwo", "Y is y$");
        let (mut v, mut e) = mapped("a|bc", rc);
        timed(&mut v, &mut e, &[('v', 0), ('L', 1), ('d', 2)]);
        assert_eq!(e.text, "a");
        // j and k swapped: each is the other once, no loop.
        let (mut v, mut e) = mapped("one\n|two\nsix", rc);
        timed(&mut v, &mut e, &[('j', 0)]);
        assert_eq!(shown(&e), "|one\ntwo\nsix");
        timed(&mut v, &mut e, &[('2', 1), ('k', 2)]);
        assert_eq!(shown(&e), "one\ntwo\n|six");
    }

    #[test]
    fn held_keys_play_as_typed_when_the_map_fails_or_times_out() {
        let rc = "nnoremap gh ^\nnnoremap ,d dd";
        let (mut v, mut e) = mapped("one\n  tw|o", rc);
        timed(&mut v, &mut e, &[('g', 0), ('h', 10)]);
        assert_eq!(shown(&e), "one\n  |two");
        timed(&mut v, &mut e, &[('g', 20), ('g', 30)]);
        assert_eq!(shown(&e), "|one\n  two", "gg");
        let (mut v, mut e) = mapped("o|ne\ntwo", rc);
        timed(&mut v, &mut e, &[(',', 0)]);
        assert_eq!(v.due(), Some(TIMEOUT_DEFAULT));
        assert!(!v.tick(&mut e, 100).took);
        assert!(v.tick(&mut e, 200).took);
        assert_eq!(v.due(), None);
        timed(&mut v, &mut e, &[('d', 300)]);
        assert_eq!(e.text, "one\ntwo", "the , went alone; d waits for a motion");
        // A held key, then a chord the app keeps: the held key plays, the chord is not taken.
        timed(&mut v, &mut e, &[('\u{1b}', 400), (',', 410)]);
        let out = v.key(&mut e, Input::Tab, 420);
        assert!(!out.took);
    }

    #[test]
    fn normal_keeps_typed_letters_out_of_the_text() {
        assert_eq!(run("a|b", "zqZ!"), "a|b");
        let (mut v, mut e) = at("a|b");
        assert!(v.key(&mut e, Input::Char('Q'), 0).took);
        assert!(v.key(&mut e, Input::Backspace, 0).took);
        assert_eq!(e.text, "ab");
    }

    #[test]
    fn esc_in_insert_returns_to_normal_one_character_back() {
        let (mut v, mut e) = at("ab|c");
        keys(&mut v, &mut e, "i");
        assert_eq!(v.mode, Mode::Insert);
        assert!(!v.key(&mut e, Input::Char('x'), 0).took, "Insert's letters are the field's");
        e.insert("x");
        keys(&mut v, &mut e, "\u{1b}");
        assert_eq!((shown(&e), v.mode), ("ab|xc".into(), Mode::Normal));
    }
}

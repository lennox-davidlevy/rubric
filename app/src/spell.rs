//! Spellcheck in the writing: misspelled words underlined, suggestions for the one under the
//! caret, and `Add word`. Offline, in Rust: `spellbook` (Hunspell) over the vendored English
//! dictionary in `dict/`, US and UK spellings both accepted.
//!
//! The dictionary lives on one worker thread (`spell`), started after the first frame and
//! dropped when Spellcheck goes off. The UI thread sends it the text on each edit (checked once
//! 150 ms pass with no newer one) and asks for suggestions for the miss under the caret only.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, DefaultHasher};
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use rune::{Color, Span};

use crate::state::{self, State};

/// SipHash with fixed keys: suggestions come back in the same order on every run.
type Fixed = BuildHasherDefault<DefaultHasher>;

static AFF: &[u8] = include_bytes!("../dict/en.aff.gz");
static DIC: &[u8] = include_bytes!("../dict/en.dic.gz");
static COMMON: &[u8] = include_bytes!("../dict/common.txt.gz");

/// How long the worker waits for a newer text before checking the last one.
pub const DEBOUNCE: Duration = Duration::from_millis(150);

// ---------------------------------------------------------------------------
// The words of a Markdown text
// ---------------------------------------------------------------------------

/// The byte ranges in `text` of the words to check: prose only, never front matter, fenced code,
/// `:::` lines, inline code, HTML tags, link destinations, URLs or emails, and never a token
/// that looks like code, a number or an acronym.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    let mut front: Option<&str> = None;
    let mut start = 0;
    for (n, line) in text.split('\n').enumerate() {
        let base = start;
        start += line.len() + 1;
        let trimmed = line.trim_end();
        if n == 0 && (trimmed == "---" || trimmed == "+++") {
            front = Some(trimmed);
            continue;
        }
        if let Some(mark) = front {
            if trimmed == mark {
                front = None;
            }
            continue;
        }
        let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
        let rest = &line[lead..];
        let mark = crate::markdown::fence_of(rest);
        if let Some((ch, len)) = fence {
            if let Some((c, m)) = mark
                && c == ch
                && m >= len
                && rest.trim_end().bytes().all(|b| b == ch)
            {
                fence = None;
            }
            continue;
        }
        if mark.is_some() {
            fence = mark;
            continue;
        }
        if rest.starts_with(":::") {
            continue;
        }
        // A reference definition: only its `[id]` is words.
        let prose = match rest.strip_prefix('[').and_then(|r| r.find("]:")) {
            Some(i) if !rest[1..1 + i].contains(']') => &line[..lead + 1 + i],
            _ => line,
        };
        line_words(prose, base, &mut out);
    }
    out
}

fn is_joined_by(c: char) -> bool {
    matches!(c, '\'' | '’' | '_' | '.' | '/')
}

/// The words of one line of prose, at `base` in the text.
fn line_words(line: &str, base: usize, out: &mut Vec<Range<usize>>) {
    let b = line.as_bytes();
    let mut i = 0;
    while i < line.len() {
        let c = line[i..].chars().next().unwrap_or(' ');
        // Inline code: to the next run of as many backticks; an unclosed run is plain text.
        if c == '`' {
            let n = b[i..].iter().take_while(|&&x| x == b'`').count();
            let mut j = i + n;
            let mut closed = None;
            while j < b.len() {
                if b[j] == b'`' {
                    let m = b[j..].iter().take_while(|&&x| x == b'`').count();
                    if m == n {
                        closed = Some(j + m);
                        break;
                    }
                    j += m;
                } else {
                    j += 1;
                }
            }
            i = closed.unwrap_or(i + n);
            continue;
        }
        // An HTML tag or an autolink.
        if c == '<' && line[i + 1..].chars().next().is_some_and(|d| d.is_ascii_alphabetic() || d == '/' || d == '!') {
            match line[i..].find('>') {
                Some(e) => i += e + 1,
                None => i += 1,
            }
            continue;
        }
        // A link's or an image's destination.
        if c == ']' && b.get(i + 1) == Some(&b'(') {
            match line[i..].find(')') {
                Some(e) => i += e + 1,
                None => i += 1,
            }
            continue;
        }
        // At a token's start: a bare URL or an email is skipped whole.
        if !c.is_whitespace() && line[..i].chars().next_back().is_none_or(char::is_whitespace) {
            let end = line[i..].find(char::is_whitespace).map_or(line.len(), |e| i + e);
            let token = &line[i..end];
            let bare = token.trim_start_matches(|ch: char| !ch.is_alphanumeric());
            if token.contains('@') || ["http://", "https://", "mailto:", "ftp://", "www."].iter().any(|p| bare.starts_with(p)) {
                i = end;
                continue;
            }
        }
        if !c.is_alphanumeric() {
            i += c.len_utf8();
            continue;
        }
        // A word: alphanumerics, joined by `'` or `’` between letters, and by `_`, `.` or `/`
        // between alphanumerics.
        let s = i;
        let mut e = i;
        let mut code = false;
        let mut prev = c;
        let mut chars = line[i..].char_indices().map(|(k, ch)| (i + k, ch)).peekable();
        while let Some((k, ch)) = chars.next() {
            if ch.is_alphanumeric() {
                e = k + ch.len_utf8();
                prev = ch;
                continue;
            }
            let next = chars.peek().map(|&(_, n)| n);
            let joins = is_joined_by(ch)
                && match ch {
                    '\'' | '’' => prev.is_alphabetic() && next.is_some_and(char::is_alphabetic),
                    _ => next.is_some_and(char::is_alphanumeric),
                };
            if !joins {
                break;
            }
            if !matches!(ch, '\'' | '’') {
                code = true;
            }
            prev = ch;
        }
        i = e;
        if !code && checked(&line[s..e]) {
            out.push(base + s..base + e);
        }
    }
}

/// Whether a word is one to check: at least two letters, no digit, not all capitals, no
/// capital after a lowercase letter, and in a Latin script (the dictionary is English).
fn checked(w: &str) -> bool {
    let mut letters = 0;
    let mut lower = false;
    let mut all_upper = true;
    let mut after_lower = false;
    for ch in w.chars() {
        if ch.is_numeric() {
            return false;
        }
        if !ch.is_alphabetic() {
            continue;
        }
        if ch as u32 > 0x24F {
            return false;
        }
        letters += 1;
        if ch.is_uppercase() {
            after_lower |= lower;
        } else {
            all_upper = false;
            lower = true;
        }
    }
    letters >= 2 && !all_upper && !after_lower
}

// ---------------------------------------------------------------------------
// The speller
// ---------------------------------------------------------------------------

/// A Latin-1 letter and the letter it is written as without its accent.
const FOLD: &[(char, char)] = &[
    ('à', 'a'), ('á', 'a'), ('â', 'a'), ('ã', 'a'), ('ä', 'a'), ('å', 'a'),
    ('À', 'A'), ('Á', 'A'), ('Â', 'A'), ('Ã', 'A'), ('Ä', 'A'), ('Å', 'A'),
    ('ç', 'c'), ('Ç', 'C'),
    ('è', 'e'), ('é', 'e'), ('ê', 'e'), ('ë', 'e'), ('È', 'E'), ('É', 'E'), ('Ê', 'E'), ('Ë', 'E'),
    ('ì', 'i'), ('í', 'i'), ('î', 'i'), ('ï', 'i'), ('Ì', 'I'), ('Í', 'I'), ('Î', 'I'), ('Ï', 'I'),
    ('ñ', 'n'), ('Ñ', 'N'),
    ('ò', 'o'), ('ó', 'o'), ('ô', 'o'), ('õ', 'o'), ('ö', 'o'), ('ø', 'o'),
    ('Ò', 'O'), ('Ó', 'O'), ('Ô', 'O'), ('Õ', 'O'), ('Ö', 'O'), ('Ø', 'O'),
    ('ù', 'u'), ('ú', 'u'), ('û', 'u'), ('ü', 'u'), ('Ù', 'U'), ('Ú', 'U'), ('Û', 'U'), ('Ü', 'U'),
    ('ý', 'y'), ('ÿ', 'y'), ('Ý', 'Y'),
];

/// `w` with its Latin-1 accents taken off, when it has any.
fn fold(w: &str) -> Option<String> {
    let mut changed = false;
    let out = w
        .chars()
        .map(|c| match FOLD.iter().find(|(a, _)| *a == c) {
            Some((_, b)) => {
                changed = true;
                *b
            }
            None => c,
        })
        .collect();
    changed.then_some(out)
}

fn gunzip(bytes: &[u8]) -> String {
    let mut out = String::new();
    flate2::read::GzDecoder::new(bytes).read_to_string(&mut out).expect("the vendored dictionary is gzipped UTF-8");
    out
}

/// The dictionary, the common words that break ties among suggestions, and the suggestions
/// made so far, by word.
pub struct Speller {
    dict: spellbook::Dictionary<Fixed>,
    common: HashSet<String>,
    cache: HashMap<String, Vec<String>>,
}

impl Speller {
    /// The vendored dictionary with the writer's own words added.
    pub fn load(user: &[String]) -> Speller {
        let (aff, dic) = (gunzip(AFF), gunzip(DIC));
        let mut dict = spellbook::Dictionary::new_with_hasher(&aff, &dic, Fixed::default()).expect("the vendored dictionary parses");
        for w in user {
            if addable(w) {
                let _ = dict.add(w);
            }
        }
        let common = gunzip(COMMON).lines().map(str::to_string).collect();
        Speller { dict, common, cache: HashMap::new() }
    }

    /// Whether `w` is spelled right, or is once its accents are taken off (`café`).
    pub fn ok(&self, w: &str) -> bool {
        self.dict.check(w) || fold(w).is_some_and(|f| self.dict.check(&f))
    }

    /// Adds a word of the writer's: accepted from now on, and offered as a suggestion.
    pub fn add(&mut self, w: &str) {
        if addable(w) {
            let _ = self.dict.add(w);
            self.cache.clear();
        }
    }

    fn common(&self, w: &str) -> bool {
        w.split([' ', '-']).all(|p| self.common.contains(p) || self.common.contains(&p.to_lowercase()))
    }

    /// At most three suggestions for `w`, best first, kept for the next time.
    pub fn suggest(&mut self, w: &str) -> Vec<String> {
        if let Some(list) = self.cache.get(w) {
            return list.clone();
        }
        let mut raw = Vec::new();
        // A capitalized word is suggested for in lowercase first (`Teh` gives `The`).
        let mut chars = w.chars();
        let capitalized = chars.next().is_some_and(char::is_uppercase) && chars.clone().count() > 0 && chars.all(|c| !c.is_uppercase());
        if capitalized {
            let mut lower = Vec::new();
            self.dict.suggest(&w.to_lowercase(), &mut lower);
            raw.extend(lower.iter().map(|s| capitalize(s)));
        }
        let mut own = Vec::new();
        self.dict.suggest(w, &mut own);
        raw.extend(own);
        // A split only as the first suggestion (`alot` gives `a lot`), each word once.
        let mut seen = HashSet::new();
        let mut top: Vec<String> = Vec::new();
        for (i, s) in raw.into_iter().enumerate() {
            if i > 0 && s.contains([' ', '-']) {
                continue;
            }
            if seen.insert(s.to_lowercase()) {
                top.push(s);
            }
            if top.len() == 5 {
                break;
            }
        }
        // Among those as near the typo, the common word first.
        let typo = w.to_lowercase();
        let mut ranked: Vec<(usize, bool, usize, String)> =
            top.into_iter().enumerate().map(|(i, s)| (distance(&typo, &s.to_lowercase()), !self.common(&s), i, s)).collect();
        ranked.sort();
        let curly = w.contains('’');
        let list: Vec<String> =
            ranked.into_iter().take(3).map(|(_, _, _, s)| if curly { s.replace('\'', "’") } else { s }).collect();
        self.cache.insert(w.to_string(), list.clone());
        list
    }
}

/// A word `Dictionary::add` takes as a word: no `/` (its flags) and no whitespace.
pub fn addable(w: &str) -> bool {
    !w.is_empty() && !w.contains('/') && !w.contains(char::is_whitespace)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The Damerau edit distance (adjacent swaps count one) between `a` and `b`.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// A misspelled word: its byte range in `s.edit.text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miss {
    pub start: usize,
    pub end: usize,
}

/// The misspelled words of `text`.
pub fn check(sp: &Speller, text: &str) -> Vec<Miss> {
    words(text).into_iter().filter(|r| !sp.ok(&text[r.clone()])).map(|r| Miss { start: r.start, end: r.end }).collect()
}

// ---------------------------------------------------------------------------
// The writer's own words: `<config>/dictionary.txt`
// ---------------------------------------------------------------------------

fn user_file(config: &Path) -> PathBuf {
    config.join("dictionary.txt")
}

/// The words in `<config>/dictionary.txt`, one a line, trimmed and each once. None when the file
/// is missing or unreadable.
pub fn load_user(config: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(user_file(config)).unwrap_or_default();
    let mut seen = HashSet::new();
    text.lines().map(str::trim).filter(|w| !w.is_empty() && seen.insert(*w)).map(str::to_string).collect()
}

/// `word` added to `<config>/dictionary.txt`, the whole file written again (a temporary file,
/// then renamed over it).
pub fn save_user(config: &Path, word: &str) -> std::io::Result<()> {
    let mut list = load_user(config);
    if list.iter().any(|w| w == word) {
        return Ok(());
    }
    list.push(word.to_string());
    std::fs::create_dir_all(config)?;
    let tmp = config.join(".dictionary.txt.tmp");
    std::fs::write(&tmp, list.join("\n") + "\n")?;
    std::fs::rename(tmp, user_file(config))
}

// ---------------------------------------------------------------------------
// The worker
// ---------------------------------------------------------------------------

/// What the UI thread asks of the worker.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// The text at `version`, checked once no newer one comes for `DEBOUNCE`.
    Check { version: i32, text: String },
    /// Suggestions for one word, at once.
    Suggest { word: String },
    /// A word of the writer's, added; the last text is checked again.
    AddWord(String),
}

/// What the worker answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Checked { version: i32, misses: Vec<Miss> },
    Suggested { word: String, list: Vec<String> },
}

/// Where the worker's answers go: the main window's state, on its own thread.
pub type Replies = Arc<dyn Fn(Reply) + Send + Sync>;

/// The jobs taken in one go: a check waits in `pending` (a newer one replacing it), and what
/// is answered at once is returned, in order.
pub fn take(pending: &mut Option<(i32, String)>, jobs: impl IntoIterator<Item = Job>) -> Vec<Job> {
    let mut now = Vec::new();
    for job in jobs {
        match job {
            Job::Check { version, text } => *pending = Some((version, text)),
            other => now.push(other),
        }
    }
    now
}

/// Starts the `spell` thread: it loads the dictionary with the words in `config`'s
/// `dictionary.txt`, and ends, freeing it, when the returned sender is dropped.
pub fn spawn(config: Option<PathBuf>, reply: Replies) -> Sender<Job> {
    spawn_waiting(config, reply, DEBOUNCE)
}

fn spawn_waiting(config: Option<PathBuf>, reply: Replies, wait: Duration) -> Sender<Job> {
    let (tx, rx) = mpsc::channel();
    let started = std::thread::Builder::new().name("spell".into()).spawn(move || {
        let user = config.as_deref().map(load_user).unwrap_or_default();
        let sp = Speller::load(&user);
        run(sp, rx, &*reply, wait);
        #[cfg(target_os = "linux")]
        // SAFETY: `malloc_trim` only gives free heap pages back to the system.
        unsafe {
            libc::malloc_trim(0);
        }
    });
    if let Err(e) = started {
        eprintln!("spellcheck: {e}");
    }
    tx
}

fn run(mut sp: Speller, rx: Receiver<Job>, reply: &dyn Fn(Reply), wait: Duration) {
    let mut pending: Option<(i32, String)> = None;
    let mut last: Option<(i32, String)> = None;
    loop {
        let first = if pending.is_some() {
            match rx.recv_timeout(wait) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some((version, text)) = pending.take() {
                        reply(Reply::Checked { version, misses: check(&sp, &text) });
                        last = Some((version, text));
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(job) => job,
                Err(_) => return,
            }
        };
        let jobs = std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok()));
        for job in take(&mut pending, jobs) {
            match job {
                Job::Suggest { word } => {
                    let list = sp.suggest(&word);
                    reply(Reply::Suggested { word, list });
                }
                Job::AddWord(word) => {
                    sp.add(&word);
                    if pending.is_none()
                        && let Some((version, text)) = &last
                    {
                        reply(Reply::Checked { version: *version, misses: check(&sp, text) });
                    }
                }
                Job::Check { .. } => {}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// On the UI thread
// ---------------------------------------------------------------------------

/// What the main window keeps of spellcheck.
pub struct Spell {
    /// `Spellcheck` in Settings.
    pub on: bool,
    /// The worker, once started.
    pub tx: Option<Sender<Job>>,
    /// Where the worker answers; set by the window.
    pub reply: Option<Replies>,
    /// The misspelled words in `s.edit.text`.
    pub misses: Vec<Miss>,
    /// The text's length when `misses` were last placed.
    pub misses_len: usize,
    /// Counts the texts sent to be checked; only the answer for the last one is taken (an older
    /// one may be another document's).
    pub version: i32,
    /// Suggestions by word, as they came.
    pub suggestions: HashMap<String, Vec<String>>,
    /// The word whose suggestions were asked for and have not come.
    pub suggesting: Option<String>,
    /// The start of the word being typed: a miss on it is not shown.
    pub typing: Option<usize>,
}

impl Default for Spell {
    fn default() -> Self {
        Spell { on: true, tx: None, reply: None, misses: Vec::new(), misses_len: 0, version: 0, suggestions: HashMap::new(), suggesting: None, typing: None }
    }
}

/// Whether the writing is checked now: Spellcheck on, and not the `vimrc`.
fn active(s: &State) -> bool {
    s.spell.on && !s.post.is_vimrc()
}

fn send(s: &mut State, job: Job) {
    if let Some(tx) = &s.spell.tx
        && tx.send(job).is_err()
    {
        s.spell.tx = None;
    }
}

/// Sends the text as it is now to be checked.
pub fn send_text(s: &mut State) {
    if !active(s) {
        return;
    }
    s.spell.version += 1;
    if s.spell.tx.is_none() {
        return;
    }
    let job = Job::Check { version: s.spell.version, text: s.edit.text.clone() };
    send(s, job);
}

/// Starts the worker when Spellcheck is on and the window can take its answers, and sends it
/// the text.
pub fn start(s: &mut State) {
    if !s.spell.on || s.spell.tx.is_some() {
        return;
    }
    let Some(reply) = s.spell.reply.clone() else { return };
    s.spell.tx = Some(spawn(s.look.config.clone(), reply));
    send_text(s);
}

/// Spellcheck turned off: the marks and the tip go, and the worker with its dictionary.
pub fn stop(s: &mut State) {
    s.spell.tx = None;
    s.spell.misses.clear();
    s.spell.suggestions.clear();
    s.spell.suggesting = None;
    s.spell.typing = None;
    if s.panels.last().is_some_and(|p| p.id == crate::inline::SPELL) {
        s.panels.clear();
    }
}

/// Another document is open: its words are checked afresh.
pub fn clear(s: &mut State) {
    s.spell.misses.clear();
    s.spell.misses_len = s.edit.text.len();
    s.spell.suggesting = None;
    s.spell.typing = None;
    send_text(s);
}

/// An answer from the worker, on the UI thread. Whether it changed what is drawn.
pub fn reply(s: &mut State, r: Reply) -> bool {
    match r {
        Reply::Checked { version, misses } => answered(s, version, misses),
        Reply::Suggested { word, list } => suggested(s, word, list),
    }
}

/// The misses of the text sent as `version`; dropped when another text was sent since.
pub fn answered(s: &mut State, version: i32, misses: Vec<Miss>) -> bool {
    if !active(s) || version != s.spell.version {
        return false;
    }
    let len = s.edit.text.len();
    s.spell.misses = misses.into_iter().filter(|m| m.start < m.end && m.end <= len).collect();
    s.spell.misses_len = len;
    s.spans = state::spans(s);
    crate::inline::changed(s);
    true
}

/// The suggestions for `word` came: kept, and the tip opens if the caret is on it.
pub fn suggested(s: &mut State, word: String, list: Vec<String>) -> bool {
    if !active(s) {
        return false;
    }
    if s.spell.suggesting.as_deref() == Some(word.as_str()) {
        s.spell.suggesting = None;
    }
    s.spell.suggestions.insert(word, list);
    crate::inline::changed(s);
    true
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\'' || c == '’'
}

/// The bytes of the word around `at` (empty between two separators).
fn word_at(text: &str, at: usize) -> (usize, usize) {
    let at = at.min(text.len());
    let a = text[..at].char_indices().rev().take_while(|&(_, c)| is_word_char(c)).last().map_or(at, |(i, _)| i);
    let b = text[at..].char_indices().find(|&(_, c)| !is_word_char(c)).map_or(text.len(), |(i, _)| at + i);
    (a, b)
}

/// The text changed: misses after the edit move with it, a miss it touched goes, and the text
/// goes to the worker. The word being typed is noted, so its miss shows only once it is done.
pub fn on_edit(s: &mut State) {
    let new_len = s.edit.text.len();
    let old_len = s.spell.misses_len;
    s.spell.misses_len = new_len;
    if !active(s) {
        return;
    }
    let (ra, rb) = s.last_range;
    let collapsed = ra == rb;
    let bounds = crate::problems::edit_bounds(s.last_range, old_len, s.edit.range(), new_len);
    let caret = s.edit.focus;
    s.spell.typing = match bounds {
        Some(_) if collapsed && s.edit.text[..caret].chars().next_back().is_some_and(is_word_char) => Some(word_at(&s.edit.text, caret).0),
        _ => None,
    };
    match bounds {
        Some((a, b_old, _)) => {
            let delta = new_len as isize - old_len as isize;
            let text = &s.edit.text;
            s.spell.misses.retain_mut(|m| {
                if m.end < a {
                    return true;
                }
                if m.start <= b_old {
                    return false;
                }
                let (ns, ne) = ((m.start as isize + delta) as usize, (m.end as isize + delta) as usize);
                if ne > text.len() || !text.is_char_boundary(ns) || !text.is_char_boundary(ne) {
                    return false;
                }
                (m.start, m.end) = (ns, ne);
                true
            });
        }
        None => s.spell.misses.clear(),
    }
    send_text(s);
}

/// The caret moved: off the word being typed, its miss may show.
pub fn moved(s: &mut State) -> bool {
    let Some(start) = s.spell.typing else { return false };
    if word_at(&s.edit.text, s.edit.focus).0 == start {
        return false;
    }
    s.spell.typing = None;
    true
}

/// Whether `m` shows: not on the word being typed.
fn visible(s: &State, m: &Miss) -> bool {
    let Some(start) = s.spell.typing else { return true };
    let (a, b) = word_at(&s.edit.text, s.edit.focus);
    !(a == start && m.start <= b && m.end >= a)
}

/// Appends the misses' underlines, in `color`, skipping any a problem underlines.
pub fn underline_spans(s: &State, color: Color, out: &mut Vec<Span>) {
    if !active(s) {
        return;
    }
    let text = &s.edit.text;
    for m in &s.spell.misses {
        if m.end > text.len() || !text.is_char_boundary(m.start) || !text.is_char_boundary(m.end) || !visible(s, m) {
            continue;
        }
        if s.problems.iter().any(|p| !p.suppressed && p.start < m.end && m.start < p.end) {
            continue;
        }
        out.push(Span::new(m.start, m.end).underline(color));
    }
}

/// The shown miss whose word holds the caret (at its start, inside it or at its end).
pub fn caret_miss(s: &State) -> Option<Miss> {
    if !active(s) {
        return None;
    }
    let caret = s.edit.focus;
    s.spell.misses.iter().copied().find(|m| m.start <= caret && caret <= m.end && m.end <= s.edit.text.len() && visible(s, m))
}

/// The miss under the caret and its suggestions, once they came. Asks for them (once) when
/// they have not.
pub fn at_caret(s: &mut State) -> Option<(Miss, Vec<String>)> {
    let m = caret_miss(s)?;
    let word = s.edit.text[m.start..m.end].to_string();
    if let Some(list) = s.spell.suggestions.get(&word) {
        return Some((m, list.clone()));
    }
    if s.spell.suggesting.as_deref() != Some(word.as_str()) && s.spell.tx.is_some() {
        s.spell.suggesting = Some(word.clone());
        send(s, Job::Suggest { word });
    }
    None
}

/// Puts suggestion `n` in place of the word under the caret, as one undo step, the caret after
/// it (on its last letter in Vim Normal). Whether it did.
pub fn apply(s: &mut State, n: usize) -> bool {
    let Some(m) = caret_miss(s) else { return false };
    let word = &s.edit.text[m.start..m.end];
    let Some(new) = s.spell.suggestions.get(word).and_then(|l| l.get(n)).cloned() else { return false };
    // The edit as a replaced selection, so the problems and the misses after it move with it.
    s.last_range = (m.start, m.end);
    s.edit.undo_group(|e| {
        e.set_selection(m.start, m.end);
        e.insert(&new);
        e.set_caret(m.start + new.len());
    });
    state::changed(s);
    if state::vim_command(s) {
        let at = crate::vim::clamp(&s.edit.text, s.edit.focus);
        s.edit.set_caret(at);
        state::moved(s);
    }
    true
}

/// `Add word` on the word under the caret: kept in `<config>/dictionary.txt`, its marks gone at
/// once, and the worker told. Whether it did.
pub fn add_word(s: &mut State) -> bool {
    let Some(m) = caret_miss(s) else { return false };
    let word = s.edit.text[m.start..m.end].to_string();
    if !addable(&word) {
        return false;
    }
    if let Some(cfg) = s.look.config.clone()
        && let Err(e) = save_user(&cfg, &word)
    {
        eprintln!("dictionary not kept: {e}");
    }
    let text = &s.edit.text;
    s.spell.misses.retain(|x| text[x.start..x.end] != word);
    // A nearby typo may now be suggested this word.
    s.spell.suggestions.clear();
    s.spell.suggesting = None;
    send(s, Job::AddWord(word));
    s.spans = state::spans(s);
    crate::inline::changed(s);
    true
}

// ---------------------------------------------------------------------------
// Synchronous, for tests and `--snap`
// ---------------------------------------------------------------------------

/// One speller shared by tests and `--snap`, which check on the UI thread.
static TEST: LazyLock<Mutex<Speller>> = LazyLock::new(|| Mutex::new(Speller::load(&[])));

/// Checks the text now, on this thread, as the worker's answer would.
pub fn check_now(s: &mut State) {
    if !active(s) {
        return;
    }
    s.spell.version += 1;
    let misses = check(&TEST.lock().unwrap_or_else(|e| e.into_inner()), &s.edit.text);
    answered(s, s.spell.version, misses);
}

/// Suggests for the miss under the caret now, on this thread.
pub fn suggest_now(s: &mut State) {
    let Some(m) = caret_miss(s) else { return };
    let word = s.edit.text[m.start..m.end].to_string();
    let list = TEST.lock().unwrap_or_else(|e| e.into_inner()).suggest(&word);
    suggested(s, word, list);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(w: &str) -> String {
        TEST.lock().unwrap().suggest(w).first().cloned().unwrap_or_default()
    }

    fn found(text: &str) -> Vec<&str> {
        words(text).into_iter().map(|r| &text[r]).collect()
    }

    fn misses(text: &str) -> Vec<&str> {
        check(&TEST.lock().unwrap(), text).into_iter().map(|m| &text[m.start..m.end]).collect()
    }

    #[test]
    fn the_right_word_is_suggested_first() {
        assert_eq!(first("recieve"), "receive");
        assert_eq!(first("Teh"), "The", "a capitalized typo is suggested for in lowercase first");
        assert_eq!(first("writting"), "writing", "the common word breaks the tie");
        assert_eq!(first("adress"), "address");
        let untill = TEST.lock().unwrap().suggest("untill");
        assert!(!untill.iter().any(|s| s.contains(' ')), "no split past the first: {untill:?}");
        assert!(untill.len() <= 3);
    }

    #[test]
    fn two_loads_suggest_in_the_same_order() {
        let mut other = Speller::load(&[]);
        for w in ["beggining", "wierd", "calender"] {
            assert_eq!(other.suggest(w), TEST.lock().unwrap().suggest(w), "{w}");
        }
    }

    #[test]
    fn a_curly_apostrophe_stays_curly_in_suggestions() {
        let list = TEST.lock().unwrap().suggest("doesn’tt");
        assert!(list.iter().any(|s| s.contains('’')) && list.iter().all(|s| !s.contains('\'')), "{list:?}");
    }

    #[test]
    fn us_uk_contractions_possessives_and_accents_are_words() {
        assert!(misses("color colour It's writer's writer’s doesn’t café naïve résumé Hugo Markdown").is_empty());
        assert_eq!(misses("A déjà moment."), ["déjà"]);
    }

    #[test]
    fn ranges_are_exact_in_utf8() {
        let text = "::: quote cite=\"Zoë 🙂\"\ncafé 🙂 recieve résumé\n:::\n";
        let got = misses(text);
        assert_eq!(got, ["recieve"]);
        let m = check(&TEST.lock().unwrap(), text)[0];
        assert_eq!(&text[m.start..m.end], "recieve");
    }

    #[test]
    fn skipped_lines_give_no_words_and_the_prose_after_them_does() {
        let text = "---\ntitle: Mispeled\n---\n::: theme wierd\n::: quote cite=Grandmaa\nInsyde.\n:::\n::: new: mapp\n::: quote : biger\n```\nfn mian() {}\n```\n~~~~\nnott\n~~~~\nAftr.";
        assert_eq!(found(text), ["Insyde", "Aftr"]);
    }

    #[test]
    fn code_links_tags_urls_and_names_are_not_words() {
        let text = "Use `cargo biuld` and ``a ` b`` then [the lnk](http://exampel.com/x) <span class=\"x\">inn</span> https://exampel.com mail me@exampel.com www.exampel.org";
        assert_eq!(found(text), ["Use", "and", "then", "the", "lnk", "inn", "mail"]);
        let text = "LSP API v4 300ms snake_case camelCase PascalCase file.rs e.g. well-known 'quoted' writers' _emph_ **bold** it's a";
        assert_eq!(found(text), ["well", "known", "quoted", "writers", "emph", "bold", "it's"]);
        assert_eq!(found("[id]: http://exampel.com/a"), ["id"]);
        assert_eq!(found("An `unclosed run"), ["An", "unclosed", "run"]);
        assert!(found("世界 λόγος").is_empty(), "not English");
    }

    #[test]
    fn the_writers_words_round_trip_and_are_no_longer_misses() {
        let dir = std::env::temp_dir().join(format!("rubric-spell-user-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        save_user(&dir, "Jev").unwrap();
        save_user(&dir, "Jev").unwrap();
        save_user(&dir, "Rubrik").unwrap();
        assert_eq!(load_user(&dir), ["Jev", "Rubrik"]);
        let sp = Speller::load(&load_user(&dir));
        assert!(check(&sp, "Jev and Rubrik").is_empty());
        assert!(!addable("a/b") && !addable("a b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_added_word_is_suggested_for_a_typo_of_it() {
        let mut sp = Speller::load(&[]);
        assert!(!sp.suggest("Jevv").contains(&"Jev".to_string()));
        sp.add("Jev");
        assert!(sp.suggest("Jevv").contains(&"Jev".to_string()));
    }

    #[test]
    fn the_worker_checks_only_the_last_text_and_suggests_at_once() {
        let mut pending = None;
        let now = take(&mut pending, [
            Job::Check { version: 2, text: "a".into() },
            Job::Suggest { word: "teh".into() },
            Job::Check { version: 3, text: "b".into() },
        ]);
        assert_eq!(now, [Job::Suggest { word: "teh".into() }]);
        assert_eq!(pending, Some((3, "b".to_string())));
    }

    #[test]
    fn the_worker_answers_through_its_channel_and_ends_with_its_sender() {
        let (out, got) = mpsc::channel();
        let out = Mutex::new(out);
        let tx = spawn_waiting(None, Arc::new(move |r| out.lock().unwrap().send(r).unwrap()), Duration::from_millis(5));
        tx.send(Job::Check { version: 1, text: "teh".into() }).unwrap();
        tx.send(Job::Check { version: 2, text: "Some recieve".into() }).unwrap();
        tx.send(Job::Suggest { word: "recieve".into() }).unwrap();
        let first = got.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(first, Reply::Suggested { ref word, .. } if word == "recieve"), "suggestions do not wait: {first:?}");
        assert_eq!(got.recv_timeout(Duration::from_secs(5)).unwrap(), Reply::Checked { version: 2, misses: vec![Miss { start: 5, end: 12 }] });
        drop(tx);
        assert!(got.recv_timeout(Duration::from_secs(5)).is_err(), "the thread ended");
    }

    fn state(text: &str, caret: usize) -> State {
        let mut s = State::open(PathBuf::from("/nonexistent/p.md"), text.to_string());
        s.edit.set_caret(caret);
        s.last_range = s.edit.range();
        s
    }

    fn typed(s: &mut State, t: &str) {
        s.last_range = s.edit.range();
        s.edit.insert(t);
        state::changed(s);
    }

    fn shown(s: &State) -> Vec<String> {
        let mut out = Vec::new();
        underline_spans(s, Color::BLACK, &mut out);
        out.iter().map(|sp| s.edit.text[sp.start as usize..sp.end as usize].to_string()).collect()
    }

    #[test]
    fn the_word_being_typed_shows_no_miss_until_a_separator_or_a_move() {
        let mut s = state("Some ", 5);
        typed(&mut s, "recie");
        check_now(&mut s);
        assert!(shown(&s).is_empty(), "mid-word");
        typed(&mut s, " ");
        check_now(&mut s);
        assert_eq!(shown(&s), ["recie"]);

        let mut s = state("Some ", 5);
        typed(&mut s, "recie");
        check_now(&mut s);
        s.edit.set_caret(0);
        state::moved(&mut s);
        assert_eq!(shown(&s), ["recie"], "the caret left the word");
    }

    #[test]
    fn misses_after_an_edit_move_with_it_and_one_it_touches_goes() {
        let mut s = state("Teh cat and recieve.", 0);
        check_now(&mut s);
        assert_eq!(s.spell.misses.len(), 2);
        typed(&mut s, "A ");
        assert_eq!(s.spell.misses.len(), 1, "the edit touched Teh");
        let m = s.spell.misses[0];
        assert_eq!(&s.edit.text[m.start..m.end], "recieve");
        let v = s.spell.version;
        answered(&mut s, v - 1, Vec::new());
        assert_eq!(s.spell.misses.len(), 1, "a stale answer is dropped");
    }

    #[test]
    fn moving_within_a_word_asks_for_its_suggestions_once() {
        let mut s = state("Some recieve here.", 0);
        check_now(&mut s);
        let (tx, rx) = mpsc::channel();
        s.spell.tx = Some(tx);
        for at in [6, 7, 8] {
            s.edit.set_caret(at);
            state::moved(&mut s);
        }
        let asked: Vec<Job> = rx.try_iter().filter(|j| matches!(j, Job::Suggest { .. })).collect();
        assert_eq!(asked, [Job::Suggest { word: "recieve".into() }]);
    }

    #[test]
    fn after_add_word_the_ui_forgets_its_suggestions() {
        let mut s = state("Jevv and Jevv.", 1);
        check_now(&mut s);
        suggest_now(&mut s);
        assert!(s.spell.suggestions.contains_key("Jevv"));
        assert!(add_word(&mut s));
        assert!(s.spell.misses.is_empty(), "both marks go at once");
        assert!(s.spell.suggestions.is_empty() && s.spell.suggesting.is_none());
    }
}

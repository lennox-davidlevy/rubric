//! A post's details: splitting front matter from the body, reading and rewriting the five
//! managed keys (`title`, `date`, `draft`, `tags`, `cover`) while leaving every other byte of
//! front matter untouched, shifting line numbers between the body and the whole file in one
//! place, and the Post panel (Ctrl+Shift+I or the quiet line under the title).

use std::io;
use std::path::Path;

use rune::{FileDialogOptions, Spring, Tx};
use serde_json::Value;

use crate::drawer::{current_year, format_date};
use crate::panel::{Item, Panel, Row, Taken};
use crate::state::{self, State};

/// The Post panel's id and width in points (picture 71).
pub const PANEL: &str = "post";
pub const WIDTH: f32 = 320.0;

/// Leave out: the parts the site has on, checked while this page shows them.
pub const LEAVE: &str = "post-leave";
const LEAVE_WIDTH: f32 = 228.0;

const MANAGED_KEYS: [&str; 5] = ["title", "date", "draft", "tags", "cover"];

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

const SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun",
    "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The five front-matter details the Post panel knows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub title: String,
    /// Raw date as written in front matter (ISO `YYYY-MM-DD`, or unparsed text as typed).
    pub date: Option<String>,
    pub draft: bool,
    pub tags: Vec<String>,
    pub cover: Option<String>,
}

/// Readable YAML front matter kept apart from the body, or a post with no front matter yet
/// (`present == false`). Every untouched line keeps its exact bytes and line ending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontMatter {
    pub present: bool,
    /// Opening delimiter line including its newline (e.g. `"---\n"` or `"---\r\n"`).
    pub open: String,
    /// Raw front-matter lines inside the fences, each including its original line ending.
    pub lines: Vec<String>,
    /// Closing delimiter without its trailing newline (e.g. `"---"` or `"..."`).
    pub close: String,
    /// Exact line-ending / blank-line separator between `close` and the body (e.g. `"\n\n"`).
    pub after: String,
    /// Default line ending for newly inserted lines (`"\n"` or `"\r\n"`).
    pub eol: String,
    pub details: Details,
}

impl Default for FrontMatter {
    fn default() -> Self {
        FrontMatter {
            present: false,
            open: "---\n".into(),
            lines: Vec::new(),
            close: "---".into(),
            after: "\n\n".into(),
            eol: "\n".into(),
            details: Details::default(),
        }
    }
}

/// How the app holds a file: either front matter separated from the body (`Managed`), or the
/// entire file left in the writing field (`Raw`) when front matter cannot be parsed or uses a
/// multi-line form the app does not write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Post {
    Managed(FrontMatter),
    Raw,
    /// One block of `rubric.md`, opened from Layout: only its inside is written.
    Block(Block),
    /// `rubric.md` whole, opened from Layout: no title or date, every byte in the writing.
    Rubric,
    /// The app's `<config>/vimrc`: plain text, never the site server's.
    Vimrc,
}

/// A block of `rubric.md` held in the writing pane: what comes before its inside (its opening
/// line with it) and after it (its closing line on), kept byte for byte. The inside is the
/// lines between, without the line ending before the closing line, which `join` puts back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// The part's name on the opening line (`banner`).
    pub part: String,
    /// What the title row shows (`Banner`).
    pub label: String,
    pub before: String,
    pub after: String,
    pub eol: String,
}

impl Block {
    fn tail<'a>(&'a self, body: &str) -> &'a str {
        if body.is_empty() { "" } else { &self.eol }
    }

    pub fn join(&self, body: &str) -> String {
        let tail = self.tail(body);
        let mut out = String::with_capacity(self.before.len() + body.len() + tail.len() + self.after.len());
        out.push_str(&self.before);
        out.push_str(body);
        out.push_str(tail);
        out.push_str(&self.after);
        out
    }

    fn matches_full(&self, body: &str, full: &str) -> bool {
        let tail = self.tail(body);
        full.len() == self.before.len() + body.len() + tail.len() + self.after.len()
            && full.starts_with(&self.before)
            && full.ends_with(&self.after)
            && full[self.before.len()..].starts_with(body)
            && full[self.before.len() + body.len()..].starts_with(tail)
    }
}

/// The 0-based lines of `part`'s first block in `rubric.md`'s `text`: its opening line and its
/// closing `:::`. A block inside it is passed over whole; a fenced code block is no block.
pub fn find_block(text: &str, part: &str) -> Option<(u32, u32)> {
    let colons = |l: &str| l.trim_start().bytes().take_while(|&b| b == b':').count();
    let mut open: Option<(u32, usize)> = None;
    let mut fence = false;
    for (i, raw) in text.split('\n').enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || colons(line) < 3 {
            continue;
        }
        let words = t.trim_start_matches(':').trim();
        match &mut open {
            None => {
                if words.split_whitespace().next() == Some(part) {
                    open = Some((i as u32, 0));
                }
            }
            Some((at, depth)) => {
                if words.is_empty() {
                    if *depth == 0 {
                        return Some((*at, i as u32));
                    }
                    *depth -= 1;
                } else {
                    *depth += 1;
                }
            }
        }
    }
    None
}

/// `text` held as `part`'s block between lines `line` (its opening) and `close`, and the block's
/// inside; `None` when the lines are not in the text.
pub fn split_block(text: &str, part: &str, label: &str, line: u32, close: u32) -> Option<(Block, String)> {
    if close <= line {
        return None;
    }
    // Where each line starts.
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let (line, close) = (line as usize, close as usize);
    if close >= starts.len() || starts[close] > text.len() {
        return None;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let from = starts[line + 1];
    let to = starts[close];
    let inside = &text[from..to];
    let body = inside.strip_suffix("\r\n").or_else(|| inside.strip_suffix('\n')).unwrap_or(inside);
    let block = Block {
        part: part.to_string(),
        label: label.to_string(),
        before: text[..from].to_string(),
        after: text[to..].to_string(),
        eol: eol.to_string(),
    };
    Some((block, body.to_string()))
}

impl Post {
    pub fn is_managed(&self) -> bool {
        matches!(self, Post::Managed(_))
    }

    pub fn details(&self) -> Option<&Details> {
        match self {
            Post::Managed(fm) => Some(&fm.details),
            Post::Raw | Post::Block(_) | Post::Rubric | Post::Vimrc => None,
        }
    }

    pub fn front_matter(&self) -> Option<&FrontMatter> {
        match self {
            Post::Managed(fm) => Some(fm),
            Post::Raw | Post::Block(_) | Post::Rubric | Post::Vimrc => None,
        }
    }

    pub fn front_matter_mut(&mut self) -> Option<&mut FrontMatter> {
        match self {
            Post::Managed(fm) => Some(fm),
            Post::Raw | Post::Block(_) | Post::Rubric | Post::Vimrc => None,
        }
    }

    pub fn is_vimrc(&self) -> bool {
        matches!(self, Post::Vimrc)
    }

    /// Whether `rubric.md` is held from Layout: a block of it, or the whole file.
    pub fn from_layout(&self) -> bool {
        matches!(self, Post::Block(_) | Post::Rubric)
    }

    /// The block of `rubric.md` held, when one is.
    pub fn block(&self) -> Option<&Block> {
        match self {
            Post::Block(b) => Some(b),
            _ => None,
        }
    }

    /// Number of lines preceding line 0 of the body in the whole file.
    pub fn line_offset(&self, body: &str) -> u32 {
        match self {
            Post::Raw | Post::Rubric | Post::Vimrc => 0,
            Post::Managed(fm) => fm.line_offset(body),
            Post::Block(b) => count_lf(&b.before),
        }
    }

    /// Joins the front matter (if present) and `body` back into the full file text.
    pub fn join(&self, body: &str) -> String {
        match self {
            Post::Raw | Post::Rubric | Post::Vimrc => body.to_string(),
            Post::Managed(fm) => fm.join(body),
            Post::Block(b) => b.join(body),
        }
    }

    /// Zero-allocation check whether `self.join(body) == full`.
    pub fn matches_full(&self, body: &str, full: &str) -> bool {
        match self {
            Post::Raw | Post::Rubric | Post::Vimrc => body == full,
            Post::Managed(fm) => fm.matches_full(body, full),
            Post::Block(b) => b.matches_full(body, full),
        }
    }

    /// `text` split as this one is held: a block of `rubric.md` stays that block, found again by
    /// its part's name (the whole file when it is gone); anything else as `split` reads it.
    pub fn resplit(&self, text: &str) -> (Post, String) {
        if matches!(self, Post::Rubric | Post::Vimrc) {
            return (self.clone(), text.to_string());
        }
        if let Post::Block(b) = self {
            return match find_block(text, &b.part).and_then(|(l, c)| split_block(text, &b.part, &b.label, l, c)) {
                Some((nb, body)) => (Post::Block(nb), body),
                None => (Post::Raw, text.to_string()),
            };
        }
        split(text)
    }
}

impl FrontMatter {
    fn effective_after<'a>(&'a self, body: &str) -> &'a str {
        if !self.after.is_empty() || body.is_empty() {
            &self.after
        } else if self.eol == "\r\n" {
            "\r\n\r\n"
        } else {
            "\n\n"
        }
    }

    /// Number of `\n` lines in the front-matter prefix before `body` line 0.
    pub fn line_offset(&self, body: &str) -> u32 {
        if !self.present {
            return 0;
        }
        let after = self.effective_after(body);
        let mut n = count_lf(&self.open);
        for l in &self.lines {
            n += count_lf(l);
        }
        n += count_lf(&self.close) + count_lf(after);
        n
    }

    pub fn join(&self, body: &str) -> String {
        if !self.present {
            return body.to_string();
        }
        let after = self.effective_after(body);
        let cap = self.open.len()
            + self.lines.iter().map(String::len).sum::<usize>()
            + self.close.len()
            + after.len()
            + body.len();
        let mut out = String::with_capacity(cap);
        out.push_str(&self.open);
        for l in &self.lines {
            out.push_str(l);
        }
        out.push_str(&self.close);
        out.push_str(after);
        out.push_str(body);
        out
    }

    /// Zero-allocation equality check against `full` (used by `state::clean` on every frame).
    pub fn matches_full(&self, body: &str, full: &str) -> bool {
        if !self.present {
            return body == full;
        }
        let after = self.effective_after(body);
        let prefix_len = self.open.len()
            + self.lines.iter().map(String::len).sum::<usize>()
            + self.close.len()
            + after.len();
        if full.len() != prefix_len + body.len() {
            return false;
        }
        if !full.ends_with(body) {
            return false;
        }
        let mut rest = &full[..prefix_len];
        for piece in std::iter::once(self.open.as_str())
            .chain(self.lines.iter().map(String::as_str))
            .chain([self.close.as_str(), after])
        {
            match rest.strip_prefix(piece) {
                Some(next) => rest = next,
                None => return false,
            }
        }
        rest.is_empty()
    }

    fn ensure_present(&mut self) {
        if !self.present {
            self.present = true;
            self.open = format!("---{}", self.eol);
            self.close = "---".into();
            self.after = format!("{}{}", self.eol, self.eol);
        }
    }

    fn find_key(&self, key: &str) -> Option<usize> {
        self.lines.iter().position(|l| line_key(l) == Some(key))
    }

    fn set_or_insert_line(&mut self, key: &str, value_line: String) {
        self.ensure_present();
        if let Some(i) = self.find_key(key) {
            let eol = line_eol(&self.lines[i], &self.eol);
            self.lines[i] = format!("{value_line}{eol}");
        } else {
            self.lines.push(format!("{value_line}{}", self.eol));
        }
    }

    fn remove_key(&mut self, key: &str) {
        if let Some(i) = self.find_key(key) {
            self.lines.remove(i);
        }
    }

    /// Takes out a top-level key with the lines that belong to it (an indented block or a `- `
    /// list under it). Returns whether anything was taken out.
    pub fn drop_key_block(&mut self, key: &str) -> bool {
        let Some(i) = self.find_key(key) else { return false };
        let mut end = i + 1;
        while end < self.lines.len() {
            let line = strip_eol(&self.lines[end]);
            if line.starts_with([' ', '\t']) || line.starts_with("- ") || line == "-" {
                end += 1;
            } else {
                break;
            }
        }
        self.lines.drain(i..end);
        true
    }

    /// Rewrites `title` in place (or adds `title:` if absent), keeping double quotes when the
    /// existing line was double-quoted or when YAML requires them. Returns whether anything changed.
    pub fn set_title(&mut self, raw: &str) -> bool {
        let clean = sanitize_single_line(raw);
        if self.present && self.details.title == clean && self.find_key("title").is_some() {
            return false;
        }
        let was_double_quoted = self.find_key("title")
            .and_then(|i| line_value(&self.lines[i]))
            .is_some_and(|v| v.trim().starts_with('"'));
        let formatted = if clean.is_empty() {
            "\"\"".to_string()
        } else if was_double_quoted || needs_yaml_quotes(&clean) {
            quote_yaml_double(&clean)
        } else {
            clean.clone()
        };
        self.details.title = clean;
        self.set_or_insert_line("title", format!("title: {formatted}"));
        true
    }

    /// Sets `date`: parses ISO (`2026-06-12`) or human (`12 June 2026` / `June 12, 2026`) into
    /// canonical `YYYY-MM-DD`; keeps unparseable text as written; removes `date:` when empty.
    pub fn set_date(&mut self, raw: &str) -> bool {
        let trimmed = sanitize_single_line(raw).trim().to_string();
        if trimmed.is_empty() {
            let had = self.details.date.take().is_some() || self.find_key("date").is_some();
            if had {
                self.remove_key("date");
            }
            return had;
        }
        // Only a date that can be read is written: Hugo refuses a page whose date it cannot read.
        let Some(day) = parse_date(&trimmed) else { return false };
        // The same day as the date there: its line (and any time of day on it) is kept.
        if self.present
            && self.find_key("date").is_some()
            && self.details.date.as_deref().and_then(parse_date).as_deref() == Some(day.as_str())
        {
            return false;
        }
        self.details.date = Some(day.clone());
        self.set_or_insert_line("date", format!("date: {day}"));
        true
    }

    /// Sets `draft`: writes `draft: true` when ticked, removes the `draft:` line when unticked.
    pub fn set_draft(&mut self, on: bool) -> bool {
        if !on {
            let had = self.details.draft || self.find_key("draft").is_some();
            self.details.draft = false;
            if had {
                self.remove_key("draft");
            }
            return had;
        }
        if self.present && self.details.draft && self.find_key("draft").is_some() {
            return false;
        }
        self.details.draft = true;
        self.set_or_insert_line("draft", "draft: true".into());
        true
    }

    /// Sets `tags` from a comma-separated string, written as `tags: [a, b]`; removes `tags:` when empty.
    pub fn set_tags_str(&mut self, raw: &str) -> bool {
        let tags: Vec<String> = sanitize_single_line(raw)
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.set_tags(tags)
    }

    pub fn set_tags(&mut self, tags: Vec<String>) -> bool {
        if tags.is_empty() {
            let had = !self.details.tags.is_empty() || self.find_key("tags").is_some();
            self.details.tags.clear();
            if had {
                self.remove_key("tags");
            }
            return had;
        }
        if self.present && self.details.tags == tags && self.find_key("tags").is_some() {
            return false;
        }
        let items: Vec<String> = tags.iter().map(|t| format_flow_item(t)).collect();
        self.details.tags = tags;
        self.set_or_insert_line("tags", format!("tags: [{}]", items.join(", ")));
        true
    }

    /// The frame parts this page leaves out: `hide: [comments, sidebar]`, or a `- ` list under
    /// `hide:`.
    pub fn hide(&self) -> Vec<String> {
        let Some(i) = self.find_key("hide") else { return Vec::new() };
        let first = line_value(&self.lines[i]).map(|v| strip_inline_comment(v).trim()).unwrap_or_default();
        if !first.is_empty() {
            return parse_flow_list(first).unwrap_or_else(|| parse_scalar(first).into_iter().filter(|v| !v.is_empty()).collect());
        }
        self.lines[i + 1..].iter()
            .map(|l| strip_eol(l))
            .take_while(|l| l.starts_with([' ', '\t']) || l.starts_with('-'))
            .filter_map(|l| l.trim().strip_prefix('-').map(|v| v.trim().to_string()))
            .filter_map(|v| parse_scalar(&v))
            .filter(|v| !v.is_empty())
            .collect()
    }

    /// Writes what this page leaves out as `hide: [a, b]` where `hide:` was (at the end when it
    /// was not there); takes `hide:` out when nothing is. Returns whether anything changed.
    pub fn set_hide(&mut self, names: Vec<String>) -> bool {
        if self.hide() == names && (self.find_key("hide").is_some() || names.is_empty()) {
            return false;
        }
        let at = self.find_key("hide");
        if at.is_some() {
            self.drop_key_block("hide");
        }
        if names.is_empty() {
            return at.is_some();
        }
        self.ensure_present();
        let items: Vec<String> = names.iter().map(|t| format_flow_item(t)).collect();
        let line = format!("hide: [{}]{}", items.join(", "), self.eol);
        match at {
            Some(i) => self.lines.insert(i.min(self.lines.len()), line),
            None => self.lines.push(line),
        }
        true
    }

    /// Sets `cover` path; removes `cover:` when empty.
    pub fn set_cover(&mut self, raw: &str) -> bool {
        let clean = sanitize_single_line(raw).trim().to_string();
        if clean.is_empty() {
            let had = self.details.cover.take().is_some() || self.find_key("cover").is_some();
            if had {
                self.remove_key("cover");
            }
            return had;
        }
        if self.present && self.details.cover.as_deref() == Some(clean.as_str()) && self.find_key("cover").is_some() {
            return false;
        }
        let formatted = if needs_yaml_quotes(&clean) { quote_yaml_double(&clean) } else { clean.clone() };
        self.details.cover = Some(clean);
        self.set_or_insert_line("cover", format!("cover: {formatted}"));
        true
    }
}

/// Splits a file's text into `(Post, body)`.
///
/// - No front matter: `Post::Managed` with `present = false` and `body = text`.
/// - Readable YAML front matter (`---` ... `---` or `...`): `Post::Managed` with `present = true`
///   and `body` starting after the closing delimiter and at most one blank line.
/// - Unreadable front matter (unclosed `---`, TOML `+++`, invalid YAML syntax, duplicate managed
///   keys, or any of the five managed keys written in a form the app does not write such as a
///   multi-line list or block scalar): `Post::Raw` with `body = text`.
pub fn split(text: &str) -> (Post, String) {
    // A byte order mark hides the opening `---`: never guess, open the file as it is.
    if text.starts_with('\u{FEFF}') {
        return (Post::Raw, text.to_string());
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let first_end = text.find('\n').map_or(text.len(), |i| i + 1);
    let first_line = &text[..first_end];
    let first_trimmed = strip_eol(first_line);

    if first_trimmed == "+++" {
        return (Post::Raw, text.to_string());
    }
    if first_trimmed != "---" {
        let fm = FrontMatter { eol: eol.into(), ..FrontMatter::default() };
        return (Post::Managed(fm), text.to_string());
    }

    // Must have a newline after the opening `---` to enclose anything.
    if !first_line.ends_with('\n') {
        return (Post::Raw, text.to_string());
    }

    let mut pos = first_end;
    let mut raw_lines = Vec::new();
    let mut close: Option<(String, usize)> = None;

    while pos < text.len() {
        let next = text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1);
        let slice = &text[pos..next];
        let trimmed = strip_eol(slice);
        if trimmed == "---" || trimmed == "..." {
            // `close` holds the delimiter bytes without trailing line ending.
            close = Some((trimmed.to_string(), pos + trimmed.len()));
            break;
        }
        raw_lines.push(slice.to_string());
        pos = next;
    }

    let Some((close_delim, after_start)) = close else {
        return (Post::Raw, text.to_string());
    };

    let Some(details) = parse_front_matter(&raw_lines) else {
        return (Post::Raw, text.to_string());
    };

    // Consume the closing delimiter's newline, plus at most one blank line (`\n` or `\r\n`).
    let mut body_start = after_start;
    if text[body_start..].starts_with("\r\n") {
        body_start += 2;
    } else if text[body_start..].starts_with('\n') {
        body_start += 1;
    }
    if text[body_start..].starts_with("\r\n") {
        body_start += 2;
    } else if text[body_start..].starts_with('\n') {
        body_start += 1;
    }

    let fm = FrontMatter {
        present: true,
        open: first_line.to_string(),
        lines: raw_lines,
        close: close_delim,
        after: text[after_start..body_start].to_string(),
        eol: eol.into(),
        details,
    };
    (Post::Managed(fm), text[body_start..].to_string())
}

/// Parses and validates the front-matter lines. Returns `None` if the YAML does not parse or if
/// any managed key (`title`, `date`, `draft`, `tags`, `cover`) uses a form the app does not write.
fn parse_front_matter(lines: &[String]) -> Option<Details> {
    let mut details = Details::default();
    let mut seen_managed = [false; 5];
    let mut current_key: Option<&str> = None;
    let mut current_is_managed = false;

    for raw in lines {
        let line = strip_eol(raw);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            // Indented continuation line: forbidden before any key or under a managed key.
            if current_key.is_none() || current_is_managed {
                return None;
            }
            continue;
        }
        // Top-level mapping entry: `<key>:` followed by end-of-line or whitespace.
        let colon = line.find(':')?;
        let key = &line[..colon];
        if key.is_empty() || !is_yaml_key(key) {
            return None;
        }
        let after_colon = &line[colon + 1..];
        if !after_colon.is_empty() && !after_colon.starts_with([' ', '\t']) {
            return None;
        }
        let val = after_colon.trim();
        current_key = Some(key);

        if let Some(idx) = MANAGED_KEYS.iter().position(|&k| k == key) {
            if seen_managed[idx] {
                return None;
            }
            seen_managed[idx] = true;
            current_is_managed = true;
            match key {
                "title" => {
                    details.title = parse_scalar(val)?;
                }
                "date" => {
                    let s = parse_scalar(val)?;
                    if !s.is_empty() {
                        details.date = Some(s);
                    }
                }
                "draft" => {
                    details.draft = parse_bool(val)?;
                }
                "tags" => {
                    details.tags = parse_flow_list(val)?;
                }
                "cover" => {
                    let s = parse_scalar(val)?;
                    if !s.is_empty() {
                        details.cover = Some(s);
                    }
                }
                _ => unreachable!(),
            }
        } else {
            current_is_managed = false;
            // Basic sanity check on unmanaged single-line quotes so broken YAML isn't missed.
            if !val.is_empty() && !unmanaged_value_plausible(val) {
                return None;
            }
        }
    }

    Some(details)
}

fn is_yaml_key(key: &str) -> bool {
    key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn unmanaged_value_plausible(val: &str) -> bool {
    if val.starts_with('"') {
        return parse_double_quoted(val).is_some();
    }
    if val.starts_with('\'') {
        return parse_single_quoted(val).is_some();
    }
    if val.starts_with('[') && !val.contains(']') {
        return false;
    }
    if val.starts_with('{') && !val.contains('}') {
        return false;
    }
    true
}

fn parse_scalar(val: &str) -> Option<String> {
    if val.is_empty() || val.starts_with('#') {
        return Some(String::new());
    }
    if val.starts_with('"') {
        return parse_double_quoted(val);
    }
    if val.starts_with('\'') {
        return parse_single_quoted(val);
    }
    // Reject block scalars (`|`, `>`, `|-`, `>-`, etc.) and flow collections (`[`, `{`).
    if matches!(val.as_bytes()[0], b'|' | b'>' | b'[' | b'{' | b'&' | b'*' | b'!') {
        return None;
    }
    let clean = strip_inline_comment(val).trim();
    Some(clean.to_string())
}

fn parse_double_quoted(val: &str) -> Option<String> {
    let bytes = val.as_bytes();
    if bytes.first() != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = val[1..].char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '"' {
            let rest = val[1 + i + 1..].trim();
            if !rest.is_empty() && !rest.starts_with('#') {
                return None;
            }
            return Some(out);
        }
        if c == '\\' {
            match chars.next().map(|(_, ch)| ch)? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => return None, // multi-line escaped newline not allowed in single-line fields
                't' => out.push('\t'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    None
}

fn parse_single_quoted(val: &str) -> Option<String> {
    if !val.starts_with('\'') {
        return None;
    }
    let mut out = String::new();
    let mut chars = val[1..].char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\'' {
            if chars.peek().is_some_and(|&(_, next)| next == '\'') {
                chars.next();
                out.push('\'');
                continue;
            }
            let rest = val[1 + i + 1..].trim();
            if !rest.is_empty() && !rest.starts_with('#') {
                return None;
            }
            return Some(out);
        }
        out.push(c);
    }
    None
}

fn parse_bool(val: &str) -> Option<bool> {
    match strip_inline_comment(val).trim() {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    }
}

fn parse_flow_list(val: &str) -> Option<Vec<String>> {
    if !val.starts_with('[') {
        return None;
    }
    // Find closing `]` outside quotes.
    let mut close_idx = None;
    let mut in_dq = false;
    let mut in_sq = false;
    let mut escaped = false;
    for (i, c) in val.char_indices().skip(1) {
        if in_dq {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_dq = false;
            }
        } else if in_sq {
            if c == '\'' {
                in_sq = false;
            }
        } else {
            match c {
                '"' => in_dq = true,
                '\'' => in_sq = true,
                '[' | '{' => return None,
                ']' => {
                    close_idx = Some(i);
                    break;
                }
                _ => {}
            }
        }
    }
    let close = close_idx?;
    let tail = val[close + 1..].trim();
    if !tail.is_empty() && !tail.starts_with('#') {
        return None;
    }
    let inner = val[1..close].trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    // Split on commas outside quotes.
    let mut items = Vec::new();
    let mut start = 0;
    let mut in_dq = false;
    let mut in_sq = false;
    let mut escaped = false;
    for (i, c) in inner.char_indices() {
        if in_dq {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_dq = false;
            }
        } else if in_sq {
            if c == '\'' {
                in_sq = false;
            }
        } else {
            match c {
                '"' => in_dq = true,
                '\'' => in_sq = true,
                ',' => {
                    let part = inner[start..i].trim();
                    if !part.is_empty() {
                        items.push(parse_scalar(part)?);
                    }
                    start = i + 1;
                }
                _ => {}
            }
        }
    }
    if in_dq || in_sq {
        return None;
    }
    let last = inner[start..].trim();
    if !last.is_empty() {
        items.push(parse_scalar(last)?);
    }
    Some(items)
}

fn strip_inline_comment(val: &str) -> &str {
    let bytes = val.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'#' && (i == 0 || bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            return &val[..i];
        }
    }
    val
}

fn line_key(raw: &str) -> Option<&str> {
    let line = strip_eol(raw);
    if line.starts_with([' ', '\t', '#']) || line.is_empty() {
        return None;
    }
    let colon = line.find(':')?;
    let key = &line[..colon];
    if !key.is_empty() && is_yaml_key(key) { Some(key) } else { None }
}

fn line_value(raw: &str) -> Option<&str> {
    let line = strip_eol(raw);
    let colon = line.find(':')?;
    Some(&line[colon + 1..])
}

fn line_eol<'a>(raw: &str, default: &'a str) -> &'a str {
    if raw.ends_with("\r\n") {
        "\r\n"
    } else if raw.ends_with('\n') {
        "\n"
    } else {
        default
    }
}

fn strip_eol(s: &str) -> &str {
    s.strip_suffix("\r\n").or_else(|| s.strip_suffix('\n')).unwrap_or(s)
}

fn count_lf(s: &str) -> u32 {
    s.bytes().filter(|&b| b == b'\n').count() as u32
}

/// Removes any `\r` or `\n` from single-line inputs (like the title field), replacing line-break
/// runs with a single space.
pub fn sanitize_single_line(s: &str) -> String {
    if !s.contains(['\n', '\r']) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut in_break = false;
    for ch in s.chars() {
        if ch == '\n' || ch == '\r' {
            if !in_break {
                out.push(' ');
                in_break = true;
            }
        } else {
            in_break = false;
            out.push(ch);
        }
    }
    out
}

fn needs_yaml_quotes(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    if s.starts_with([' ', '\t']) || s.ends_with([' ', '\t']) {
        return true;
    }
    if matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off"
    ) {
        return true;
    }
    let first = s.as_bytes()[0];
    if matches!(first, b'-' | b'?' | b':' | b',' | b'[' | b']' | b'{' | b'}' | b'#' | b'&' | b'*' | b'!' | b'|' | b'>' | b'\'' | b'"' | b'%' | b'@' | b'`') {
        return true;
    }
    s.contains(": ") || s.contains(" #") || s.ends_with(':') || s.contains(['"', '\'', '\n', '\r', '\t'])
}

fn format_flow_item(s: &str) -> String {
    if needs_yaml_quotes(s) || s.contains([',', '[', ']', '{', '}']) {
        quote_yaml_double(s)
    } else {
        s.to_string()
    }
}

fn quote_yaml_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' | '\r' => out.push(' '),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Reads a date as a writer types it into canonical `YYYY-MM-DD`: ISO (with a time after it or
/// not), numbers split by `/`, `.`, `-` or spaces, a month's name or short name with or without a
/// comma or year, `today`, `tomorrow`, `yesterday`. A two-digit year is 20xx; no year is this
/// year. Day and month numbers that read both ways follow the system's order. `None` when it
/// cannot be read or is no day of the calendar.
pub fn parse_date(raw: &str) -> Option<String> {
    read_date(raw, crate::calendar::month_first(), today)
}

fn today() -> (i32, u32, u32) {
    let iso = crate::posts::today_iso();
    let mut p = iso.split('-').map(|n| n.parse::<u32>().unwrap_or(1));
    (p.next().unwrap_or(1970) as i32, p.next().unwrap_or(1), p.next().unwrap_or(1))
}

/// [`parse_date`] with the order of day and month numbers (`month_first`) and today given.
pub fn read_date(raw: &str, month_first: bool, today: impl Fn() -> (i32, u32, u32)) -> Option<String> {
    let s = raw.trim().to_ascii_lowercase();
    let ymd = |y: i32, m: u32, d: u32| valid_date(y, m, d).then(|| format!("{y:04}-{m:02}-{d:02}"));
    let shift = |n: i64| {
        let (y, m, d) = today();
        let (y, m, d) = crate::posts::date_from_unix_days(crate::calendar::days_from_civil(y, m, d) + n);
        ymd(y, m, d)
    };
    match s.as_str() {
        "" => return None,
        "today" => return shift(0),
        "tomorrow" => return shift(1),
        "yesterday" => return shift(-1),
        _ => {}
    }
    // ISO with a time after it: `2026-06-12T08:30:00Z`, `2026-06-12 08:30`.
    let b = s.as_bytes();
    let s = match s.find(['t', ' ']) {
        Some(at) if b.len() > 5 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'-' => &s[..at],
        _ => s.as_str(),
    };

    // Numbers (with their digit count) and at most one month's name.
    let mut nums: Vec<(u32, usize)> = Vec::new();
    let mut month: Option<u32> = None;
    for t in s.split(|c: char| c.is_whitespace() || matches!(c, ',' | '/' | '.' | '-')).filter(|t| !t.is_empty()) {
        if t.bytes().all(|c| c.is_ascii_digit()) {
            nums.push((t.parse().ok()?, t.len()));
        } else if let Some(day) = t.strip_suffix("st").or_else(|| t.strip_suffix("nd")).or_else(|| t.strip_suffix("rd")).or_else(|| t.strip_suffix("th"))
            .filter(|d| !d.is_empty() && d.len() <= 2 && d.bytes().all(|c| c.is_ascii_digit()))
        {
            nums.push((day.parse().ok()?, day.len()));
        } else if month.is_none() && let Some(m) = parse_month(t) {
            month = Some(m);
        } else if t == "of" || WEEKDAYS.iter().any(|w| w.starts_with(t) && t.len() >= 3) {
            // `20th of June`, `Saturday, June 20`: read past.
        } else {
            return None;
        }
    }
    let year = |(n, len): (u32, usize)| match len {
        4 => Some(n as i32),
        2 => Some(2000 + n as i32),
        _ => None,
    };
    let day_len = |len: usize| (1..=2).contains(&len);

    if let Some(m) = month {
        return match nums[..] {
            [(d, l)] if day_len(l) => ymd(today().0, m, d),
            // The four-digit one is the year; else the year comes last.
            [a, (d, l)] if a.1 == 4 && day_len(l) => ymd(year(a)?, m, d),
            [(d, l), y] if day_len(l) => ymd(year(y)?, m, d),
            _ => None,
        };
    }
    let (a, b, y) = match nums[..] {
        [y, (m, ml), (d, dl)] if y.1 == 4 => return if day_len(ml) && day_len(dl) { ymd(year(y)?, m, d) } else { None },
        [a, b, y] => (a, b, year(y)?),
        [a, b] => (a, b, today().0),
        _ => return None,
    };
    if !day_len(a.1) || !day_len(b.1) {
        return None;
    }
    let (md, dm) = (ymd(y, a.0, b.0), ymd(y, b.0, a.0));
    match (md, dm) {
        (Some(x), Some(z)) => Some(if month_first { x } else { z }),
        (x, z) => x.or(z),
    }
}

const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn parse_month(word: &str) -> Option<u32> {
    MONTHS.iter().position(|m| m.eq_ignore_ascii_case(word))
        .or_else(|| SHORT_MONTHS.iter().position(|m| m.eq_ignore_ascii_case(word)))
        .map(|i| i as u32 + 1)
        .or_else(|| word.eq_ignore_ascii_case("sept").then_some(9))
}

fn valid_date(year: i32, month: u32, day: u32) -> bool {
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap { 29 } else { 28 },
        _ => return false,
    };
    day <= max_day
}

/// Formats a stored date for the Post panel's Date field: `12 June 2026` when parseable,
/// otherwise the raw string as written.
pub fn panel_date(raw: &str) -> String {
    if let Some(iso) = parse_date(raw) {
        let mut parts = iso.split('-');
        if let (Some(y), Some(m), Some(d)) = (
            parts.next().and_then(|s| s.parse::<i32>().ok()),
            parts.next().and_then(|s| s.parse::<usize>().ok()),
            parts.next().and_then(|s| s.parse::<u32>().ok()),
        ) && (1..=12).contains(&m)
        {
            return format!("{d} {} {y}", MONTHS[m - 1]);
        }
    }
    raw.to_string()
}

/// Formats the quiet line under the title: only what the post has, joined by ` · `.
/// Date (`12 June`, with year when not `this_year`, or raw text if unparseable), `Draft`,
/// comma-separated tags, and cover filename.
pub fn quiet_line(details: &Details, this_year: i32) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(raw_date) = details.date.as_deref().filter(|d| !d.trim().is_empty()) {
        let shown = parse_date(raw_date)
            .and_then(|iso| format_date(&iso, this_year))
            .unwrap_or_else(|| raw_date.trim().to_string());
        parts.push(shown);
    }
    if details.draft {
        parts.push("Draft".into());
    }
    if !details.tags.is_empty() {
        parts.push(details.tags.join(", "));
    }
    if let Some(cover) = details.cover.as_deref().filter(|c| !c.trim().is_empty()) {
        let name = cover.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(cover);
        parts.push(name.to_string());
    }
    parts.join(" · ")
}

// ---------------------------------------------------------------------------
// The line shift, in one place: body line <-> file line.
// ---------------------------------------------------------------------------

/// Shifts a 0-based body line to its 0-based line in the whole file sent to the server.
pub fn to_file_line(shift: u32, body_line: u32) -> u32 {
    body_line.saturating_add(shift)
}

/// Shifts a 0-based file line from the server back to its 0-based body line; returns `None` if
/// the line lies inside the front matter (dropped).
pub fn to_body_line(shift: u32, file_line: u32) -> Option<u32> {
    file_line.checked_sub(shift)
}

/// Shifts outgoing LSP request/notification params from body lines to file lines.
pub fn outgoing_to_file(method: &str, mut params: Value, shift: u32) -> Value {
    if shift == 0 {
        return params;
    }
    match method {
        "rubric/cursor" | "rubric/peek" | "rubric/part" | "rubric/draft" | "rubric/alter" | "rubric/choose" => {
            if let Some(line) = params.get("line").and_then(Value::as_u64) {
                params["line"] = Value::from(to_file_line(shift, line as u32));
            }
        }
        "textDocument/inlineCompletion" => {
            if let Some(line) = params.get("position").and_then(|p| p.get("line")).and_then(Value::as_u64) {
                params["position"]["line"] = Value::from(to_file_line(shift, line as u32));
            }
        }
        _ => {}
    }
    params
}

/// Shifts incoming LSP notification params from file lines to body lines. Returns `None` if the
/// whole notification belongs to a front-matter line and must be dropped.
pub fn incoming_notification_from_file(method: &str, mut params: Value, shift: u32) -> Option<Value> {
    if shift == 0 {
        return Some(params);
    }
    match method {
        "textDocument/publishDiagnostics" => {
            if let Some(list) = params.get_mut("diagnostics").and_then(Value::as_array_mut) {
                list.retain_mut(|d| {
                    let Some(start_line) = d.get("range").and_then(|r| r.get("start")).and_then(|s| s.get("line")).and_then(Value::as_u64) else {
                        return false;
                    };
                    let Some(body_start) = to_body_line(shift, start_line as u32) else {
                        return false;
                    };
                    d["range"]["start"]["line"] = Value::from(body_start);
                    if let Some(end_line) = d.get("range").and_then(|r| r.get("end")).and_then(|e| e.get("line")).and_then(Value::as_u64) {
                        d["range"]["end"]["line"] = Value::from(to_body_line(shift, end_line as u32).unwrap_or(body_start));
                    }
                    if let Some(fix) = d.get_mut("data").and_then(|x| x.get_mut("fix")) {
                        let ok = (|| -> Option<()> {
                            let r = fix.get_mut("range")?;
                            let sl = r.get("start")?.get("line")?.as_u64()? as u32;
                            let el = r.get("end")?.get("line")?.as_u64()? as u32;
                            let bsl = to_body_line(shift, sl)?;
                            let bel = to_body_line(shift, el)?;
                            r["start"]["line"] = Value::from(bsl);
                            r["end"]["line"] = Value::from(bel);
                            Some(())
                        })()
                        .is_some();
                        if !ok && let Some(obj) = d.get_mut("data").and_then(Value::as_object_mut) {
                            obj.remove("fix");
                        }
                    }
                    true
                });
            }
            Some(params)
        }
        "rubric/drafted" => {
            if let Some(line) = params.get("line").and_then(Value::as_u64) {
                let body_line = to_body_line(shift, line as u32)?;
                params["line"] = Value::from(body_line);
            }
            Some(params)
        }
        _ => Some(params),
    }
}

/// Shifts an incoming `textDocument/inlineCompletion` response from file lines to body lines,
/// dropping any item whose target or pin line lies inside the front matter.
pub fn incoming_completion_from_file(mut result: Value, shift: u32) -> Value {
    if shift == 0 {
        return result;
    }
    let items = if result.get("items").is_some() {
        result.get_mut("items").and_then(Value::as_array_mut)
    } else {
        result.as_array_mut()
    };
    if let Some(list) = items {
        list.retain_mut(|item| {
            if let Some(start_line) = item.get("range").and_then(|r| r.get("start")).and_then(|s| s.get("line")).and_then(Value::as_u64) {
                let Some(body_line) = to_body_line(shift, start_line as u32) else { return false };
                item["range"]["start"]["line"] = Value::from(body_line);
            }
            if let Some(end_line) = item.get("range").and_then(|r| r.get("end")).and_then(|e| e.get("line")).and_then(Value::as_u64) {
                let Some(body_line) = to_body_line(shift, end_line as u32) else { return false };
                item["range"]["end"]["line"] = Value::from(body_line);
            }
            if let Some(arg) = item.get_mut("command")
                .filter(|c| c.get("command").and_then(Value::as_str) == Some("rubric.pin"))
                .and_then(|c| c.get_mut("arguments"))
                .and_then(|a| a.get_mut(0))
                .and_then(Value::as_object_mut)
            {
                if let Some(line) = arg.get("line").and_then(Value::as_u64) {
                    let Some(body_line) = to_body_line(shift, line as u32) else { return false };
                    arg.insert("line".into(), Value::from(body_line));
                }
                if let Some(drop) = arg.get("drop").and_then(Value::as_u64) {
                    match to_body_line(shift, drop as u32) {
                        Some(body_drop) => {
                            arg.insert("drop".into(), Value::from(body_drop));
                        }
                        None => {
                            arg.remove("drop");
                        }
                    }
                }
            }
            true
        });
    }
    result
}

/// Shifts an incoming `rubric/part` or `rubric/draft` response (`close`, `drop`) from file lines
/// to body lines.
pub fn incoming_response_from_file(mut result: Value, shift: u32) -> Value {
    if shift == 0 {
        return result;
    }
    if let Some(obj) = result.as_object_mut() {
        for field in ["close", "drop"] {
            if let Some(line) = obj.get(field).and_then(Value::as_u64) {
                match to_body_line(shift, line as u32) {
                    Some(body_line) => {
                        obj.insert(field.into(), Value::from(body_line));
                    }
                    None => {
                        obj.remove(field);
                    }
                }
            }
        }
    }
    result
}

// ---------------------------------------------------------------------------
// The Post panel (picture 71, Ctrl+Shift+I or clicking the quiet line).
// ---------------------------------------------------------------------------

/// Whether the Post panel is currently open.
pub fn open(s: &State) -> bool {
    s.panels.first().is_some_and(|p| p.id == PANEL)
}

/// Builds the Post panel's rows from `s.post`, including Cover (`Change…` opens the system image
/// chooser, falling back to an inline text field if no XDG portal answers).
pub fn panel(s: &State) -> Option<Panel> {
    let details = s.post.details()?;
    let date_val = details.date.as_deref().map(panel_date).unwrap_or_default();
    let cover_row = if s.cover_fallback {
        Row::Field {
            id: "cover".into(),
            label: Some("Cover".into()),
            placeholder: "/images/cover.jpg".into(),
            value: details.cover.clone().unwrap_or_default(),
            prompt: false,
        }
    } else {
        let cover_name = details.cover.as_deref()
            .filter(|c| !c.trim().is_empty())
            .map(|c| c.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(c).to_string())
            .unwrap_or_else(|| "None".into());
        Row::Item(Item::new("cover", "Cover").note(cover_name).chip_icon(crate::icons::IMAGE.name, "Change cover"))
    };
    let unread = date_unread(s, &date_val);
    let mut rows = vec![
        Row::Field { id: "title".into(), label: Some("Title".into()), placeholder: "Untitled".into(), value: details.title.clone(), prompt: false },
        Row::Field { id: "date".into(), label: Some("Date".into()), placeholder: "12 June 2026".into(), value: date_val, prompt: false },
        Row::Item(Item::new("draft", "Draft").check(details.draft)),
        Row::Field { id: "tags".into(), label: Some("Tags".into()), placeholder: "coast, walking".into(), value: details.tags.join(", "), prompt: false },
        cover_row,
    ];
    if unread {
        rows.insert(2, date_warning());
    }
    // What this page leaves out of what the site has on; with nothing on, no row.
    let on = frame_on(s);
    if !on.is_empty() {
        let hidden = s.post.front_matter().map(FrontMatter::hide).unwrap_or_default();
        let out: Vec<&str> = on.iter().filter(|(n, _)| hidden.contains(n)).map(|(_, l)| l.as_str()).collect();
        let mut leave = Item::new("leave", "Leave out").more();
        if !out.is_empty() {
            leave = leave.note(out.join(", "));
        }
        rows.push(Row::Sep);
        rows.push(Row::Item(leave));
    }
    Some(Panel::new(PANEL, "Post", WIDTH, rows))
}

/// Whether the open page is a post (a page that is not one has only `Every page`).
fn is_post(s: &State) -> bool {
    match s.site_pages.as_ref().and_then(|p| p.pages.iter().find(|e| state::unescaped(&e.uri) == state::unescaped(&s.uri))) {
        Some(e) => e.kind == "post",
        None => s.path.components().any(|c| c.as_os_str() == "posts"),
    }
}

/// The open page's kind, as a frame part's scope names it: home, pages or posts.
fn page_kind(s: &State) -> &'static str {
    match s.site_pages.as_ref().and_then(|p| p.pages.iter().find(|e| state::unescaped(&e.uri) == state::unescaped(&s.uri))) {
        Some(e) if e.kind == "home" => "home",
        Some(e) if e.kind == "post" => "posts",
        Some(_) => "pages",
        None if is_post(s) => "posts",
        None => "pages",
    }
}

/// The parts the site has on that show on this page, which it can leave out, as `(name,
/// label)`: `Every page`, then `Every post` for a post.
fn frame_on(s: &State) -> Vec<(String, String)> {
    let Some(f) = &s.rubric.frame else { return Vec::new() };
    let kind = page_kind(s);
    f.page.iter().chain(&f.post).filter(|p| p.on && p.shows_on(kind)).map(|p| (p.name.clone(), p.label.clone())).collect()
}

/// The Leave out panel: the two groups of what is on, checked while this page shows it.
pub fn leave_panel(s: &State) -> Panel {
    let hidden = s.post.front_matter().map(FrontMatter::hide).unwrap_or_default();
    let mut rows = Vec::new();
    let f = s.rubric.frame.clone().unwrap_or_default();
    let groups: [(&str, &Vec<crate::rubric::Part>); 2] = [("Every page", &f.page), ("Every post", &f.post)];
    let kind = page_kind(s);
    for (name, parts) in groups {
        let on: Vec<_> = parts.iter().filter(|p| p.on && p.shows_on(kind)).collect();
        if on.is_empty() {
            continue;
        }
        rows.push(Row::Head { name: name.into(), note: String::new() });
        for p in on {
            rows.push(Row::Item(Item::new(p.name.clone(), p.label.clone()).check(!hidden.contains(&p.name))));
        }
    }
    Panel::new(LEAVE, "Leave out", LEAVE_WIDTH, rows)
}

/// The frame was answered: the open panel gains or updates its Leave out row.
pub fn frame_arrived(s: &mut State) {
    if s.panels.len() == 1 {
        let at = s.panels[0].active_id().map(str::to_string);
        refresh_panel(s, at.as_deref(), false);
    }
}

/// What the Post panel or its Leave out panel answered.
pub fn act_in(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    if id == PANEL {
        if let Taken::Chose(row) = &taken
            && row == "leave"
        {
            tx.color_motion(Spring::NONE);
            let mut p = leave_panel(s);
            p.from = s.panels.first().map(|f| f.active);
            s.panels.truncate(1);
            s.panels.push(p);
            return;
        }
        act(s, taken, tx);
        return;
    }
    match taken {
        Taken::Chose(name) => {
            tx.color_motion(Spring::NONE);
            let mut hidden = s.post.front_matter().map(FrontMatter::hide).unwrap_or_default();
            if let Some(i) = hidden.iter().position(|n| *n == name) {
                hidden.remove(i);
            } else {
                hidden.push(name.clone());
            }
            if let Some(fm) = s.post.front_matter_mut()
                && fm.set_hide(hidden)
            {
                state::details_changed(s, tx);
            }
            // Both panels again, the row kept.
            let first = s.panels.first().and_then(|p| p.active_id()).map(str::to_string);
            if let Some(mut fresh) = panel(s) {
                if let Some(id) = first {
                    fresh.focus(&id);
                }
                let mut leave = leave_panel(s);
                leave.focus(&name);
                leave.from = Some(fresh.active);
                s.panels = vec![fresh, leave];
            }
        }
        Taken::Closed | Taken::Passed => close(s, tx),
        _ => {}
    }
}

/// A chosen image file as a site-relative URL: one inside `<site>/static/` is its path there
/// (`"/..."`); any other is copied into `<site>/static/images/` under a unique name with no
/// whitespace and is `"/images/<name>"`.
pub fn site_image_url(site: &Path, chosen: &Path) -> io::Result<String> {
    let static_dir = site.join("static");
    let canon_static = std::fs::canonicalize(&static_dir).unwrap_or_else(|_| static_dir.clone());
    let canon_chosen = std::fs::canonicalize(chosen).unwrap_or_else(|_| chosen.to_path_buf());
    if let Ok(rel) = canon_chosen.strip_prefix(&canon_static) {
        let mut parts = Vec::new();
        for c in rel.components() {
            parts.push(c.as_os_str().to_string_lossy().into_owned());
        }
        return Ok(format!("/{}", parts.join("/")));
    }
    let images_dir = static_dir.join("images");
    std::fs::create_dir_all(&images_dir)?;
    let stem = chosen.file_stem().and_then(|s| s.to_str()).map(no_whitespace).filter(|s| !s.is_empty()).unwrap_or_else(|| "image".into());
    let ext = chosen.extension().and_then(|s| s.to_str()).map(no_whitespace).filter(|s| !s.is_empty());
    let name = |n: u32| {
        let stem = if n < 2 { stem.clone() } else { format!("{stem}-{n}") };
        match &ext {
            Some(e) => format!("{stem}.{e}"),
            None => stem,
        }
    };
    let mut n = 1u32;
    let mut dest_name = name(n);
    while images_dir.join(&dest_name).exists() {
        n += 1;
        dest_name = name(n);
    }
    std::fs::copy(chosen, images_dir.join(&dest_name))?;
    Ok(format!("/images/{dest_name}"))
}

/// `name` with each run of whitespace as one `-`.
pub fn no_whitespace(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join("-")
}

/// The system image chooser's options, starting in the site's `static/images` (else `static`).
pub fn image_options(s: &State, title: &str) -> FileDialogOptions {
    let site = s.current_site.clone().or_else(|| state::site_of(&s.path));
    let dir = site.as_ref().and_then(|root| {
        let images = root.join("static/images");
        if images.is_dir() {
            Some(images)
        } else {
            let st = root.join("static");
            st.is_dir().then_some(st)
        }
    });
    FileDialogOptions { title: title.into(), directory: dir, ..Default::default() }
        .filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "avif", "svg"])
}

/// Opens the system image chooser for the open post's `cover:` (or switches Cover to an inline
/// path field if no XDG portal answers).
pub fn choose_cover(s: &mut State, tx: &mut Tx) {
    let opts = image_options(s, "Choose cover image");

    tx.open_file(opts, |s: &mut State, res, tx| match res {
        Ok(Some(chosen)) => {
            let url = match s.current_site.clone().or_else(|| state::site_of(&s.path)) {
                Some(site) => match site_image_url(&site, &chosen) {
                    Ok(u) => u,
                    Err(e) => {
                        eprintln!("cover copy failed: {e}");
                        return;
                    }
                },
                None => chosen.to_string_lossy().into_owned(),
            };
            if let Some(fm) = s.post.front_matter_mut()
                && fm.set_cover(&url)
            {
                state::details_changed(s, tx);
            }
            s.cover_fallback = false;
            if open(s) {
                refresh_panel(s, Some("cover"), false);
            }
        }
        Ok(None) => {}
        Err(_) => {
            s.cover_fallback = true;
            if open(s) {
                refresh_panel(s, Some("cover"), true);
                crate::look::give_field(s, tx);
            }
        }
    });
}

/// Opens the Post panel hung under the quiet line, or closes it if already open.
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if open(s) {
        close(s, tx);
        return;
    }
    open_panel(s, tx);
}

pub fn open_panel(s: &mut State, tx: &mut Tx) {
    if !s.post.is_managed() || s.split <= 0.0 {
        return;
    }
    tx.color_motion(Spring::NONE);
    let prev_cover = s.left_cover;
    let had_drawer = s.drawer.open;
    if s.drawer.open {
        s.drawer.open = false;
        s.drawer.hovered = None;
    }
    crate::look::close_panels(s);
    s.cover_fallback = false;
    // What the site has on, for Leave out; the row comes when it is answered.
    crate::rubric::refresh(s);
    if let Some(p) = panel(s) {
        s.panels = vec![p];
        crate::look::sync_field(s);
        // If `"post-title"` had focus, hand keys back to `"editor"` (or keep them off the title)
        // so panel arrow keys route through `editor::key`.
        tx.focus("editor", false);
    }
    crate::toolbar::sync_cover(s);
    state::begin_cover_slide(s, tx.scale(), had_drawer, prev_cover);
    if had_drawer {
        crate::drawer::leave(s, tx);
    }
}

pub fn close(s: &mut State, tx: &mut Tx) {
    crate::look::close_panels(s);
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// Anchor rectangle for hanging the Post panel under the quiet line.
pub fn anchor_rect(s: &State) -> [f32; 4] {
    if s.quiet_rect[2] > 0.0 {
        s.quiet_rect
    } else {
        [s.pane[0] + 24.0, s.pane[1] + 56.0 + 44.0, 200.0, 24.0]
    }
}

/// Live typing inside one of the Post panel's fields: updates front matter and the row value at once.
pub fn typed(s: &mut State, tx: &mut Tx) {
    if !open(s) {
        return;
    }
    let Some(row_id) = s.panels.last().and_then(Panel::active_id).map(str::to_string) else { return };
    let val = sanitize_single_line(&s.field.text);
    if val != s.field.text {
        s.field.text = val.clone();
        let end = s.field.text.len();
        s.field.set_caret(end);
    }
    apply_field(s, &row_id, &val, false, tx);
    if row_id == "date" {
        sync_warning(s);
    }
}

/// Leaving the Date field (another row, a click elsewhere, or the panel closing): the text typed
/// there is read now, written only when it can be read, and left in the field otherwise.
pub fn leave_date(s: &mut State) {
    let Some(raw) = s.date_typed.take() else { return };
    if s.post.front_matter_mut().is_some_and(|fm| fm.set_date(&raw)) {
        state::details_changed_quiet(s);
    }
    sync_warning(s);
}

/// The id of the row under the Date field when what it holds cannot be read.
pub const DATE_FIX: &str = "date-fix";

/// `Not a date`, and its one fix: today.
fn date_warning() -> Row {
    let today = crate::posts::today_iso();
    let shown = format_date(&today, current_year()).unwrap_or(today);
    Row::Warn { id: DATE_FIX.into(), name: "Not a date".into(), fix: format!("Use {shown}") }
}

/// The Date row's value: what it shows, and what was typed in it while it has the keys.
fn date_value(s: &State) -> Option<String> {
    s.panels.first().filter(|p| p.id == PANEL)?.rows.iter().find_map(|r| match r {
        Row::Field { id, value, .. } if id == "date" => Some(value.clone()),
        _ => None,
    })
}

/// Puts the warning under the Date row when what it holds was left or submitted and cannot be
/// read, and takes it away otherwise; the row with the focus stays the same row.
fn sync_warning(s: &mut State) {
    let Some(value) = date_value(s) else { return };
    let want = date_unread(s, &value);
    let Some(p) = s.panels.first_mut().filter(|p| p.id == PANEL) else { return };
    let Some(date) = p.rows.iter().position(|r| r.id() == Some("date")) else { return };
    let has = p.rows.get(date + 1).is_some_and(|r| r.id() == Some(DATE_FIX));
    if want && !has {
        p.rows.insert(date + 1, date_warning());
        if p.active > date {
            p.active += 1;
        }
    } else if !want && has {
        p.rows.remove(date + 1);
        if p.active > date + 1 {
            p.active -= 1;
        } else if p.active == date + 1 {
            p.active = date;
        }
    }
}

/// Writes `iso` as the post's date, as Return in the Date field does, and closes its month.
fn use_date(s: &mut State, iso: &str, tx: &mut Tx) {
    s.date_picker = None;
    apply_field(s, "date", iso, true, tx);
    sync_warning(s);
}

/// The Date row's index and whether its field has the keys.
fn date_row(s: &State) -> Option<usize> {
    s.panels.first().filter(|p| p.id == PANEL)?.rows.iter().position(|r| r.id() == Some("date"))
}

/// The calendar in the Date field: opens its month under it, on the field's date or today's, or
/// closes it. The Date row takes the focus as a press on it would.
pub fn toggle_picker(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.date_picker.take().is_some() {
        return;
    }
    let Some(i) = date_row(s) else { return };
    if s.panels.first().is_some_and(|p| p.active != i) || !s.field_live {
        crate::look::pressed(s, 0, i, None, tx);
    }
    let shown = if s.field_live && s.panels.first().is_some_and(|p| p.active == i) { s.field.text.clone() } else { date_value(s).unwrap_or_default() };
    let start = parse_date(&shown).or_else(|| s.post.details().and_then(|d| d.date.as_deref()).and_then(parse_date)).unwrap_or_else(crate::posts::today_iso);
    s.date_picker = crate::calendar::Picker::at(&start).or_else(|| crate::calendar::Picker::at(&crate::posts::today_iso()));
}

/// A day of the month pressed: it is the post's date.
pub fn pick_day(s: &mut State, iso: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    use_date(s, iso, tx);
}

/// The previous (`-1`) or next (`1`) month.
pub fn picker_month(s: &mut State, n: i32, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if let Some(p) = &mut s.date_picker {
        p.months(n);
    }
}

/// The pointer over a day: the keys go there, as a menu's row under the pointer takes them.
pub fn picker_hover(s: &mut State, day: u32, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if let Some(p) = &mut s.date_picker {
        p.day = day;
    }
}

/// Closes the Date field's month and nothing else: Esc, or a press outside it.
pub fn close_picker(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.date_picker = None;
}

/// A key while the Post panel is on top. With the month open: the arrows move the day (a week
/// up and down), Page Up and Page Down the month, Return writes the day, Esc closes the month;
/// any other key closes it and goes on. With it closed, Alt+Down on the Date row opens it.
pub fn picker_key(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> Option<Taken> {
    use rune::Key;
    let plain = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift;
    let Some(p) = &mut s.date_picker else {
        let on_date = s.panels.first().and_then(Panel::active_id) == Some("date");
        if on_date && ev.key == Key::Down && ev.mods.alt && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.shift {
            toggle_picker(s, tx);
            return Some(Taken::Moved);
        }
        return None;
    };
    match ev.key {
        Key::Left if plain => p.days(-1),
        Key::Right if plain => p.days(1),
        Key::Up if plain => p.days(-7),
        Key::Down if plain => p.days(7),
        Key::PageUp if plain => p.months(-1),
        Key::PageDown if plain => p.months(1),
        Key::Enter if plain => {
            let iso = p.iso();
            use_date(s, &iso, tx);
        }
        Key::Escape if plain => s.date_picker = None,
        _ => {
            s.date_picker = None;
            return None;
        }
    }
    Some(Taken::Moved)
}

/// Whether the Date field shows text that was left or submitted and cannot be read.
pub fn date_unread(s: &State, value: &str) -> bool {
    s.date_typed.is_none() && !value.trim().is_empty() && parse_date(value).is_none()
}

/// Handles choices, submissions, and dismissal in the Post panel.
pub fn act(s: &mut State, taken: Taken, tx: &mut Tx) {
    match taken {
        Taken::Chose(id) if id == "draft" => {
            let next = !s.post.details().is_some_and(|d| d.draft);
            if let Some(fm) = s.post.front_matter_mut()
                && fm.set_draft(next)
            {
                state::details_changed(s, tx);
            }
            refresh_panel(s, Some("draft"), false);
        }
        Taken::Chose(id) | Taken::Chip(id) if id == "cover" => {
            choose_cover(s, tx);
        }
        Taken::Chose(id) if id == DATE_FIX => {
            let today = crate::posts::today_iso();
            use_date(s, &today, tx);
        }
        Taken::Submitted(id, val) => {
            apply_field(s, &id, &val, true, tx);
            sync_warning(s);
        }
        Taken::Closed | Taken::Passed => {
            close(s, tx);
        }
        _ => {}
    }
}

fn apply_field(s: &mut State, row_id: &str, raw: &str, normalize_display: bool, tx: &mut Tx) {
    let changed = match row_id {
        "title" => {
            let clean = sanitize_single_line(raw);
            if s.title_edit.text != clean {
                s.title_edit = rune::TextEdit::new(clean.clone());
                let end = s.title_edit.text.len();
                s.title_edit.set_caret(end);
            }
            s.post.front_matter_mut().is_some_and(|fm| fm.set_title(&clean))
        }
        // Typing only holds the text; Return (or leaving the field) reads it.
        "date" if !normalize_display => {
            s.date_typed = Some(raw.to_string());
            false
        }
        "date" => {
            s.date_typed = None;
            s.post.front_matter_mut().is_some_and(|fm| fm.set_date(raw))
        }
        "tags" => s.post.front_matter_mut().is_some_and(|fm| fm.set_tags_str(raw)),
        "cover" => s.post.front_matter_mut().is_some_and(|fm| fm.set_cover(raw)),
        _ => false,
    };
    if changed {
        state::details_changed(s, tx);
    }
    // Keep the panel's Row::Field value synchronized with what was typed (or normalized on Return).
    if let Some(p) = s.panels.first_mut().filter(|p| p.id == PANEL) {
        for r in &mut p.rows {
            if let Row::Field { id, value, .. } = r
                && id == row_id
            {
                *value = if normalize_display {
                    match row_id {
                        "title" => s.post.details().map(|d| d.title.clone()).unwrap_or_default(),
                        // What cannot be read stays as typed, drawn in the failed color.
                        "date" if !raw.trim().is_empty() && parse_date(raw).is_none() => raw.to_string(),
                        "date" => s.post.details().and_then(|d| d.date.as_deref()).map(panel_date).unwrap_or_default(),
                        "tags" => s.post.details().map(|d| d.tags.join(", ")).unwrap_or_default(),
                        "cover" => s.post.details().and_then(|d| d.cover.clone()).unwrap_or_default(),
                        _ => raw.to_string(),
                    }
                } else {
                    raw.to_string()
                };
            }
        }
    }
    if normalize_display && let Some(p) = s.panels.first().filter(|p| p.id == PANEL) {
        if let Some(Row::Field { value, .. }) = p.row() {
            s.field = rune::TextEdit::new(value.clone());
            let end = s.field.text.len();
            s.field.set_caret(end);
        }
    }
}

fn refresh_panel(s: &mut State, focus: Option<&str>, sync_field: bool) {
    let Some(mut fresh) = panel(s) else { return };
    if let Some(id) = focus {
        fresh.focus(id);
    }
    s.panels = vec![fresh];
    if sync_field {
        crate::look::sync_field(s);
    }
}

/// Returns the formatted quiet line for `s`, or `None` if the post is `Raw`.
pub fn quiet_text(s: &State) -> Option<String> {
    let d = s.post.details()?;
    Some(quiet_line(d, current_year()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn collect_md(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_md(&p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("md") {
                out.push(p);
            }
        }
    }

    /// Splits `text`, checks it joins back to the same bytes, and returns the body and whether the
    /// front matter was read.
    fn round_trip(text: &str) -> (String, bool) {
        let (post, body) = split(text);
        assert_eq!(post.join(&body), text, "round trip of {text:?}");
        assert!(post.matches_full(&body, text));
        let read = post.details().is_some() && matches!(&post, Post::Managed(fm) if fm.present);
        (body, read)
    }

    #[test]
    fn split_and_join_keep_every_byte_at_the_edges() {
        // CRLF throughout: the body starts after the blank line, line endings kept.
        let (body, read) = round_trip("---\r\ntitle: Fog\r\ndate: 2026-05-19\r\n---\r\n\r\nMist.\r\nCliffs.\r\n");
        assert!(read);
        assert_eq!(body, "Mist.\r\nCliffs.\r\n");
        // No final newline.
        let (body, read) = round_trip("---\ntitle: Fog\n---\n\nMist.");
        assert!(read);
        assert_eq!(body, "Mist.");
        // Front matter only, with and without a newline after the closing line.
        let (body, read) = round_trip("---\ntitle: Fog\n---\n");
        assert!(read);
        assert_eq!(body, "");
        let (body, read) = round_trip("---\ntitle: Fog\n---");
        assert!(read);
        assert_eq!(body, "");
        // An empty body after the blank line.
        let (body, read) = round_trip("---\ntitle: Fog\n---\n\n");
        assert!(read);
        assert_eq!(body, "");
        // `---` inside the body is the body's.
        let (body, read) = round_trip("---\ntitle: Fog\n---\n\nAbove.\n\n---\n\nBelow.\n");
        assert!(read);
        assert_eq!(body, "Above.\n\n---\n\nBelow.\n");
        // Typing into an empty body after front matter only adds the blank line once.
        let (post, _) = split("---\ntitle: Fog\n---\n");
        assert_eq!(post.join("Words."), "---\ntitle: Fog\n---\nWords.");
    }

    #[test]
    fn a_post_that_starts_with_a_byte_order_mark_opens_raw() {
        let text = "\u{FEFF}---\ntitle: Fog\n---\n\nMist.\n";
        let (post, body) = split(text);
        assert!(matches!(post, Post::Raw), "never guessed at");
        assert_eq!(body, text, "the whole file, mark and all, is the writing");
        assert_eq!(post.join(&body), text);
    }

    #[test]
    fn every_sample_post_splits_and_joins_to_the_exact_same_bytes() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut files = Vec::new();
        collect_md(&repo.join("testing/pages"), &mut files);
        collect_md(&repo.join("sites/app-slice/pages"), &mut files);
        assert!(files.len() >= 10, "expected sample posts, found {}", files.len());
        for f in files {
            let raw = std::fs::read_to_string(&f).unwrap();
            let (post, body) = split(&raw);
            assert!(post.is_managed(), "expected managed front matter in {}", f.display());
            assert_eq!(post.join(&body), raw, "round-trip mismatch in {}", f.display());
            assert!(post.matches_full(&body, &raw), "matches_full mismatch in {}", f.display());
            assert!(!body.starts_with("---\n"), "front matter leaked into body of {}", f.display());
        }
    }

    #[test]
    fn reads_all_five_keys_and_preserves_unmanaged_lines_and_comments_byte_for_byte() {
        let raw = "---\n# writer comment\ntitle: \"Three days on the coast path\"\ndate: 2026-06-12\ndraft: true\ntags: [coast, walking]\nhide: [comments, pager]\ncover: /images/estuary.jpg\ncustom:\n  nested: keep me\n---\n\nThe path leaves St Dogmaels.\n";
        let (mut post, body) = split(raw);
        assert_eq!(body, "The path leaves St Dogmaels.\n");
        assert_eq!(post.line_offset(&body), 12);

        let d = post.details().unwrap().clone();
        assert_eq!(d.title, "Three days on the coast path");
        assert_eq!(d.date.as_deref(), Some("2026-06-12"));
        assert!(d.draft);
        assert_eq!(d.tags, vec!["coast", "walking"]);
        assert_eq!(d.cover.as_deref(), Some("/images/estuary.jpg"));

        // Rewrite title: every other line stays byte-for-byte identical.
        post.front_matter_mut().unwrap().set_title("Four days on the coast");
        let joined = post.join(&body);
        assert_eq!(
            joined,
            "---\n# writer comment\ntitle: \"Four days on the coast\"\ndate: 2026-06-12\ndraft: true\ntags: [coast, walking]\nhide: [comments, pager]\ncover: /images/estuary.jpg\ncustom:\n  nested: keep me\n---\n\nThe path leaves St Dogmaels.\n"
        );

        // Untick draft: removes only the `draft:` line.
        post.front_matter_mut().unwrap().set_draft(false);
        assert!(!post.join(&body).contains("draft:"));
        assert!(post.join(&body).contains("# writer comment\n"));
        assert!(post.join(&body).contains("hide: [comments, pager]\n"));
        assert!(post.join(&body).contains("custom:\n  nested: keep me\n"));
        assert_eq!(post.line_offset(&body), 11);

        // Tick draft back on: adds `draft: true` at the end of front matter.
        post.front_matter_mut().unwrap().set_draft(true);
        assert!(post.join(&body).contains("custom:\n  nested: keep me\ndraft: true\n---"));
        assert_eq!(post.line_offset(&body), 12);

        // Rewrite date, tags, and cover each in place while leaving every other byte untouched.
        post.front_matter_mut().unwrap().set_date("15 July 2026");
        post.front_matter_mut().unwrap().set_tags_str("sea, cliff, wind");
        post.front_matter_mut().unwrap().set_cover("/images/cliff.jpg");
        assert_eq!(
            post.join(&body),
            "---\n# writer comment\ntitle: \"Four days on the coast\"\ndate: 2026-07-15\ntags: [sea, cliff, wind]\nhide: [comments, pager]\ncover: /images/cliff.jpg\ncustom:\n  nested: keep me\ndraft: true\n---\n\nThe path leaves St Dogmaels.\n"
        );
    }

    #[test]
    fn adds_front_matter_on_first_detail_change_for_a_post_with_none() {
        let raw = "Plain writing.\n";
        let (mut post, body) = split(raw);
        assert!(post.is_managed());
        assert_eq!(body, raw);
        assert_eq!(post.line_offset(&body), 0);
        assert_eq!(post.join(&body), raw);

        post.front_matter_mut().unwrap().set_title("A new heading");
        let joined = post.join(&body);
        assert_eq!(joined, "---\ntitle: A new heading\n---\n\nPlain writing.\n");
        assert_eq!(post.line_offset(&body), 4);
    }

    #[test]
    fn refuses_unreadable_front_matter_and_multiline_managed_forms() {
        let cases = [
            // Unclosed front matter
            "---\ntitle: Unclosed\nBody line\n",
            // TOML front matter
            "+++\ntitle = \"TOML\"\n+++\n\nBody\n",
            // Syntax error (line with no colon)
            "---\ntitle: Good\nnot a mapping line\n---\n\nBody\n",
            // Unclosed double quote
            "---\ntitle: \"No closing quote\n---\n\nBody\n",
            // Multi-line block list (indented) for tags
            "---\ntitle: Walk\ntags:\n  - coast\n  - walking\n---\n\nBody\n",
            // Multi-line block list (unindented) for tags
            "---\ntitle: Walk\ntags:\n- coast\n- walking\n---\n\nBody\n",
            // Block scalar for title
            "---\ntitle: >\n  Wrapped title\n---\n\nBody\n",
            // Non-boolean draft
            "---\ntitle: Walk\ndraft: maybe\n---\n\nBody\n",
            // Scalar tags instead of flow list
            "---\ntitle: Walk\ntags: walking\n---\n\nBody\n",
            // Duplicate managed key
            "---\ntitle: One\ntitle: Two\n---\n\nBody\n",
        ];
        for raw in cases {
            let (post, body) = split(raw);
            assert_eq!(post, Post::Raw, "should refuse: {raw:?}");
            assert_eq!(body, raw, "raw post keeps full text in body");
            assert_eq!(post.line_offset(&body), 0);
        }
    }

    /// Read with the month first or the day first, on 2026-11-29.
    fn us(raw: &str) -> Option<String> {
        read_date(raw, true, || (2026, 11, 29))
    }
    fn eu(raw: &str) -> Option<String> {
        read_date(raw, false, || (2026, 11, 29))
    }

    #[test]
    fn a_date_iso() {
        assert_eq!(us("2026-06-20").as_deref(), Some("2026-06-20"));
        assert_eq!(eu("2026-6-2").as_deref(), Some("2026-06-02"));
    }

    #[test]
    fn a_date_iso_with_a_time() {
        assert_eq!(us("2026-06-20T08:30:00Z").as_deref(), Some("2026-06-20"));
        assert_eq!(us("2026-06-20 08:30").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_slashes_and_a_two_digit_year() {
        assert_eq!(us("06/20/26").as_deref(), Some("2026-06-20"));
        assert_eq!(us("6/20/2026").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_dots() {
        assert_eq!(eu("20.06.26").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_dashes_year_last() {
        assert_eq!(us("06-20-2026").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_whose_numbers_read_one_way_only() {
        assert_eq!(us("20/06/26").as_deref(), Some("2026-06-20"));
        assert_eq!(eu("06/20/26").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_whose_numbers_read_both_ways_follows_the_system() {
        assert_eq!(us("06/07/26").as_deref(), Some("2026-06-07"));
        assert_eq!(eu("06/07/26").as_deref(), Some("2026-07-06"));
    }

    #[test]
    fn a_date_of_numbers_with_no_year() {
        assert_eq!(us("6/20").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_the_months_name_first() {
        assert_eq!(us("June 20, 2026").as_deref(), Some("2026-06-20"));
        assert_eq!(us("june 20 26").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_the_months_name_after_the_day() {
        assert_eq!(eu("20 June 2026").as_deref(), Some("2026-06-20"));
        assert_eq!(eu("20th June").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_a_short_months_name() {
        assert_eq!(us("Jun 20").as_deref(), Some("2026-06-20"));
        assert_eq!(us("Sept. 3, 2027").as_deref(), Some("2027-09-03"));
    }

    #[test]
    fn a_date_with_the_months_name_and_no_year() {
        assert_eq!(us("June 20").as_deref(), Some("2026-06-20"));
        assert_eq!(us("June 20th").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_the_year_before_the_months_name() {
        assert_eq!(us("2026 June 20").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_a_weekday() {
        assert_eq!(us("Saturday, June 20, 2026").as_deref(), Some("2026-06-20"));
        assert_eq!(us("sat 6/20").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_with_of() {
        assert_eq!(eu("20th of June").as_deref(), Some("2026-06-20"));
    }

    #[test]
    fn a_date_iso_unpadded_with_a_time() {
        assert_eq!(us("2026-6-2T08:30").as_deref(), Some("2026-06-02"));
    }

    #[test]
    fn a_date_today() {
        assert_eq!(us("Today").as_deref(), Some("2026-11-29"));
    }

    #[test]
    fn a_date_tomorrow_across_a_month() {
        assert_eq!(read_date("tomorrow", true, || (2026, 11, 30)).as_deref(), Some("2026-12-01"));
    }

    #[test]
    fn a_date_yesterday_across_a_year() {
        assert_eq!(read_date("yesterday", true, || (2027, 1, 1)).as_deref(), Some("2026-12-31"));
    }

    #[test]
    fn a_date_that_cannot_be_read() {
        for raw in ["", "early summer", "June", "2026-06", "06/20/202", "31/31/26", "2026-02-30", "June 20 June"] {
            assert_eq!(us(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn parses_dates_keeps_unreadable_as_written_and_formats_quiet_line() {
        assert_eq!(parse_date("2026-06-12").as_deref(), Some("2026-06-12"));
        assert_eq!(parse_date("12 June 2026").as_deref(), Some("2026-06-12"));
        assert_eq!(parse_date("June 12, 2026").as_deref(), Some("2026-06-12"));
        assert_eq!(parse_date("2026-06-12T08:30:00Z").as_deref(), Some("2026-06-12"));
        assert_eq!(parse_date("2026-02-30"), None);
        assert_eq!(parse_date("early summer"), None);

        assert_eq!(panel_date("2026-06-12"), "12 June 2026");
        assert_eq!(panel_date("early summer"), "early summer");

        let d = Details {
            title: "Three days".into(),
            date: Some("2026-06-12".into()),
            draft: true,
            tags: vec!["coast".into(), "walking".into()],
            cover: Some("/images/estuary.jpg".into()),
        };
        assert_eq!(quiet_line(&d, 2026), "12 June · Draft · coast, walking · estuary.jpg");
        assert_eq!(quiet_line(&d, 2027), "12 June 2026 · Draft · coast, walking · estuary.jpg");

        let minimal = Details { date: Some("early summer".into()), ..Details::default() };
        assert_eq!(quiet_line(&minimal, 2026), "early summer");
        assert_eq!(quiet_line(&Details::default(), 2026), "");
    }

    #[test]
    fn set_date_writes_only_a_date_it_can_read_and_keeps_a_same_day_line_with_its_time() {
        let text = "---\ntitle: Walk\ndate: 2026-06-12T08:30:00+01:00\n---\n\nBody.\n";
        let (mut post, body) = split(text);
        let fm = post.front_matter_mut().unwrap();
        assert!(!fm.set_date("12 June 2026"), "the same day leaves the line as it is");
        assert!(!fm.set_date("June 12, 26"));
        assert!(!fm.set_date("early summer"), "a date that cannot be read is not written");
        assert!(!fm.set_date("6/"), "nor a partly typed one");
        assert_eq!(post.join(&body), text);

        assert!(post.front_matter_mut().unwrap().set_date("July 4, 2026"));
        assert!(post.join(&body).contains("date: 2026-07-04\n"));
        assert!(post.front_matter_mut().unwrap().set_date(""));
        assert!(!post.join(&body).contains("date:"));
    }

    #[test]
    fn line_shift_translates_outgoing_and_incoming_and_drops_front_matter_lines() {
        let shift = 5;
        assert_eq!(to_file_line(shift, 2), 7);
        assert_eq!(to_body_line(shift, 7), Some(2));
        assert_eq!(to_body_line(shift, 4), None);

        let cur = outgoing_to_file("rubric/cursor", json!({ "uri": "file:///a.md", "line": 3 }), shift);
        assert_eq!(cur["line"], 8);
        let ic = outgoing_to_file("textDocument/inlineCompletion", json!({ "position": { "line": 2, "character": 9 } }), shift);
        assert_eq!(ic["position"]["line"], 7);
        let choose = outgoing_to_file("rubric/choose", json!({ "uri": "file:///a.md", "line": 2, "index": 1 }), shift);
        assert_eq!((choose["line"].as_u64(), choose["index"].as_u64()), (Some(7), Some(1)));
        let alter = outgoing_to_file("rubric/alter", json!({ "uri": "file:///a.md", "line": 2, "action": "build" }), shift);
        assert_eq!(alter["line"], 7);

        let diags = incoming_notification_from_file(
            "textDocument/publishDiagnostics",
            json!({
                "uri": "file:///a.md",
                "diagnostics": [
                    { "range": { "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 5 } }, "code": "new-part" },
                    { "range": { "start": { "line": 7, "character": 0 }, "end": { "line": 7, "character": 5 } }, "code": "draft-ready" }
                ]
            }),
            shift,
        ).unwrap();
        let list = diags["diagnostics"].as_array().unwrap();
        assert_eq!(list.len(), 1, "front-matter diagnostic dropped");
        assert_eq!(list[0]["range"]["start"]["line"], 2);

        assert!(incoming_notification_from_file("rubric/drafted", json!({ "line": 3, "status": "ready" }), shift).is_none());
        let drafted = incoming_notification_from_file("rubric/drafted", json!({ "line": 8, "status": "ready" }), shift).unwrap();
        assert_eq!(drafted["line"], 3);

        let comp = incoming_completion_from_file(
            json!([
                { "insertText": " bad", "range": { "start": { "line": 1, "character": 0 } } },
                { "insertText": " quote", "range": { "start": { "line": 7, "character": 11 } }, "command": { "command": "rubric.pin", "arguments": [{ "line": 7, "text": "::: quote", "drop": 9 }] } }
            ]),
            shift,
        );
        let arr = comp.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["range"]["start"]["line"], 2);
        assert_eq!(arr[0]["command"]["arguments"][0]["line"], 2);
        assert_eq!(arr[0]["command"]["arguments"][0]["drop"], 4);

        let resp = incoming_response_from_file(json!({ "name": "quote", "close": 10, "drop": 10 }), shift);
        assert_eq!(resp["close"], 5);
        assert_eq!(resp["drop"], 5);
    }

    // Sitting 28: a block of rubric.md, and what a page leaves out.

    const RUBRIC: &str = "::: theme paper\n\n# kept\n::: banner\nChristmas menus are up.\n:::\n\n::: sidebar side=left\n::: posts\n:::\n[Here](/)\n:::\n";

    #[test]
    fn a_block_holds_only_its_inside_and_joins_back_byte_for_byte() {
        let (b, body) = split_block(RUBRIC, "banner", "Banner", 3, 5).unwrap();
        assert_eq!(body, "Christmas menus are up.");
        let post = Post::Block(b);
        assert_eq!(post.join(&body), RUBRIC);
        assert!(post.matches_full(&body, RUBRIC));
        assert_eq!(post.line_offset(&body), 4, "the body's line 0 is the file's line 4");
        let edited = post.join("Three dinners under ten pounds.\nBook now.");
        assert_eq!(edited, RUBRIC.replace("Christmas menus are up.", "Three dinners under ten pounds.\nBook now."));
        assert!(!post.matches_full(&body, &edited));
    }

    #[test]
    fn an_empty_block_takes_writing_inside_its_lines_and_crlf_is_kept() {
        let text = "::: banner\r\n:::\r\n";
        let (b, body) = split_block(text, "banner", "Banner", 0, 1).unwrap();
        assert_eq!(body, "");
        let post = Post::Block(b);
        assert_eq!(post.join(""), text);
        assert_eq!(post.join("Hi"), "::: banner\r\nHi\r\n:::\r\n");
    }

    #[test]
    fn a_block_is_found_by_its_part_past_one_inside_it_and_not_in_code() {
        assert_eq!(find_block(RUBRIC, "banner"), Some((3, 5)));
        assert_eq!(find_block(RUBRIC, "sidebar"), Some((7, 11)), "the posts block inside is passed over");
        assert_eq!(find_block("```\n::: banner\n:::\n```\n", "banner"), None);
        assert_eq!(find_block(RUBRIC, "footer"), None);
    }

    #[test]
    fn a_block_changed_on_disk_around_it_is_held_again_and_one_gone_is_the_whole_file() {
        let (b, _) = split_block(RUBRIC, "banner", "Banner", 3, 5).unwrap();
        let held = Post::Block(b);
        let moved = format!("::: header\n- [Posts](/posts/)\n:::\n\n{RUBRIC}");
        let (again, body) = held.resplit(&moved);
        assert_eq!(body, "Christmas menus are up.");
        assert_eq!(again.join(&body), moved);
        let (gone, whole) = held.resplit("::: theme paper\n");
        assert_eq!(gone, Post::Raw);
        assert_eq!(whole, "::: theme paper\n");
    }

    fn managed(text: &str) -> FrontMatter {
        match split(text).0 {
            Post::Managed(fm) => fm,
            other => panic!("not managed: {other:?}"),
        }
    }

    #[test]
    fn hide_is_read_from_a_flow_list_or_a_dash_list() {
        assert_eq!(managed("---\ntitle: A\nhide: [comments, sidebar]\n---\n\nx").hide(), ["comments", "sidebar"]);
        assert_eq!(managed("---\nhide:\n  - comments\n  - \"tags\"\ntitle: A\n---\n\nx").hide(), ["comments", "tags"]);
        assert!(managed("---\ntitle: A\n---\n\nx").hide().is_empty());
    }

    #[test]
    fn set_hide_rewrites_its_own_line_in_place_and_drops_it_when_empty() {
        let text = "---\n# mine\nhide:\n  - comments\ntitle: A\nextra: 1\n---\n\nBody.\n";
        let (post, body) = split(text);
        let Post::Managed(mut fm) = post else { panic!() };
        assert!(fm.set_hide(vec!["comments".into(), "sidebar".into()]));
        assert_eq!(fm.join(&body), "---\n# mine\nhide: [comments, sidebar]\ntitle: A\nextra: 1\n---\n\nBody.\n");
        assert!(!fm.set_hide(vec!["comments".into(), "sidebar".into()]), "the same list changes nothing");
        assert!(fm.set_hide(Vec::new()));
        assert_eq!(fm.join(&body), "---\n# mine\ntitle: A\nextra: 1\n---\n\nBody.\n");
        assert!(!fm.set_hide(Vec::new()));
    }

    #[test]
    fn set_hide_on_a_page_with_no_front_matter_writes_one() {
        let (post, body) = split("About me.\n");
        let Post::Managed(mut fm) = post else { panic!() };
        assert!(fm.set_hide(vec!["sidebar".into()]));
        assert_eq!(fm.join(&body), "---\nhide: [sidebar]\n---\n\nAbout me.\n");
    }
}

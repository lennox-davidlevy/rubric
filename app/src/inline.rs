//! Panels that open by themselves at the caret (the design's `Inline-Problem` and
//! `Inline-Complete`): a problem's message and fix under its word, a misspelled word's
//! suggestions under it, a part's settings and values after a space on its `:::` line, and the
//! server's picks for a `:::` line of words when it has more than one. None takes a key it does
//! not need: the tip only Tab and Esc; the settings Up, Down, Right, Return, Tab and Esc; the
//! picks Up, Down, Ctrl+J, Ctrl+K, Tab, Return and Esc; typing and Backspace go to the writing.
//!
//! The settings come from one `rubric/part` per part name, variant and document, kept and
//! filtered here as the writer types; the values on the line are read from the line itself.

use std::collections::HashMap;

use rune::{Key, KeyEvent, Tx};
use serde_json::{Value, json};

use crate::draft::{self, Asked, What};
use crate::panel::{self, Item, Panel, Row, Taken};
use crate::part::Part;
use crate::position;
use crate::state::State;

/// The panels' ids: a problem's tip, a misspelled word's, a part's settings, and one setting's
/// values.
pub const PROBLEM: &str = "problem";
pub const SPELL: &str = "spell";
pub const COMPLETE: &str = "complete";
pub const VALUES: &str = "complete-values";
pub const PICKS: &str = "picks";

const TIP_WIDTH: f32 = 250.0;
const SPELL_WIDTH: f32 = 200.0;
const SETTINGS_WIDTH: f32 = 220.0;
const VALUES_WIDTH: f32 = 170.0;
const PICKS_WIDTH: f32 = 220.0;

pub fn owns(id: &str) -> bool {
    matches!(id, PROBLEM | SPELL | COMPLETE | VALUES | PICKS)
}

/// What the inline panels keep between keys.
#[derive(Clone, Debug, Default)]
pub struct Inline {
    /// The document the parts below were asked about.
    pub uri: String,
    /// Each part name and variant asked about: its settings, or none when the line places no
    /// part. A variant adds settings of its own.
    pub parts: HashMap<Drawn, Option<Part>>,
    /// The `rubric/part` on its way: its id, the part asked about, and whether the line held
    /// nothing after the name but the setting being typed (only then is "no part" kept for it).
    pub asking: Option<(i64, Drawn, bool)>,
    /// A `rubric/part` that failed, or found no part on a line with more on it, at this version
    /// and for this part: not asked again until the text changes.
    pub failed: Option<(i32, Drawn)>,
    /// Esc closed a panel at this version and caret; it stays closed until either changes.
    pub dismissed: Option<(i32, usize)>,
    /// What the panels were last built from: version, caret, and `seq`.
    pub built: Option<(i32, usize, u32)>,
    /// Goes up when problems or a part's settings arrive, so the panels are built again.
    pub seq: u32,
    /// Where a tip's word was last drawn, at this version and caret: the tip stays there for a
    /// frame in which the writing has no caret (a press on one of its rows).
    pub word_at: std::cell::Cell<Option<((i32, usize), [f32; 4])>>,
}

/// A part's name and the `variant=` its line sets, if any.
pub type Drawn = (String, Option<String>);

/// The part the line of `t` draws: its name, and the variant the line sets besides the setting
/// being typed.
pub fn drawn(text: &str, t: &Typing) -> Drawn {
    let r = position::line_range(text, t.line);
    let rest = format!("{} {}", &text[r.start..t.start.clamp(r.start, r.end)], &text[t.end.clamp(r.start, r.end)..r.end]);
    let variant = given(&rest).into_iter().find(|(k, _)| k == "variant").map(|(_, v)| v);
    (t.name.clone(), variant)
}

/// The caret on a `:::` line that places a part, after its name: the setting being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Typing {
    /// 0-based body line.
    pub line: u32,
    pub name: String,
    /// Bytes of the typed setting in the text: from after the space to the caret.
    pub start: usize,
    pub end: usize,
    /// The key typed so far, and the value after its `=`, if any.
    pub key: String,
    pub value: Option<String>,
}

fn is_name(t: &str) -> bool {
    let mut b = t.bytes();
    b.next().is_some_and(|c| c.is_ascii_lowercase()) && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// The setting typed at `caret`, when it ends a token after a part's name on a `:::` line, past
/// no `:` of words. None anywhere else.
pub fn typing(text: &str, caret: usize) -> Option<Typing> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let ls = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let le = text[caret..].find('\n').map_or(text.len(), |i| caret + i);
    let t = &text[ls..le];
    let c = caret - ls;
    if !t.trim_start_matches([' ', '\t']).starts_with(":::") || !crate::part::names_something(t) {
        return None;
    }
    // The caret ends its token.
    if t[c..].chars().next().is_some_and(|ch| !ch.is_whitespace()) {
        return None;
    }
    let indent = t.len() - t.trim_start_matches([' ', '\t']).len();
    let colons = t[indent..].bytes().take_while(|&b| b == b':').count();
    let ns = indent + colons + (t[indent + colons..].len() - t[indent + colons..].trim_start().len());
    let ne = t[ns..].find(char::is_whitespace).map_or(t.len(), |i| ns + i);
    let name = &t[ns..ne];
    if !is_name(name) || c <= ne {
        return None;
    }
    if crate::part::refine_colon(t).is_some_and(|col| col < c) {
        return None;
    }
    let ts = t[..c].rfind(char::is_whitespace).map_or(0, |i| i + 1);
    if ts <= ne {
        return None;
    }
    let token = &t[ts..c];
    let (key, value) = match token.split_once('=') {
        Some((k, v)) => (k, Some(v)),
        None => (token, None),
    };
    if !(key.is_empty() && value.is_none()) && !is_name(key) {
        return None;
    }
    if value.is_some_and(|v| v.contains('"')) {
        return None;
    }
    Some(Typing {
        line: position::line_char(text, ls).0,
        name: name.to_string(),
        start: ls + ts,
        end: caret,
        key: key.to_string(),
        value: value.map(str::to_string),
    })
}

/// The settings a `:::` line gives, `key=value` and `key="value"`, in order.
pub fn given(line: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(eq) = rest.find('=') {
        let key_start = rest[..eq].rfind(char::is_whitespace).map_or(0, |i| i + 1);
        let key = &rest[key_start..eq];
        let after = &rest[eq + 1..];
        let (value, next) = if let Some(q) = after.strip_prefix('"') {
            match q.find('"') {
                Some(end) => (&q[..end], &q[end + 1..]),
                None => (q, ""),
            }
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        if is_name(key) {
            out.push((key.to_string(), value.to_string()));
        }
        rest = next;
    }
    out
}

/// The panels open now are the inline ones (or there are none).
pub fn showing(s: &State) -> bool {
    s.panels.first().is_some_and(|p| owns(&p.id))
}

/// Whether nothing else has the writing's keys: no other panel, screen or field.
fn free(s: &State) -> bool {
    s.panels.iter().all(|p| owns(&p.id))
        && s.part_wait.is_none()
        && !s.anchor_wait
        && !s.waiting_for_page
        && !s.field_live
        && !s.site_theme.open
        && !s.rubric.open
        && !s.parts.open
        && !s.drawer.open
        && !s.sites.open
        && !s.settings_open
        && s.jev_key_sheet.is_none()
        && s.split > 0.0
}

/// The caret moved, the text changed, or an answer came: the tip or the settings for where the
/// caret is now, or none. Asks for a part's settings the first time its name is typed after.
pub fn sync(s: &mut State) {
    if s.post.is_vimrc() {
        return;
    }
    if s.inline.uri != s.uri {
        s.inline = Inline { uri: s.uri.clone(), ..Inline::default() };
    }
    if !free(s) {
        return;
    }
    let (a, caret) = s.edit.range();
    let at = (s.version, caret, s.inline.seq);
    if showing(s) && s.inline.built == Some(at) {
        return;
    }
    s.inline.built = Some(at);
    let shown = showing(s);
    let clear = |s: &mut State| {
        if shown {
            s.panels.clear();
        }
    };
    if a != caret || s.inline.dismissed == Some((s.version, caret)) {
        return clear(s);
    }
    // The caret ends a line of words the server has more than one pick for.
    if let Some(p) = picks(s) {
        s.panels = vec![p];
        return;
    }
    // A setting being typed comes before a problem over it: the server marks `size=` or
    // `size=l` as unfinished or not allowed while it is still being typed.
    if let Some(t) = typing(&s.edit.text, caret) {
        let key = drawn(&s.edit.text, &t);
        match s.inline.parts.get(&key) {
            Some(Some(part)) => {
                if let Some(stack) = settings(part, &t, &s.edit.text) {
                    let keep = s.panels.first().filter(|p| p.id == COMPLETE).and_then(|p| p.active_id().map(str::to_string));
                    s.panels = stack;
                    if let (Some(id), 1) = (keep, s.panels.len())
                        && let Some(p) = s.panels.first_mut()
                    {
                        p.focus(&id);
                    }
                    return;
                }
            }
            // Asked about first; the tip waits for the answer.
            None if s.inline.failed.as_ref() != Some(&(s.version, key.clone())) => {
                clear(s);
                ask(s, &t, key);
                return;
            }
            _ => {}
        }
    }
    match tip(s).or_else(|| spelling(s)) {
        Some(p) => s.panels = vec![p],
        None => clear(s),
    }
}

/// The ghost's picks, the one shown lit; none for one pick.
fn picks(s: &State) -> Option<Panel> {
    let g = crate::state::showing(s).filter(|g| g.picks.len() > 1)?;
    let rows = g.picks.iter().enumerate().map(|(i, p)| Row::Item(Item::new(format!("pick:{i}"), crate::ghost::label(p)))).collect();
    let mut p = Panel::new(PICKS, "Picks", PICKS_WIDTH, rows);
    p.wraps = true;
    p.active = g.at;
    Some(p)
}

/// Pick `at` shown on the line, in the page, and lit in the panel.
fn choose(s: &mut State, at: usize) {
    crate::state::choose(s, at);
    if let Some(p) = s.panels.last_mut().filter(|p| p.id == PICKS) {
        p.active = at;
    }
}

/// The pick lit in the panel after `down` (or Up).
fn step_pick(s: &mut State, down: bool) {
    let Some(mut g) = s.ghost.clone() else { return };
    g.step(down);
    choose(s, g.at);
}

/// The misspelled word under the caret: its suggestions, then `Add word`. None until its
/// suggestions came (they are asked for here).
fn spelling(s: &mut State) -> Option<Panel> {
    let (_, list) = crate::spell::at_caret(s)?;
    let mut rows: Vec<Row> = list.into_iter().enumerate().map(|(i, w)| Row::Item(Item::new(format!("use:{i}"), w))).collect();
    if !rows.is_empty() {
        rows.push(Row::Sep);
    }
    rows.push(Row::Item(Item::new("add", "Add word")));
    let mut p = Panel::new(SPELL, "Spelling", SPELL_WIDTH, rows);
    p.wraps = true;
    Some(p)
}

/// One `rubric/part` for a part not asked about yet.
fn ask(s: &mut State, t: &Typing, key: Drawn) {
    if s.inline.asking.as_ref().is_some_and(|(_, n, _)| *n == key) {
        return;
    }
    let text = s.edit.text[position::line_range(&s.edit.text, t.line)].to_string();
    let clean = only_typing(&text, &t);
    let params = json!({ "uri": s.uri, "line": t.line });
    if let Some(id) = draft::send(s, "rubric/part", What::Complete, t.line, text, params) {
        s.inline.asking = Some((id, key, clean));
    }
}

/// Whether the line `text` holds nothing after the part's name but the setting being typed.
fn only_typing(text: &str, t: &Typing) -> bool {
    let ls = text.trim_start_matches([' ', '\t']);
    let after = ls.trim_start_matches(':').trim_start();
    let rest = after.strip_prefix(t.name.as_str()).unwrap_or(after);
    rest.split_whitespace().filter(|w| *w != typed_token(t)).count() == 0
}

fn typed_token(t: &Typing) -> String {
    match &t.value {
        Some(v) => format!("{}={v}", t.key),
        None => t.key.clone(),
    }
}

/// The site's parts changed (a part kept or removed, another theme): every part is asked
/// about again.
pub fn forget(s: &mut State) {
    s.inline.parts.clear();
    s.inline.asking = None;
    s.inline.failed = None;
    s.inline.seq += 1;
}

/// The answer to `ask`: the part's settings, kept by its name, or that the name places none.
pub fn answered(s: &mut State, id: i64, result: Result<Value, String>) {
    let Some((asked, name, clean)) = s.inline.asking.take() else { return };
    if asked != id {
        s.inline.asking = Some((asked, name, clean));
        return;
    }
    match result {
        Ok(v) if v.get("error").is_none() => match Part::parse(&v) {
            Some(part) => {
                s.inline.parts.insert(name, Some(part));
            }
            None if clean => {
                s.inline.parts.insert(name, None);
            }
            // A line with more on it may only be malformed: the name is asked again once the
            // text changes, and not kept as placing nothing.
            None => s.inline.failed = Some((s.version, name)),
        },
        _ => s.inline.failed = Some((s.version, name)),
    }
    s.inline.seq += 1;
    sync(s);
}

/// Problems or anything else the panels are built from changed.
pub fn changed(s: &mut State) {
    s.inline.seq += 1;
    sync(s);
}

/// The problem whose word holds the caret: its message, and its fix as a row.
fn tip(s: &State) -> Option<Panel> {
    let p = crate::problems::caret_problem(s)?;
    let mut rows = vec![Row::Text(p.message.clone())];
    if let Some(fix) = &p.fix {
        rows.push(Row::Item(Item::new("fix", fix.title.clone())));
    }
    Some(Panel::new(PROBLEM, "Problem", TIP_WIDTH, rows))
}

/// The value a setting draws with on `line`: the line's, else its default.
fn current<'a>(x: &'a crate::part::Setting, on_line: &'a [(String, String)]) -> Option<&'a str> {
    on_line.iter().find(|(k, _)| *k == x.name).map(|(_, v)| v.as_str()).or(x.default.as_deref())
}

/// The settings for what is typed, narrowed to the key typed so far; with its `=` typed, that
/// setting's values beside them, narrowed to the value typed. None when nothing is left, or the
/// value typed is the one value left.
fn settings(part: &Part, t: &Typing, text: &str) -> Option<Vec<Panel>> {
    let line = &text[position::line_range(text, t.line)];
    let on_line = given(line);
    let all: Vec<&crate::part::Setting> = part.settings.iter().chain(part.look.iter()).collect();
    let shown: Vec<&&crate::part::Setting> = match &t.value {
        Some(_) => all.iter().filter(|x| x.name == t.key).collect(),
        None => all.iter().filter(|x| x.name.starts_with(&t.key)).collect(),
    };
    if shown.is_empty() {
        return None;
    }
    let rows = shown.iter().map(|x| {
        let item = Item::new(format!("set:{}", x.name), x.name.clone()).value(current(x, &on_line).unwrap_or("none"));
        Row::Item(if x.values.is_empty() { item } else { item.more() })
    });
    let first = Panel::new(COMPLETE, "Settings", SETTINGS_WIDTH, rows.collect());
    let Some(typed) = &t.value else { return Some(vec![first]) };
    let x = shown[0];
    let values: Vec<&String> = x.values.iter().filter(|v| v.starts_with(typed.as_str())).collect();
    if values.is_empty() || (values.len() == 1 && values[0] == typed) {
        return None;
    }
    Some(vec![first, values_panel(x, &values, current(x, &on_line))])
}

fn values_panel(x: &crate::part::Setting, values: &[&String], now: Option<&str>) -> Panel {
    let rows = values.iter().map(|v| Row::Item(Item::new((*v).clone(), (*v).clone()).check(now == Some(v.as_str())))).collect();
    let mut p = Panel::new(VALUES, x.name.clone(), VALUES_WIDTH, rows);
    p.from = Some(0);
    if let Some(v) = now {
        p.focus(v);
    }
    p
}

/// Esc: the panel closes and stays closed until the caret or the text moves on. The picks go
/// with their ghost.
fn dismiss(s: &mut State) {
    s.inline.dismissed = Some((s.version, s.edit.range().1));
    if s.panels.iter().any(|p| p.id == PICKS) {
        crate::state::drop_ghost(s);
    }
    s.panels.clear();
}

/// A key while an inline panel is open. `Passed` leaves the panel and gives the key to the
/// writing, which builds the panel again for where the caret is after it.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> Taken {
    let Some(top) = s.panels.last().map(|p| p.id.clone()) else { return Taken::Passed };
    if top == PICKS {
        return pick_key(s, ev, tx);
    }
    if top == SPELL {
        // Ctrl+J and Ctrl+K step through the rows as Tab and Shift+Tab do.
        let ctrl = ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift;
        let step = match &ev.key {
            Key::Command('j') if ctrl => Some(true),
            Key::Command('k') if ctrl => Some(false),
            Key::Text(t) if ctrl && t == "j" => Some(true),
            Key::Text(t) if ctrl && t == "k" => Some(false),
            _ => None,
        };
        if let Some(down) = step {
            if let Some(p) = s.panels.last_mut() {
                p.step(down);
            }
            return Taken::Moved;
        }
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return Taken::Passed;
    }
    if top == SPELL {
        return match ev.key {
            Key::Tab => {
                if let Some(p) = s.panels.last_mut() {
                    p.step(!ev.mods.shift);
                }
                Taken::Moved
            }
            Key::Enter if !ev.mods.shift => {
                let Some(id) = s.panels.last().and_then(|p| p.active_id()).map(str::to_string) else { return Taken::Passed };
                act(s, SPELL, Taken::Chose(id.clone()), tx);
                Taken::Chose(id)
            }
            // In Vim's Insert, Esc is Vim's: it leaves Insert.
            Key::Escape if s.vim_on && s.vim.inserting() => Taken::Passed,
            Key::Escape => {
                dismiss(s);
                Taken::Closed
            }
            _ => Taken::Passed,
        };
    }
    if top == PROBLEM {
        return match ev.key {
            Key::Tab if !ev.mods.shift && s.panels.last().is_some_and(|p| p.rows.iter().any(|r| r.id() == Some("fix"))) => {
                act(s, PROBLEM, Taken::Chose("fix".into()), tx);
                Taken::Chose("fix".into())
            }
            Key::Escape => {
                dismiss(s);
                Taken::Closed
            }
            _ => Taken::Passed,
        };
    }
    match ev.key {
        Key::Escape if s.panels.len() > 1 => {
            s.panels.pop();
            Taken::Back
        }
        Key::Escape => {
            dismiss(s);
            Taken::Closed
        }
        Key::Left if !ev.mods.shift && s.panels.len() > 1 => {
            s.panels.pop();
            Taken::Back
        }
        Key::Up | Key::Down | Key::Tab => {
            let taken = panel::key(&mut s.panels, ev, "", false);
            crate::look::act(s, &top, taken.clone(), tx);
            taken
        }
        Key::Right | Key::Enter if !ev.mods.shift => {
            let Some(id) = s.panels.last().and_then(|p| p.active_id()).map(str::to_string) else { return Taken::Moved };
            let opens = top == COMPLETE && s.panels.last().and_then(Panel::row).is_some_and(|r| matches!(r, Row::Item(i) if i.more));
            if ev.key == Key::Right && !opens {
                return Taken::Moved;
            }
            act(s, &top, Taken::Chose(id.clone()), tx);
            Taken::Chose(id)
        }
        _ => Taken::Passed,
    }
}

/// A key while the picks are open: Up, Down, Ctrl+J and Ctrl+K step through them (in Vim's Insert
/// too), Tab and Return take the one shown, Esc closes them (in Vim's Insert, leaves Insert).
fn pick_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> Taken {
    let ctrl = ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift;
    let plain = !ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift && !ev.mods.cmd;
    let step = match &ev.key {
        Key::Command('j') if ctrl => Some(true),
        Key::Command('k') if ctrl => Some(false),
        Key::Text(t) if ctrl && t == "j" => Some(true),
        Key::Text(t) if ctrl && t == "k" => Some(false),
        Key::Down if plain => Some(true),
        Key::Up if plain => Some(false),
        _ => None,
    };
    if let Some(down) = step {
        step_pick(s, down);
        return Taken::Moved;
    }
    match ev.key {
        Key::Tab | Key::Enter if plain => {
            take(s, tx);
            Taken::Closed
        }
        Key::Escape if s.vim_on && s.vim.inserting() => Taken::Passed,
        Key::Escape => {
            dismiss(s);
            Taken::Closed
        }
        _ => Taken::Passed,
    }
}

/// The pick shown taken, as Tab takes a single one.
fn take(s: &mut State, tx: &mut Tx) {
    s.panels.clear();
    crate::state::tab(s, tx);
}

/// The pointer moved onto a row of an inline panel.
pub fn moved(s: &mut State, id: &str) {
    if id != PICKS {
        return;
    }
    let at = s.panels.last().and_then(|p| p.active_id()).and_then(|r| r.strip_prefix("pick:")).and_then(|n| n.parse().ok());
    if let Some(at) = at {
        choose(s, at);
    }
}

/// What an inline panel answered, by key or by a press.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    let Taken::Chose(row) = taken else { return };
    match id {
        PROBLEM => {
            s.panels.clear();
            if crate::problems::apply_fix(s) {
                crate::state::schedule_save(s, tx);
            }
        }
        SPELL => {
            s.panels.clear();
            if row == "add" {
                crate::spell::add_word(s);
            } else if let Some(n) = row.strip_prefix("use:").and_then(|n| n.parse().ok())
                && crate::spell::apply(s, n)
            {
                crate::state::schedule_save(s, tx);
            }
        }
        COMPLETE => {
            let Some(name) = row.strip_prefix("set:") else { return };
            let Some(t) = typing(&s.edit.text, s.edit.range().1) else { return };
            let Some(Some(part)) = s.inline.parts.get(&drawn(&s.edit.text, &t)) else { return };
            let Some(x) = part.settings.iter().chain(part.look.iter()).find(|x| x.name == name).cloned() else { return };
            if x.values.is_empty() {
                // Text and numbers are typed: the key and its `=` in place of what was typed.
                s.panels.clear();
                write_key(s, &t, name);
                return;
            }
            open_values(s, &t, &x, &row);
        }
        PICKS => {
            if let Some(n) = row.strip_prefix("pick:").and_then(|n| n.parse().ok()) {
                choose(s, n);
                take(s, tx);
                crate::state::schedule_save(s, tx);
            }
        }
        VALUES => {
            let Some(name) = s.panels.first().and_then(|f| f.active_id()).and_then(|r| r.strip_prefix("set:")).map(str::to_string) else { return };
            let Some(t) = typing(&s.edit.text, s.edit.range().1) else { return };
            s.panels.clear();
            set(s, &t, &name, &row);
        }
        _ => {}
    }
}

/// A setting's values beside the settings, at its row `row`, the one the line draws checked.
fn open_values(s: &mut State, t: &Typing, x: &crate::part::Setting, row: &str) {
    let line = s.edit.text[position::line_range(&s.edit.text, t.line)].to_string();
    let on_line = given(&line);
    let values: Vec<&String> = x.values.iter().collect();
    let mut p = values_panel(x, &values, current(x, &on_line));
    p.from = s.panels.first().and_then(|f| f.rows.iter().position(|r| r.id() == Some(row)));
    s.panels.truncate(1);
    s.panels.push(p);
}

/// For `--snap`: the settings at the caret with `name`'s values open beside them, from `part`.
pub fn show_values(s: &mut State, part: Part, name: &str) {
    s.inline.uri = s.uri.clone();
    let Some(t) = typing(&s.edit.text, s.edit.range().1) else { return };
    let key = drawn(&s.edit.text, &t);
    s.inline.parts.insert(key.clone(), Some(part));
    sync(s);
    let Some(Some(part)) = s.inline.parts.get(&key) else { return };
    let Some(x) = part.settings.iter().chain(part.look.iter()).find(|x| x.name == name).cloned() else { return };
    let row = format!("set:{name}");
    if let Some(first) = s.panels.first_mut() {
        first.focus(&row);
    }
    open_values(s, &t, &x, &row);
}

/// `key=` in place of the setting typed, the caret after it, as one undo step.
fn write_key(s: &mut State, t: &Typing, key: &str) {
    let typed = format!("{key}=");
    let (a, b) = (t.start, t.end);
    s.edit.undo_group(|e| {
        e.set_selection(a, b);
        e.insert(&typed);
        e.set_caret(a + typed.len());
    });
    crate::state::changed(s);
}

/// A value chosen: the server writes the line with it (as the part's menu does), the setting
/// being typed left out, and the app puts that line in place.
fn set(s: &mut State, t: &Typing, name: &str, value: &str) {
    let text = s.edit.text[position::line_range(&s.edit.text, t.line)].to_string();
    let params = json!({ "uri": s.uri, "line": t.line, "set": { "name": name, "value": value } });
    s.setting = true;
    draft::send(s, "rubric/part", What::Set, t.line, text, params);
}

/// Where a tip's word starts (a problem's or a misspelled one's), from the caret's left edge
/// `caret_x` on its line.
pub fn word_x(s: &State, caret_x: f32) -> f32 {
    let caret = s.edit.focus;
    let Some(start) = crate::problems::caret_problem(s).map(|p| p.start).or_else(|| crate::spell::caret_miss(s).map(|m| m.start)) else { return caret_x };
    let start = start.min(caret);
    // A word that wraps onto the caret's line starts at the line's start.
    let between = &s.edit.text[start..caret];
    if between.contains('\n') {
        return caret_x;
    }
    caret_x - draft::writing_width(between, s.writing_scale())
}

/// The `Asked` an answer came for: only `rubric/part` for the settings is this module's.
pub fn is_mine(asked: &Asked) -> bool {
    asked.what == What::Complete
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> Option<Typing> {
        typing(text, text.len())
    }

    #[test]
    fn a_setting_is_typed_after_a_space_past_the_parts_name() {
        let t = at_end("before\n::: quote ").unwrap();
        assert_eq!((t.line, t.name.as_str(), t.key.as_str(), t.value.as_deref()), (1, "quote", "", None));
        let t = at_end("::: quote size=large si").unwrap();
        assert_eq!((t.key.as_str(), t.value.as_deref()), ("si", None));
        let t = at_end("::: quote size=").unwrap();
        assert_eq!((t.key.as_str(), t.value.as_deref()), ("size", Some("")));
        let t = at_end("::: quote size=la").unwrap();
        assert_eq!(t.value.as_deref(), Some("la"));
        assert_eq!(&"::: quote size=la"[t.start..t.end], "size=la");
    }

    #[test]
    fn nothing_is_typed_on_the_name_in_words_after_a_colon_or_mid_token() {
        for text in ["::: quote", "::: quo", ":::", "::: new: a map ", "::: quote : bigger ", "plain words ", "::: theme ", "::: Quote "] {
            assert_eq!(at_end(text), None, "{text:?}");
        }
        assert_eq!(typing("::: quote size=large", 12), None, "mid-token");
        assert!(typing("::: quote si\nnext", 12).is_some(), "a token ending its line");
    }

    #[test]
    fn the_lines_settings_are_read_quoted_or_not() {
        assert_eq!(given("::: quote size=large cite=\"A b\" : x"), vec![("size".into(), "large".into()), ("cite".into(), "A b".into())]);
        assert!(given("::: quote").is_empty());
    }

    fn part() -> Part {
        let v = json!({ "name": "quote", "settings": [
            { "name": "size", "type": "choice", "values": ["normal", "large"], "default": "normal" },
            { "name": "align", "type": "choice", "values": ["left", "center"], "default": "left" },
            { "name": "cite", "type": "text" }
        ], "look": [{ "name": "shadow", "type": "choice", "values": ["none", "soft"], "default": "none" }] });
        Part::parse(&v).unwrap()
    }

    fn ids(p: &Panel) -> Vec<String> {
        p.rows.iter().filter_map(|r| r.id().map(str::to_string)).collect()
    }

    #[test]
    fn the_settings_narrow_to_the_key_typed_and_show_the_lines_values() {
        let text = "::: quote size=large ";
        let stack = settings(&part(), &at_end(text).unwrap(), text).unwrap();
        assert_eq!(ids(&stack[0]), ["set:size", "set:align", "set:cite", "set:shadow"]);
        let Row::Item(size) = &stack[0].rows[0] else { panic!() };
        assert_eq!(size.note.as_deref(), Some("large"), "the line's value");
        let text = "::: quote s";
        let stack = settings(&part(), &at_end(text).unwrap(), text).unwrap();
        assert_eq!(ids(&stack[0]), ["set:size", "set:shadow"]);
        assert!(settings(&part(), &at_end("::: quote x").unwrap(), "::: quote x").is_none());
    }

    #[test]
    fn the_settings_are_kept_by_the_part_and_the_variant_its_line_sets() {
        let text = "::: ticket variant=worn ";
        let key = drawn(text, &at_end(text).unwrap());
        assert_eq!(key, ("ticket".to_string(), Some("worn".to_string())));
        let plain = "::: ticket ";
        assert_ne!(drawn(plain, &at_end(plain).unwrap()), key, "the plain part's settings are another entry");
        let typed = "::: ticket variant=wo";
        assert_eq!(drawn(typed, &at_end(typed).unwrap()).1, None, "a variant still being typed is not the line's yet");
        let before = "::: ticket we variant=worn";
        assert_eq!(drawn(before, &typing(before, 13).unwrap()).1.as_deref(), Some("worn"), "set after the caret");
    }

    #[test]
    fn with_its_equals_typed_a_settings_values_show_beside_it() {
        let text = "::: quote size=";
        let stack = settings(&part(), &at_end(text).unwrap(), text).unwrap();
        assert_eq!(stack.len(), 2);
        assert_eq!(ids(&stack[1]), ["normal", "large"]);
        let text = "::: quote size=l";
        assert_eq!(ids(&settings(&part(), &at_end(text).unwrap(), text).unwrap()[1]), ["large"]);
        let text = "::: quote size=large";
        assert!(settings(&part(), &at_end(text).unwrap(), text).is_none(), "a whole value is left alone");
    }
}

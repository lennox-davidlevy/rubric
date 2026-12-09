//! A placed part's line: Tab asks the server what the part is (`rubric/part`) and what its
//! drafts are (`rubric/draft`), and opens the design's `part-menu`: the part's settings, its
//! look, a line of words, Change… (a new variant), its takes, and Remove. A setting's change
//! is the server's to write (`rubric/part` with `set`); the app puts the answer's line in
//! place. Neovim's `act_own` (`editors/nvim/lua/rubric/drafts.lua`) is the model.

use rune::{Key, TextEdit, Tx};
use serde_json::{Value, json};

use crate::draft::{self, Asked, Open, View, What, find, readable};
use crate::panel::{Item, Panel, Row, Taken};
use crate::position;
use crate::state::{self, State};

/// The panels' ids: the part's menu, a choice of more than four values, Change…, Remove….
pub const PART: &str = "part";
pub const CHOICES: &str = "part-choices";
pub const CHANGE: &str = "change";
pub const REMOVE: &str = "remove";
/// A frame part's `On`: the kinds of page it shows on.
pub const ON: &str = "part-on";
/// A figure's Alter image…: its mode and words; and its takes, when they do not fit a row.
pub const ALTER: &str = "alter";
pub const ALTER_TAKES: &str = "alter-takes";
/// Alter image…'s modes, as the server names them.
const ALTER_MODES: [&str; 3] = ["photo", "motion", "vector"];

/// A choice with more values than this is a second panel of items, not a row of segments.
const SEGMENTS: usize = 4;
const WIDTH: f32 = 276.0;
/// `Row::Seg`'s label column, and the room each pill keeps around its word (its border in it).
const SEG_LABEL: f32 = 56.0;
const SEG_AIR: f32 = 14.0;
/// The segments' track inside a `WIDTH` panel: the surface's padding and border, the row's
/// padding (10, 6) and gap (8), the label column, and the track's own padding (2 a side).
const SEG_TRACK: f32 = WIDTH - 2.0 * (crate::panel::PAD + crate::panel::BORDER) - 10.0 - 6.0 - 8.0 - SEG_LABEL - 2.0 * 2.0;
/// The gap between two pills.
const SEG_GAP: f32 = 2.0;
/// The choices panel's least width, and its item row's room beside the word: padding (10, 8),
/// two gaps, the check, and the surface's padding and border.
const CHOICES_WIDTH: f32 = 220.0;
const CHOICES_AIR: f32 = 10.0 + 8.0 + 2.0 * 8.0 + 12.0 + 2.0 * (crate::panel::PAD + crate::panel::BORDER);

/// Whether a label and its choices sit on one row of segments without crowding.
fn fits_segments(label: &str, choices: &[String]) -> bool {
    choices.len() <= SEGMENTS
        && draft::caption_width(label) <= SEG_LABEL
        && choices.iter().map(|c| draft::caption_width(c) + SEG_AIR).sum::<f32>() + SEG_GAP * (choices.len().saturating_sub(1)) as f32 <= SEG_TRACK
}

pub fn owns(id: &str) -> bool {
    matches!(id, PART | CHOICES | CHANGE | REMOVE | ON | ALTER | ALTER_TAKES)
}

/// What `rubric/part` answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    /// "catalog", "own" or "variant".
    pub kind: String,
    pub variant: Option<Variant>,
    /// Every block on the site drawing it, this one with them.
    pub blocks: u32,
    pub settings: Vec<Setting>,
    pub look: Vec<Setting>,
    /// The block's closing line, when it has one, as the line was when asked.
    pub close: Option<u32>,
    /// A frame part, in rubric.md: never added to every site.
    pub frame: bool,
    /// A frame part's kinds of page: where it shows, by default, and where it may.
    pub scope: Option<Scope>,
    /// The header: its `sticky` reads `Position`, and `Contents` opens its links.
    pub contents: bool,
    /// A figure: its picture's takes in Alter image….
    pub alter: Option<Alter>,
}

/// What `rubric/part` and `rubric/alter` say of a figure's picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Alter {
    /// Why it cannot be altered.
    pub why: Option<String>,
    /// Antigravity is there for Photo.
    pub photo: bool,
    /// "none", "running", "ready" or "failed".
    pub status: String,
    pub started: u64,
    pub message: Option<String>,
    pub mode: Option<String>,
    /// The takes ready, and the one on screen (0: the original).
    pub takes: u32,
    pub take: u32,
    /// The kept media it changes.
    pub of: Option<String>,
}

impl Alter {
    pub fn parse(v: &Value) -> Option<Alter> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let num = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Some(Alter {
            why: text("why"),
            photo: v.get("photo").and_then(Value::as_bool).unwrap_or(false),
            status: text("status")?,
            started: num("started"),
            message: text("message"),
            mode: text("mode"),
            takes: num("takes") as u32,
            take: num("take") as u32,
            of: text("of"),
        })
    }

    /// The mode Alter image… opens on: the last one used, else Photo when there is a way to.
    fn mode(&self) -> usize {
        let last = self.mode.as_deref().and_then(|m| ALTER_MODES.iter().position(|x| *x == m));
        last.unwrap_or(if self.photo { 0 } else { 1 })
    }

    /// Its takes as a row: Original and each take, as segments when they fit.
    fn takes_row(&self) -> Row {
        let choices: Vec<String> = std::iter::once("Original".to_string()).chain((1..=self.takes).map(|n| n.to_string())).collect();
        if fits_segments("Take", &choices) {
            Row::Seg { id: "alter-take".into(), label: "Take".into(), choices, on: self.take as usize }
        } else {
            Row::Item(Item::new("alter-takes", "Take").note(take_name(self.take)).more())
        }
    }
}

/// "Original", or "Take 2".
fn take_name(n: u32) -> String {
    if n == 0 { "Original".into() } else { format!("Take {n}") }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pub value: Vec<String>,
    pub default: Vec<String>,
    pub allowed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variant {
    pub of: String,
    pub name: String,
    pub everywhere: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    pub name: String,
    /// What it takes: none for text and numbers.
    pub values: Vec<String>,
    pub default: Option<String>,
    /// What the line sets.
    pub value: Option<String>,
}

impl Setting {
    pub fn parse(v: &Value) -> Option<Setting> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Setting {
            name: text("name")?,
            values: v.get("values").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            default: text("default"),
            value: text("value"),
        })
    }

    /// The value the line draws with: its own, else the default.
    fn shown(&self) -> Option<&str> {
        self.value.as_deref().or(self.default.as_deref())
    }

    /// A draft's setting before it is kept, to read and not to set: its values, else its default.
    pub fn drafted_row(&self) -> Row {
        let what = if self.values.is_empty() { self.default.clone().unwrap_or_default() } else { self.values.join(", ") };
        Row::Item(Item::new(format!("drafted:{}", self.name), readable(&self.name)).value(what.replace('-', " ")).off())
    }

    fn row(&self) -> Row {
        self.row_as(readable(&self.name))
    }

    /// Its row under `label`: segments when they fit, else an item that opens the choices.
    fn row_as(&self, label: String) -> Row {
        let id = format!("set:{}", self.name);
        if self.values.is_empty() {
            return Row::Field { id, label: Some(label), placeholder: "None".into(), value: self.value.clone().unwrap_or_default(), prompt: false };
        }
        let on = self.shown().and_then(|v| self.values.iter().position(|x| x == v)).unwrap_or(0);
        let choices: Vec<String> = self.values.iter().map(|v| readable(v)).collect();
        if fits_segments(&label, &choices) {
            Row::Seg { id, label, choices, on }
        } else {
            Row::Item(Item::new(id, label).note(self.values.get(on).map(|v| readable(v)).unwrap_or_default()).more())
        }
    }
}

impl Part {
    pub fn parse(v: &Value) -> Option<Part> {
        let list = |k: &str| v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Setting::parse).collect()).unwrap_or_default();
        Some(Part {
            name: v.get("name")?.as_str()?.to_string(),
            kind: v.get("kind").and_then(Value::as_str).unwrap_or("catalog").to_string(),
            variant: v.get("variant").and_then(|x| Some(Variant {
                of: x.get("of")?.as_str()?.to_string(),
                name: x.get("name")?.as_str()?.to_string(),
                everywhere: x.get("everywhere").and_then(Value::as_bool).unwrap_or(false),
            })),
            blocks: v.get("uses").and_then(|u| u.get("blocks")).and_then(Value::as_u64).unwrap_or(0) as u32,
            settings: list("settings"),
            look: list("look"),
            close: v.get("close").and_then(Value::as_u64).map(|n| n as u32),
            frame: v.get("place").and_then(Value::as_str) == Some("site"),
            scope: v.get("scope").map(|x| {
                let kinds = |k: &str| x.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
                Scope { value: kinds("value"), default: kinds("default"), allowed: kinds("allowed") }
            }),
            contents: false,
            alter: v.get("alter").and_then(Alter::parse),
        })
    }

    fn setting_mut(&mut self, name: &str) -> Option<&mut Setting> {
        self.settings.iter_mut().chain(self.look.iter_mut()).find(|x| x.name == name)
    }

    fn setting(&self, name: &str) -> Option<&Setting> {
        self.settings.iter().chain(self.look.iter()).find(|x| x.name == name)
    }

    /// "Quote", or "Quote · torn-edge" for a variant.
    fn title(&self) -> String {
        match &self.variant {
            Some(v) => format!("{} · {}", readable(&v.of), v.name),
            None => readable(&self.name),
        }
    }
}

/// The key that removes: Cmd+Backspace on the Mac, Ctrl+Delete elsewhere.
pub fn remove_key() -> Key {
    if cfg!(target_os = "macos") { Key::Backspace } else { Key::Delete }
}

/// A `:::` line that names something: not a closer, not `new:`, not the theme line.
pub fn names_something(line: &str) -> bool {
    let t = line.trim_start_matches([' ', '\t']);
    let after = t.trim_start_matches(':');
    if t.len() - after.len() < 3 {
        return false;
    }
    let words = after.trim();
    !words.is_empty() && !draft::is_new_line(line) && words != "theme" && !words.starts_with("theme ")
}

/// Where the words after a lone `:` start on a `:::` line: the byte of that `:`, outside any
/// quoted value and with a space before it.
pub fn refine_colon(line: &str) -> Option<usize> {
    let t = line.trim_start_matches([' ', '\t']);
    let start = line.len() - t.len() + (t.len() - t.trim_start_matches(':').len());
    let mut quoted = false;
    let mut prev = b' ';
    for (i, b) in line.bytes().enumerate().skip(start) {
        match b {
            b'"' => quoted = !quoted,
            b':' if !quoted && prev.is_ascii_whitespace() => return Some(i),
            _ => {}
        }
        prev = b;
    }
    None
}

/// The line without the words after its `:`.
pub fn lead(line: &str) -> &str {
    refine_colon(line).map_or(line, |c| &line[..c]).trim_end()
}

/// The line `at` becomes `new` as one undo step, the caret at its end.
pub fn set_line(edit: &mut TextEdit, at: u32, new: &str) {
    let r = position::line_range(&edit.text, at);
    let new = new.to_string();
    edit.undo_group(|e| {
        e.set_selection(r.start, r.end);
        e.insert(&new);
        e.set_caret(r.start + new.len());
    });
}

/// The part's line `at` and its closer `close` go, as one undo step; what is between stays.
/// The caret goes to where the line was. Without a closer, the line alone goes.
pub fn unwrap(edit: &mut TextEdit, at: u32, close: Option<u32>) {
    let closer = close.filter(|&c| c > at).filter(|&c| {
        let r = position::line_range(&edit.text, c);
        let t = edit.text[r].trim();
        t.len() >= 3 && t.bytes().all(|b| b == b':')
    });
    let cut = |text: &str, line: u32| -> (usize, usize) {
        let r = position::line_range(text, line);
        // The line goes with its newline; the last line takes the one before it.
        if r.end < text.len() { (r.start, r.end + 1) } else { (r.start.saturating_sub(1), r.end) }
    };
    let first = cut(&edit.text, at);
    edit.undo_group(|e| {
        if let Some(c) = closer {
            let (a, b) = cut(&e.text, c);
            e.set_selection(a, b);
            e.insert("");
        }
        e.set_selection(first.0, first.1);
        e.insert("");
        let caret = first.0.min(e.text.len());
        e.set_caret(caret);
    });
}

/// Both requests sent together for a `:::` line that names something: whichever answers first
/// waits for the other; if `rubric/part` says there is no part, the words menu opens and the
/// draft's answer is dropped.
#[derive(Clone, Debug)]
pub struct Pending {
    pub line: u32,
    pub text: String,
    pub change: bool,
    pub part_id: i64,
    pub draft_id: i64,
    pub part: Option<Part>,
    pub view: Option<View>,
}

/// Tab or right-click on a `:::` line that names something: asks `rubric/part` and `rubric/draft`
/// together. `change` when Tab took a pick that asks for a change. False on any other line.
pub fn tab(s: &mut State, change: bool, tx: &mut Tx) -> bool {
    let (line, text) = draft::caret_line(s);
    if !names_something(text) {
        return false;
    }
    let text = text.to_string();
    state::start_look(s);
    let part_id = draft::send(s, "rubric/part", What::Part(change), line, text.clone(), json!({ "uri": s.uri, "line": line }));
    let draft_id = draft::send(s, "rubric/draft", What::PartLook(change), line, text.clone(), draft::params(None, &s.uri, line));
    s.part_wait = part_id.zip(draft_id).map(|(part_id, draft_id)| Pending {
        line, text, change, part_id, draft_id, part: None, view: None,
    });
    tx.text_line("editor", s.edit.focus, |s: &mut State, line, _| state::anchor_from_line(s, line));
    true
}

/// The answers to `rubric/part` and the line's drafts, and to a setting's change.
pub fn answered(s: &mut State, id: i64, asked: Asked, answer: Value) {
    match asked.what {
        What::Part(_) => {
            if !s.part_wait.as_ref().is_some_and(|w| w.part_id == id) {
                return;
            }
            if !still_there(s, &asked) {
                s.part_wait = None;
                return;
            }
            let Some(part) = Part::parse(&answer) else {
                // No part: words the catalog has no part for, or a part the site lacks.
                s.part_wait = None;
                return crate::insert::words_menu(s, asked);
            };
            let ready = {
                let w = s.part_wait.as_mut().unwrap();
                w.part = Some(part);
                w.view.is_some()
            };
            if ready && let Some(w) = s.part_wait.take() {
                open_part_menu(s, w, asked);
            }
        }
        What::PartLook(_) => {
            if !s.part_wait.as_ref().is_some_and(|w| w.draft_id == id) {
                return;
            }
            if !still_there(s, &asked) {
                s.part_wait = None;
                return;
            }
            let view = View::parse(&answer).unwrap_or_default();
            let ready = {
                let w = s.part_wait.as_mut().unwrap();
                w.view = Some(view);
                w.part.is_some()
            };
            if ready && let Some(w) = s.part_wait.take() {
                open_part_menu(s, w, asked);
            }
        }
        What::Set => {
            let at = find(&s.edit.text, asked.line, &asked.text);
            if draft::replace(&mut s.edit, &asked, &answer) {
                if let (Some(open), Some(at)) = (s.view.as_mut(), at) {
                    open.asked.line = at;
                    open.asked.text = s.edit.text[position::line_range(&s.edit.text, at)].to_string();
                }
                state::rewritten(s);
            }
            if let Some((name, value)) = s.set_next.take() {
                send_set(s, &name, &value);
            }
        }
        What::Parts => crate::insert::parts_answered(s, asked, answer),
        _ => {}
    }
}

/// The caret is still on the line asked about, which reads as it did.
fn still_there(s: &State, asked: &Asked) -> bool {
    let (line, text) = draft::caret_line(s);
    text == asked.text && find(&s.edit.text, asked.line, &asked.text) == Some(line)
}

fn open_part_menu(s: &mut State, w: Pending, asked: Asked) {
    let (Some(mut part), Some(view)) = (w.part, w.view) else { return };
    part.contents = part.frame && crate::rubric::is_doc(s)
        && s.rubric.frame.as_ref().and_then(|f| f.part(&part.name)).map_or(part.name == "header", |p| p.family() == "header");
    s.drafter = view.drafter.clone().or(s.drafter.take());
    s.drafter_tool = view.drafter_tool.clone().or(s.drafter_tool.take());
    s.drafter_note = view.drafter_note.clone().or(s.drafter_note.take());
    let open = Open { view, asked: Asked { what: What::Look, ..asked }, take_before: None, tools: None, offer: None, offer_for: None, part: Some(part) };
    let anchor = state::keep_anchor(s);
    crate::look::close_panels(s);
    s.anchor = anchor;
    let Some(p) = panel(s, &open) else { return };
    let changes = open.view.of.is_some();
    s.panels = vec![p];
    s.view = Some(open);
    if w.change && changes {
        open_change(s, None);
        s.focus_field = true;
    }
}

/// A setting's values as a list, the one shown checked and focused: as wide as its longest.
pub fn choices(part: &Part, name: &str) -> Option<Panel> {
    let x = part.setting(name)?;
    let rows = x.values.iter().map(|v| Row::Item(Item::new(v.clone(), readable(v)).check(x.shown() == Some(v.as_str())))).collect();
    let widest = x.values.iter().map(|v| draft::ui_width(&readable(v), 13.0)).fold(0.0, f32::max);
    let mut p = Panel::new(CHOICES, readable(&x.name), (widest + CHOICES_AIR).max(CHOICES_WIDTH).ceil(), rows);
    if let Some(v) = x.shown() {
        p.focus(v);
    }
    Some(p)
}

/// The part's menu, by where its drafts are.
pub fn panel(s: &State, open: &Open) -> Option<Panel> {
    let part = open.part.as_ref()?;
    let chip = draft::chip(s, open);
    let (rows, width) = rows(part, &open.view, chip.as_ref());
    Some(Panel::new(PART, part.title(), width, rows))
}

/// The rows of a part's menu: while a take of it (or of a new variant) drafts or waits, the
/// draft's rows with a way back; otherwise its settings, look, words, Change…, what its kind
/// offers, and Remove.
pub fn rows(part: &Part, view: &View, chip: Option<&draft::Note>) -> (Vec<Row>, f32) {
    let with_chip = |i: Item| match chip {
        Some(c) => i.drafter(c),
        None => i,
    };
    let reroll = || Row::Item(with_chip(Item::new("reroll", "Reroll").key(Key::Command('r'))));
    let notes = || Row::Item(Item::new("notes", "Reroll with changes…").more());
    // Throws away the take or variant drafting, ready or failed, as a `new:` line's Cancel does.
    let back = || Row::Item(Item::new("cancel", "Cancel"));
    let title = part.title();
    match view.status.as_deref() {
        Some("drafting") => {
            return (vec![
                Row::Item(Item::new("stop", "Stop").key(Key::Command('.'))),
                Row::Sep,
                back(),
            ], 250.0);
        }
        Some("ready") => {
            let mut rows = vec![Row::Item(Item::new("keep", "Keep").key(Key::Enter)), reroll(), notes()];
            if view.takes >= 2 {
                rows.push(Row::Item(Item::new("takes", format!("Takes ({})", view.takes)).more()));
            }
            // The take's settings, the ones it adds with them, to try before keeping it.
            if !part.settings.is_empty() {
                rows.push(Row::Sep);
                rows.extend(part.settings.iter().map(Setting::row));
            }
            rows.extend([Row::Sep, back()]);
            return (rows, if part.settings.is_empty() { 250.0 } else { WIDTH });
        }
        Some("failed") => {
            let why = view.message.as_deref().map_or_else(|| "No reason given".into(), readable);
            let retry = Row::Item(with_chip(Item::new("retry", "Retry").key(Key::Command('r'))));
            return (vec![Row::Title(format!("{title} failed")), Row::Text(why), retry, notes(), Row::Sep, back()], 270.0);
        }
        _ => {}
    }
    // A take of the figure's picture being made, or ready to look at and keep.
    if let Some(a) = &part.alter {
        let cancel = || Row::Item(Item::new("alter-cancel", "Cancel"));
        match a.status.as_str() {
            "running" => return (vec![cancel()], 250.0),
            "ready" => {
                let mut rows = vec![Row::Item(Item::new("alter-keep", "Keep").key(Key::Enter))];
                if a.of.is_some() {
                    rows.push(Row::Item(Item::new("alter-keep-new", "Keep as new")));
                }
                rows.push(Row::Item(Item::new("alter-reroll", "Reroll").key(Key::Command('r'))));
                rows.extend([a.takes_row(), Row::Sep, cancel()]);
                return (rows, WIDTH);
            }
            "failed" => {
                let why = a.message.as_deref().map_or_else(|| "No reason given".into(), readable);
                return (vec![
                    Row::Title("Picture not altered".into()),
                    Row::Text(why),
                    Row::Item(Item::new("alter-reroll", "Retry").key(Key::Command('r'))),
                    Row::Sep,
                    cancel(),
                ], 270.0);
            }
            _ => {}
        }
    }
    // The header's sticky is where it sits as the page scrolls.
    let mut rows: Vec<Row> = part.settings.iter().map(|x| if part.contents && x.name == "sticky" { x.row_as("Position".into()) } else { x.row() }).collect();
    // A hairline only between groups: none at the menu's top.
    let sep = |rows: &mut Vec<Row>| if !rows.is_empty() { rows.push(Row::Sep) };
    if let Some(sc) = &part.scope {
        rows.push(Row::Item(Item::new("on", "On").note(crate::rubric::caption(&sc.value, &sc.allowed)).more()));
        if part.contents {
            rows.push(Row::Item(Item::new("contents", "Contents").more()));
        }
    }
    if !part.look.is_empty() {
        sep(&mut rows);
        rows.push(Row::Head { name: "Look".into(), note: String::new() });
        rows.extend(part.look.iter().map(Setting::row));
    }
    sep(&mut rows);
    rows.extend([Row::Field { id: "words".into(), label: None, placeholder: "In words: bigger, centered".into(), value: String::new(), prompt: false }]);
    let changes = view.of.is_some();
    let own = part.kind != "catalog";
    if changes || own || part.alter.is_some() {
        rows.push(Row::Sep);
    }
    if changes {
        rows.push(Row::Item(Item::new("change", "Change…").more()));
    }
    if let Some(a) = &part.alter {
        let item = Item::new("alter", "Alter image…");
        rows.push(Row::Item(match &a.why {
            Some(why) => item.note(why.clone()).off(),
            None => item.more(),
        }));
    }
    if own && changes {
        if view.takes >= 2 {
            rows.push(Row::Item(Item::new("takes", format!("Takes ({})", view.takes)).more()));
        }
        rows.push(reroll());
        rows.push(notes());
    }
    match &part.variant {
        Some(v) => {
            rows.push(Row::Sep);
            let every = if v.everywhere { format!("Every {} plain", v.of) } else { format!("Every {} as {}", v.of, v.name) };
            rows.push(Row::Item(Item::new("everywhere", every)));
            rows.push(Row::Item(Item::new("plain", "Revert to original")));
        }
        None if part.kind == "own" && !part.frame => rows.push(Row::Item(Item::new("global", "Add to every site"))),
        None => {}
    }
    rows.push(Row::Sep);
    rows.push(Row::Item(if own {
        Item::new("remove-ask", "Remove…").danger().key(remove_key()).more()
    } else {
        Item::new("remove", "Remove").danger().key(remove_key())
    }));
    (rows, WIDTH)
}

/// What a part's panel (`id`) answered.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    let Some(open) = s.view.clone() else { return };
    let Some(part) = open.part.clone() else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else {
        s.panels.clear();
        return draft::closed(s, false);
    };
    match (id, taken) {
        (PART, Taken::Set(row, n)) if row == "alter-take" => send_alter(s, "take", json!({ "to": n })),
        (ALTER, Taken::Set(..)) => {}
        (PART, Taken::Set(row, n)) => {
            let Some(name) = row.strip_prefix("set:") else { return };
            let Some(value) = part.setting(name).and_then(|x| x.values.get(n)).map(|v| v.to_string()) else { return };
            send_set(s, name, &value);
        }
        (PART, Taken::Submitted(row, words)) if row == "words" => {
            let new = match words.trim() {
                "" => lead(&open.asked.text).to_string(),
                w => format!("{} : {w}", lead(&open.asked.text)),
            };
            close(s);
            set_line(&mut s.edit, line, &new);
            state::changed(s);
        }
        (PART, Taken::Submitted(row, value)) => {
            if let Some(name) = row.strip_prefix("set:") {
                send_set(s, name, value.trim());
            }
        }
        (PART, Taken::Chose(row)) => match row.as_str() {
            "change" => open_change(s, None),
            "alter" => open_alter(s),
            "alter-keep" | "alter-keep-new" => {
                send_alter(s, "keep", json!({ "asNew": row == "alter-keep-new" }));
                close(s);
            }
            "alter-reroll" => send_alter(s, "reroll", json!({})),
            "alter-cancel" => {
                send_alter(s, "cancel", json!({}));
                close(s);
            }
            "alter-takes" => {
                let Some(a) = &part.alter else { return };
                let rows = (0..=a.takes).map(|n| Row::Item(Item::new(n.to_string(), take_name(n)).check(n == a.take))).collect();
                draft::second(s, Panel::new(ALTER_TAKES, "Takes", 220.0, rows), "alter-takes");
            }
            "on" => {
                let Some(sc) = &part.scope else { return };
                draft::second(s, Panel::new(ON, "On", crate::rubric::SCOPE_WIDTH, crate::rubric::scope_rows(&sc.value, &sc.allowed)), "on");
            }
            "contents" => {
                close(s);
                crate::rubric::open_links(s, tx);
            }
            "remove" => {
                close(s);
                unwrap(&mut s.edit, line, part.close.and_then(|c| c.checked_sub(open.asked.line)).map(|d| line + d));
                state::changed(s);
                draft::flash(s, "Removed", draft::Tone::Ink, format!("{}, from this block", part.title()));
            }
            "remove-ask" => {
                let blocks = part.blocks.max(1);
                let rows = vec![
                    Row::Title(format!("{} is in {blocks} block{}", part.title(), if blocks == 1 { "" } else { "s" })),
                    Row::Item(Item::new("keep", "Keep")),
                    Row::Item(Item::new("unwrap", "Remove from this block")),
                    Row::Sep,
                    Row::Item(Item::new("remove-site", "Remove from site").danger()),
                ];
                draft::second(s, Panel::new(REMOVE, "Remove", 250.0, rows), "remove-ask");
            }
            "global" => {
                draft::ask_then_say(s, "keep", line, open.asked.text.clone(), json!({ "global": true }), "Kept", format!("{}, in every site", part.title()));
                close(s);
            }
            "everywhere" => {
                let on = !part.variant.as_ref().is_some_and(|v| v.everywhere);
                draft::ask(s, "everywhere", What::Act, line, open.asked.text.clone(), json!({ "on": on }));
                close(s);
            }
            "plain" => {
                draft::ask(s, "plain", What::Act, line, open.asked.text.clone(), json!({}));
                close(s);
            }
            name if name.starts_with("set:") => {
                let Some(p) = choices(&part, &name[4..]) else { return };
                draft::second(s, p, name);
            }
            // The draft's own rows: as on a `new:` line.
            _ => draft::act(s, draft::MENU, Taken::Chose(row), tx),
        },
        (PART | CHANGE | ALTER, Taken::Chip(row)) => draft::act(s, draft::MENU, Taken::Chip(row), tx),
        (ON, Taken::Chose(row)) => {
            let Some(sc) = part.scope.clone() else { return };
            let next = crate::rubric::toggled(&sc.value, &sc.allowed, &sc.default, &row);
            if next == sc.value {
                return;
            }
            if let Some(p) = s.view.as_mut().and_then(|o| o.part.as_mut()).and_then(|p| p.scope.as_mut()) {
                p.value = next.clone();
            }
            if let Some(panel) = s.panels.get_mut(1).filter(|p| p.id == ON) {
                panel.rows = crate::rubric::scope_rows(&next, &sc.allowed);
            }
            send_set(s, crate::rubric::SCOPE_KEY, &next.join(","));
        }
        (ON, Taken::Back) => {
            s.panels.truncate(1);
        }
        (ALTER_TAKES, Taken::Chose(n)) => {
            s.panels.truncate(1);
            if let Ok(n) = n.parse::<u32>() {
                send_alter(s, "take", json!({ "to": n }));
            }
        }
        (ALTER | ALTER_TAKES, Taken::Back) => {
            s.panels.truncate(1);
        }
        (ALTER, Taken::Submitted(..) | Taken::Chose(_)) => {
            let words = crate::post::sanitize_single_line(&s.field.text).trim().to_string();
            if words.is_empty() {
                return;
            }
            let mode = s.panels.get(1).and_then(|p| p.rows.iter().find_map(|r| match r {
                Row::Seg { id, on, .. } if id == "alter-mode" => Some(*on),
                _ => None,
            })).unwrap_or(0);
            let mut extra = json!({ "mode": ALTER_MODES[mode.min(2)], "prompt": words });
            if let Some(c) = draft::choice_for(s, &open.asked.text) {
                extra["drafter"] = c.json();
            }
            send_alter(s, "build", extra);
            close(s);
        }
        (CHOICES, Taken::Chose(value)) => {
            let Some(row) = s.panels.first().and_then(|p| second_from(s, p)) else { return };
            s.panels.truncate(1);
            if let Some(name) = row.strip_prefix("set:") {
                send_set(s, name, &value);
            }
            tx.focus("editor", false);
        }
        (CHANGE, Taken::Submitted(..) | Taken::Chose(_)) => {
            let words = crate::post::sanitize_single_line(&s.field.text).trim().to_string();
            if words.is_empty() {
                return;
            }
            // The words go after the line's ":", in place of any there, and the draft
            // starts from them; a drafter chosen for the line goes with it.
            let new = format!("{} : {words}", lead(&open.asked.text));
            let mut extra = json!({ "variant": true });
            if let Some(c) = draft::choice_for(s, &open.asked.text) {
                extra["drafter"] = c.json();
            }
            close(s);
            set_line(&mut s.edit, line, &new);
            state::changed(s);
            let mut p = draft::params(Some("build"), &s.uri, line);
            if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
                p.extend(e.clone());
            }
            draft::send(s, "rubric/draft", What::Build, line, new, p);
        }
        (REMOVE, Taken::Chose(row)) => match row.as_str() {
            "keep" => {
                s.panels.truncate(1);
                tx.focus("editor", false);
            }
            "unwrap" => {
                close(s);
                unwrap(&mut s.edit, line, part.close.and_then(|c| c.checked_sub(open.asked.line)).map(|d| line + d));
                state::changed(s);
                draft::flash(s, "Removed", draft::Tone::Ink, format!("{}, from this block", part.title()));
            }
            "remove-site" => {
                draft::ask_then_say(s, "remove", line, open.asked.text.clone(), json!({}), "Removed", format!("{}, from this site", part.title()));
                close(s);
            }
            _ => {}
        },
        (_, Taken::Closed | Taken::Passed) => draft::closed(s, false),
        _ => {}
    }
}

/// The id of the row of `first` that opened the second panel.
fn second_from(s: &State, first: &Panel) -> Option<String> {
    s.panels.get(1)?.from.and_then(|i| first.rows.get(i)).and_then(Row::id).map(str::to_string)
}

/// The panels close, and the menu's line is let go.
fn close(s: &mut State) {
    s.panels.clear();
    draft::closed(s, false);
}

/// Change…: what to change (`words`, else the line's), then "Draft variant" with the drafter.
pub fn open_change(s: &mut State, words: Option<String>) {
    let Some(open) = &s.view else { return };
    if open.part.is_none() {
        return;
    }
    let words = words.or_else(|| open.view.change.clone()).unwrap_or_default();
    let draft = Item::new("variant", "Draft variant").key(Key::Enter);
    let draft = match draft::chip(s, open) {
        Some(c) => draft.drafter(&c),
        None => draft,
    };
    let rows = vec![
        Row::Field { id: "words".into(), label: None, placeholder: "What to change".into(), value: words, prompt: true },
        Row::Sep,
        Row::Item(draft),
    ];
    draft::second(s, Panel::new(CHANGE, "Change", crate::panel::PROMPT_WIDTH, rows), "change");
}

/// Alter image…: Photo, Motion or Vector, the words, and "Alter" with the drafter.
pub fn open_alter(s: &mut State) {
    let Some(open) = &s.view else { return };
    let Some(a) = open.part.as_ref().and_then(|p| p.alter.as_ref()) else { return };
    let go = Item::new("alter-go", "Alter").key(Key::Enter);
    let go = match draft::chip(s, open) {
        Some(c) => go.drafter(&c),
        None => go,
    };
    let rows = vec![
        Row::Seg { id: "alter-mode".into(), label: "Mode".into(), choices: vec!["Photo".into(), "Motion".into(), "Vector".into()], on: a.mode() },
        Row::Field { id: "alter-words".into(), label: None, placeholder: "What to change".into(), value: String::new(), prompt: true },
        Row::Sep,
        Row::Item(go),
    ];
    let mut p = Panel::new(ALTER, "Alter image", crate::panel::PROMPT_WIDTH, rows);
    p.focus("alter-words");
    draft::second(s, p, "alter");
    s.focus_field = true;
}

/// Asks `rubric/alter` with `action` on the menu's line; the answer is the picture's takes,
/// or the line to put in place on Keep.
fn send_alter(s: &mut State, action: &str, extra: Value) {
    let Some(open) = &s.view else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else { return };
    let text = open.asked.text.clone();
    let mut p = json!({ "uri": s.uri, "line": line });
    if !action.is_empty() {
        p["action"] = json!(action);
    }
    if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        p.extend(e.clone());
    }
    draft::send(s, "rubric/alter", What::Alter, line, text, p);
}

/// The figure's takes as `rubric/alter` says them: the open menu shows them; a keep's line
/// goes in place.
pub fn altered(s: &mut State, asked: Asked, answer: Value) {
    if let Some(err) = answer.get("error").and_then(Value::as_str) {
        draft::flash(s, "Picture not altered", draft::Tone::Warn, readable(err));
        return;
    }
    if answer.get("replace").is_some() {
        if draft::replace(&mut s.edit, &asked, &answer) {
            state::changed(s);
        }
        let name = answer.get("name").and_then(Value::as_str).map(readable).unwrap_or_default();
        draft::flash(s, "Kept", draft::Tone::Ink, name);
        return;
    }
    let Some(a) = Alter::parse(answer.get("view").unwrap_or(&answer)) else { return };
    let Some(open) = s.view.as_mut().filter(|o| o.asked.text == asked.text) else { return };
    if let Some(p) = open.part.as_mut() {
        p.alter = Some(a);
    }
    draft::refresh_menu(s);
}

/// The server says a take of a picture finished: the open figure's menu asks again.
pub fn refresh_alter(s: &mut State) {
    if s.view.as_ref().and_then(|o| o.part.as_ref()).is_some_and(|p| p.alter.is_some()) {
        send_alter(s, "", json!({}));
    }
}

/// Sends a setting's change, or holds it until the one on its way is answered; the menu shows
/// it at once.
fn send_set(s: &mut State, name: &str, value: &str) {
    if let Some(part) = s.view.as_mut().and_then(|o| o.part.as_mut())
        && let Some(x) = part.setting_mut(name)
    {
        let plain = value.is_empty() || x.default.as_deref() == Some(value);
        x.value = (!plain).then(|| value.to_string());
    }
    draft::refresh_menu(s);
    if s.setting {
        s.set_next = Some((name.to_string(), value.to_string()));
        return;
    }
    let Some(open) = &s.view else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else { return };
    let text = open.asked.text.clone();
    let p = json!({ "uri": s.uri, "line": line, "set": { "name": name, "value": value } });
    s.setting = true;
    draft::send(s, "rubric/part", What::Set, line, text, p);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &str, variant: Option<Variant>) -> Part {
        Part {
            name: "quote".into(),
            kind: kind.into(),
            variant,
            blocks: 3,
            settings: vec![
                Setting { name: "size".into(), values: vec!["normal".into(), "large".into()], default: Some("normal".into()), value: None },
                Setting { name: "cite".into(), ..Setting::default() },
            ],
            look: vec![Setting { name: "shadow".into(), values: vec!["none".into(), "soft".into(), "deep".into()], default: Some("none".into()), value: None }],
            close: Some(2),
            frame: false,
            scope: None,
            contents: false,
            alter: None,
        }
    }

    fn ids(part: &Part, view: &View) -> Vec<String> {
        rows(part, view, Some(&draft::Note::of_short("opus, low"))).0.iter().filter(|r| r.takes_focus()).filter_map(|r| r.id().map(str::to_string)).collect()
    }

    fn changeable() -> View {
        View { of: Some("quote".into()), ..View::default() }
    }

    fn choice(name: &str, values: &[&str]) -> Setting {
        Setting { name: name.into(), values: values.iter().map(|v| v.to_string()).collect(), default: values.first().map(|v| v.to_string()), value: None }
    }

    fn segmented(x: &Setting) -> bool {
        match x.row() {
            Row::Seg { .. } => true,
            Row::Item(i) if i.more => false,
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn the_catalogs_short_choices_stay_segments() {
        for values in [
            &["prose", "wide", "full"][..],
            &["small", "medium", "large"],
            &["none", "soft", "deep"],
            &["none", "outlined"],
            &["theme", "square", "round"],
            &["normal", "smaller", "bigger"],
            &["gathering", "rolling"],
        ] {
            assert!(segmented(&choice("text", values)), "{values:?}");
        }
    }

    #[test]
    fn choices_that_crowd_the_row_open_a_list_instead() {
        for values in [
            &["plain", "cat-patrol", "kittens", "spotlight"][..],
            &["plain", "blueprint", "storm", "thunderhead"],
            &["a-long-first-choice", "a-long-second-choice"],
            &["candlelight", "moonlight", "starlight"],
        ] {
            let x = choice("variant", values);
            assert!(!segmented(&x), "{values:?}");
            let Row::Item(i) = x.row() else { unreachable!() };
            assert_eq!(i.note.as_deref(), Some(readable(values[0]).as_str()), "the list row shows what is chosen");
        }
    }

    #[test]
    fn a_long_setting_name_opens_a_list_too() {
        assert!(segmented(&choice("fill", &["none", "soft"])));
        assert!(!segmented(&choice("background", &["none", "soft"])));
    }

    #[test]
    fn the_headers_sticky_reads_position_as_segments_or_a_list() {
        let mut p = part("catalog", None);
        p.contents = true;
        p.settings = vec![choice("sticky", &["top", "none"])];
        let label = |p: &Part| match &rows(p, &changeable(), None).0[0] {
            Row::Seg { label, .. } => label.clone(),
            Row::Item(i) => i.label.clone(),
            r => panic!("{r:?}"),
        };
        assert!(matches!(rows(&p, &changeable(), None).0[0], Row::Seg { .. }));
        assert_eq!(label(&p), "Position");
        p.settings = vec![choice("sticky", &["stays-at-the-top", "scrolls-away-with-page"])];
        assert!(matches!(rows(&p, &changeable(), None).0[0], Row::Item(_)));
        assert_eq!(label(&p), "Position");
    }

    #[test]
    fn a_catalog_part_has_its_settings_look_words_change_and_remove() {
        assert_eq!(ids(&part("catalog", None), &changeable()), ["set:size", "set:cite", "set:shadow", "words", "change", "remove"]);
        assert_eq!(ids(&part("catalog", None), &View::default()), ["set:size", "set:cite", "set:shadow", "words", "remove"], "no Change… where the server offers none");
    }

    #[test]
    fn an_own_part_has_takes_reroll_with_changes_every_site_and_remove_with_a_second_step() {
        let view = View { takes: 2, ..changeable() };
        assert_eq!(ids(&part("own", None), &view), ["set:size", "set:cite", "set:shadow", "words", "change", "takes", "reroll", "notes", "global", "remove-ask"]);
        let one = changeable();
        assert!(!ids(&part("own", None), &one).contains(&"takes".to_string()), "Takes from two");
    }

    #[test]
    fn a_variant_turns_every_line_on_or_off_and_goes_back() {
        let v = |everywhere| Some(Variant { of: "quote".into(), name: "torn-edge".into(), everywhere });
        let off = part("variant", v(false));
        assert_eq!(ids(&off, &changeable()), ["set:size", "set:cite", "set:shadow", "words", "change", "reroll", "notes", "everywhere", "plain", "remove-ask"]);
        let label = |p: &Part| rows(p, &changeable(), None).0.iter().find_map(|r| match r {
            Row::Item(i) if i.id == "everywhere" => Some(i.label.clone()),
            _ => None,
        }).unwrap();
        assert!(label(&off).ends_with("as torn-edge"));
        assert!(label(&part("variant", v(true))).ends_with("plain"));
    }

    fn label_of(part: &Part, view: &View, id: &str) -> String {
        rows(part, view, None).0.iter().find_map(|r| match r {
            Row::Item(i) if i.id == id => Some(i.label.clone()),
            _ => None,
        }).unwrap_or_else(|| panic!("no {id}"))
    }

    #[test]
    fn a_part_with_no_settings_opens_on_a_row_not_a_hairline() {
        let mut p = part("catalog", None);
        p.settings.clear();
        let r = rows(&p, &changeable(), None).0;
        assert!(!matches!(r.first(), Some(Row::Sep)), "{:?}", r.first());
        p.look.clear();
        let r = rows(&p, &changeable(), None).0;
        assert!(!matches!(r.first(), Some(Row::Sep)), "{:?}", r.first());
    }

    #[test]
    fn a_parts_menu_has_no_head_that_repeats_its_line() {
        // The line names the part, and the status line says a draft is running: no row says so again.
        let heads = |r: Vec<Row>| r.iter().filter(|r| matches!(r, Row::Head { name, .. } if name != "Look")).count();
        for kind in ["catalog", "own"] {
            assert_eq!(heads(rows(&part(kind, None), &changeable(), None).0), 0, "{kind}");
        }
        let drafting = View { status: Some("drafting".into()), new_variant: Some("quote".into()), ..changeable() };
        assert_eq!(heads(rows(&part("catalog", None), &drafting, None).0), 0);
        let ready = View { status: Some("ready".into()), ..drafting };
        assert_eq!(heads(rows(&part("catalog", None), &ready, None).0), 0);
        for status in ["drafting", "ready"] {
            let v = View { status: Some(status.into()), ..View::default() };
            assert_eq!(heads(draft::menu_rows(&v, None).0), 0, "a new: line {status}");
        }
    }

    #[test]
    fn throwing_a_draft_away_and_going_back_to_the_catalogs_part_are_named_apart() {
        let drafting = View { status: Some("drafting".into()), new_variant: Some("quote".into()), ..changeable() };
        let new_line = draft::menu_rows(&View { status: Some("ready".into()), ..View::default() }, None).0;
        let cancel = new_line.iter().find_map(|r| match r {
            Row::Item(i) if i.id == "cancel" => Some(i.label.clone()),
            _ => None,
        }).unwrap();
        assert_eq!(label_of(&part("catalog", None), &drafting, "cancel"), cancel, "as a new: line's");
        let kept = part("variant", Some(Variant { of: "quote".into(), name: "torn-edge".into(), everywhere: false }));
        let plain = label_of(&kept, &changeable(), "plain");
        assert_ne!(plain, cancel);
        assert!(!plain.contains("quote"), "{plain}");
    }

    #[test]
    fn a_variant_drafting_or_ready_offers_the_drafts_rows_and_a_way_back() {
        let drafting = View { status: Some("drafting".into()), new_variant: Some("quote".into()), ..changeable() };
        assert_eq!(ids(&part("catalog", None), &drafting), ["stop", "cancel"]);
        let ready = View { status: Some("ready".into()), takes: 2, ..drafting };
        assert_eq!(ids(&part("catalog", None), &ready), ["keep", "reroll", "notes", "takes", "set:size", "set:cite", "cancel"], "the take's settings to try before keeping it");
        let mut bare = part("catalog", None);
        bare.settings.clear();
        assert_eq!(ids(&bare, &ready), ["keep", "reroll", "notes", "takes", "cancel"]);
    }

    #[test]
    fn a_new_lines_ready_draft_shows_its_settings_to_read_and_not_to_choose() {
        let wear = Setting { name: "wear".into(), values: vec!["new".into(), "very-old".into()], default: Some("new".into()), value: None };
        let view = View { status: Some("ready".into()), settings: vec![wear], ..View::default() };
        let rows = draft::menu_rows(&view, None).0;
        let row = rows.iter().find_map(|r| match r {
            Row::Item(i) if i.id == "drafted:wear" => Some(i.clone()),
            _ => None,
        }).expect("the drafted setting is shown");
        assert!(row.off && row.note.as_deref().is_some_and(|n| n.contains("very old")), "{row:?}");
        let keep = rows.iter().position(|r| r.id() == Some("keep")).unwrap();
        let at = rows.iter().position(|r| r.id() == Some("drafted:wear")).unwrap();
        assert!(keep < at, "Keep comes first");
        assert!(!draft::menu_rows(&View { status: Some("drafting".into()), ..view }, None).0.iter().any(|r| r.id() == Some("drafted:wear")), "only once it is ready");
    }

    #[test]
    fn a_choice_of_more_than_four_is_a_row_that_opens_its_values() {
        let mut p = part("catalog", None);
        p.settings[0].values = (0..6).map(|i| format!("v{i}")).collect();
        let r = rows(&p, &View::default(), None).0;
        assert!(matches!(&r[0], Row::Item(i) if i.more && i.id == "set:size"), "{:?}", r[0]);
    }

    #[test]
    fn the_words_after_a_lone_colon_are_found_outside_quotes() {
        assert_eq!(lead("::: quote size=large : bigger"), "::: quote size=large");
        assert_eq!(lead("::: quote cite=\"a : b\""), "::: quote cite=\"a : b\"");
        assert_eq!(lead("::: quote"), "::: quote");
        assert!(names_something("::: quote") && !names_something(":::") && !names_something("::: new: x") && !names_something("::: theme paper"));
    }

    #[test]
    fn unwrap_takes_the_line_and_its_closer_and_keeps_the_writing() {
        let text = "a\n::: quote\nWords.\n:::\nb";
        let mut e = TextEdit::new(text);
        unwrap(&mut e, 1, Some(3));
        assert_eq!(e.text, "a\nWords.\nb");
        e.undo();
        assert_eq!(e.text, text, "one undo");
        let mut e = TextEdit::new("::: divider\nb");
        unwrap(&mut e, 0, None);
        assert_eq!(e.text, "b");
        let mut e = TextEdit::new("a\n::: quote\nWords.\n:::");
        unwrap(&mut e, 1, Some(3));
        assert_eq!(e.text, "a\nWords.");
    }

    #[test]
    fn a_frame_part_of_the_sites_own_is_never_added_to_every_site() {
        let view = View { of: Some("quote".into()), ..View::default() };
        let own = part("own", None);
        let ids_of = |p: &Part| rows(p, &view, None).0.iter().filter_map(|r| r.id().map(str::to_string)).collect::<Vec<_>>();
        assert!(ids_of(&own).contains(&"global".to_string()));
        assert!(!ids_of(&Part { frame: true, ..own.clone() }).contains(&"global".to_string()));
    }

    fn figure(alter: Alter) -> Part {
        Part { alter: Some(alter), ..part("catalog", None) }
    }

    #[test]
    fn a_figure_offers_alter_image_beside_change_and_says_why_when_it_cannot() {
        let ok = ids(&figure(Alter { status: "none".into(), ..Alter::default() }), &changeable());
        let at = |id: &str| ok.iter().position(|x| x == id).unwrap();
        assert_eq!(at("alter"), at("change") + 1);
        let (rows, _) = rows(&figure(Alter { status: "none".into(), why: Some("No local image".into()), ..Alter::default() }), &changeable(), None);
        let item = rows.iter().find_map(|r| match r { Row::Item(i) if i.id == "alter" => Some(i), _ => None }).unwrap();
        assert!(item.off && !item.more && item.note.is_some() && item.icon.is_none());
        assert!(!ids(&part("catalog", None), &changeable()).contains(&"alter".to_string()), "only figures alter");
    }

    #[test]
    fn a_take_running_offers_only_cancel_and_a_ready_one_keep_reroll_takes_and_cancel() {
        assert_eq!(ids(&figure(Alter { status: "running".into(), ..Alter::default() }), &changeable()), ["alter-cancel"]);
        let ready = Alter { status: "ready".into(), takes: 2, take: 2, ..Alter::default() };
        assert_eq!(ids(&figure(ready.clone()), &changeable()), ["alter-keep", "alter-reroll", "alter-take", "alter-cancel"]);
        let of = ids(&figure(Alter { of: Some("plate".into()), ..ready.clone() }), &changeable());
        assert!(of.contains(&"alter-keep-new".to_string()), "an update can keep as new");
        let (r, _) = rows(&figure(ready), &changeable(), None);
        assert!(r.iter().any(|r| matches!(r, Row::Seg { id, on: 2, choices, .. } if id == "alter-take" && choices.len() == 3)));
        let many = ids(&figure(Alter { status: "ready".into(), takes: 9, take: 1, ..Alter::default() }), &changeable());
        assert!(many.contains(&"alter-takes".to_string()), "too many takes open a list");
        assert!(ids(&figure(Alter { status: "failed".into(), ..Alter::default() }), &changeable()).contains(&"alter-reroll".to_string()));
    }

    #[test]
    fn alter_image_opens_on_photo_with_antigravity_else_motion_else_the_last_mode() {
        assert_eq!(Alter { photo: true, ..Alter::default() }.mode(), 0);
        assert_eq!(Alter::default().mode(), 1);
        assert_eq!(Alter { photo: true, mode: Some("vector".into()), ..Alter::default() }.mode(), 2);
        assert!(Alter::parse(&json!({ "photo": true })).is_none(), "no status, no takes");
    }
}

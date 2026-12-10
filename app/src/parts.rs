//! Parts: every part the site can use, in the writing pane's place (in page-only view, a column
//! the page gives up), with the page beside it showing the selected part alone on its preview
//! page. Reached from the drawer's foot (Lucide `layout-grid`). The server lists the parts
//! (`rubric/library`), draws the preview (`rubric/libraryPreview`) and removes a part of the
//! site's own (`rubric/libraryRemove`).
//!
//! The list: the site's own newest first, each with its date and the words asked, its variants
//! under it; then the catalog's groups. Frame parts are Rubric's: the last row, `Header, footer
//! and more`, opens it. The field filters as it is typed over names, descriptions and words
//! asked, and asks Jev only after a pause with no match; with still none, the one row is `New
//! part` with the words. Enter or a press on a part puts it on the caret's line of the open
//! document. A row's `···` offers Change… and, for the site's own, Remove….

use std::collections::HashMap;

use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::draft::readable;
use crate::panel::{Item, Panel, Row, Taken};
use crate::state::{self, State};
use crate::toolbar::{self, Shortcut};
use crate::{fonts, icons, position, tip};

/// A part row's height, and an own part's with its second line, in points.
pub const ROW: f32 = 30.0;
pub const ROW2: f32 = 44.0;

/// The column the page gives up in page-only view.
pub const COLUMN: f32 = crate::toolbar::LEFT_COVER;

/// The search field's key, and the list's, for its scroll bar.
pub const FIELD: &str = "parts-field";
pub const LIST: &str = "parts-list";

/// The row menu's panels: Change… and Remove…, Remove's confirmation, and New part's words.
pub const MENU: &str = "parts-menu";
pub const CONFIRM: &str = "parts-confirm";
pub const NEW: &str = "parts-new";

/// The `New part` row's id, where a part's name would be, and the last row's, which opens Rubric.
pub const NEW_ROW: &str = "+new";
pub const RUBRIC_ROW: &str = "+rubric";

/// The group that is not the catalog's own.
pub const ON_SITE: &str = "On this site";

/// How long after the last key Jev is asked, in seconds.
pub const PAUSE: f64 = crate::insert::PAUSE;

/// The row menu's width, in points.
pub const MENU_WIDTH: f32 = 200.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Catalog,
    Own,
    Variant,
}

/// One part, as `rubric/library` gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub label: String,
    pub description: String,
    pub kind: Kind,
    /// A frame part (`place: site`).
    pub frame: bool,
    pub group: Option<String>,
    /// The built-in a frame part of the site's own stands for.
    pub stands_for: Option<String>,
    /// The part a variant is of.
    pub of: Option<String>,
    /// Takes nothing inside: no closer.
    pub empty: bool,
    pub changeable: bool,
    /// The site's own: when kept (an ISO time) and the words asked.
    pub date: Option<String>,
    pub words: Option<String>,
    pub blocks: u32,
    pub pages: u32,
}

impl Entry {
    pub fn parse(v: &Value) -> Option<Entry> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let uses = v.get("uses");
        let n = |k: &str| uses.and_then(|u| u.get(k)).and_then(Value::as_u64).unwrap_or(0) as u32;
        Some(Entry {
            name: s("name")?,
            label: s("label").unwrap_or_default(),
            description: s("description").unwrap_or_default(),
            kind: match v.get("kind").and_then(Value::as_str) {
                Some("own") => Kind::Own,
                Some("variant") => Kind::Variant,
                _ => Kind::Catalog,
            },
            frame: v.get("place").and_then(Value::as_str) == Some("site"),
            group: s("group"),
            stands_for: s("for"),
            of: s("of"),
            empty: v.get("empty").and_then(Value::as_bool).unwrap_or(false),
            changeable: v.get("changeable").and_then(Value::as_bool).unwrap_or(false),
            date: s("date"),
            words: s("words"),
            blocks: n("blocks"),
            pages: n("pages"),
        })
    }

    /// The site's own, which Remove takes away.
    pub fn own(&self) -> bool {
        self.kind != Kind::Catalog
    }

    /// Its name where its part is not right above it: a variant names its part too.
    pub fn full_label(&self) -> String {
        match (&self.of, self.kind) {
            (Some(of), Kind::Variant) => format!("{} {}", readable(of), self.label.to_lowercase()),
            _ => self.label.clone(),
        }
    }

    /// The line that puts it in the writing: a variant is its part's, with `variant=`.
    pub fn opener(&self) -> String {
        match (&self.of, self.kind) {
            (Some(of), Kind::Variant) => format!("::: {of} variant={}", self.name.strip_prefix(&format!("{of}--")).unwrap_or(&self.name)),
            _ => format!("::: {}", self.name),
        }
    }

    /// Whether its row has a menu.
    fn has_menu(&self) -> bool {
        self.changeable || self.own()
    }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Head(String),
    /// A part; `under` when it is a variant drawn under its part.
    Part { entry: Entry, under: bool },
    /// No part fits the words: draft one.
    New(String),
    /// What is around the writing: Rubric.
    Rubric,
}

impl Line {
    /// The row's id: the part's name, or `NEW_ROW`; none for a group's head.
    pub fn id(&self) -> Option<&str> {
        match self {
            Line::Head(_) => None,
            Line::Part { entry, .. } => Some(&entry.name),
            Line::New(_) => Some(NEW_ROW),
            Line::Rubric => Some(RUBRIC_ROW),
        }
    }
}

/// What opens the frame after the pane closed over the writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Change,
    Draft,
}

#[derive(Clone, Debug, Default)]
pub struct Parts {
    pub open: bool,
    /// Every part, as last answered.
    pub all: Vec<Entry>,
    list_req: Option<i64>,
    pub field: TextEdit,
    /// Jev's order for words nothing here matched, once answered (empty when it found none or
    /// failed).
    pub ranked: Option<(String, Vec<Entry>)>,
    /// When Jev is asked, on the window's clock, and the words asked.
    pub due: Option<f64>,
    rank_req: Option<(i64, String)>,
    /// The selected row's id.
    pub selected: Option<String>,
    pub hover: Option<String>,
    /// The part the page is to show, the one asked, and the preview's address on the page.
    want: Option<String>,
    asked: Option<String>,
    preview_req: Option<i64>,
    pub shown: Option<String>,
    clear_req: Option<i64>,
    /// The split when Parts opened from writing only; put back when it closes.
    pub split_before: Option<f32>,
    /// The part whose row menu is open, and where each row's `···` and New part's `+` is.
    pub menu: Option<String>,
    pub more_rects: HashMap<String, [f32; 4]>,
    remove_req: Option<(i64, String)>,
    then: Option<Then>,
    pub list_h: f32,
}

/// The words in the field.
fn query(p: &Parts) -> String {
    p.field.text.trim().to_string()
}

/// Parts whose name, description or words asked match `query`, flat, in the list's order within
/// each tier: the name starts with it, then holds it, then a word of the description starts with
/// it, then the words asked hold it.
pub fn find(parts: &[Entry], query: &str) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let word_starts = |t: &str| t.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.to_lowercase().starts_with(&q));
    let mut tiers: [Vec<Entry>; 4] = Default::default();
    for e in parts {
        let name = e.name.to_lowercase();
        let nice = e.full_label().to_lowercase();
        let words = e.words.as_deref().unwrap_or("").to_lowercase();
        let tier = if name.starts_with(&q) || nice.starts_with(&q) {
            0
        } else if name.contains(&q) || nice.contains(&q) {
            1
        } else if word_starts(&e.description) || e.description.to_lowercase().contains(&q) {
            2
        } else if words.contains(&q) {
            3
        } else {
            continue;
        };
        tiers[tier].push(e.clone());
    }
    tiers.into_iter().flatten().collect()
}

/// The list as it shows: with no words, the groups; with words, what matches them here, else
/// Jev's order, else the one `New part` row.
pub fn lines(p: &Parts) -> Vec<Line> {
    let q = query(p);
    let mut out = if q.is_empty() {
        grouped(&p.all)
    } else {
        let found = find(&p.all, &q);
        if !found.is_empty() {
            flat(found)
        } else {
            match &p.ranked {
                Some((w, list)) if *w == q && !list.is_empty() => flat(list.clone()),
                Some((w, _)) if *w == q => vec![Line::New(q.clone())],
                _ => Vec::new(),
            }
        }
    };
    // Last, under the whole list: what is around the writing, in Rubric.
    if q.is_empty() {
        out.push(Line::Rubric);
    }
    out
}

/// A flat list: a variant right under its part stays under it.
fn flat(list: Vec<Entry>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for e in list {
        let under = e.kind == Kind::Variant && matches!(out.last(), Some(Line::Part { entry, under }) if Some(&entry.name) == e.of.as_ref() || *under && entry.of == e.of);
        out.push(Line::Part { entry: e, under });
    }
    out
}

/// The parts under their groups' heads: the site's own, then the catalog's groups. A variant
/// goes with its part.
pub fn grouped(all: &[Entry]) -> Vec<Line> {
    let mut out = Vec::new();
    let mut section_of: HashMap<&str, String> = HashMap::new();
    let mut current: Option<String> = None;
    for e in all {
        let section = match e.kind {
            Kind::Own => ON_SITE.to_string(),
            Kind::Variant => e.of.as_deref().and_then(|o| section_of.get(o).cloned()).unwrap_or_else(|| ON_SITE.to_string()),
            Kind::Catalog => e.group.clone().unwrap_or_else(|| "Other".into()),
        };
        section_of.insert(&e.name, section.clone());
        if current.as_ref() != Some(&section) {
            out.push(Line::Head(section.clone()));
            current = Some(section);
        }
        out.push(Line::Part { entry: e.clone(), under: e.kind == Kind::Variant && e.of.as_deref().is_some_and(|o| section_of.contains_key(o)) });
    }
    out
}

fn selectable(p: &Parts) -> Vec<String> {
    lines(p).iter().filter_map(|l| l.id().map(str::to_string)).collect()
}

fn entry(p: &Parts, name: &str) -> Option<Entry> {
    p.all.iter().chain(p.ranked.iter().flat_map(|(_, l)| l)).find(|e| e.name == name).cloned()
}

// ---------------------------------------------------------------------------
// Opening and closing
// ---------------------------------------------------------------------------

/// Opens Parts in the writing pane's place, the field with the keys, and asks for the list.
pub fn open(s: &mut State, tx: &mut Tx) {
    if s.parts.open || s.sites.open || s.current_site.is_none() || s.waiting_for_page {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::site_theme::leave(s, tx);
    crate::drawer::close_no_focus(s, tx);
    crate::look::close_panels(s);
    s.date_picker = None;
    crate::settings::close_site_settings(s);
    if s.split >= 1.0 {
        s.parts.split_before = Some(s.split);
        toolbar::set_panes(s, toolbar::Panes::Both, tx);
    }
    let p = &mut s.parts;
    p.open = true;
    p.field = TextEdit::new("");
    p.ranked = None;
    p.due = None;
    p.rank_req = None;
    p.selected = None;
    p.hover = None;
    p.menu = None;
    p.want = None;
    p.then = None;
    if s.split <= 0.0 {
        let prev_cover = s.left_cover;
        toolbar::sync_cover(s);
        state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    refresh(s);
    tx.focus(FIELD, false);
}

/// Asks for the list.
pub fn refresh(s: &mut State) {
    if s.parts.list_req.is_none() {
        s.parts.list_req = state::request(s, "rubric/library", json!({}));
    }
}

/// Whether Parts takes a column at the left over the page (page-only view).
pub fn in_column(s: &State) -> bool {
    s.parts.open && s.split <= 0.0
}

/// Closes Parts: the page shows what it showed before, the preview goes, and the view it opened
/// from comes back with the writing's keys.
pub fn leave(s: &mut State, tx: &mut Tx) {
    if !s.parts.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    show_page(s);
    s.parts.clear_req = state::request(s, "rubric/libraryPreview", json!({}));
    let prev_cover = s.left_cover;
    let p = &mut s.parts;
    p.open = false;
    p.menu = None;
    p.hover = None;
    p.due = None;
    p.rank_req = None;
    p.want = None;
    p.asked = None;
    p.preview_req = None;
    if prev_cover > 0.0 && s.split <= 0.0 {
        toolbar::sync_cover(s);
        state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    if let Some(split) = s.parts.split_before.take() {
        toolbar::set_panes(s, if split <= 0.0 { toolbar::Panes::Page } else { toolbar::Panes::Write }, tx);
    }
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// Opens or closes Parts.
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if s.parts.open { leave(s, tx) } else { open(s, tx) }
}

/// Drops everything (another site was opened).
pub fn reset(s: &mut State) {
    s.parts = Parts::default();
}

/// The page shows the writer's page again, if it showed the preview.
fn show_page(s: &mut State) {
    if s.parts.shown.take().is_none() {
        return;
    }
    if let (Some(page), Some(url)) = (&s.page, toolbar::browser_url(s).or_else(|| s.page_url.clone())) {
        page.send(crate::page::PageCmd::Load(url));
    }
}

// ---------------------------------------------------------------------------
// Looking
// ---------------------------------------------------------------------------

/// The row `id` is selected, and the page shows its part.
pub fn select(s: &mut State, id: Option<String>, tx: &mut Tx) {
    if s.parts.selected == id {
        return;
    }
    tx.color_motion(Spring::NONE);
    s.parts.selected = id.clone();
    if let Some(id) = id.filter(|i| i != NEW_ROW && i != RUBRIC_ROW) {
        s.parts.want = Some(id);
        ask_preview(s);
    }
}

/// The selection moved by keys: `to` rows from the selected one (or from the top), kept in view.
fn walk(s: &mut State, to: impl Fn(Option<usize>, usize) -> usize, tx: &mut Tx) {
    let ids = selectable(&s.parts);
    if ids.is_empty() {
        return;
    }
    let at = s.parts.selected.as_ref().and_then(|sel| ids.iter().position(|i| i == sel));
    let next = to(at, ids.len()).min(ids.len() - 1);
    let id = ids[next].clone();
    tx.scroll_into_view_in(LIST, row_key(&id));
    select(s, Some(id), tx);
}

/// Asks for the wanted part's preview when nothing is in flight.
fn ask_preview(s: &mut State) {
    if s.parts.preview_req.is_some() || s.parts.want == s.parts.asked {
        return;
    }
    let Some(name) = s.parts.want.clone() else { return };
    s.parts.asked = Some(name.clone());
    s.parts.preview_req = state::request(s, "rubric/libraryPreview", json!({ "name": name }));
}

/// The preview page is drawn: the page shows it, once; it follows each new drawing by itself.
fn show_preview(s: &mut State, path: &str) {
    let Some(root) = s.page_url.clone() else { return };
    let url = format!("{}/{}", root.trim_end_matches('/'), path.trim_start_matches('/'));
    if s.parts.shown.as_deref() == Some(url.as_str()) {
        return;
    }
    if let Some(page) = &s.page {
        page.send(crate::page::PageCmd::Load(url.clone()));
    }
    s.parts.shown = Some(url);
}

// ---------------------------------------------------------------------------
// Searching
// ---------------------------------------------------------------------------

/// The field changed: the rows follow at once, the first selected; words that match nothing
/// are asked of Jev once the field has rested `PAUSE`.
pub fn typed(s: &mut State, tx: &mut Tx) {
    let q = query(&s.parts);
    let p = &mut s.parts;
    p.due = None;
    if !q.is_empty() && find(&p.all, &q).is_empty() && !p.ranked.as_ref().is_some_and(|(w, _)| *w == q) && !p.rank_req.as_ref().is_some_and(|(_, w)| *w == q) {
        p.rank_req = None;
        p.due = Some(tx.clock() + PAUSE);
        tx.wake_after(std::time::Duration::from_secs_f64(PAUSE));
    }
    let first = selectable(&s.parts).into_iter().next();
    if first.is_some() {
        tx.scroll_to_y(LIST, 0.0);
    }
    select(s, first, tx);
}

/// At the start of each frame (`AppSpec::poll`): Jev asked once the pause is over; after an
/// insert or a new line, the menu on the caret's line.
pub fn poll(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    if let Some(then) = s.parts.then.take() {
        match then {
            Then::Change => {
                crate::part::tab(s, true, tx);
            }
            Then::Draft => {
                crate::draft::tab(s);
            }
        }
        return true;
    }
    let Some(due) = s.parts.due else { return false };
    if clock < due {
        tx.wake_after(std::time::Duration::from_secs_f64(due - clock));
        return false;
    }
    s.parts.due = None;
    let words = query(&s.parts);
    if !s.parts.open || words.is_empty() {
        return true;
    }
    let mut params = json!({ "words": words });
    if !s.uri.is_empty() {
        params["uri"] = json!(s.uri);
    }
    s.parts.rank_req = state::request(s, "rubric/library", params).map(|id| (id, words));
    true
}

/// Takes the server's answer when it is one of Parts'.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    let parse = |v: &Value| -> Option<Vec<Entry>> { Some(v.get("parts")?.as_array()?.iter().filter_map(Entry::parse).collect()) };
    if s.parts.list_req == Some(id) {
        s.parts.list_req = None;
        match result.as_ref().ok().and_then(parse) {
            // Frame parts are Rubric's.
            Some(all) => s.parts.all = all.into_iter().filter(|e| !e.frame).collect(),
            None => eprintln!("rubric/library failed: {result:?}"),
        }
        if s.parts.selected.as_deref().is_some_and(|sel| !selectable(&s.parts).iter().any(|i| i == sel)) {
            s.parts.selected = None;
        }
        return true;
    }
    if let Some((req, words)) = s.parts.rank_req.clone()
        && req == id
    {
        s.parts.rank_req = None;
        // Failed or none near: the one row drafts a part for the words.
        let list: Vec<Entry> = result.as_ref().ok().and_then(parse).unwrap_or_default().into_iter().filter(|e| !e.frame).collect();
        s.parts.ranked = Some((words.clone(), list));
        if s.parts.open && query(&s.parts) == words {
            let first = selectable(&s.parts).into_iter().next();
            s.parts.selected = first.clone();
            if let Some(f) = first.filter(|f| f != NEW_ROW && f != RUBRIC_ROW) {
                s.parts.want = Some(f);
                ask_preview(s);
            }
        }
        return true;
    }
    if s.parts.preview_req == Some(id) {
        s.parts.preview_req = None;
        if s.parts.open {
            if let Some(url) = result.as_ref().ok().and_then(|v| v.get("url")).and_then(Value::as_str) {
                let url = url.to_string();
                show_preview(s, &url);
            }
            ask_preview(s);
        }
        return true;
    }
    if s.parts.clear_req == Some(id) {
        s.parts.clear_req = None;
        return true;
    }
    if let Some((req, name)) = s.parts.remove_req.clone()
        && req == id
    {
        s.parts.remove_req = None;
        match result.as_ref().ok().filter(|v| v.get("removed").is_some()) {
            Some(_) => {
                crate::inline::forget(s);
                let label = s.parts.all.iter().find(|e| e.name == name).map_or_else(|| readable(&name), Entry::full_label);
                crate::draft::flash(s, "Removed", crate::draft::Tone::Ink, format!("{label}, from this site"));
            }
            None => {
                eprintln!("rubric/libraryRemove failed: {result:?}");
                crate::draft::flash(s, "Not removed", crate::draft::Tone::Warn, readable(&name));
            }
        }
        refresh(s);
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Inserting
// ---------------------------------------------------------------------------

/// Whether a part for the writing can go in the open document: a page or a post, not rubric.md.
pub fn can_insert(s: &State) -> bool {
    !s.uri.is_empty() && !s.waiting_for_page && !crate::rubric::in_rubric(s) && s.post.block().is_none()
}

/// `head` on the caret's line when it is empty, else on a new line under it, with `:::` under it
/// when `close`: one undo step, the caret at the end of `head`. Returns the line.
pub fn put_block(edit: &mut TextEdit, head: &str, close: bool) -> u32 {
    let line = position::line_char(&edit.text, edit.focus).0;
    let r = position::line_range(&edit.text, line);
    let empty = edit.text[r.clone()].trim().is_empty();
    let block = if close { format!("{head}\n:::") } else { head.to_string() };
    let (at, end, lead, line) = if empty { (r.start, r.end, "", line) } else { (r.end, r.end, "\n", line + 1) };
    let caret = at + lead.len() + head.len();
    let new = format!("{lead}{block}");
    edit.undo_group(|x| {
        x.set_selection(at, end);
        x.insert(&new);
        x.set_caret(caret);
    });
    line
}

/// Enter or a press on a row: a part goes on the caret's line and the writing comes back; `New
/// part` asks for the words; the last row opens Rubric.
pub fn activate(s: &mut State, id: &str, change: bool, tx: &mut Tx) {
    if id == NEW_ROW {
        let words = query(&s.parts);
        if !words.is_empty() {
            new_part(s, &words, tx);
        }
        return;
    }
    if id == RUBRIC_ROW {
        leave(s, tx);
        crate::rubric::open(s, tx);
        return;
    }
    let Some(e) = entry(&s.parts, id) else { return };
    if !can_insert(s) {
        return;
    }
    to_writing(s, tx);
    put_block(&mut s.edit, &e.opener(), !e.empty);
    state::changed(s);
    state::moved(s);
    tx.focus("editor", false);
    if change {
        s.parts.then = Some(Then::Change);
    }
}

/// Parts closes for the writing: from page only, the writing comes back beside the page.
fn to_writing(s: &mut State, tx: &mut Tx) {
    leave(s, tx);
    if s.split <= 0.0 {
        toolbar::set_panes(s, toolbar::Panes::Both, tx);
    }
}

/// `::: new: words` on the caret's line of the open document, the pane closed, the draft menu
/// open on it.
pub fn new_part(s: &mut State, words: &str, tx: &mut Tx) {
    if !can_insert(s) {
        return;
    }
    to_writing(s, tx);
    put_block(&mut s.edit, &format!("::: new: {words}"), true);
    state::changed(s);
    state::moved(s);
    tx.focus("editor", false);
    s.parts.then = Some(Then::Draft);
}

// ---------------------------------------------------------------------------
// The row menu, Remove's confirmation, and New part's words
// ---------------------------------------------------------------------------

/// A row's `···`: Change… where the part can change, Remove… on the site's own.
pub fn open_menu(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(e) = entry(&s.parts, name) else { return };
    let mut rows = Vec::new();
    if e.changeable && can_insert(s) {
        rows.push(Row::Item(Item::new("change", "Change…")));
    }
    if e.own() {
        if !rows.is_empty() {
            rows.push(Row::Sep);
        }
        rows.push(Row::Item(Item::new("remove", "Remove…").danger().more()));
    }
    if rows.is_empty() {
        return;
    }
    s.panels = vec![Panel::new(MENU, e.full_label(), MENU_WIDTH, rows)];
    s.parts.menu = Some(name.to_string());
}

/// `+` by the field: New part's words, starting with what was typed.
pub fn open_new(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !can_insert(s) {
        return;
    }
    let rows = vec![Row::Field { id: "words".into(), label: None, placeholder: "What it is".into(), value: query(&s.parts), prompt: true }];
    s.panels = vec![Panel::new(NEW, "New part", crate::panel::PROMPT_WIDTH, rows)];
    s.parts.menu = Some(NEW_ROW.into());
    crate::look::sync_field(s);
    crate::look::give_field(s, tx);
}

pub fn owns_panel(id: &str) -> bool {
    matches!(id, MENU | CONFIRM | NEW)
}

/// Whether a row's menu, its confirmation or New part's words are open over Parts.
pub fn menu_open(s: &State) -> bool {
    s.parts.open && s.parts.menu.is_some() && s.panels.first().is_some_and(|p| owns_panel(&p.id))
}

/// Closes the menu; the field has the keys again.
pub fn close_menu(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    s.parts.menu = None;
    tx.focus(FIELD, false);
}

/// Where the menu opens: under its row's `···` (or the `+`), its right edge on the button's,
/// inside the window.
pub fn menu_rect(s: &State) -> [f32; 4] {
    let h = s.panels.first().map_or(0.0, Panel::height);
    let w = s.panels.first().map_or(MENU_WIDTH, |p| p.width);
    let at = s.parts.menu.as_ref().and_then(|m| s.parts.more_rects.get(m)).copied().unwrap_or([COLUMN - 40.0, crate::TITLE + 40.0, 26.0, 24.0]);
    let x = (at[0] + at[2] - w).clamp(4.0, (s.width - w - 4.0).max(4.0));
    let below = at[1] + at[3] + 2.0;
    let y = if below + h <= s.height - 4.0 { below } else { (at[1] - 2.0 - h).max(crate::TITLE) };
    [x, y, w, h]
}

/// How many blocks on how many pages, as Remove's confirmation says it; none when unused.
pub fn uses(e: &Entry) -> Option<String> {
    if e.blocks == 0 {
        return None;
    }
    let plural = |n: u32, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
    Some(format!("{} on {}", plural(e.blocks, "block"), plural(e.pages.max(1), "page")))
}

/// What the menu answered.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    let Some(name) = s.parts.menu.clone() else {
        crate::look::close_panels(s);
        return;
    };
    match (id, taken) {
        (MENU, Taken::Chose(row)) if row == "change" => {
            close_menu(s, tx);
            activate(s, &name, true, tx);
        }
        (MENU, Taken::Chose(row)) if row == "remove" => {
            tx.color_motion(Spring::NONE);
            let Some(e) = entry(&s.parts, &name) else { return };
            let mut rows = Vec::new();
            if let Some(u) = uses(&e) {
                rows.push(Row::Title(u));
            }
            rows.push(Row::Item(Item::new("remove", "Remove").danger()));
            rows.push(Row::Item(Item::new("keep", "Keep")));
            let mut p = Panel::new(CONFIRM, e.full_label(), MENU_WIDTH, rows);
            p.focus("keep");
            s.panels = vec![p];
        }
        (CONFIRM, Taken::Chose(row)) if row == "remove" => {
            close_menu(s, tx);
            // The part going, or a variant of it, is looked at no more: the page shows the
            // writer's again.
            let going = |x: &Option<String>| x.as_deref().is_some_and(|x| x == name || x.starts_with(&format!("{name}--")));
            if going(&s.parts.selected) || going(&s.parts.want) || going(&s.parts.asked) {
                s.parts.selected = None;
                s.parts.want = None;
                s.parts.asked = None;
                show_page(s);
            }
            s.parts.remove_req = state::request(s, "rubric/libraryRemove", json!({ "name": name })).map(|id| (id, name));
        }
        (CONFIRM, Taken::Chose(row)) if row == "keep" => close_menu(s, tx),
        (NEW, Taken::Submitted(_, words)) => {
            let words = crate::post::sanitize_single_line(&words).trim().to_string();
            if words.is_empty() {
                return;
            }
            close_menu(s, tx);
            new_part(s, &words, tx);
        }
        (_, Taken::Closed | Taken::Back) => close_menu(s, tx),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// Parts' keys while it is open and no menu is: the arrows walk, Enter puts the part in, Esc
/// closes; the window's shortcuts work, those that take the window elsewhere closing Parts first.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.parts.open || !s.panels.is_empty() || s.drawer.open {
        return false;
    }
    if let Some(sc) = toolbar::shortcut(ev) {
        return match sc {
            Shortcut::Themes | Shortcut::PostDetails | Shortcut::WritingZoomIn | Shortcut::WritingZoomOut | Shortcut::WritingZoomReset => true,
            Shortcut::BothPanes | Shortcut::WritingOnly | Shortcut::PageOnly | Shortcut::PageZoomIn | Shortcut::PageZoomOut | Shortcut::PageZoomReset
            | Shortcut::TogglePageWidth | Shortcut::OpenInBrowser | Shortcut::Save | Shortcut::Settings => toolbar::key(s, ev, tx),
            Shortcut::CloseWindow | Shortcut::Drawer | Shortcut::NewPost | Shortcut::Sites | Shortcut::ReloadPage | Shortcut::SiteTheme | Shortcut::Rubric => {
                leave(s, tx);
                toolbar::key(s, ev, tx);
                true
            }
        };
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    let page = ((s.parts.list_h / ROW).floor() as usize).max(1);
    match ev.key {
        Key::Escape => leave(s, tx),
        Key::Enter => {
            let id = s.parts.selected.clone().or_else(|| selectable(&s.parts).into_iter().next().filter(|_| !query(&s.parts).is_empty()));
            if let Some(id) = id {
                activate(s, &id, false, tx);
            }
        }
        Key::Up => walk(s, |at, _| at.map_or(0, |a| a.saturating_sub(1)), tx),
        Key::Down => walk(s, |at, _| at.map_or(0, |a| a + 1), tx),
        Key::PageUp => walk(s, |at, _| at.unwrap_or(0).saturating_sub(page), tx),
        Key::PageDown => walk(s, |at, _| at.unwrap_or(0) + page, tx),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------------------
// The view
// ---------------------------------------------------------------------------

pub fn row_key(id: &str) -> String {
    format!("parts-row-{id}")
}

/// The date a part was kept, as the drawer writes a post's.
fn day(iso: &str) -> Option<String> {
    crate::drawer::format_date(iso.get(..10)?, crate::drawer::current_year())
}

/// Parts over the writing pane (or in page-only view's column).
pub fn view(s: &State) -> El {
    let c = s.look.palette;
    let kit = crate::kit(&c);
    let p = &s.parts;
    let input = text_input(&p.field, fonts::ui(400.0))
        .key(FIELD)
        .label("Search parts")
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(c.ink)
        .caret(c.accent, c.accent.alpha(0.25))
        .placeholder("Search parts", c.ink3)
        .on_edit(|s: &mut State| &mut s.parts.field)
        .on_input_change(typed)
        .on_input_key(key);
    let field = row().key("parts-field-box").grow(1.0).min_w(0.0).h(30.0).pl(8.0).pr(9.0).gap(7.0).center_y().radius(6.0)
        .fill(c.pane).border(1.0, c.line)
        .child(icon(&icons::SEARCH, icons::PICKER).color(c.ink2))
        .child(input);
    let new_lit = menu_open(s) && p.menu.as_deref() == Some(NEW_ROW);
    let new = crate::chrome::icon_button("parts-new", "New part", &icons::PLUS, new_lit || p.hover.as_deref() == Some("+new-button"), &c)
        .on_hover_change(|s: &mut State, on, tx| hover(s, "+new-button", on, tx))
        .on_layout_tx(|s: &mut State, rect, tx| {
            if s.parts.more_rects.get(NEW_ROW) != Some(&rect) {
                s.parts.more_rects.insert(NEW_ROW.into(), rect);
            }
            tx.live_only();
        })
        .on_press(open_new);
    let new = tip::with::<State>(new, "parts-new", tip::Tip::new("New part").side(rune::Side::Bottom));
    let close = crate::chrome::close("parts-close", p.hover.as_deref() == Some("+close"), &c)
        .on_hover_change(|s: &mut State, on, tx| hover(s, "+close", on, tx))
        .on_press(leave);
    let close = tip::with::<State>(close, "parts-close", tip::Tip::new("Close").side(rune::Side::Bottom));
    let top = crate::chrome::bar("parts-top", field, vec![new, close]);
    let mut list = col().w_full().px(8.0).pb(16.0);
    for (n, l) in lines(p).into_iter().enumerate() {
        list = list.child(match l {
            Line::Head(name) => head(n, &name, &c),
            Line::Part { entry, under } => part_row(s, &entry, under),
            Line::New(words) => new_row(s, &words),
            Line::Rubric => rubric_row(s),
        });
    }
    let viewport = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(list)
        .on_layout(|s: &mut State, rect| s.parts.list_h = rect[3]);
    let mut body = col().key("parts").fill(c.pane)
        .role("group")
        .label("Parts")
        .preserve_focus_on_press(true)
        .on_press(|_: &mut State| {})
        .child(top)
        .child(crate::scroll_bar(&kit, LIST, viewport).w_full().grow(1.0).min_h(0.0));
    body = if in_column(s) {
        body.absolute(0.0, crate::TITLE).w(COLUMN.min(s.width)).h((s.height - crate::TITLE).max(0.0)).border_sides([0.0, 1.0, 0.0, 0.0], c.line)
    } else {
        body.absolute(0.0, 0.0).w_full().h_full()
    };
    body
}

fn hover(s: &mut State, id: &str, on: bool, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if on {
        s.parts.hover = Some(id.to_string());
    } else if s.parts.hover.as_deref() == Some(id) {
        s.parts.hover = None;
    }
}

fn head(n: usize, name: &str, c: &crate::theme::Palette) -> El {
    crate::chrome::heading(&format!("parts-head-{n}"), name, n == 0, c)
}

fn part_row(s: &State, e: &Entry, under: bool) -> El {
    let c = s.look.palette;
    let p = &s.parts;
    let on = p.selected.as_deref() == Some(e.name.as_str());
    let name = e.name.clone();
    let label = if under { e.label.clone() } else { e.full_label() };
    let name_el = text(label.clone()).font(fonts::ui(400.0)).color(c.ink).truncate().shrink().w_full().min_w(0.0);
    let mut more = None;
    if e.has_menu() {
        let more_name = name.clone();
        let rect_name = name.clone();
        let lit = menu_open(s) && p.menu.as_deref() == Some(e.name.as_str());
        // Always there, so the menu hangs from it; seen on hover or focus.
        let seen = lit || on;
        more = Some(
            row().key(format!("parts-more-{}", e.name)).w(crate::chrome::ICON_BUTTON).h(crate::chrome::ICON_BUTTON).radius(6.0).center()
                .role("button")
                .label(format!("More for {label}"))
                .fill(if lit { c.line } else { c.pane.alpha(0.0) })
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_layout_tx(move |s: &mut State, rect, tx| {
                    if s.parts.more_rects.get(&rect_name) != Some(&rect) {
                        s.parts.more_rects.insert(rect_name.clone(), rect);
                    }
                    tx.live_only();
                })
                .on_press(move |s: &mut State, tx: &mut rune::Tx| open_menu(s, &more_name, tx))
                .child(icon(&icons::ELLIPSIS, icons::PICKER).color(if seen { c.ink2 } else { c.ink2.alpha(0.0) })),
        );
    }
    let sub = e.own().then(|| {
        let date = e.date.as_deref().and_then(day);
        match (date, e.words.as_deref().filter(|w| !w.trim().is_empty())) {
            (Some(d), Some(w)) => Some(format!("{d} · {w}")),
            (Some(d), None) => Some(d),
            (None, Some(w)) => Some(w.to_string()),
            (None, None) => None,
        }
    }).flatten();
    let hover_name = name.clone();
    let press_name = name.clone();
    let mut r = row().key(row_key(&e.name)).w_full().h(if sub.is_some() { ROW2 } else { ROW }).pl(if under { 26.0 } else { 10.0 }).pr(6.0).gap(10.0).center_y().radius(6.0)
        .role("button")
        .label(label)
        .fill(if on { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_hover_change(move |s: &mut State, on, tx| {
            if on {
                select(s, Some(hover_name.clone()), tx);
            }
        })
        .on_press(move |s: &mut State, tx: &mut rune::Tx| activate(s, &press_name, false, tx));
    let second = sub.map(|sub| text(sub).key(format!("parts-sub-{}", e.name)).font(fonts::caption(400.0)).color(c.ink2).truncate().w_full().min_w(0.0));
    r = r.child(crate::chrome::row_words(name_el, second)).child(crate::chrome::trailing(more, None));
    r
}

fn new_row(s: &State, words: &str) -> El {
    let c = s.look.palette;
    let on = s.parts.selected.as_deref() == Some(NEW_ROW);
    row().key(row_key(NEW_ROW)).w_full().h(ROW).pl(10.0).pr(6.0).gap(8.0).center_y().radius(6.0)
        .role("button")
        .label("New part")
        .fill(if on { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| {
            if on {
                select(s, Some(NEW_ROW.into()), tx);
            }
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| activate(s, NEW_ROW, false, tx))
        .child(icon(&icons::PLUS, icons::PICKER).color(c.ink2))
        .child(text("New part").font(fonts::ui(400.0)).color(c.ink))
        .child(text(words.to_string()).font(fonts::ui(400.0)).color(c.ink2).truncate().shrink().grow(1.0).min_w(0.0))
        .child(crate::chrome::trailing(None, None))
}

/// The last row: what is around the writing, opening Rubric, under a hairline.
fn rubric_row(s: &State) -> El {
    let c = s.look.palette;
    let on = s.parts.selected.as_deref() == Some(RUBRIC_ROW);
    let r = row().key(row_key(RUBRIC_ROW)).w_full().h(ROW).pl(10.0).pr(6.0).gap(10.0).center_y().radius(6.0)
        .role("button")
        .label("Header, footer and more")
        .fill(if on { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| {
            if on {
                select(s, Some(RUBRIC_ROW.into()), tx);
            }
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| activate(s, RUBRIC_ROW, false, tx))
        .child(icon(&icons::PANELS_TOP_LEFT, icons::PICKER).color(c.ink2))
        .child(text("Header, footer and more").font(fonts::ui(400.0)).color(c.ink).truncate().shrink().grow(1.0).min_w(0.0))
        .child(crate::chrome::trailing(None, Some(crate::chrome::trailing_icon(&icons::CHEVRON_RIGHT, &c))));
    col().w_full().pt(8.0).child(el().w_full().h(1.0).mb(8.0).fill(c.line)).child(r)
}

/// Whether the page shows a part's preview: the strip reads `Sample`.
pub fn showing_preview(s: &State) -> bool {
    s.parts.open && s.parts.shown.is_some()
}

/// The title the bar shows while Parts is open.
pub fn title(s: &State) -> Option<&'static str> {
    s.parts.open.then_some("Parts")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, kind: Kind, group: Option<&str>, frame: bool, of: Option<&str>) -> Entry {
        Entry { name: name.into(), label: readable(name.rsplit("--").next().unwrap()), kind, group: group.map(str::to_string), frame, of: of.map(str::to_string), ..Entry::default() }
    }

    #[test]
    fn the_groups_are_the_sites_own_then_the_catalogs_with_each_variant_under_its_part() {
        let all = vec![
            e("tide-table", Kind::Own, None, false, None),
            e("tide-table--dark", Kind::Variant, None, false, Some("tide-table")),
            e("quote", Kind::Catalog, Some("Writing"), false, None),
            e("quote--poet", Kind::Variant, None, false, Some("quote")),
            e("steps", Kind::Catalog, Some("Lists and steps"), false, None),
        ];
        let got: Vec<String> = grouped(&all).iter().map(|l| match l {
            Line::Head(h) => format!("# {h}"),
            Line::Part { entry, under } => format!("{}{}", if *under { "  " } else { "" }, entry.name),
            Line::New(w) => format!("+ {w}"),
            Line::Rubric => "rubric".into(),
        }).collect();
        assert_eq!(got, [
            format!("# {ON_SITE}"), "tide-table".into(), "  tide-table--dark".into(),
            "# Writing".into(), "quote".into(), "  quote--poet".into(),
            "# Lists and steps".into(), "steps".into(),
        ]);
    }

    #[test]
    fn a_variant_inserts_as_its_part_with_its_variant() {
        let v = e("quote--poet", Kind::Variant, None, false, Some("quote"));
        assert_eq!(v.opener(), "::: quote variant=poet");
        assert_eq!(e("quote", Kind::Catalog, None, false, None).opener(), "::: quote");
    }

    #[test]
    fn a_block_goes_on_an_empty_caret_line_or_under_a_written_one_in_one_undo() {
        let mut ed = TextEdit::new("a\n\nb");
        ed.set_caret(2);
        assert_eq!(put_block(&mut ed, "::: quote", true), 1);
        assert_eq!(ed.text, "a\n::: quote\n:::\nb");
        assert_eq!(ed.range(), (11, 11));
        ed.undo();
        assert_eq!(ed.text, "a\n\nb");
        let mut ed = TextEdit::new("a\nb");
        ed.set_caret(0);
        assert_eq!(put_block(&mut ed, "::: divider", false), 1);
        assert_eq!(ed.text, "a\n::: divider\nb");
        assert_eq!(ed.range(), (13, 13));
    }

    #[test]
    fn the_use_count_shows_only_above_zero() {
        let mut x = e("tide-table", Kind::Own, None, false, None);
        assert_eq!(uses(&x), None);
        x.blocks = 3;
        x.pages = 2;
        assert!(uses(&x).is_some_and(|u| u.starts_with('3') && u.contains('2')));
    }
}

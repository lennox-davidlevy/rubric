//! Rubric: `rubric.md`, what is around the writing on every page, as a document in the writing
//! pane. Reached from the drawer's `Rubric` row, Parts' last row or `Ctrl+Shift+L` (which goes
//! back to the document it came from when Rubric is open). Its head names it, says how many
//! parts are on, and switches between two views of the one text:
//!
//! - **Text** is the file, with each part's scope drawn at the end of its `:::` line.
//! - **List** is the parts in page order, each with its checkbox, its scope (which opens the
//!   scope list), `···` (the part's menu, as Tab opens it in Text) and › where it holds
//!   something. The server works out each change (`rubric/frameEdit`); the answer lands in the
//!   open text as one undo step and is saved as typing is (`links::write_titled_keeping`).
//!
//! The header's › (or `Contents` in its menu) opens its links, whose back button returns to the
//! view that opened them. The page beside is never moved: a click on a frame part there puts the
//! caret on its line (Text) or lights its row (List), and the part under the caret or the lit row
//! is outlined in the page (`rubric/highlight`).

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use rune::{Cursor, El, Key, KeyEvent, Phase, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::chrome::{self, Choice};
use crate::links::Link;
use crate::panel::{Item, Panel, Row, Taken};
use crate::state::{self, State};
use crate::{fonts, icons, position};

/// A link row's height, in points.
pub const ROW: f32 = chrome::ROW;

/// What has the keys while List, or the header's links, shows.
pub const LIST: &str = "rubric-list";
pub const LINKS: &str = "rubric-links";

/// The scope list opened from a List row's caption.
pub const SCOPE: &str = "rubric-scope";

/// The setting a frame part's kinds of page are written as.
pub const SCOPE_KEY: &str = "on";

/// The Address form's two fields.
pub const NAME_FIELD: &str = "rubric-address-name";
pub const URL_FIELD: &str = "rubric-address-url";

/// The kinds of page a part shows on, as `on=` writes them, and as the scope list says them.
pub const KINDS: [(&str, &str); 3] = [("home", "Home"), ("pages", "Pages"), ("posts", "Posts")];

/// The setting drawn as a two-way switch under a part's row in List, as the design draws it.
const SWITCHES: &[(&str, &str, [(&str, &str); 2])] = &[
    ("header", "sticky", [("scrolls", "Scrolls"), ("stays", "Stays")]),
    ("sidebar", "side", [("left", "Left"), ("right", "Right")]),
];

/// List's page order, by family: what is above the writing, then what is around and under it.
const ABOVE: &[&str] = &["header", "banner", "search", "theme-switch", "languages"];
const BELOW: &[&str] = &[
    "breadcrumbs", "cover", "post-meta", "sidebar", "page-contents", "author", "tags", "share", "series", "related", "pager", "comments",
    "footer", "social", "reading-progress", "to-top",
];

/// The checkbox's square box.
const CHECK_BOX: f32 = 24.0;

pub const SCOPE_WIDTH: f32 = 200.0;

/// A frame part's settings, as `rubric/frame` gives them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    pub name: String,
    pub values: Vec<String>,
    pub default: Option<String>,
    pub value: Option<String>,
}

impl Setting {
    /// The value in force: the one written, else the default.
    pub fn current(&self) -> Option<&str> {
        self.value.as_deref().or(self.default.as_deref())
    }
}

/// One part of the frame, as `rubric/frame` gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub label: String,
    pub on: bool,
    pub holds_writing: bool,
    pub settings: Vec<Setting>,
    /// Its opening and closing lines in `rubric.md`, while it is on.
    pub line: Option<u32>,
    pub close: Option<u32>,
    /// The built-in part a writer's own part stands for.
    pub stands_for: Option<String>,
    /// The site can have its own drawing of it.
    pub changeable: bool,
    /// Where it shows, where it shows when its line says nothing, and where it may.
    pub scope: Vec<String>,
    pub scope_default: Vec<String>,
    pub scope_allowed: Vec<String>,
}

impl Part {
    pub fn setting(&self, name: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.name == name)
    }

    /// The built-in part it is, or stands for.
    pub fn family(&self) -> &str {
        self.stands_for.as_deref().unwrap_or(&self.name)
    }

    /// Whether it shows on pages of `kind` (home, pages, posts).
    pub fn shows_on(&self, kind: &str) -> bool {
        self.scope.iter().any(|k| k == kind)
    }
}

/// The frame: the two groups and the header's links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub page: Vec<Part>,
    pub post: Vec<Part>,
    pub links: Vec<Link>,
}

impl Frame {
    pub fn parse(v: &Value) -> Option<Frame> {
        let strings = |x: Option<&Value>| -> Vec<String> {
            x.and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default()
        };
        let every = || KINDS.iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>();
        let or_every = |x: Vec<String>| if x.is_empty() { every() } else { x };
        let parts = |k: &str| -> Option<Vec<Part>> {
            Some(v.get(k)?.as_array()?.iter().filter_map(|p| {
                Some(Part {
                    name: p.get("name")?.as_str()?.to_string(),
                    label: p.get("label")?.as_str()?.to_string(),
                    on: p.get("on").and_then(Value::as_bool).unwrap_or(false),
                    holds_writing: p.get("holdsWriting").and_then(Value::as_bool).unwrap_or(false),
                    settings: p.get("settings").and_then(Value::as_array).map(|a| a.iter().filter_map(|s| Some(Setting {
                        name: s.get("name")?.as_str()?.to_string(),
                        values: strings(s.get("values")),
                        default: s.get("default").and_then(Value::as_str).map(str::to_string),
                        value: s.get("value").and_then(Value::as_str).map(str::to_string),
                    })).collect()).unwrap_or_default(),
                    line: p.get("line").and_then(Value::as_u64).map(|n| n as u32),
                    close: p.get("close").and_then(Value::as_u64).map(|n| n as u32),
                    stands_for: p.get("for").and_then(Value::as_str).map(str::to_string),
                    changeable: p.get("changeable").and_then(Value::as_bool).unwrap_or(false),
                    scope: or_every(strings(p.get("scope"))),
                    scope_default: or_every(strings(p.get("scopeDefault"))),
                    scope_allowed: or_every(strings(p.get("scopeAllowed"))),
                })
            }).collect())
        };
        let links = v.get("links").and_then(Value::as_array).map(|a| a.iter().filter_map(|l| Some(Link {
            label: l.get("label")?.as_str()?.to_string(),
            url: l.get("url")?.as_str()?.to_string(),
        })).collect()).unwrap_or_default();
        Some(Frame { page: parts("page")?, post: parts("post")?, links })
    }

    pub fn part(&self, name: &str) -> Option<&Part> {
        self.page.iter().chain(&self.post).find(|p| p.name == name)
    }

    fn part_mut(&mut self, name: &str) -> Option<&mut Part> {
        self.page.iter_mut().chain(&mut self.post).find(|p| p.name == name)
    }

    /// The header that is on: the built-in or one standing for it.
    pub fn header(&self) -> Option<&Part> {
        self.page.iter().find(|p| p.on && p.family() == "header")
    }

    pub fn header_on(&self) -> bool {
        self.header().is_some()
    }

    /// How many parts are on.
    pub fn on_count(&self) -> usize {
        self.page.iter().chain(&self.post).filter(|p| p.on).count()
    }

    /// List's rows: the parts on in page order, how many of them are above the writing, then
    /// the parts not used.
    pub fn in_order(&self) -> (Vec<&Part>, usize, Vec<&Part>) {
        let all: Vec<&Part> = self.page.iter().chain(&self.post).collect();
        let rank = |p: &&Part| {
            let f = p.family();
            ABOVE.iter().position(|x| *x == f).or_else(|| BELOW.iter().position(|x| *x == f).map(|i| ABOVE.len() + i)).unwrap_or(usize::MAX)
        };
        let mut on: Vec<&Part> = all.iter().copied().filter(|p| p.on).collect();
        on.sort_by_key(rank);
        let above = on.iter().filter(|p| ABOVE.contains(&p.family())).count();
        let off = all.into_iter().filter(|p| !p.on).collect();
        (on, above, off)
    }
}

/// The document's two views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Text,
    List,
}

/// A header link being dragged to a new place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drag {
    pub from: usize,
    pub to: usize,
}

/// The `Address…` form.
#[derive(Clone, Debug, Default)]
pub struct Address {
    pub name: TextEdit,
    pub url: TextEdit,
}

/// Where a part's scope is drawn at its line's end in Text, measured as a draft label is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineBox {
    pub dy: f32,
    pub h: f32,
    pub wrapped: bool,
    pub text_w: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Rubric {
    /// List, or the header's links, shows in the text's place.
    pub open: bool,
    pub view: View,
    /// The header's links show, opened from this view.
    pub links_from: Option<View>,
    /// The frame as last answered, with the changes asked since drawn on it.
    pub frame: Option<Frame>,
    frame_req: Option<i64>,
    /// The text's version the frame was asked for.
    frame_for: Option<i32>,
    /// Changes waiting to be asked, in order, and the one asked: one from an open scope list
    /// keeps it open.
    pending: VecDeque<(Value, bool)>,
    edit_req: Option<(i64, bool)>,
    /// The split when Rubric opened from page only; put back when it closes.
    pub split_before: Option<f32>,
    /// The document open before Rubric, open again when it closes.
    pub return_to: Option<PathBuf>,
    pub hover: Option<String>,
    /// List's lit row: a part's name.
    pub selected: Option<String>,
    pub drag: Option<Drag>,
    pub address: Option<Address>,
    /// Where List's captions and `···` are, by `scope-<name>` and `more-<name>`.
    pub rects: HashMap<String, [f32; 4]>,
    /// The rect an editor panel opened from List hangs from.
    pub anchor: Option<String>,
    /// The part whose scope list is open from List.
    pub menu: Option<String>,
    /// The part last outlined in the page, as told; `None` before anything was.
    lit: Option<Option<String>>,
    /// Each scope's line box in Text, by line, and what they were measured for.
    pub boxes: HashMap<u32, LineBox>,
    boxes_for: Option<(i32, i32, u16)>,
    boxes_seq: u64,
    /// A row scrolled into view once drawn.
    pub reveal: Option<String>,
}

// ---------------------------------------------------------------------------
// Scope
// ---------------------------------------------------------------------------

/// What a scope reads as: `Every page`, or the kinds, `Home, Posts`.
pub fn caption(scope: &[String], allowed: &[String]) -> String {
    if allowed.len() == KINDS.len() && KINDS.iter().all(|(k, _)| scope.iter().any(|s| s == k)) {
        return "Every page".into();
    }
    KINDS.iter().filter(|(k, _)| scope.iter().any(|s| s == k)).map(|(_, w)| *w).collect::<Vec<_>>().join(", ")
}

/// The scope after `row` of the scope list is chosen: `every` clears the kinds; a kind is added
/// or taken out, and none left is the default again.
pub fn toggled(scope: &[String], allowed: &[String], default: &[String], row: &str) -> Vec<String> {
    let every = allowed.len() == KINDS.len() && scope.len() == KINDS.len();
    if row == "every" {
        return allowed.to_vec();
    }
    if !allowed.iter().any(|a| a == row) {
        return scope.to_vec();
    }
    let mut next: Vec<String> = if every { Vec::new() } else { scope.to_vec() };
    if next.iter().any(|k| k == row) {
        next.retain(|k| k != row);
    } else {
        next.push(row.to_string());
    }
    if next.is_empty() {
        return default.to_vec();
    }
    KINDS.iter().map(|(k, _)| k.to_string()).filter(|k| next.contains(k)).collect()
}

/// The scope list's rows: `Every page`, then the three kinds; those a part may not show on are
/// off.
pub fn scope_rows(scope: &[String], allowed: &[String]) -> Vec<Row> {
    let every = allowed.len() == KINDS.len() && scope.len() == KINDS.len();
    let mut every_row = Item::new("every", "Every page").check(every);
    if allowed.len() < KINDS.len() {
        every_row = every_row.off();
    }
    let mut rows = vec![Row::Item(every_row), Row::Sep];
    for (k, w) in KINDS {
        let mut item = Item::new(k, w).check(!every && scope.iter().any(|s| s == k));
        if !allowed.iter().any(|a| a == k) {
            item = item.off();
        }
        rows.push(Row::Item(item));
    }
    rows
}

// ---------------------------------------------------------------------------
// The text
// ---------------------------------------------------------------------------

/// The part a `:::` line opens: its name, when it names one (not a closer, `new:` or the theme).
pub fn opener_name(line: &str) -> Option<&str> {
    if !crate::part::names_something(line) {
        return None;
    }
    let name = line.trim_start().trim_start_matches(':').split_whitespace().next()?;
    (name.bytes().next().is_some_and(|b| b.is_ascii_lowercase()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')).then_some(name)
}

fn is_closer(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && t.bytes().all(|b| b == b':')
}

/// The part whose block holds line `at` of `text`, and its opening line: a block runs from its
/// `:::` line to its closer, or is its line alone when another part comes first.
pub fn part_at(text: &str, at: u32) -> Option<(u32, String)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let at = (at as usize).min(lines.len().saturating_sub(1));
    for i in (0..=at).rev() {
        if let Some(name) = opener_name(lines[i]) {
            if i == at {
                return Some((i as u32, name.to_string()));
            }
            for (j, l) in lines.iter().enumerate().skip(i + 1) {
                if is_closer(l) {
                    return (at <= j).then(|| (i as u32, name.to_string()));
                }
                if opener_name(l).is_some() {
                    return None;
                }
            }
            return None;
        }
        if is_closer(lines[i]) && i < at {
            return None;
        }
    }
    None
}

/// What a line's `on=` says, as kinds, when it says anything.
fn line_scope(line: &str) -> Option<Vec<String>> {
    let head = crate::part::lead(line);
    let value = head.split_whitespace().find_map(|t| t.strip_prefix("on="))?.trim_matches('"');
    Some(value.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect())
}

/// Each frame part's line in the text, with its scope as the line reads.
pub fn scope_marks(s: &State) -> Vec<(u32, String)> {
    let Some(f) = &s.rubric.frame else { return Vec::new() };
    let mut out = Vec::new();
    for (i, line) in s.edit.text.split('\n').enumerate() {
        let Some(name) = opener_name(line) else { continue };
        let Some(p) = f.part(name) else { continue };
        let scope = line_scope(line)
            .map(|asked| p.scope_allowed.iter().filter(|k| asked.contains(k)).cloned().collect::<Vec<_>>())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| p.scope_default.clone());
        out.push((i as u32, caption(&scope, &p.scope_allowed)));
    }
    out
}

/// Measures where each scope goes, as `state::sync_draft_boxes` does for draft labels.
pub fn sync_boxes(s: &mut State, tx: &mut Tx) {
    if s.post != crate::post::Post::Rubric || s.rubric.open {
        if !s.rubric.boxes.is_empty() {
            s.rubric.boxes.clear();
        }
        s.rubric.boxes_for = None;
        return;
    }
    let stamp = (s.version, (s.editor_rect[2] * 10.0).round() as i32, s.writing_zoom);
    if s.editor_rect[2] <= 0.0 || s.rubric.boxes_for == Some(stamp) {
        return;
    }
    s.rubric.boxes_for = Some(stamp);
    s.rubric.boxes_seq = s.rubric.boxes_seq.wrapping_add(1);
    let seq = s.rubric.boxes_seq;
    let marks = scope_marks(s);
    s.rubric.boxes.retain(|l, _| marks.iter().any(|(m, _)| m == l));
    let scale = s.writing_scale();
    for (line, _) in marks {
        let r = position::line_range(&s.edit.text, line);
        let text_w = crate::draft::writing_width(&s.edit.text[r.clone()], scale);
        let end = r.end;
        let start = r.start;
        let keep = move |s: &mut State, b: rune::TextLine| {
            let wrapped = b.next.is_some_and(|next| next <= end);
            s.rubric.boxes.insert(line, LineBox { dy: b.rect[1] - s.editor_rect[1], h: b.rect[3], wrapped, text_w });
        };
        // Read as `state::sync_draft_boxes` reads: a box from before the edit is not kept, and a
        // second read sees the edit laid out.
        tx.text_line("editor", start, move |s: &mut State, b, tx| {
            if s.rubric.boxes_seq != seq {
                return;
            }
            if let Some(b) = b
                && state::fits(&s.edit.text, &b, start, end)
            {
                keep(s, b);
            }
            tx.text_line("editor", start, move |s: &mut State, b, _| {
                if s.rubric.boxes_seq == seq
                    && let Some(b) = b
                {
                    keep(s, b);
                }
            });
        });
    }
}

// ---------------------------------------------------------------------------
// The server
// ---------------------------------------------------------------------------

/// Asks for the frame when nothing is in flight.
pub fn refresh(s: &mut State) {
    if s.rubric.frame_req.is_none() && s.rubric.edit_req.is_none() {
        s.rubric.frame_for = Some(s.version);
        s.rubric.frame_req = state::request(s, "rubric/frame", json!({}));
    }
}

/// Queues a change to `rubric.md` and asks it when nothing is in flight; `keep` when the scope
/// list it came from stays open.
fn change(s: &mut State, params: Value, keep: bool) {
    s.rubric.pending.push_back((params, keep));
    kick(s);
}

fn kick(s: &mut State) {
    if s.rubric.frame_req.is_some() || s.rubric.edit_req.is_some() {
        return;
    }
    if let Some((next, keep)) = s.rubric.pending.pop_front() {
        s.rubric.edit_req = state::request(s, "rubric/frameEdit", next).map(|id| (id, keep));
    }
}

/// Drops everything (another site was opened).
pub fn reset(s: &mut State) {
    s.rubric = Rubric::default();
}

/// Takes the server's answer when it is one of Rubric's.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    if s.rubric.frame_req == Some(id) {
        s.rubric.frame_req = None;
        match result.as_ref().ok().and_then(Frame::parse) {
            Some(f) if s.rubric.pending.is_empty() => s.rubric.frame = Some(f),
            // Changes asked since are drawn on the old one until their answers are in.
            Some(_) => {}
            None => eprintln!("rubric/frame failed"),
        }
        s.rubric.boxes_for = None;
        if crate::post::open(s) {
            crate::post::frame_arrived(s);
        }
        kick(s);
        return true;
    }
    if let Some((req, keep)) = s.rubric.edit_req
        && req == id
    {
        s.rubric.edit_req = None;
        match result.as_ref().ok().and_then(|v| v.get("text")).and_then(Value::as_str) {
            Some(text) => {
                let text = text.to_string();
                crate::links::write_titled_keeping(s, &text, "Rubric not saved", keep);
            }
            None => {
                eprintln!("rubric/frameEdit failed: {result:?}");
                crate::draft::flash(s, "Rubric not saved", crate::draft::Tone::Warn, "rubric.md was not changed.");
            }
        }
        if s.rubric.pending.is_empty() {
            refresh(s);
        } else {
            kick(s);
        }
        return true;
    }
    false
}

/// At the start of each frame (`AppSpec::poll`): List and the links go when another document
/// took Rubric's place, the frame follows the text, and the page outlines the part the writer is
/// on.
pub fn poll(s: &mut State, _tx: &mut Tx) -> bool {
    let mut changed = false;
    let doc = is_doc(s);
    if !doc && (s.rubric.open || s.rubric.links_from.is_some()) {
        s.rubric.open = false;
        s.rubric.links_from = None;
        s.rubric.menu = None;
        s.rubric.anchor = None;
        changed = true;
    }
    if doc && s.rubric.frame_for != Some(s.version) && s.rubric.pending.is_empty() {
        refresh(s);
    }
    let want = if doc { lit_part(s) } else { None };
    // The Theme Studio lights its own component while it is open.
    if s.client.is_some() && !s.studio.open && s.rubric.lit.as_ref() != Some(&want) && (doc || s.rubric.lit.is_some()) {
        state::notify(s, "rubric/highlight", json!({ "part": want }));
        s.rubric.lit = Some(want);
    }
    changed
}

/// The family of the part to outline in the page: the links' header, List's lit row, or the
/// block under the caret in Text.
pub fn lit_part(s: &State) -> Option<String> {
    if covered(s) {
        return None;
    }
    let f = s.rubric.frame.as_ref()?;
    let family = |name: &str| f.part(name).map_or(name.to_string(), |p| p.family().to_string());
    if s.rubric.links_from.is_some() {
        return Some("header".into());
    }
    if s.rubric.open {
        return s.rubric.selected.as_deref().map(family);
    }
    let at = position::line_char(&s.edit.text, s.edit.focus).0;
    part_at(&s.edit.text, at).map(|(_, name)| family(&name))
}

/// A click on a frame part in the page (`rubric/clicked` with its family): List lights its row;
/// Text takes the caret to its line.
pub fn clicked(s: &mut State, family: &str, line: Option<u32>) -> bool {
    if !is_doc(s) || covered(s) {
        return false;
    }
    if !s.rubric.open {
        return line.is_some_and(|l| state::page_clicked(s, l));
    }
    if s.rubric.links_from.is_some() {
        return false;
    }
    let Some(name) = s.rubric.frame.as_ref().and_then(|f| f.page.iter().chain(&f.post).find(|p| p.on && p.family() == family)).map(|p| p.name.clone()) else {
        return false;
    };
    s.rubric.selected = Some(name.clone());
    s.rubric.reveal = Some(name);
    true
}

// ---------------------------------------------------------------------------
// Opening and closing
// ---------------------------------------------------------------------------

/// Whether `rubric.md` is the open document.
pub fn in_rubric(s: &State) -> bool {
    !s.uri.is_empty() && crate::posts::site_root(s).is_some_and(|site| s.path == site.join("rubric.md"))
}

/// Whether Rubric is the open document.
pub fn is_doc(s: &State) -> bool {
    s.post == crate::post::Post::Rubric && in_rubric(s)
}

/// Whether another screen (the theme picker, Parts, Sites) is over Rubric: the page beside is
/// that screen's, not Rubric's.
fn covered(s: &State) -> bool {
    s.site_theme.open || s.parts.open || s.sites.open
}

/// Opens Rubric in the writing pane, in the view it was last in. The page stays where it is.
pub fn open(s: &mut State, tx: &mut Tx) {
    if is_doc(s) || s.sites.open || s.current_site.is_none() || s.waiting_for_page {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::site_theme::leave(s, tx);
    crate::parts::leave(s, tx);
    crate::drawer::close_no_focus(s, tx);
    crate::look::close_panels(s);
    s.date_picker = None;
    crate::settings::close_site_settings(s);
    let from = (!s.uri.is_empty() && !in_rubric(s)).then(|| s.path.clone());
    if !state::open_rubric(s, None, tx) {
        return;
    }
    if from.is_some() {
        s.rubric.return_to = from;
    }
    if s.split <= 0.0 {
        s.rubric.split_before.get_or_insert(s.split);
        crate::toolbar::set_panes(s, crate::toolbar::Panes::Both, tx);
    }
    s.rubric.links_from = None;
    s.rubric.menu = None;
    s.rubric.anchor = None;
    s.rubric.address = None;
    s.rubric.drag = None;
    s.rubric.open = s.rubric.view == View::List;
    if s.site_pages.is_none() {
        crate::posts::request_pages(s);
    }
    refresh(s);
    if s.rubric.open {
        tx.focus(LIST, false);
    }
}

/// Leaves Rubric for the document it opened from.
pub fn leave(s: &mut State, tx: &mut Tx) {
    if !is_doc(s) {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    s.rubric.open = false;
    s.rubric.links_from = None;
    s.rubric.menu = None;
    s.rubric.anchor = None;
    s.rubric.address = None;
    s.rubric.drag = None;
    if let Some(back) = s.rubric.return_to.take() {
        state::switch_document(s, back, tx);
    }
    if let Some(split) = s.rubric.split_before.take() {
        crate::toolbar::set_panes(s, if split <= 0.0 { crate::toolbar::Panes::Page } else { crate::toolbar::Panes::Write }, tx);
    }
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// `Ctrl+Shift+L`: opens Rubric, or goes back from it.
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if is_doc(s) { leave(s, tx) } else { open(s, tx) }
}

/// `Text | List` pressed.
pub fn set_view(s: &mut State, view: View, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    s.rubric.view = view;
    s.rubric.links_from = None;
    s.rubric.menu = None;
    s.rubric.anchor = None;
    s.rubric.address = None;
    s.rubric.open = view == View::List;
    if s.rubric.open {
        // The row of the part under the caret is lit.
        let at = position::line_char(&s.edit.text, s.edit.focus).0;
        if let Some((_, name)) = part_at(&s.edit.text, at) {
            s.rubric.reveal = Some(name.clone());
            s.rubric.selected = Some(name);
        }
        tx.focus(LIST, false);
    } else {
        if let Some(line) = s.rubric.selected.as_ref().and_then(|n| s.rubric.frame.as_ref()?.part(n)?.line) {
            s.edit.set_caret(position::line_range(&s.edit.text, line).start);
            s.reveal_caret = true;
            state::moved(s);
        }
        tx.focus("editor", false);
    }
}

/// The header's links, opened from the view showing.
pub fn open_links(s: &mut State, tx: &mut Tx) {
    if !is_doc(s) {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    s.rubric.links_from = Some(s.rubric.view);
    s.rubric.open = true;
    s.rubric.drag = None;
    s.rubric.address = None;
    s.rubric.anchor = None;
    if s.site_pages.is_none() {
        crate::posts::request_pages(s);
    }
    tx.scroll_to_y("writing", 0.0);
    tx.focus(LINKS, false);
}

/// `‹ Rubric` on the links: back to the view that opened them.
pub fn back(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(view) = s.rubric.links_from.take() else { return };
    s.rubric.address = None;
    s.rubric.drag = None;
    s.rubric.view = view;
    s.rubric.open = view == View::List;
    tx.focus(if s.rubric.open { LIST } else { "editor" }, false);
}

// ---------------------------------------------------------------------------
// List
// ---------------------------------------------------------------------------

/// A row lit: the page outlines its part.
pub fn select(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.rubric.selected = Some(name.to_string());
}

/// A part's checkbox pressed: on writes its block (and its starter), off takes it out.
pub fn toggle_part(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(p) = s.rubric.frame.as_ref().and_then(|f| f.part(name)).cloned() else { return };
    set_on(s, name, !p.on);
}

fn set_on(s: &mut State, name: &str, on: bool) {
    if let Some(f) = &mut s.rubric.frame {
        // A part standing for another takes its place, and back.
        let family = f.part(name).map_or(name.to_string(), |p| p.family().to_string());
        if on {
            for p in f.page.iter_mut().chain(&mut f.post) {
                if p.family() == family && p.name != name {
                    p.on = false;
                }
            }
        }
        if let Some(p) = f.part_mut(name) {
            p.on = on;
            if !on {
                p.line = None;
                p.close = None;
            }
        }
    }
    change(s, json!({ "part": name, "on": on }), false);
}

/// A switch's value chosen.
pub fn set_setting(s: &mut State, part: &str, setting: &str, value: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(f) = &mut s.rubric.frame else { return };
    let Some(p) = f.part_mut(part) else { return };
    let Some(st) = p.settings.iter_mut().find(|x| x.name == setting) else { return };
    if st.current() == Some(value) {
        return;
    }
    st.value = Some(value.to_string());
    change(s, json!({ "part": part, "settings": { setting: value } }), false);
}

/// A row's scope pressed: its scope list, hung from the caption.
pub fn open_scope(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(p) = s.rubric.frame.as_ref().and_then(|f| f.part(name)) else { return };
    let rows = scope_rows(&p.scope, &p.scope_allowed);
    s.panels = vec![Panel::new(SCOPE, p.label.clone(), SCOPE_WIDTH, rows)];
    s.rubric.menu = Some(name.to_string());
    s.rubric.selected = Some(name.to_string());
}

/// The scope list's row chosen: the line's `on=` written, the list kept open.
pub fn choose_scope(s: &mut State, name: &str, row: &str) {
    let Some(p) = s.rubric.frame.as_mut().and_then(|f| f.part_mut(name)) else { return };
    let next = toggled(&p.scope, &p.scope_allowed, &p.scope_default, row);
    if next == p.scope {
        return;
    }
    p.scope = next.clone();
    let rows = scope_rows(&p.scope, &p.scope_allowed);
    if let Some(panel) = s.panels.first_mut().filter(|x| x.id == SCOPE) {
        panel.rows = rows;
    }
    change(s, json!({ "part": name, "scope": next }), true);
}

/// A row's `···`: the part's menu, as Tab on its line opens it in Text, hung from the button.
pub fn open_menu(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(line) = s.rubric.frame.as_ref().and_then(|f| f.part(name)).and_then(|p| p.line) else { return };
    if s.rubric.edit_req.is_some() || !s.rubric.pending.is_empty() {
        return;
    }
    crate::look::close_panels(s);
    s.rubric.menu = None;
    s.rubric.selected = Some(name.to_string());
    s.rubric.anchor = Some(format!("more-{name}"));
    s.edit.set_caret(position::line_range(&s.edit.text, line).start);
    s.last_range = s.edit.range();
    crate::part::tab(s, false, tx);
}

/// Where an editor panel opened from List hangs: from the row's `···`.
pub fn panel_anchor(s: &State) -> Option<[f32; 4]> {
    if !s.rubric.open || s.panels.is_empty() {
        return None;
    }
    let r = s.rubric.rects.get(s.rubric.anchor.as_ref()?)?;
    Some([r[0], r[1], 1.0, r[3]])
}

/// A row's ›: the header's links; another part's block, in Text.
pub fn open_part(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(p) = s.rubric.frame.as_ref().and_then(|f| f.part(name)).cloned() else { return };
    if p.family() == "header" {
        open_links(s, tx);
        return;
    }
    s.rubric.selected = Some(name.to_string());
    set_view(s, View::Text, tx);
}

pub fn owns_panel(id: &str) -> bool {
    id == SCOPE
}

/// Whether a row's scope list is open over List.
pub fn menu_open(s: &State) -> bool {
    s.rubric.open && s.rubric.menu.is_some() && s.panels.first().is_some_and(|p| owns_panel(&p.id))
}

/// Closes the scope list; List has the keys again.
pub fn close_menu(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    s.rubric.menu = None;
    tx.focus(LIST, false);
}

/// Where the scope list opens: under its row's caption, inside the window.
pub fn menu_rect(s: &State) -> [f32; 4] {
    let h = s.panels.first().map_or(0.0, Panel::height);
    let w = s.panels.first().map_or(SCOPE_WIDTH, |p| p.width);
    let at = s.rubric.menu.as_ref().and_then(|m| s.rubric.rects.get(&format!("scope-{m}"))).copied().unwrap_or([s.pane[0] + 40.0, crate::TITLE + 80.0, 60.0, 16.0]);
    let x = at[0].clamp(4.0, (s.width - w - 4.0).max(4.0));
    let below = at[1] + at[3] + 4.0;
    let y = if below + h <= s.height - 4.0 { below } else { (at[1] - 4.0 - h).max(crate::TITLE) };
    [x, y, w, h]
}

/// What the scope list answered.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    let Some(name) = s.rubric.menu.clone() else {
        crate::look::close_panels(s);
        return;
    };
    match (id, taken) {
        (SCOPE, Taken::Chose(row)) => choose_scope(s, &name, &row),
        (_, Taken::Closed | Taken::Back | Taken::Passed) => close_menu(s, tx),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// The header's links
// ---------------------------------------------------------------------------

/// The two-way switch under `part`'s row: its setting and two values with their words.
pub fn switch_of(part: &str) -> Option<(&'static str, [(&'static str, &'static str); 2])> {
    SWITCHES.iter().find(|(p, _, _)| *p == part).map(|&(_, setting, values)| (setting, values))
}

/// Whether Comments is on with no service named: it draws nothing.
pub fn no_service(p: &Part) -> bool {
    p.name == "comments" && p.on && p.setting("service").is_some_and(|s| s.current().is_none_or(|v| v.trim().is_empty()))
}

/// `links` with the one at `from` moved to `to`.
pub fn reorder(links: &[Link], from: usize, to: usize) -> Vec<Link> {
    let mut out = links.to_vec();
    if from < out.len() {
        let l = out.remove(from);
        out.insert(to.min(out.len()), l);
    }
    out
}

/// An address as typed, as a link holds it: a site's own path or a full address as it is, any
/// other gets `https://`.
pub fn address_url(typed: &str) -> String {
    let t = typed.trim();
    if t.starts_with('/') || t.starts_with('#') || t.contains("://") || t.starts_with("mailto:") {
        t.to_string()
    } else {
        format!("https://{t}")
    }
}

/// What a link is: a page of the site, a tag, or an outside address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Page,
    Tag,
    Address,
}

/// The site's pages and tags a header can link to, in the order `Not in it` lists them: Home,
/// the pages, Posts, the tags.
pub fn candidates(s: &State) -> Vec<(Link, Kind)> {
    let mut out = vec![(Link { label: "Home".into(), url: "/".into() }, Kind::Page)];
    let site = crate::posts::site_root(s);
    if let (Some(pages), Some(site)) = (&s.site_pages, &site) {
        for p in pages.pages.iter().filter(|p| p.kind == "page") {
            if let Some(url) = state::uri_path(&p.uri).and_then(|path| crate::links::page_url(site, &path)) {
                out.push((Link { label: p.title.clone(), url }, Kind::Page));
            }
        }
    }
    out.push((Link { label: "Posts".into(), url: "/posts/".into() }, Kind::Page));
    if let Some(pages) = &s.site_pages {
        for t in &pages.tags {
            if let Some(slug) = t.tag_slug() {
                out.push((Link { label: t.title.clone(), url: crate::links::tag_url(slug) }, Kind::Tag));
            }
        }
    }
    out
}

fn same_url(a: &str, b: &str) -> bool {
    let norm = |u: &str| {
        let t = u.trim().trim_matches('/');
        if t.is_empty() { "/".to_string() } else { format!("/{t}/") }
    };
    norm(a) == norm(b)
}

/// What `url` links to, among `candidates`.
pub fn kind_of(cands: &[(Link, Kind)], url: &str) -> Kind {
    cands.iter().find(|(l, _)| same_url(&l.url, url)).map_or(Kind::Address, |(_, k)| *k)
}

/// The candidates not in `links`.
pub fn not_in(cands: &[(Link, Kind)], links: &[Link]) -> Vec<(Link, Kind)> {
    cands.iter().filter(|(c, _)| !links.iter().any(|l| same_url(&l.url, &c.url))).cloned().collect()
}

/// The header's links written as `links`.
fn set_links(s: &mut State, links: Vec<Link>) {
    let on = s.rubric.frame.as_ref().is_some_and(Frame::header_on);
    if let Some(f) = &mut s.rubric.frame {
        f.links = links.clone();
    }
    let list: Vec<Value> = links.iter().map(|l| json!({ "label": l.label, "url": l.url })).collect();
    let mut params = json!({ "part": "header", "links": list });
    if !on {
        params["on"] = json!(true);
        if let Some(p) = s.rubric.frame.as_mut().and_then(|f| f.part_mut("header")) {
            p.on = true;
        }
    }
    change(s, params, false);
}

fn links(s: &State) -> Vec<Link> {
    s.rubric.frame.as_ref().map(|f| f.links.clone()).unwrap_or_default()
}

/// `−` on a link: it leaves the header.
pub fn remove_link(s: &mut State, at: usize, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let mut l = links(s);
    if at < l.len() {
        l.remove(at);
        set_links(s, l);
    }
}

/// `+` on a page or tag: it joins the header at its end.
pub fn add_link(s: &mut State, link: Link, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let mut l = links(s);
    if !l.iter().any(|x| same_url(&x.url, &link.url)) {
        l.push(link);
        set_links(s, l);
    }
}

/// A link's grip dragged: it follows the pointer by whole rows and lands where it is let go.
pub fn drag_link(s: &mut State, at: usize, d: &rune::Drag, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let n = links(s).len();
    if n == 0 {
        return;
    }
    let to = ((at as f32) + (d.dy / ROW).round()).clamp(0.0, (n - 1) as f32) as usize;
    match d.phase {
        Phase::Down => s.rubric.drag = Some(Drag { from: at, to: at }),
        Phase::Move => s.rubric.drag = Some(Drag { from: at, to }),
        Phase::Up => {
            s.rubric.drag = None;
            if to != at {
                let next = reorder(&links(s), at, to);
                set_links(s, next);
            }
        }
    }
}

/// The links as drawn: in the order a drag would leave them.
pub fn shown_links(s: &State) -> Vec<(usize, Link)> {
    let l: Vec<(usize, Link)> = links(s).into_iter().enumerate().collect();
    match s.rubric.drag {
        Some(Drag { from, to }) if from < l.len() => {
            let mut out = l;
            let x = out.remove(from);
            out.insert(to.min(out.len()), x);
            out
        }
        _ => l,
    }
}

/// `Address…`: the form opens with its name field.
pub fn start_address(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.rubric.address = Some(Address::default());
    tx.focus(NAME_FIELD, false);
}

/// Save in the form: the address joins the header at its end.
pub fn save_address(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(a) = &s.rubric.address else { return };
    let (label, url) = (a.name.text.trim().to_string(), a.url.text.trim().to_string());
    if label.is_empty() || url.is_empty() {
        return;
    }
    s.rubric.address = None;
    let mut l = links(s);
    l.push(Link { label: crate::post::sanitize_single_line(&label), url: address_url(&url) });
    set_links(s, l);
    tx.focus(LINKS, false);
}

pub fn cancel_address(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.rubric.address = None;
    tx.focus(LINKS, false);
}

/// Keys in the form's fields: Return goes from the name to the address, then saves; Esc cancels.
fn address_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx, url: bool) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match ev.key {
        Key::Escape => cancel_address(s, tx),
        Key::Enter if !url => tx.focus(URL_FIELD, false),
        Key::Enter => save_address(s, tx),
        Key::Tab => tx.focus(if url { NAME_FIELD } else { URL_FIELD }, false),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// List's and the links' keys while no panel is open: the arrows walk List's rows, Space checks
/// one, Enter opens its menu; Esc on the links goes back. The writing takes no keys under them.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.rubric.open || !is_doc(s) || !s.panels.is_empty() {
        return false;
    }
    if crate::toolbar::shortcut(ev).is_some() {
        return crate::toolbar::key(s, ev, tx);
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return true;
    }
    if s.rubric.links_from.is_some() {
        if ev.key == Key::Escape {
            back(s, tx);
        }
        return true;
    }
    let order: Vec<String> = s.rubric.frame.as_ref().map(|f| {
        let (on, _, off) = f.in_order();
        on.into_iter().chain(off).map(|p| p.name.clone()).collect()
    }).unwrap_or_default();
    let at = s.rubric.selected.as_ref().and_then(|n| order.iter().position(|o| o == n));
    let walk = |to: usize, s: &mut State, tx: &mut Tx| {
        if let Some(name) = order.get(to) {
            s.rubric.selected = Some(name.clone());
            tx.scroll_into_view_in("writing", row_key(name));
        }
    };
    match ev.key {
        Key::Down => walk(at.map_or(0, |a| (a + 1).min(order.len().saturating_sub(1))), s, tx),
        Key::Up => walk(at.map_or(0, |a| a.saturating_sub(1)), s, tx),
        Key::Text(ref t) if t == " " => {
            if let Some(name) = s.rubric.selected.clone() {
                toggle_part(s, &name, tx);
            }
        }
        Key::Enter => {
            if let Some(name) = s.rubric.selected.clone() {
                open_menu(s, &name, tx);
            }
        }
        _ => {}
    }
    true
}

// ---------------------------------------------------------------------------
// The view
// ---------------------------------------------------------------------------

pub fn row_key(name: &str) -> String {
    format!("rubric-row-{name}")
}

fn hover(s: &mut State, id: &str, on: bool, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if on {
        s.rubric.hover = Some(id.to_string());
    } else if s.rubric.hover.as_deref() == Some(id) {
        s.rubric.hover = None;
    }
}

fn keep_rect(key: String) -> impl Fn(&mut State, [f32; 4], &mut Tx) + 'static {
    move |s: &mut State, rect, tx| {
        if s.rubric.rects.get(&key) != Some(&rect) {
            s.rubric.rects.insert(key.clone(), rect);
        }
        tx.live_only();
    }
}

/// The document's head: `Rubric` with `Text | List` at its right, and how many parts are on.
pub fn head(s: &State) -> El {
    let c = s.look.palette;
    let z = s.writing_scale();
    let on = usize::from(s.rubric.view == View::List);
    let seg = chrome::segmented::<State>("rubric-view", &[Choice::words("Text"), Choice::words("List")], on, false, &c, |s, i, tx| {
        set_view(s, if i == 0 { View::Text } else { View::List }, tx);
    });
    let n = s.rubric.frame.as_ref().map_or(0, Frame::on_count);
    let words = if n == 1 { "Around every page · 1 part".to_string() } else { format!("Around every page · {n} parts") };
    col().key("rubric-head").w_full()
        .child(row().w_full().gap(12.0).center_y()
            .child(text("Rubric").key("rubric-title").font(fonts::title_at(z)).color(c.ink).grow(1.0).min_w(0.0).truncate())
            .child(seg))
        .child(text(words).key("rubric-caption").font(fonts::quiet_at(z)).color(c.ink2).pt(4.0))
}

/// A checkbox: a hairline square, with the check when on.
pub fn checkbox(on: bool, c: &crate::theme::Palette) -> El {
    let mut b = row().w(14.0).h(14.0).radius(3.0).center().border(1.0, if on { c.ink2 } else { c.ink3 });
    if on {
        b = b.child(icon(&icons::CHECK, 10.0).color(c.ink));
    }
    b
}

/// List: the parts on in page order with the writing's place among them, then those not used.
pub fn list_view(s: &State) -> El {
    let c = s.look.palette;
    let mut list = col().key(LIST).w_full().pb(16.0)
        .role("group")
        .label("Parts in Rubric")
        .focusable(true)
        .preserve_focus_on_press(true);
    let Some(f) = &s.rubric.frame else { return list };
    let (on, above, off) = f.in_order();
    for (i, p) in on.iter().enumerate() {
        if i == above {
            list = list.child(writing_rule(&c));
        }
        list = list.child(part_row(s, p));
        if let Some((setting, values)) = switch_of(p.family())
            && p.setting(setting).is_some()
        {
            list = list.child(switch_view(s, p, setting, values));
        }
        if no_service(p) {
            list = list.child(
                row().key(format!("rubric-warn-{}", p.name)).w_full().pl(34.0).pr(12.0).pb(6.0).gap(6.0)
                    .child(text("No service").font(fonts::caption(400.0)).color(c.fail))
                    .child(text("Comments are not shown.").font(fonts::caption(400.0)).color(c.ink2).wrap().shrink()),
            );
        }
    }
    if above >= on.len() {
        list = list.child(writing_rule(&c));
    }
    if !off.is_empty() {
        list = list.child(chrome::heading("rubric-not-used", "Not used", false, &c));
        for p in off {
            list = list.child(part_row(s, p));
        }
    }
    list
}

/// `The writing`, between hairlines: where the page's own writing sits among the parts.
fn writing_rule(c: &crate::theme::Palette) -> El {
    row().key("rubric-writing").w_full().h(chrome::HEAD + 6.0).px(10.0).gap(10.0).center_y()
        .child(el().grow(1.0).h(1.0).fill(c.line))
        .child(text("The writing").font(fonts::small(400.0)).color(c.ink3))
        .child(el().grow(1.0).h(1.0).fill(c.line))
}

fn part_row(s: &State, p: &Part) -> El {
    let c = s.look.palette;
    let name = p.name.clone();
    let lit = s.rubric.selected.as_deref() == Some(p.name.as_str()) || s.rubric.hover.as_deref() == Some(p.name.as_str());
    let check_name = name.clone();
    let check = row().key(format!("rubric-check-{}", p.name)).w(CHECK_BOX).h(CHECK_BOX).center()
        .role("checkbox")
        .label(p.label.clone())
        .checked(p.on)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| toggle_part(s, &check_name, tx))
        .child(checkbox(p.on, &c));
    let label = text(p.label.clone()).font(fonts::ui(400.0)).color(if p.on { c.ink } else { c.ink2 }).truncate().shrink().min_w(0.0);
    let second = p.on.then(|| {
        let scope_name = name.clone();
        let hover_id = format!("+scope-{}", p.name);
        let open = (menu_open(s) && s.rubric.menu.as_deref() == Some(p.name.as_str())) || s.rubric.hover.as_deref() == Some(hover_id.as_str());
        row().key(format!("rubric-scope-{}", p.name)).radius(4.0).px(4.0).ml(-4.0).self_start()
            .role("button")
            .label(format!("Where {} shows", p.label))
            .fill(if open { c.line } else { c.line.alpha(0.0) })
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_hover_change(move |s: &mut State, on, tx| hover(s, &hover_id, on, tx))
            .on_layout_tx(keep_rect(format!("scope-{}", p.name)))
            .on_press(move |s: &mut State, tx: &mut rune::Tx| open_scope(s, &scope_name, tx))
            .child(text(caption(&p.scope, &p.scope_allowed)).font(fonts::caption(400.0)).color(c.ink2))
    });
    let more = p.on.then(|| {
        let more_name = name.clone();
        let shown = lit || (!s.panels.is_empty() && s.rubric.anchor.as_deref() == Some(format!("more-{}", p.name).as_str()));
        row().key(format!("rubric-more-{}", p.name)).w(chrome::ICON_BUTTON).h(chrome::ICON_BUTTON).radius(6.0).center()
            .role("button")
            .label(format!("More for {}", p.label))
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_layout_tx(keep_rect(format!("more-{}", p.name)))
            .on_press(move |s: &mut State, tx: &mut rune::Tx| open_menu(s, &more_name, tx))
            .child(icon(&icons::ELLIPSIS, icons::PICKER).color(if shown { c.ink2 } else { c.ink2.alpha(0.0) }))
    });
    let opens = p.on && (p.holds_writing || p.family() == "header");
    let chevron = opens.then(|| {
        let open_name = name.clone();
        row().key(format!("rubric-open-{}", p.name)).w(chrome::ICON_BUTTON).h(chrome::ICON_BUTTON).radius(6.0).center()
            .role("button")
            .label(format!("Open {}", p.label))
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| open_part(s, &open_name, tx))
            .child(chrome::trailing_icon(&icons::CHEVRON_RIGHT, &c))
    });
    let hover_name = name.clone();
    let press_name = name.clone();
    let mut r = row().key(row_key(&p.name)).w_full().h(if p.on { chrome::ROW2 } else { chrome::ROW }).pl(4.0).pr(6.0).gap(6.0).center_y().radius(6.0)
        .fill(if lit { c.hover } else { c.hover.alpha(0.0) })
        .preserve_focus_on_press(true)
        .on_hover_change(move |s: &mut State, on, tx| hover(s, &hover_name, on, tx))
        .on_press(move |s: &mut State, tx: &mut rune::Tx| select(s, &press_name, tx))
        .child(check)
        .child(chrome::row_words(label, second))
        .child(chrome::trailing(more, chevron));
    if s.rubric.reveal.as_deref() == Some(p.name.as_str()) {
        let key = row_key(&p.name);
        r = r.child(el().key("rubric-reveal").absolute(0.0, 0.0).w(0.0).h(0.0).on_mount(move |s: &mut State, tx| {
            s.rubric.reveal = None;
            tx.scroll_into_view_in("writing", key.clone());
        }));
    }
    r
}

fn switch_view(s: &State, p: &Part, setting: &'static str, values: [(&'static str, &'static str); 2]) -> El {
    let c = s.look.palette;
    let current = p.setting(setting).and_then(Setting::current).unwrap_or(values[0].0).to_string();
    let on = values.iter().position(|(v, _)| *v == current).unwrap_or(0);
    let part = p.name.clone();
    let seg = chrome::segmented::<State>(&format!("rubric-switch-{}", p.name), &[Choice::words(values[0].1), Choice::words(values[1].1)], on, false, &c, move |s, i, tx| {
        set_setting(s, &part, setting, values[i].0, tx);
    });
    row().w_full().pl(34.0).pr(6.0).pb(6.0).child(seg)
}

fn kind_icon(k: Kind) -> &'static rune::Icon {
    match k {
        Kind::Page => &icons::FILE_TEXT,
        Kind::Tag => &icons::TAG,
        Kind::Address => &icons::LINK,
    }
}

fn small_button(key: String, label: String, glyph: &'static rune::Icon, c: &crate::theme::Palette) -> El {
    row().key(key).w(chrome::ICON_BUTTON).h(chrome::ICON_BUTTON).radius(6.0).center()
        .role("button")
        .label(label)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .child(icon(glyph, icons::PICKER).color(c.ink2))
}

/// The header's links: `‹ Rubric`, the title with `Scrolls | Stays`, where it shows, its links
/// with grips and `−`, then what is not in it with `+`, and `Address…`.
pub fn links_view(s: &State) -> El {
    let c = s.look.palette;
    let z = s.writing_scale();
    let cands = candidates(s);
    let header = s.rubric.frame.as_ref().and_then(Frame::header).cloned();
    let back_btn = row().key("rubric-back").h(chrome::BUTTON).pl(2.0).pr(8.0).gap(2.0).center_y().radius(6.0).self_start()
        .role("button")
        .label("Rubric")
        .fill(if s.rubric.hover.as_deref() == Some("+back") { c.hover } else { c.hover.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| hover(s, "+back", on, tx))
        .on_press(back)
        .child(icon(&icons::CHEVRON_LEFT, icons::PICKER).color(c.ink2))
        .child(text("Rubric").font(fonts::ui(400.0)).color(c.ink));
    let mut title = row().w_full().gap(12.0).center_y()
        .child(text("Header").key("rubric-links-title").font(fonts::title_at(z)).color(c.ink).grow(1.0).min_w(0.0).truncate());
    if let Some(h) = &header
        && let Some((setting, values)) = switch_of("header")
        && h.setting(setting).is_some()
    {
        let current = h.setting(setting).and_then(Setting::current).unwrap_or(values[0].0).to_string();
        let on = values.iter().position(|(v, _)| *v == current).unwrap_or(0);
        let part = h.name.clone();
        title = title.child(chrome::segmented::<State>("rubric-links-position", &[Choice::words(values[0].1), Choice::words(values[1].1)], on, false, &c, move |s, i, tx| {
            set_setting(s, &part, setting, values[i].0, tx);
        }));
    }
    let shows = header.as_ref().map_or_else(|| "Every page".to_string(), |h| caption(&h.scope, &h.scope_allowed));
    let mut list = col().key(LINKS).w_full().pb(16.0)
        .role("group")
        .label("Header")
        .focusable(true)
        .preserve_focus_on_press(true)
        .child(row().w_full().ml(-2.0).pb(10.0).child(back_btn))
        .child(title)
        .child(text(shows).key("rubric-links-caption").font(fonts::quiet_at(z)).color(c.ink2).pt(4.0).pb(18.0));
    for (n, (at, l)) in shown_links(s).into_iter().enumerate() {
        let dragging = s.rubric.drag.is_some_and(|d| d.from == at);
        let grip = row().key(format!("rubric-grip-{at}")).w(20.0).h(24.0).center()
            .role("button")
            .label(format!("Move {}", l.label))
            .cursor(Cursor::Grab)
            .preserve_focus_on_press(true)
            .on_drag(move |s: &mut State, d, tx| drag_link(s, at, d, tx))
            .child(icon(&icons::GRIP_VERTICAL, icons::PICKER).color(c.ink3));
        let minus = small_button(format!("rubric-remove-{at}"), format!("Take out {}", l.label), &icons::MINUS, &c)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| remove_link(s, at, tx));
        list = list.child(
            row().key(format!("rubric-link-{n}")).w_full().h(ROW).pr(6.0).gap(8.0).center_y().radius(6.0)
                .fill(if dragging { c.hover } else { c.hover.alpha(0.0) })
                .child(grip)
                .child(icon(kind_icon(kind_of(&cands, &l.url)), icons::PICKER).color(c.ink2))
                .child(text(l.label.clone()).key(format!("rubric-link-label-{n}")).font(fonts::ui(400.0)).color(c.ink).truncate().shrink().min_w(0.0))
                .child(text(l.url.clone()).font(fonts::caption(400.0)).color(c.ink3).truncate().shrink().grow(1.0).min_w(0.0))
                .child(minus),
        );
    }
    let rest = not_in(&cands, &links(s));
    list = list.child(chrome::heading("rubric-not-in", "Not in it", false, &c));
    for (n, (l, k)) in rest.into_iter().enumerate() {
        let add = l.clone();
        let plus = small_button(format!("rubric-add-{n}"), format!("Add {}", l.label), &icons::PLUS, &c)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| add_link(s, add.clone(), tx));
        list = list.child(
            row().key(format!("rubric-out-{n}")).w_full().h(ROW).pl(20.0).pr(6.0).gap(8.0).center_y()
                .child(icon(kind_icon(k), icons::PICKER).color(c.ink3))
                .child(text(l.label.clone()).font(fonts::ui(400.0)).color(c.ink2).truncate().shrink().grow(1.0).min_w(0.0))
                .child(plus),
        );
    }
    match &s.rubric.address {
        None => {
            list = list.child(
                row().key("rubric-address").w_full().h(ROW).pl(20.0).pr(6.0).gap(8.0).center_y().radius(6.0)
                    .role("button")
                    .label("Address…")
                    .fill(if s.rubric.hover.as_deref() == Some("+address") { c.hover } else { c.hover.alpha(0.0) })
                    .cursor(Cursor::Pointer)
                    .preserve_focus_on_press(true)
                    .on_hover_change(|s: &mut State, on, tx| hover(s, "+address", on, tx))
                    .on_press(start_address)
                    .child(icon(&icons::LINK, icons::PICKER).color(c.ink3))
                    .child(text("Address…").font(fonts::ui(400.0)).color(c.ink2)),
            );
        }
        Some(a) => list = list.child(address_form(s, a)),
    }
    list
}

fn field_row(label: &'static str, key: &'static str, edit: &TextEdit, placeholder: &'static str, url: bool, c: &crate::theme::Palette) -> El {
    let input = text_input(edit, fonts::ui(400.0))
        .key(key)
        .label(label)
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(c.ink)
        .caret(c.accent, c.accent.alpha(0.25))
        .placeholder(placeholder, c.ink3)
        .on_edit(move |s: &mut State| {
            let a = s.rubric.address.get_or_insert_with(Address::default);
            if url { &mut a.url } else { &mut a.name }
        })
        .on_submit(move |s: &mut State, tx| {
            if url { save_address(s, tx) } else { tx.focus(URL_FIELD, false) }
        })
        .on_input_key(move |s: &mut State, ev, tx| address_key(s, ev, tx, url));
    row().w_full().gap(10.0).center_y()
        .child(text(label).font(fonts::caption(400.0)).color(c.ink2).w(56.0))
        .child(row().grow(1.0).min_w(0.0).h(30.0).px(9.0).center_y().radius(6.0).fill(c.pop).border(1.0, c.line).child(input))
}

fn address_form(s: &State, a: &Address) -> El {
    let c = s.look.palette;
    let can = !a.name.text.trim().is_empty() && !a.url.text.trim().is_empty();
    let cancel = chrome::secondary("rubric-address-cancel", "Cancel", None, &c).on_press(cancel_address);
    let save = chrome::primary("rubric-address-save", "Save", can, &c);
    let save = if can { save.on_press(save_address) } else { save.on_press(|_: &mut State| {}) };
    col().key("rubric-address-form").w_full().pl(20.0).py(6.0).gap(6.0)
        .child(field_row("Name", NAME_FIELD, &a.name, "Instagram", false, &c))
        .child(field_row("Address", URL_FIELD, &a.url, "instagram.com/name", true, &c))
        .child(row().w_full().gap(8.0).child(el().grow(1.0)).child(cancel).child(save))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(label: &str, url: &str) -> Link {
        Link { label: label.into(), url: url.into() }
    }

    fn kinds(k: &[&str]) -> Vec<String> {
        k.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_frame_answer_is_read_with_each_parts_scope() {
        let v = json!({
            "uri": "file:///s/rubric.md",
            "page": [
                { "name": "header", "label": "Header", "group": "page", "on": true, "holdsWriting": true, "line": 2, "close": 5,
                  "settings": [{ "name": "sticky", "type": "choice", "values": ["scrolls", "stays"], "default": "scrolls" }],
                  "scope": ["home"], "scopeDefault": ["home", "pages", "posts"], "scopeAllowed": ["home", "pages", "posts"] },
                { "name": "breadcrumbs", "label": "Breadcrumbs", "group": "page", "on": false, "holdsWriting": false, "settings": [] },
            ],
            "post": [{ "name": "comments", "label": "Comments", "group": "post", "on": true, "holdsWriting": false,
                       "settings": [{ "name": "service", "type": "text" }], "line": 7,
                       "scope": ["posts"], "scopeDefault": ["posts"], "scopeAllowed": ["posts"] }],
            "links": [{ "label": "Posts", "url": "/posts/" }],
        });
        let f = Frame::parse(&v).unwrap();
        let h = f.part("header").unwrap();
        assert_eq!((h.line, h.close), (Some(2), Some(5)));
        assert_eq!(h.scope, kinds(&["home"]));
        assert!(h.shows_on("home") && !h.shows_on("posts"));
        assert_eq!(caption(&h.scope, &h.scope_allowed), "Home");
        let c = f.part("comments").unwrap();
        assert_eq!(caption(&c.scope, &c.scope_allowed), "Posts");
        assert!(no_service(c));
        assert_eq!(f.links, vec![l("Posts", "/posts/")]);
        assert_eq!(f.on_count(), 2);
    }

    #[test]
    fn list_puts_the_header_and_banner_above_the_writing_and_the_rest_below_then_what_is_not_used() {
        let p = |name: &str, on: bool| Part { name: name.into(), label: name.into(), on, ..Part::default() };
        let f = Frame { page: vec![p("footer", true), p("banner", true), p("header", true), p("breadcrumbs", false)], post: vec![p("tags", true)], links: vec![] };
        let (on, above, off) = f.in_order();
        assert_eq!(on.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["header", "banner", "tags", "footer"]);
        assert_eq!(above, 2);
        assert_eq!(off.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["breadcrumbs"]);
    }

    #[test]
    fn every_page_clears_the_kinds_and_a_kind_is_added_or_taken_out() {
        let all = kinds(&["home", "pages", "posts"]);
        assert_eq!(toggled(&all, &all, &all, "home"), kinds(&["home"]));
        assert_eq!(toggled(&kinds(&["home"]), &all, &all, "posts"), kinds(&["home", "posts"]));
        assert_eq!(toggled(&kinds(&["home"]), &all, &all, "home"), all);
        assert_eq!(toggled(&kinds(&["home", "posts"]), &all, &all, "every"), all);
        assert_eq!(toggled(&kinds(&["home", "pages"]), &all, &all, "posts"), all);
        // A post's part shows on posts only.
        let posts = kinds(&["posts"]);
        assert_eq!(toggled(&posts, &posts, &posts, "home"), posts);
    }

    #[test]
    fn the_part_under_the_caret_is_the_block_it_is_in() {
        let text = "::: theme paper\n\n::: header\n- [A](/a/)\n:::\n\n::: breadcrumbs\n\n::: footer\nSmall.\n:::\n";
        assert_eq!(part_at(text, 3), Some((2, "header".into())));
        assert_eq!(part_at(text, 4), Some((2, "header".into())));
        assert_eq!(part_at(text, 5), None);
        assert_eq!(part_at(text, 6), Some((6, "breadcrumbs".into())));
        assert_eq!(part_at(text, 7), None);
        assert_eq!(part_at(text, 9), Some((8, "footer".into())));
        assert_eq!(part_at(text, 0), None);
    }

    #[test]
    fn a_line_says_its_scope_and_says_nothing_without_one() {
        assert_eq!(line_scope("::: banner on=home,posts"), Some(kinds(&["home", "posts"])));
        assert_eq!(line_scope("::: banner on=home : in words on=pages"), Some(kinds(&["home"])));
        assert_eq!(line_scope("::: banner"), None);
    }

    #[test]
    fn a_link_dragged_lands_where_it_is_let_go_and_the_rest_keep_their_order() {
        let links = [l("About", "/about/"), l("Cooking", "/tags/cooking/"), l("Posts", "/posts/")];
        assert_eq!(reorder(&links, 2, 0), vec![l("Posts", "/posts/"), l("About", "/about/"), l("Cooking", "/tags/cooking/")]);
        assert_eq!(reorder(&links, 0, 9), vec![l("Cooking", "/tags/cooking/"), l("Posts", "/posts/"), l("About", "/about/")]);
    }

    #[test]
    fn an_address_without_a_scheme_gets_https_and_a_path_is_kept() {
        assert_eq!(address_url(" instagram.com/firstkitchen "), "https://instagram.com/firstkitchen");
        assert_eq!(address_url("/about/"), "/about/");
        assert_eq!(address_url("http://a.b"), "http://a.b");
        assert_eq!(address_url("mailto:a@b.c"), "mailto:a@b.c");
    }

    #[test]
    fn only_what_is_not_in_the_header_is_offered() {
        let cands = vec![(l("Home", "/"), Kind::Page), (l("About", "/about/"), Kind::Page), (l("Cooking", "/tags/cooking/"), Kind::Tag)];
        let out = not_in(&cands, &[l("Cooking", "/tags/cooking"), l("Insta", "https://instagram.com/x")]);
        assert_eq!(out.iter().map(|(x, _)| x.label.as_str()).collect::<Vec<_>>(), ["Home", "About"]);
        assert_eq!(kind_of(&cands, "/tags/cooking"), Kind::Tag);
        assert_eq!(kind_of(&cands, "https://instagram.com/x"), Kind::Address);
    }
}

/// Another lit a part in the page (the Theme Studio): the Layout's own is sent again when it next
/// looks.
pub fn forget_lit(s: &mut State) {
    s.rubric.lit = None;
}

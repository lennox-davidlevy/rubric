//! The Theme Studio: a page of the site's theme picker (`site_theme.rs`) where a theme of the
//! site's own is made, from `New theme…`. Three stages, from the server's draft
//! (`rubric/studio`, `rubric/studioChanged`):
//!
//! - **Brief**: the words, the references (a website, a PDF with its pages, pictures), how the
//!   fonts are had and how much ornament, and `Create theme` beside the drafter.
//! - **Generating**: one line (the phase, its clock, `Stop`) over the brief, grayed.
//! - **Review**: the take's name, the takes, `Keep` / `Reroll` / `Discard`, the colors, the fonts
//!   and a whole-theme note with `Apply`; then the components (Header, Prose, … Footer, and
//!   `More parts`), each a row that opens in place to accept it, note a change or reroll it. The
//!   open one is lit in the page (`rubric/highlight`). `Apply notes` runs the queued notes.
//!
//! `Edit…` on a custom theme in the picker opens the studio on that theme as take 1.
//!
//! The page beside it is the picker's: the sample post, drawn by the server in the take shown.

use std::path::PathBuf;

use rune::{Color, Cursor, El, FileDialogOptions, Key, KeyEvent, LoopSpec, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::state::{self, State};
use crate::tip::{self, Tip};
use crate::{fonts, icons};

pub const WORDS: &str = "studio-words";
pub const NAME: &str = "studio-name";
pub const NOTE: &str = "studio-note";
pub const PART_NOTE: &str = "studio-part-note";
/// The components every theme is reviewed by, in the sample page's order.
pub const COMPONENTS: [&str; 9] = ["header", "prose", "quote", "callout", "figure", "cards", "table", "code", "footer"];
/// `More parts`' row, as the open row.
const MORE: &str = "more";
const SCROLL: &str = "studio-scroll";

/// What a reference is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Url,
    Pdf,
    Image,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Url => "url",
            Kind::Pdf => "pdf",
            Kind::Image => "image",
        }
    }
    fn parse(s: &str) -> Option<Kind> {
        match s {
            "url" => Some(Kind::Url),
            "pdf" => Some(Kind::Pdf),
            "image" => Some(Kind::Image),
            _ => None,
        }
    }
    fn glyph(self) -> &'static rune::Icon {
        match self {
            Kind::Url => &icons::GLOBE,
            Kind::Pdf => &icons::FILE_TEXT,
            Kind::Image => &icons::IMAGE,
        }
    }
}

/// One reference row: a website typed in, or a file chosen; a PDF's pages; what went wrong with
/// it, once the server tried.
#[derive(Clone, Debug)]
pub struct Reference {
    pub kind: Kind,
    /// A website's address (typed), or a file's path.
    pub value: TextEdit,
    pub pages: TextEdit,
    pub problem: Option<String>,
    pub fix: Option<String>,
}

impl Reference {
    pub fn new(kind: Kind, value: &str) -> Reference {
        Reference { kind, value: TextEdit::new(value), pages: TextEdit::new(""), problem: None, fix: None }
    }
    /// What the row shows: a file by its name, a website as typed.
    pub fn shown(&self) -> String {
        match self.kind {
            Kind::Url => self.value.text.trim().to_string(),
            _ => std::path::Path::new(&self.value.text).file_name().map_or_else(|| self.value.text.clone(), |n| n.to_string_lossy().into_owned()),
        }
    }
    fn filled(&self) -> bool {
        !self.value.text.trim().is_empty()
    }
}

/// How the theme's fonts are had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fonts {
    #[default]
    Auto,
    BuiltIn,
    Files,
}

impl Fonts {
    const ALL: [Fonts; 3] = [Fonts::Auto, Fonts::BuiltIn, Fonts::Files];
    fn word(self) -> &'static str {
        match self {
            Fonts::Auto => "auto",
            Fonts::BuiltIn => "built-in",
            Fonts::Files => "files",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ornaments {
    None,
    #[default]
    Subtle,
    Rich,
}

impl Ornaments {
    const ALL: [Ornaments; 3] = [Ornaments::None, Ornaments::Subtle, Ornaments::Rich];
    fn word(self) -> &'static str {
        match self {
            Ornaments::None => "none",
            Ornaments::Subtle => "subtle",
            Ornaments::Rich => "rich",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Drafting,
    Ready,
    Failed,
}

/// One take, as the review shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub n: u32,
    pub name: String,
    /// Paper, ink, accent, muted, rule and tint.
    pub colors: [Color; 6],
    pub fonts: String,
}

/// Where a component's call is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartStatus {
    Rerolling,
    Failed,
}

/// A component as the writer works on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub accepted: bool,
    pub note: Option<String>,
    pub status: Option<PartStatus>,
    pub message: Option<String>,
}

/// The server's draft, as `rubric/studio` answers it.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub status: Status,
    pub phase: String,
    /// When the run started, in ms since the epoch.
    pub started: u64,
    pub message: Option<String>,
    pub takes: Vec<Take>,
    pub shown: Option<u32>,
    /// Each reference's problem and fix, in the brief's order.
    pub problems: Vec<(Option<String>, Option<String>)>,
    /// The components worked on, by part.
    pub components: Vec<(String, Component)>,
    /// Every other part a theme may style, for `More parts`.
    pub more: Vec<String>,
    /// The custom theme being edited.
    pub editing: Option<String>,
}

impl Draft {
    pub fn component(&self, part: &str) -> Option<&Component> {
        self.components.iter().find(|(p, _)| p == part).map(|(_, c)| c)
    }
    /// Whether `Apply notes` has anything to run.
    pub fn has_notes(&self) -> bool {
        self.components.iter().any(|(_, c)| c.note.is_some() && c.status != Some(PartStatus::Rerolling))
    }
}

/// What the column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Brief,
    Generating,
    Review,
}

/// What an action asked of the server waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    State,
    Keep,
    Discard,
    /// A name sent before a keep: the keep follows its answer.
    NameThenKeep,
    /// `Edit…`: the theme as take 1, drawn in the page.
    Edit,
    /// `Remove`: the picker's list again.
    Removed,
    /// Asked at opening: a draft the server holds (one still drafting, or its takes) comes
    /// back with its brief.
    Reattach,
}

#[derive(Clone, Debug, Default)]
pub struct Studio {
    pub open: bool,
    pub words: TextEdit,
    pub refs: Vec<Reference>,
    pub fonts: Fonts,
    pub font_files: Vec<PathBuf>,
    pub ornaments: Ornaments,
    /// The server's draft, once it said one.
    pub draft: Option<Draft>,
    /// The review's name field and whole-theme note.
    pub name: TextEdit,
    pub note: TextEdit,
    /// The brief is shown over a draft that has takes (`‹ Brief` from the review).
    pub at_brief: bool,
    /// What the server refused, until the next action.
    pub error: Option<String>,
    /// The requests in flight, by id.
    pub asked: Vec<(i64, Asked)>,
    /// The second the generating clock last drew.
    pub second: u64,
    /// The component row open (or `more` for `More parts`), and the More parts row it is in.
    pub open_part: Option<String>,
    pub more_open: bool,
    /// The open component's note field.
    pub part_note: TextEdit,
    /// A component opened from the page: brought into view, its note focused, next frame.
    pub reveal: Option<String>,
}

/// The column's stage, from the draft.
pub fn stage(st: &Studio) -> Stage {
    match &st.draft {
        Some(d) if d.status == Status::Drafting => Stage::Generating,
        Some(d) if !d.takes.is_empty() && !st.at_brief => Stage::Review,
        _ => Stage::Brief,
    }
}

/// Whether `Create theme` can go: words, or a reference filled in.
pub fn can_create(st: &Studio) -> bool {
    !st.words.text.trim().is_empty() || st.refs.iter().any(Reference::filled)
}

/// The take shown, if any.
pub fn shown(st: &Studio) -> Option<&Take> {
    let d = st.draft.as_ref()?;
    d.takes.iter().find(|t| Some(t.n) == d.shown)
}

fn color(colors: &Value, key: &str) -> Color {
    colors.get(key).and_then(Value::as_str).and_then(crate::theme::Rgb::parse).map_or(Color::TRANSPARENT, crate::theme::Rgb::color)
}

/// A `rubric/studio` answer as a draft; `None` for `null` or anything that is not one.
pub fn parse(v: &Value) -> Option<Draft> {
    let status = match v.get("status")?.as_str()? {
        "drafting" => Status::Drafting,
        "ready" => Status::Ready,
        "failed" => Status::Failed,
        _ => return None,
    };
    let takes = v.get("takes").and_then(Value::as_array).map_or_else(Vec::new, |list| {
        list.iter()
            .filter_map(|t| {
                let c = t.get("colors").cloned().unwrap_or(Value::Null);
                Some(Take {
                    n: t.get("n")?.as_u64()? as u32,
                    name: t.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                    colors: ["paper", "ink", "accent", "muted", "rule", "tint"].map(|k| color(&c, k)),
                    fonts: t.get("fonts").and_then(Value::as_str).unwrap_or_default().to_string(),
                })
            })
            .collect()
    });
    let problems = v.pointer("/brief/refs").and_then(Value::as_array).map_or_else(Vec::new, |refs| {
        refs.iter()
            .map(|r| (r.get("problem").and_then(Value::as_str).map(str::to_string), r.get("fix").and_then(Value::as_str).map(str::to_string)))
            .collect()
    });
    let components = v.get("components").and_then(Value::as_object).map_or_else(Vec::new, |m| {
        m.iter()
            .map(|(part, c)| {
                let status = match c.get("status").and_then(Value::as_str) {
                    Some("rerolling") => Some(PartStatus::Rerolling),
                    Some("failed") => Some(PartStatus::Failed),
                    _ => None,
                };
                (part.clone(), Component {
                    accepted: c.get("accepted").and_then(Value::as_bool).unwrap_or(false),
                    note: c.get("note").and_then(Value::as_str).map(str::to_string),
                    status,
                    message: c.get("message").and_then(Value::as_str).map(str::to_string),
                })
            })
            .collect()
    });
    let more = v.get("more").and_then(Value::as_array).map_or_else(Vec::new, |m| {
        m.iter().filter_map(Value::as_str).filter(|p| !COMPONENTS.contains(p)).map(str::to_string).collect()
    });
    Some(Draft {
        components,
        more,
        editing: v.get("editing").and_then(Value::as_str).map(str::to_string),
        status,
        phase: v.get("phase").and_then(Value::as_str).unwrap_or_default().to_string(),
        started: v.get("started").and_then(Value::as_u64).unwrap_or(0),
        message: v.get("message").and_then(Value::as_str).map(str::to_string),
        takes,
        shown: v.get("shown").and_then(Value::as_u64).map(|n| n as u32),
        problems,
    })
}

/// The brief's rows as the server takes them: those filled in, with a PDF's pages.
pub fn refs_json(st: &Studio) -> Vec<Value> {
    st.refs.iter().filter(|r| r.filled()).map(|r| {
        let mut v = json!({ "kind": r.kind.word(), "value": r.value.text.trim() });
        if r.kind == Kind::Pdf && !r.pages.text.trim().is_empty() {
            v["pages"] = json!(r.pages.text.trim());
        }
        v
    }).collect()
}

/// The brief the server holds, in the fields, when nothing was typed in them since opening.
pub fn fill_brief(st: &mut Studio, v: &Value) {
    let Some(b) = v.get("brief") else { return };
    if !st.words.text.is_empty() || !st.refs.is_empty() {
        return;
    }
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    st.words = TextEdit::new(&text(b, "words"));
    st.refs = b.get("refs").and_then(Value::as_array).map_or_else(Vec::new, |refs| {
        refs.iter()
            .filter_map(|r| {
                let mut out = Reference::new(Kind::parse(r.get("kind")?.as_str()?)?, &text(r, "value"));
                out.pages = TextEdit::new(&text(r, "pages"));
                out.problem = r.get("problem").and_then(Value::as_str).map(str::to_string);
                out.fix = r.get("fix").and_then(Value::as_str).map(str::to_string);
                Some(out)
            })
            .collect()
    });
    st.fonts = Fonts::ALL.into_iter().find(|f| f.word() == text(b, "fonts")).unwrap_or_default();
    st.ornaments = Ornaments::ALL.into_iter().find(|o| o.word() == text(b, "ornaments")).unwrap_or_default();
    st.font_files = b.get("fontFiles").and_then(Value::as_array).map_or_else(Vec::new, |f| f.iter().filter_map(Value::as_str).map(PathBuf::from).collect());
}

/// Takes in a draft answered by the server: its problems onto the rows they belong to, the name
/// field to the take shown.
pub fn take_draft(st: &mut Studio, d: Option<Draft>) {
    if let Some(d) = &d {
        let filled: Vec<usize> = st.refs.iter().enumerate().filter(|(_, r)| r.filled()).map(|(i, _)| i).collect();
        if filled.len() == d.problems.len() {
            for (&i, (problem, fix)) in filled.iter().zip(&d.problems) {
                st.refs[i].problem.clone_from(problem);
                st.refs[i].fix.clone_from(fix);
            }
        }
        let was = shown(st).map(|t| (t.n, t.name.clone()));
        let now = d.takes.iter().find(|t| Some(t.n) == d.shown).map(|t| (t.n, t.name.clone()));
        if was != now
            && let Some((_, name)) = &now
        {
            st.name = TextEdit::new(name);
        }
        if d.status == Status::Ready && !d.takes.is_empty() && st.draft.as_ref().is_some_and(|o| o.status == Status::Drafting) {
            st.at_brief = false;
        }
    }
    st.draft = d;
}

/// Opens the studio over the picker's list, on an empty brief. The page keeps the sample post.
pub fn open(s: &mut State, tx: &mut Tx) {
    if !s.site_theme.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    // The list's look goes: the page is the site's own until a take is drawn.
    if s.site_theme.sent.as_ref().is_some_and(|v| !v.is_null()) {
        state::notify(s, "rubric/previewTheme", json!({}));
    }
    s.site_theme.sent = None;
    let st = &mut s.studio;
    *st = Studio { open: true, ..Studio::default() };
    crate::site_theme::show_sample(s);
    ask(s, json!({}), Asked::Reattach);
    tx.focus(WORDS, false);
}

/// Back to the list: `‹ Themes`. The page goes back to the site's own theme.
pub fn back(s: &mut State, tx: &mut Tx) {
    if !s.studio.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    unlight(s);
    s.studio.open = false;
    s.studio.asked.clear();
    state::notify(s, "rubric/previewTheme", json!({}));
    s.site_theme.sent = None;
    crate::site_theme::reload(s);
    tx.focus(crate::site_theme::FIELD, false);
}

/// The picker closed: the studio with it.
pub fn closed(s: &mut State) {
    unlight(s);
    s.studio.open = false;
    s.studio.asked.clear();
}

fn ask(s: &mut State, params: Value, what: Asked) {
    s.studio.error = None;
    if let Some(id) = state::request(s, "rubric/studio", params) {
        s.studio.asked.push((id, what));
    }
}

/// `Create theme`: the brief to the server, which answers with the draft drafting.
pub fn create(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !can_create(&s.studio) || s.studio.draft.as_ref().is_some_and(|d| d.status == Status::Drafting) {
        return;
    }
    let st = &mut s.studio;
    for r in &mut st.refs {
        r.problem = None;
        r.fix = None;
    }
    st.at_brief = false;
    let mut params = json!({
        "action": "create",
        "words": st.words.text.trim(),
        "refs": refs_json(st),
        "fonts": st.fonts.word(),
        "ornaments": st.ornaments.word(),
    });
    if st.fonts == Fonts::Files {
        params["fontFiles"] = json!(st.font_files.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>());
    }
    ask(s, params, Asked::State);
}

/// `Reroll`, and `Apply` with the whole-theme note.
pub fn reroll(s: &mut State, with_note: bool, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let note = s.studio.note.text.trim().to_string();
    if with_note && note.is_empty() {
        return;
    }
    let params = if with_note { json!({ "action": "reroll", "note": note }) } else { json!({ "action": "reroll" }) };
    if with_note {
        s.studio.note = TextEdit::new("");
    }
    ask(s, params, Asked::State);
}

/// A take's number: that take is shown, in the page too.
pub fn step_to(s: &mut State, n: u32, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(d) = &mut s.studio.draft else { return };
    if d.shown == Some(n) || !d.takes.iter().any(|t| t.n == n) {
        return;
    }
    // Shown at once; the server draws it in the page.
    d.shown = Some(n);
    if let Some(t) = d.takes.iter().find(|t| t.n == n) {
        s.studio.name = TextEdit::new(&t.name);
    }
    ask(s, json!({ "action": "take", "to": n }), Asked::State);
}

/// The name field, sent when it differs from the take's.
fn name_changed(st: &Studio) -> Option<String> {
    let name = st.name.text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty() && shown(st).is_some_and(|t| t.name != name)).then_some(name)
}

pub fn rename(s: &mut State) {
    if let Some(name) = name_changed(&s.studio) {
        ask(s, json!({ "action": "name", "name": name }), Asked::State);
    }
}

/// `Keep`: the take shown becomes the site's theme, under its name.
pub fn keep(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if shown(&s.studio).is_none() {
        return;
    }
    match name_changed(&s.studio) {
        Some(name) => ask(s, json!({ "action": "name", "name": name }), Asked::NameThenKeep),
        None => ask(s, json!({ "action": "keep" }), Asked::Keep),
    }
}

pub fn discard(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    ask(s, json!({ "action": "discard" }), Asked::Discard);
}

pub fn stop(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    ask(s, json!({ "action": "stop" }), Asked::State);
}

// ── components ─────────────────────────────────────────────────────────

/// A component's name as its row shows it.
pub fn part_label(part: &str) -> String {
    let words = part.replace('-', " ");
    let mut c = words.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// A component row pressed: it opens and lights its part in the page, closing the one open; the
/// open one closes. `More parts` opens below and keeps its own row open with it.
pub fn toggle_part(s: &mut State, part: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let st = &mut s.studio;
    if part == MORE {
        st.more_open = !st.more_open;
        if !st.more_open && st.open_part.as_deref().is_some_and(|p| !COMPONENTS.contains(&p)) {
            st.open_part = None;
            light(s, None);
        }
        return;
    }
    let open = st.open_part.as_deref() != Some(part);
    st.open_part = open.then(|| part.to_string());
    st.part_note = TextEdit::new("");
    light(s, open.then_some(part));
    if open {
        tx.focus(PART_NOTE, false);
    }
}

/// A component clicked on the sample page (`rubric/clicked` with `sample`): in the review, it
/// opens as its row would, `More parts` with it when it is one of those, and is brought into
/// view with its note field. A part the review has no row for is passed over.
pub fn clicked_part(s: &mut State, part: &str) -> bool {
    if !s.studio.open || stage(&s.studio) != Stage::Review {
        return false;
    }
    let Some(d) = &s.studio.draft else { return false };
    let more = d.more.iter().any(|p| p == part);
    if !COMPONENTS.contains(&part) && !more {
        return false;
    }
    let st = &mut s.studio;
    if more {
        st.more_open = true;
    }
    if st.open_part.as_deref() != Some(part) {
        st.part_note = TextEdit::new("");
    }
    st.open_part = Some(part.to_string());
    st.reveal = Some(part.to_string());
    state::app_pressed(s);
    light(s, Some(part));
    true
}

/// Scrolls a component clicked on the sample page into view and gives its note field the keys.
pub fn reveal(s: &mut State, tx: &mut Tx) {
    if let Some(part) = s.studio.reveal.take() {
        tx.scroll_into_view_in(SCROLL, format!("studio-part-wrap-{part}"));
        tx.focus(PART_NOTE, false);
    }
}

fn light(s: &mut State, part: Option<&str>) {
    state::notify(s, "rubric/highlight", json!({ "part": part }));
    crate::rubric::forget_lit(s);
}

fn unlight(s: &mut State) {
    if s.studio.open_part.take().is_some() {
        light(s, None);
    }
}

/// An action on the open component: `accept`, `note` (the field's words), `clear`, or `reroll`
/// (with the field's words, if any).
pub fn part_action(s: &mut State, action: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(part) = s.studio.open_part.clone() else { return };
    let note = s.studio.part_note.text.trim().to_string();
    let mut c = json!({ "part": part, "action": action });
    match action {
        "note" if note.is_empty() => return,
        "note" | "reroll" if !note.is_empty() => c["note"] = json!(note),
        _ => {}
    }
    if matches!(action, "note" | "reroll") {
        s.studio.part_note = TextEdit::new("");
    }
    // Shown at once; the server's answer follows.
    if let Some(d) = &mut s.studio.draft {
        let at = d.components.iter().position(|(p, _)| *p == part).unwrap_or_else(|| {
            d.components.push((part.clone(), Component::default()));
            d.components.len() - 1
        });
        let now = &mut d.components[at].1;
        match action {
            "accept" => *now = Component { accepted: true, ..Component::default() },
            "clear" => *now = Component::default(),
            "note" => *now = Component { note: Some(note), ..Component::default() },
            _ => {
                now.accepted = false;
                now.status = Some(PartStatus::Rerolling);
                now.message = None;
            }
        }
    }
    ask(s, json!({ "action": "component", "component": c }), Asked::State);
}

/// `Apply notes`: every queued note runs.
pub fn apply_notes(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !s.studio.draft.as_ref().is_some_and(Draft::has_notes) {
        return;
    }
    ask(s, json!({ "action": "apply" }), Asked::State);
}

/// `Edit…` on a custom theme: the studio opens on it as take 1.
pub fn edit(s: &mut State, slug: &str, tx: &mut Tx) {
    open(s, tx);
    s.studio.asked.retain(|(_, a)| *a != Asked::Reattach);
    ask(s, json!({ "action": "edit", "slug": slug }), Asked::Edit);
}

/// `Remove` confirmed on a custom theme.
pub fn remove(s: &mut State, slug: &str) {
    ask(s, json!({ "action": "remove", "slug": slug }), Asked::Removed);
}

/// `rubric/studioChanged`: the draft is asked for again.
pub fn changed(s: &mut State) {
    if s.studio.open {
        ask(s, json!({}), Asked::State);
    }
}

/// An answer to one of the studio's requests. Answers whether it was one.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    let Some(at) = s.studio.asked.iter().position(|(i, _)| *i == id) else { return false };
    let (_, what) = s.studio.asked.remove(at);
    let v = match result {
        Ok(v) => v,
        Err(e) => {
            s.studio.error = Some(e.clone());
            return true;
        }
    };
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        s.studio.error = Some(e.to_string());
        return true;
    }
    match what {
        Asked::State => take_draft(&mut s.studio, parse(v)),
        Asked::Reattach => {
            let d = parse(v);
            if d.is_some() {
                fill_brief(&mut s.studio, v);
            }
            let preview = d.as_ref().is_some_and(|d| d.shown.is_some());
            take_draft(&mut s.studio, d);
            if preview {
                state::notify(s, "rubric/previewTheme", json!({ "name": "rubric-draft" }));
            }
        }
        Asked::Edit => {
            let d = parse(v);
            let preview = d.as_ref().is_some_and(|d| d.shown.is_some());
            if d.is_some() {
                fill_brief(&mut s.studio, v);
            }
            take_draft(&mut s.studio, d);
            s.studio.at_brief = false;
            if preview {
                state::notify(s, "rubric/previewTheme", json!({ "name": "rubric-draft" }));
            }
        }
        Asked::Removed => crate::site_theme::reload(s),
        Asked::NameThenKeep => {
            take_draft(&mut s.studio, parse(v));
            ask(s, json!({ "action": "keep" }), Asked::Keep);
        }
        Asked::Discard => {
            unlight(s);
            s.studio.draft = None;
            s.studio.open = false;
            s.site_theme.sent = None;
            crate::site_theme::reload(s);
        }
        Asked::Keep => {
            let Some(slug) = v.get("kept").and_then(Value::as_str).map(str::to_string) else { return true };
            kept(s, &slug, v.get("line").is_some(), v.get("edited").is_some());
        }
    }
    true
}

/// A theme kept as `slug`: it is the site's now (unless edited in place: then the site stays on
/// whatever theme it was drawn in). With rubric.md held open, its theme line changes in the open
/// text, saved as any writing is; else the server wrote it.
fn kept(s: &mut State, slug: &str, held: bool, edited: bool) {
    unlight(s);
    if !edited {
        if held && !s.waiting_for_page && crate::rubric::in_rubric(s) {
            let next = crate::settings::with_theme_line(&state::full_text(s), slug);
            crate::links::write(s, &next);
        }
        crate::inline::forget(s);
        let p = &mut s.site_theme;
        p.current = Some(slug.to_string());
        p.current_choice = json!({ "name": slug });
        p.writes += 1;
    }
    s.site_theme.sent = None;
    s.studio = Studio::default();
    crate::site_theme::reload(s);
}

/// At the start of each frame: the generating clock moves once a second.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    reveal(s, tx);
    if !s.studio.open || stage(&s.studio) != Stage::Generating || clock_hidden() {
        return false;
    }
    let now = crate::draft::now_ms();
    let second = now / 1000;
    tx.wake_after(std::time::Duration::from_millis(1000 - now % 1000 + 5));
    if second == s.studio.second {
        return false;
    }
    s.studio.second = second;
    true
}

/// The studio's keys before its fields'. Esc goes back a step: from the brief over a draft to
/// its review, else to the list.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.studio.open || ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    if ev.key == Key::Escape {
        if s.studio.at_brief && s.studio.draft.as_ref().is_some_and(|d| !d.takes.is_empty()) {
            s.studio.at_brief = false;
        } else {
            back(s, tx);
        }
        return true;
    }
    false
}

// ── files ──────────────────────────────────────────────────────────────

fn add_url(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.studio.refs.push(Reference::new(Kind::Url, ""));
    tx.focus(format!("studio-ref-url-{}", s.studio.refs.len() - 1), false);
}

fn dialog(s: &State, title: &str) -> FileDialogOptions {
    FileDialogOptions { title: title.into(), directory: dirs_home(s), ..Default::default() }
}

fn dirs_home(_: &State) -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn add_pdf(s: &mut State, tx: &mut Tx) {
    let opts = dialog(s, "Choose PDF").filter("PDF", &["pdf"]);
    tx.open_file(opts, |s: &mut State, res, _| {
        if let Ok(Some(path)) = res {
            s.studio.refs.push(Reference::new(Kind::Pdf, &path.to_string_lossy()));
        }
    });
}

fn add_pictures(s: &mut State, tx: &mut Tx) {
    let opts = dialog(s, "Choose pictures").filter("Pictures", &["png", "jpg", "jpeg", "webp"]);
    tx.open_files(opts, |s: &mut State, res, _| {
        if let Ok(Some(paths)) = res {
            for p in paths {
                s.studio.refs.push(Reference::new(Kind::Image, &p.to_string_lossy()));
            }
        }
    });
}

fn add_fonts(s: &mut State, tx: &mut Tx) {
    let opts = dialog(s, "Choose fonts").filter("Fonts", &["woff2", "ttf", "otf"]);
    tx.open_files(opts, |s: &mut State, res, _| {
        if let Ok(Some(paths)) = res {
            for p in paths {
                if !s.studio.font_files.contains(&p) {
                    s.studio.font_files.push(p);
                }
            }
        }
    });
}

fn remove_ref(s: &mut State, i: usize, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if i < s.studio.refs.len() {
        s.studio.refs.remove(i);
        tx.focus(WORDS, false);
    }
}

// ── the view ───────────────────────────────────────────────────────────

/// A ghost button of words, as `New theme…` in the picker's bar.
pub fn quiet(key: &str, label: &str, c: &crate::theme::Palette) -> El {
    row().key(key.to_string()).h(crate::chrome::BUTTON).px(8.0).center_y().radius(6.0)
        .role("button")
        .label(label.to_string())
        .fill(c.hover.alpha(0.0))
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .child(text(label.to_string()).font(fonts::ui(400.0)).color(c.ink2))
}

fn bar(s: &State) -> El {
    let c = s.look.palette;
    let over_takes = s.studio.draft.as_ref().is_some_and(|d| !d.takes.is_empty() && d.status != Status::Drafting);
    let review = stage(&s.studio) == Stage::Review;
    let (label, to_brief) = if review { ("Brief", true) } else { ("Themes", false) };
    let back_btn = row().key("studio-back").h(crate::chrome::BUTTON).pl(4.0).pr(8.0).gap(4.0).center_y().radius(6.0)
        .role("button")
        .label(label)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            if to_brief {
                tx.color_motion(Spring::NONE);
                s.studio.at_brief = true;
            } else {
                back(s, tx);
            }
        })
        .child(icon(&icons::CHEVRON_LEFT, icons::PICKER).color(c.ink2))
        .child(text(label).font(fonts::ui(400.0)).color(c.ink));
    let mut buttons = Vec::new();
    if over_takes && !review {
        let b = crate::chrome::icon_button("studio-takes", "Takes", &icons::CHEVRON_RIGHT, false, &c).on_press(|s: &mut State, tx: &mut rune::Tx| {
            tx.color_motion(Spring::NONE);
            s.studio.at_brief = false;
        });
        buttons.push(tip::with::<State>(b, "studio-takes", Tip::new("Takes").side(rune::Side::Bottom)));
    }
    crate::chrome::bar("studio-top", back_btn, buttons).border_sides([0.0, 0.0, 1.0, 0.0], c.line)
}

fn label_cell(words: &str, c: &crate::theme::Palette) -> El {
    row().w(84.0).h(crate::chrome::SEG).center_y().child(text(words.to_string()).font(fonts::caption(400.0)).color(c.ink3))
}

fn field_box(key: &str, c: &crate::theme::Palette) -> El {
    row().key(key.to_string()).w_full().min_h(30.0).px(8.0).py(5.0).radius(6.0).fill(c.pane).border(1.0, c.line)
}

fn problem_line(key: String, problem: &str, fix: Option<&str>, c: &crate::theme::Palette) -> El {
    let words = match fix {
        Some(f) => format!("{problem} · {f}"),
        None => problem.to_string(),
    };
    row().key(key).w_full().pl(30.0).pb(4.0).child(text(words).font(fonts::caption(400.0)).color(c.fail).wrap().w_full())
}

fn ref_row(s: &State, i: usize, r: &Reference) -> El {
    let c = s.look.palette;
    let mut line = row().key(format!("studio-ref-{i}")).w_full().h(30.0).pl(2.0).gap(8.0).center_y()
        .child(icon(r.kind.glyph(), icons::PICKER).key(format!("studio-ref-kind-{i}")).role("img").label(r.kind.word()).color(c.ink2));
    line = match r.kind {
        Kind::Url => line.child(
            text_input(&r.value, fonts::ui(400.0)).key(format!("studio-ref-url-{i}")).label("Website").single_line().grow(1.0).min_w(0.0)
                .color(c.ink).caret(c.accent, c.accent.alpha(0.25)).placeholder("https://", c.ink3)
                .on_edit(move |s: &mut State| &mut s.studio.refs[i].value),
        ),
        _ => line.child(text(r.shown()).font(fonts::ui(400.0)).color(c.ink).truncate().shrink().grow(1.0).min_w(0.0)),
    };
    if r.kind == Kind::Pdf {
        line = line.child(text("Pages").font(fonts::caption(400.0)).color(c.ink3)).child(
            row().w(84.0).h(24.0).px(6.0).center_y().radius(5.0).fill(c.pane).border(1.0, c.line).child(
                text_input(&r.pages, fonts::caption(400.0)).key(format!("studio-ref-pages-{i}")).label("Pages").single_line().w_full()
                    .color(c.ink).caret(c.accent, c.accent.alpha(0.25)).placeholder("Auto", c.ink3)
                    .on_edit(move |s: &mut State| &mut s.studio.refs[i].pages),
            ),
        );
    }
    let x = crate::chrome::icon_button(&format!("studio-ref-remove-{i}"), "Remove", &icons::X, false, &c)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| remove_ref(s, i, tx));
    line = line.child(tip::with::<State>(x, format!("studio-ref-remove-{i}"), Tip::new("Remove").side(rune::Side::Left)));
    let mut out = col().w_full().child(line);
    if let Some(p) = &r.problem {
        out = out.child(problem_line(format!("studio-ref-problem-{i}"), p, r.fix.as_deref(), &c));
    }
    out
}

fn adder(key: &str, label: &str, glyph: &'static rune::Icon, c: &crate::theme::Palette, press: fn(&mut State, &mut Tx)) -> El {
    let b = crate::chrome::icon_button(key, label, glyph, false, c).on_press(press);
    tip::with::<State>(b, key.to_string(), Tip::new(label.to_string()).side(rune::Side::Bottom))
}

/// The drafter beside `Create theme`: its mark, its model and its effort.
fn drafter(s: &State) -> Option<El> {
    let c = s.look.palette;
    let note = s.drafter_note.as_ref().map(|d| crate::draft::Note::of(d, &s.settings_tools))
        .or_else(|| s.drafter.as_deref().map(crate::draft::Note::of_short))?;
    let mark = match &note.mark {
        crate::draft::NoteMark::StandIn => crate::marks::stand_in(),
        crate::draft::NoteMark::Tool(t) => crate::marks::of(t),
    };
    let mut b = row().key("studio-drafter").h(22.0).px(6.0).gap(6.0).center_y().radius(4.0).shrink().min_w(0.0)
        .role("img").label(note.name.clone())
        .child(icon(mark, crate::draft::NOTE_MARK).color(c.ink2))
        .child(text(note.name.clone()).font(fonts::small(400.0)).color(c.ink2).truncate().shrink());
    if let Some(bars) = &note.bars {
        b = b.child(crate::chooser::meter(&c, bars, crate::chooser::Size::Row));
    }
    Some(b)
}

fn brief_view(s: &State) -> (El, El) {
    let c = s.look.palette;
    let st = &s.studio;
    let words = rune::auto_grow(
        text_input(&st.words, fonts::ui(400.0)).key(WORDS).label("Words").w_full()
            .color(c.ink).caret(c.accent, c.accent.alpha(0.25)).placeholder("Describe a theme", c.ink3)
            .on_edit(|s: &mut State| &mut s.studio.words)
            .on_submit(|s: &mut State, _| s.studio.words.insert("\n")),
        3,
        8,
    );
    let mut body = col().w_full().px(16.0).pt(12.0).gap(6.0)
        .child(field_box("studio-words-box", &c).child(words))
        .child(
            row().key("studio-refs").w_full().h(32.0).mt(6.0).gap(2.0).center_y()
                .child(text("References").font(fonts::caption(400.0)).color(c.ink3).grow(1.0))
                .child(adder("studio-add-url", "Website", &icons::GLOBE, &c, add_url))
                .child(adder("studio-add-pdf", "PDF", &icons::FILE_TEXT, &c, add_pdf))
                .child(adder("studio-add-image", "Pictures", &icons::IMAGE, &c, add_pictures)),
        );
    for (i, r) in st.refs.iter().enumerate() {
        body = body.child(ref_row(s, i, r));
    }
    let fonts_seg = crate::chrome::segmented::<State>(
        "studio-fonts",
        &[crate::chrome::Choice::words("Auto"), crate::chrome::Choice::words("Built-in"), crate::chrome::Choice::words("Files")],
        Fonts::ALL.iter().position(|f| *f == st.fonts).unwrap_or(0),
        false,
        &c,
        |s, n, tx| {
            tx.color_motion(Spring::NONE);
            s.studio.fonts = Fonts::ALL[n];
        },
    );
    let mut fonts_row = row().w_full().mt(10.0).gap(8.0).center_y().child(label_cell("Fonts", &c)).child(fonts_seg);
    if st.fonts == Fonts::Files {
        fonts_row = fonts_row.child(el().grow(1.0)).child(adder("studio-add-fonts", "Font files", &icons::PLUS, &c, add_fonts));
    }
    body = body.child(fonts_row);
    if st.fonts == Fonts::Files {
        for (i, f) in st.font_files.iter().enumerate() {
            let name = f.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let x = crate::chrome::icon_button(&format!("studio-font-remove-{i}"), "Remove", &icons::X, false, &c).on_press(move |s: &mut State, tx: &mut rune::Tx| {
                tx.color_motion(Spring::NONE);
                if i < s.studio.font_files.len() {
                    s.studio.font_files.remove(i);
                }
            });
            body = body.child(row().key(format!("studio-font-file-{i}")).w_full().h(28.0).pl(92.0).gap(8.0).center_y()
                .child(text(name).font(fonts::caption(400.0)).color(c.ink2).truncate().shrink().grow(1.0).min_w(0.0))
                .child(x));
        }
    }
    let orn = crate::chrome::segmented::<State>(
        "studio-ornaments",
        &[crate::chrome::Choice::words("None"), crate::chrome::Choice::words("Subtle"), crate::chrome::Choice::words("Rich")],
        Ornaments::ALL.iter().position(|o| *o == st.ornaments).unwrap_or(1),
        false,
        &c,
        |s, n, tx| {
            tx.color_motion(Spring::NONE);
            s.studio.ornaments = Ornaments::ALL[n];
        },
    );
    body = body.child(row().w_full().gap(8.0).center_y().child(label_cell("Ornaments", &c)).child(orn));
    let failed = st.draft.as_ref().filter(|d| d.status == Status::Failed).and_then(|d| d.message.clone());
    if let Some(m) = st.error.clone().or(failed) {
        body = body.child(row().key("studio-message").w_full().mt(10.0).child(text(m).font(fonts::caption(400.0)).color(c.fail).wrap().w_full()));
    }
    let create = crate::chrome::primary("studio-create", "Create theme", can_create(st), &c).on_press(create);
    let mut foot = row().key("studio-foot").w_full().h(56.0).px(16.0).gap(12.0).center_y().border_sides([1.0, 0.0, 0.0, 0.0], c.line).child(create);
    if let Some(d) = drafter(s) {
        foot = foot.child(d);
    }
    (body, foot)
}

/// The brief as it was sent, grayed, under the generating line.
fn sent_brief(s: &State) -> El {
    let c = s.look.palette;
    let st = &s.studio;
    let mut out = col().key("studio-sent").w_full().gap(4.0).pt(10.0);
    if !st.words.text.trim().is_empty() {
        out = out.child(text(st.words.text.trim().to_string()).key("studio-sent-words").font(fonts::ui(400.0)).color(c.ink3).wrap().w_full());
    }
    for (i, r) in st.refs.iter().enumerate().filter(|(_, r)| r.filled()) {
        let mut line = row().key(format!("studio-sent-ref-{i}")).w_full().gap(6.0).center_y()
            .child(text(r.shown()).font(fonts::caption(400.0)).color(c.ink3).truncate().shrink());
        if r.kind == Kind::Pdf && !r.pages.text.trim().is_empty() {
            line = line.child(text(format!("pp. {}", r.pages.text.trim())).font(fonts::caption(400.0)).color(c.ink3));
        }
        out = out.child(line);
        if let Some(p) = &r.problem {
            out = out.child(problem_line(format!("studio-sent-problem-{i}"), p, r.fix.as_deref(), &c).pl(0.0));
        }
    }
    out
}

/// The generating clock is off with `RUBRIC_DRAFT_TIMER=0`, as a draft's is.
fn clock_hidden() -> bool {
    crate::draft::timer_hidden(std::env::var("RUBRIC_DRAFT_TIMER").ok().as_deref())
}

fn generating_view(s: &State) -> El {
    let c = s.look.palette;
    let d = s.studio.draft.as_ref();
    let phase = d.map(|d| d.phase.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| "Drafting theme".into());
    let started = d.map_or(0, |d| d.started);
    let clock = (!clock_hidden()).then(|| crate::draft::clock(crate::draft::now_ms().saturating_sub(started)));
    let stop = crate::chrome::secondary("studio-stop", "Stop", None, &c).on_press(stop);
    let line = row().key("studio-generating").w_full().h(44.0).gap(8.0).center_y().border_sides([0.0, 0.0, 1.0, 0.0], c.line)
        .child(icon(&icons::LOADER_CIRCLE, icons::PICKER).key("studio-spin").role("img").label("Drafting").color(c.ink2).looping(LoopSpec::rotation(1.0)))
        .child(text(phase).key("studio-phase").font(fonts::ui(400.0)).color(c.ink))
        .child(clock.map_or_else(el, |t| text(t).key("studio-clock").font(fonts::ui(400.0)).color(c.ink3)))
        .child(el().grow(1.0))
        .child(stop);
    col().w_full().px(16.0).pt(4.0).child(line).child(sent_brief(s))
}

fn review_view(s: &State) -> El {
    let c = s.look.palette;
    let st = &s.studio;
    let Some(d) = &st.draft else { return col() };
    let name = row().key("studio-name-box").grow(1.0).min_w(0.0).h(30.0).px(8.0).center_y().radius(6.0).fill(c.pane).border(1.0, c.line).child(
        text_input(&st.name, fonts::ui(400.0)).key(NAME).label("Name").single_line().w_full()
            .color(c.ink).caret(c.accent, c.accent.alpha(0.25))
            .on_edit(|s: &mut State| &mut s.studio.name)
            .on_submit(|s: &mut State, _| rename(s)),
    );
    let mut takes = row().key("studio-takes-row").gap(2.0).center_y();
    for t in &d.takes {
        let on = d.shown == Some(t.n);
        let n = t.n;
        takes = takes.child(
            row().key(format!("studio-take-{n}")).w(26.0).h(26.0).center().radius(5.0)
                .role("button").label(format!("Take {n}"))
                .fill(if on { c.hover } else { c.hover.alpha(0.0) })
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| step_to(s, n, tx))
                .child(text(n.to_string()).font(fonts::ui(if on { 600.0 } else { 400.0 })).color(if on { c.ink } else { c.ink2 })),
        );
    }
    let actions = row().key("studio-actions").w_full().gap(8.0).center_y()
        .child(crate::chrome::primary("studio-keep", "Keep", shown(st).is_some(), &c).on_press(keep))
        .child(crate::chrome::secondary("studio-reroll", "Reroll", None, &c).on_press(|s: &mut State, tx: &mut rune::Tx| reroll(s, false, tx)))
        .child(quiet("studio-discard", "Discard", &c).on_press(discard));
    let mut body = col().w_full().px(16.0).pt(12.0).gap(10.0)
        .child(row().w_full().gap(10.0).center_y().child(name).child(takes))
        .child(actions);
    let failed = (d.status == Status::Failed).then(|| d.message.clone()).flatten();
    if let Some(m) = st.error.clone().or(failed) {
        body = body.child(row().key("studio-message").w_full().child(text(m).font(fonts::caption(400.0)).color(c.fail).wrap().w_full()));
    }
    body = body.child(el().w_full().h(1.0).fill(c.line));
    if let Some(t) = shown(st) {
        let mut sw = row().key("studio-swatches").gap(6.0);
        for (i, &color) in t.colors.iter().enumerate() {
            sw = sw.child(el().key(format!("studio-swatch-{i}")).w(32.0).h(22.0).radius(3.0).fill(color).border(1.0, c.line));
        }
        body = body.child(sw).child(text(t.fonts.clone()).key("studio-fonts-line").font(fonts::ui(400.0)).color(c.ink2).truncate().w_full());
    }
    let note = row().key("studio-note-box").grow(1.0).min_w(0.0).h(30.0).px(8.0).center_y().radius(6.0).fill(c.pane).border(1.0, c.line).child(
        text_input(&st.note, fonts::ui(400.0)).key(NOTE).label("Whole-theme note").single_line().w_full()
            .color(c.ink).caret(c.accent, c.accent.alpha(0.25)).placeholder("Whole-theme note", c.ink3)
            .on_edit(|s: &mut State| &mut s.studio.note)
            .on_submit(|s: &mut State, tx| reroll(s, true, tx)),
    );
    let apply = crate::chrome::secondary("studio-apply", "Apply", None, &c).on_press(|s: &mut State, tx: &mut rune::Tx| reroll(s, true, tx));
    body = body.child(row().w_full().gap(8.0).center_y().child(note).child(apply));
    body = body.child(el().w_full().h(1.0).fill(c.line));
    let mut parts = col().key("studio-parts").w_full().gap(2.0);
    for part in COMPONENTS {
        parts = parts.child(part_row(s, d, part));
    }
    let more_open = st.more_open;
    parts = parts.child(
        row().key("studio-part-more").w_full().h(30.0).pl(4.0).pr(6.0).gap(6.0).center_y().radius(6.0)
            .role("button").label("More parts")
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut State, tx: &mut rune::Tx| toggle_part(s, MORE, tx))
            .child(icon(if more_open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, icons::PICKER).color(c.ink2))
            .child(text("More parts").font(fonts::ui(400.0)).color(c.ink)),
    );
    if more_open {
        let mut more = col().key("studio-more-list").w_full().gap(2.0).pl(12.0);
        for part in &d.more {
            more = more.child(part_row(s, d, part));
        }
        parts = parts.child(more);
    }
    body = body.child(parts);
    if d.has_notes() {
        body = body.child(row().w_full().child(crate::chrome::secondary("studio-apply-notes", "Apply notes", None, &c).on_press(apply_notes)));
    }
    body
}

/// A component's row: its name and where it is (accepted, noted, rerolling, failed); open, its
/// note field, `Accept`, `Reroll`, `Clear`, and what failed.
fn part_row(s: &State, d: &Draft, part: &str) -> El {
    let c = s.look.palette;
    let st = &s.studio;
    let open = st.open_part.as_deref() == Some(part);
    let comp = d.component(part).cloned().unwrap_or_default();
    let label = part_label(part);
    let mark = match (comp.status, comp.accepted, comp.note.is_some()) {
        (Some(PartStatus::Rerolling), ..) => Some(icon(&icons::LOADER_CIRCLE, icons::PICKER).role("img").label("Rerolling").color(c.ink2).looping(LoopSpec::rotation(1.0))),
        (Some(PartStatus::Failed), ..) => Some(icon(&icons::CIRCLE_ALERT, icons::PICKER).role("img").label("Failed").color(c.fail)),
        (None, true, _) => Some(icon(&icons::CHECK, icons::PICKER).role("img").label("Accepted").color(c.ink2)),
        (None, false, true) => Some(icon(&icons::PENCIL, icons::PICKER).role("img").label("Note").color(c.ink2)),
        _ => None,
    };
    let press = part.to_string();
    let mut head = row().key(format!("studio-part-{part}")).w_full().h(30.0).pl(4.0).pr(6.0).gap(6.0).center_y().radius(6.0)
        .role("button").label(label.clone())
        .fill(if open { c.hover } else { c.hover.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| toggle_part(s, &press, tx))
        .child(icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, icons::PICKER).color(c.ink2))
        .child(text(label).font(fonts::ui(400.0)).color(c.ink).grow(1.0));
    if let Some(m) = mark {
        head = head.child(m.key(format!("studio-part-mark-{part}")));
    }
    let mut out = col().key(format!("studio-part-wrap-{part}")).w_full().child(head);
    if !open {
        if let Some(n) = &comp.note {
            out = out.child(row().key(format!("studio-part-said-{part}")).w_full().pl(26.0).pb(4.0)
                .child(text(n.clone()).font(fonts::caption(400.0)).color(c.ink3).truncate().w_full()));
        }
        return out;
    }
    let rerolling = comp.status == Some(PartStatus::Rerolling);
    let field = row().key("studio-part-note-box").w_full().h(30.0).px(8.0).center_y().radius(6.0).fill(c.pane).border(1.0, c.line).child(
        text_input(&st.part_note, fonts::ui(400.0)).key(PART_NOTE).label("Note").single_line().w_full()
            .color(c.ink).caret(c.accent, c.accent.alpha(0.25)).placeholder(comp.note.clone().unwrap_or_else(|| "Note".into()), c.ink3)
            .on_edit(|s: &mut State| &mut s.studio.part_note)
            .on_submit(|s: &mut State, tx| part_action(s, "note", tx)),
    );
    let mut buttons = row().key("studio-part-actions").w_full().gap(8.0).center_y()
        .child(crate::chrome::secondary("studio-part-accept", "Accept", None, &c).on_press(|s: &mut State, tx: &mut rune::Tx| part_action(s, "accept", tx)))
        .child(crate::chrome::secondary("studio-part-reroll", "Reroll", None, &c).on_press(|s: &mut State, tx: &mut rune::Tx| part_action(s, "reroll", tx)));
    if comp != Component::default() && !rerolling {
        buttons = buttons.child(quiet("studio-part-clear", "Clear", &c).on_press(|s: &mut State, tx: &mut rune::Tx| part_action(s, "clear", tx)));
    }
    let mut inner = col().key(format!("studio-part-open-{part}")).w_full().pl(26.0).pr(6.0).pt(4.0).pb(8.0).gap(8.0).child(field);
    if let Some(m) = comp.message.filter(|_| comp.status == Some(PartStatus::Failed)) {
        inner = inner.child(text(m).key("studio-part-message").font(fonts::caption(400.0)).color(c.fail).wrap().w_full());
    }
    if !rerolling {
        inner = inner.child(buttons);
    }
    out.child(inner)
}

/// The studio, in the picker's place.
pub fn view(s: &State) -> El {
    let c = s.look.palette;
    let kit = crate::kit(&c);
    let mut out = col().key("studio").w_full().h_full().fill(c.pane).child(bar(s));
    let (content, foot) = match stage(&s.studio) {
        Stage::Brief => {
            let (b, f) = brief_view(s);
            (b, Some(f))
        }
        Stage::Generating => (generating_view(s), None),
        Stage::Review => (review_view(s), None),
    };
    let viewport = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(content.pb(16.0));
    out = out.child(crate::scroll_bar(&kit, SCROLL, viewport).w_full().grow(1.0).min_h(0.0));
    if let Some(f) = foot {
        out = out.child(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(takes: &[u32], shown: u32) -> Value {
        json!({
            "status": "ready", "started": 1, "brief": { "words": "w", "refs": [] }, "shown": shown,
            "takes": takes.iter().map(|n| json!({ "n": n, "name": format!("Take {n}"), "colors": { "paper": "#ffffff" }, "fonts": "A · B" })).collect::<Vec<_>>(),
        })
    }

    #[test]
    fn create_is_off_with_no_words_and_no_references() {
        let mut st = Studio::default();
        assert!(!can_create(&st));
        st.refs.push(Reference::new(Kind::Url, "  "));
        assert!(!can_create(&st), "an empty website row is nothing");
        st.refs.push(Reference::new(Kind::Image, "/x/a.png"));
        assert!(can_create(&st));
        let mut words = Studio::default();
        words.words = TextEdit::new("a gothic rulebook");
        assert!(can_create(&words));
    }

    #[test]
    fn a_failed_reference_keeps_its_row_and_its_problem() {
        let mut st = Studio::default();
        st.refs.push(Reference::new(Kind::Url, "https://example.com"));
        st.refs.push(Reference::new(Kind::Url, ""));
        st.refs.push(Reference::new(Kind::Pdf, "/x/book.pdf"));
        let v = json!({ "status": "drafting", "started": 1, "takes": [], "brief": { "words": "", "refs": [
            { "kind": "url", "value": "https://example.com", "problem": "Website needs Chromium", "fix": "Install Chromium" },
            { "kind": "pdf", "value": "/x/book.pdf" },
        ] } });
        take_draft(&mut st, parse(&v));
        assert_eq!(st.refs.len(), 3);
        assert!(st.refs[0].problem.is_some() && st.refs[0].fix.is_some());
        assert!(st.refs[1].problem.is_none() && st.refs[2].problem.is_none());
        assert_eq!(stage(&st), Stage::Generating);
        assert_eq!(refs_json(&st).len(), 2, "the empty row is not sent");
    }

    #[test]
    fn stepping_takes_changes_what_is_shown_and_the_name() {
        let mut s = State::open(PathBuf::from("/x/post.md"), String::new());
        s.studio.open = true;
        take_draft(&mut s.studio, parse(&ready(&[1, 2], 2)));
        assert_eq!(stage(&s.studio), Stage::Review);
        assert_eq!(s.studio.name.text, "Take 2");
        let mut tx = Tx::default();
        step_to(&mut s, 1, &mut tx);
        assert_eq!(shown(&s.studio).map(|t| t.n), Some(1));
        assert_eq!(s.studio.name.text, "Take 1");
        step_to(&mut s, 7, &mut tx);
        assert_eq!(shown(&s.studio).map(|t| t.n), Some(1), "no such take");
    }

    #[test]
    fn a_failed_first_take_is_the_brief_again_and_a_failed_reroll_keeps_the_review() {
        let mut st = Studio::default();
        take_draft(&mut st, parse(&json!({ "status": "failed", "message": "stopped", "takes": [], "brief": { "refs": [] } })));
        assert_eq!(stage(&st), Stage::Brief);
        let mut failed = ready(&[1], 1);
        failed["status"] = json!("failed");
        take_draft(&mut st, parse(&failed));
        assert_eq!(stage(&st), Stage::Review);
        st.at_brief = true;
        assert_eq!(stage(&st), Stage::Brief);
    }

    #[test]
    fn leaving_and_opening_again_while_drafting_comes_back_to_the_run() {
        let mut s = State::open(PathBuf::from("/x/post.md"), String::new());
        s.site_theme.open = true;
        let mut tx = Tx::default();
        open(&mut s, &mut tx);
        s.studio.words = TextEdit::new("a plum harbor");
        let drafting = json!({ "status": "drafting", "phase": "Drafting theme", "started": 1, "takes": [], "brief": {
            "words": "a plum harbor", "fonts": "built-in", "ornaments": "rich",
            "refs": [{ "kind": "pdf", "value": "/x/book.pdf", "pages": "2", "problem": "No page 2" }],
        } });
        take_draft(&mut s.studio, parse(&drafting));
        back(&mut s, &mut tx);
        // `New theme…` again: an empty brief until the server answers that it is drafting.
        open(&mut s, &mut tx);
        assert_eq!(stage(&s.studio), Stage::Brief);
        s.studio.asked.push((41, Asked::Reattach));
        assert!(answered(&mut s, 41, &Ok(drafting)));
        assert_eq!(stage(&s.studio), Stage::Generating, "Stop is there again");
        assert_eq!(s.studio.words.text, "a plum harbor");
        assert_eq!((s.studio.fonts, s.studio.ornaments), (Fonts::BuiltIn, Ornaments::Rich));
        assert_eq!(s.studio.refs.len(), 1);
        assert_eq!((s.studio.refs[0].kind, s.studio.refs[0].pages.text.as_str()), (Kind::Pdf, "2"));
        assert!(s.studio.refs[0].problem.is_some());
        // With no draft there, the brief stays empty.
        open(&mut s, &mut tx);
        s.studio.asked.push((42, Asked::Reattach));
        assert!(answered(&mut s, 42, &Ok(Value::Null)));
        assert_eq!(stage(&s.studio), Stage::Brief);
        assert!(s.studio.words.text.is_empty());
    }

    fn reviewing(components: Value) -> State {
        let mut s = State::open(PathBuf::from("/x/post.md"), String::new());
        s.studio.open = true;
        let mut v = ready(&[1], 1);
        v["components"] = components;
        v["more"] = json!(["header", "timeline", "tags"]);
        take_draft(&mut s.studio, parse(&v));
        s
    }

    #[test]
    fn opening_a_component_closes_the_other_and_more_parts_keeps_its_own() {
        let mut s = reviewing(json!({}));
        let mut tx = Tx::default();
        toggle_part(&mut s, "quote", &mut tx);
        assert_eq!(s.studio.open_part.as_deref(), Some("quote"));
        toggle_part(&mut s, "table", &mut tx);
        assert_eq!(s.studio.open_part.as_deref(), Some("table"));
        toggle_part(&mut s, "table", &mut tx);
        assert_eq!(s.studio.open_part, None);
        toggle_part(&mut s, MORE, &mut tx);
        toggle_part(&mut s, "timeline", &mut tx);
        assert!(s.studio.more_open);
        assert_eq!(s.studio.open_part.as_deref(), Some("timeline"));
        // More parts closed: its open row goes with it.
        toggle_part(&mut s, MORE, &mut tx);
        assert_eq!(s.studio.open_part, None);
        assert_eq!(s.studio.draft.as_ref().unwrap().more, ["timeline", "tags"], "the nine are not among More parts");
    }

    #[test]
    fn a_component_clicked_on_the_sample_opens_in_the_review() {
        let mut s = reviewing(json!({}));
        let (client, sent) = crate::lsp::Client::recording();
        s.client = Some(client);
        let mut tx = Tx::default();
        assert!(clicked_part(&mut s, "quote"));
        assert_eq!((s.studio.open_part.as_deref(), s.studio.reveal.as_deref()), (Some("quote"), Some("quote")));
        let lit = std::iter::from_fn(|| sent.try_recv().ok()).filter(|m| m["method"] == "rubric/highlight").last();
        assert_eq!(lit.map(|m| m["params"]["part"].clone()), Some(json!("quote")), "the page lights it");
        assert!(!s.studio.more_open);
        // A part of More parts opens that list too.
        assert!(clicked_part(&mut s, "timeline"));
        assert!(s.studio.more_open);
        assert_eq!(s.studio.open_part.as_deref(), Some("timeline"));
        // A note half typed stays when its part is clicked again, and goes for another.
        s.studio.part_note = TextEdit::new("dates in small caps");
        assert!(clicked_part(&mut s, "timeline"));
        assert_eq!(s.studio.part_note.text, "dates in small caps");
        assert!(clicked_part(&mut s, "table"));
        assert!(s.studio.part_note.text.is_empty());
        // No row for it: nothing changes.
        assert!(!clicked_part(&mut s, "pricing"));
        assert_eq!(s.studio.open_part.as_deref(), Some("table"));
        // The next frame brings it into view, once.
        poll(&mut s, &mut tx);
        assert_eq!(s.studio.reveal, None);
    }

    #[test]
    fn a_click_on_the_sample_is_passed_over_on_the_brief_and_with_the_studio_closed() {
        let mut s = reviewing(json!({}));
        s.studio.at_brief = true;
        assert!(!clicked_part(&mut s, "quote"));
        assert_eq!(s.studio.open_part, None);
        s.studio.at_brief = false;
        s.studio.open = false;
        assert!(!clicked_part(&mut s, "quote"));
        assert_eq!(s.studio.open_part, None);
    }

    #[test]
    fn apply_notes_has_work_only_with_a_note_waiting() {
        let none = reviewing(json!({ "quote": { "accepted": true } }));
        assert!(!none.studio.draft.as_ref().unwrap().has_notes());
        let running = reviewing(json!({ "table": { "note": "thinner", "status": "rerolling" } }));
        assert!(!running.studio.draft.as_ref().unwrap().has_notes(), "a note already running is not waiting");
        let waiting = reviewing(json!({ "callout": { "note": "rounder" }, "code": { "note": "darker", "status": "failed", "message": "x" } }));
        assert!(waiting.studio.draft.as_ref().unwrap().has_notes());
    }

    #[test]
    fn a_note_typed_on_the_open_component_is_queued_and_shown_at_once() {
        let mut s = reviewing(json!({}));
        let mut tx = Tx::default();
        toggle_part(&mut s, "callout", &mut tx);
        part_action(&mut s, "note", &mut tx);
        assert!(s.studio.draft.as_ref().unwrap().component("callout").is_none(), "no words, no note");
        s.studio.part_note = TextEdit::new(" rounder ");
        part_action(&mut s, "note", &mut tx);
        let d = s.studio.draft.as_ref().unwrap();
        assert_eq!(d.component("callout").and_then(|c| c.note.as_deref()), Some("rounder"));
        assert!(s.studio.part_note.text.is_empty());
        part_action(&mut s, "accept", &mut tx);
        assert_eq!(s.studio.draft.as_ref().unwrap().component("callout"), Some(&Component { accepted: true, ..Component::default() }));
    }

    #[test]
    fn a_name_is_sent_only_when_it_changed() {
        let mut st = Studio::default();
        take_draft(&mut st, parse(&ready(&[1], 1)));
        assert_eq!(name_changed(&st), None);
        st.name = TextEdit::new("  Plum   harbor ");
        assert_eq!(name_changed(&st).as_deref(), Some("Plum harbor"));
        st.name = TextEdit::new("   ");
        assert_eq!(name_changed(&st), None);
    }

    #[test]
    fn keeping_while_a_post_is_open_never_overwrites_rubric_md_with_the_post() {
        let dir = std::env::temp_dir().join(format!("rubric-studio-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pages/posts")).unwrap();
        let rubric = dir.join("rubric.md");
        std::fs::write(&rubric, "::: theme paper\n\n::: header\n:::\n").unwrap();
        let post = dir.join("pages/posts/walk.md");
        std::fs::write(&post, "# Walk\n\nA walk in the rain.\n").unwrap();

        let mut s = State::open(post, "# Walk\n\nA walk in the rain.\n".into());
        s.current_site = Some(dir.clone());
        s.uri = "file:///walk.md".into();
        s.studio.open = true;
        s.studio.asked.push((99, Asked::Keep));
        assert!(answered(&mut s, 99, &Ok(json!({ "kept": "plum-harbor", "line": "theme plum-harbor" }))));
        assert_eq!(std::fs::read_to_string(&rubric).unwrap(), "::: theme paper\n\n::: header\n:::\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeping_an_edited_theme_does_not_switch_the_current_theme() {
        let mut s = State::open(PathBuf::from("/x/post.md"), String::new());
        s.site_theme.open = true;
        s.site_theme.current = Some("paper".into());
        s.site_theme.current_choice = json!({ "name": "paper" });
        s.studio.open = true;
        s.studio.open_part = Some("quote".into());
        s.studio.asked.push((100, Asked::Keep));
        assert!(answered(&mut s, 100, &Ok(json!({ "kept": "gothic-rulebook", "edited": true }))));
        assert_eq!(s.site_theme.current.as_deref(), Some("paper"));
        assert!(!s.studio.open);
        assert_eq!(s.studio.open_part, None);
    }

    #[test]
    fn studio_lets_clicks_reach_the_sample_page_and_takes_keys_back_on_component_click() {
        let mut s = reviewing(json!({}));
        s.site_theme.open = true;
        s.studio.open = false;
        assert!(state::covered(&s), "picker list still swallows page presses");
        s.studio.open = true;
        assert!(!state::covered(&s), "studio lets presses reach the sample page");
        s.drawer.open = true;
        assert!(state::covered(&s), "a drawer over the studio still swallows presses");
        s.drawer.open = false;
        s.page_has_keys = true;
        assert!(clicked_part(&mut s, "quote"));
        assert!(!s.page_has_keys, "keys return to the studio's note field");
    }
}

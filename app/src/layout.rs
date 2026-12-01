//! Layout: what is around the writing on every page and every post, in the writing pane's place
//! (in page-only view, a column the page gives up), with the page beside it redrawn as a part is
//! switched. Reached from the drawer's foot (Lucide `panels-top-left`) or `Ctrl+Shift+L`. The
//! server reads the frame (`rubric/frame`) and works out each change to `rubric.md`
//! (`rubric/frameEdit`); the app writes the answer, into the open text when `rubric.md` is open,
//! else whole to disk (`links::write_titled`). One change is asked at a time, in order.
//!
//! A part's row: its checkbox, its name, and › when it holds writing. The header's › opens its
//! links (`Screen::Links`); the others open their block in the writing pane
//! (`state::open_block`).

use std::collections::VecDeque;
use std::path::PathBuf;

use rune::{Cursor, El, Key, KeyEvent, Phase, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::links::Link;
use crate::state::{self, State};
use crate::toolbar::{self, Shortcut};
use crate::{fonts, icons};

/// A row's height, in points.
pub const ROW: f32 = 30.0;

/// The column the page gives up in page-only view.
pub const COLUMN: f32 = crate::toolbar::LEFT_COVER;

/// The list's key, for its scroll bar.
pub const LIST: &str = "layout-list";

/// The Address form's two fields.
pub const NAME_FIELD: &str = "layout-address-name";
pub const URL_FIELD: &str = "layout-address-url";

/// The setting drawn as a two-way switch under a part's row while it is on, as the design draws
/// it: the part, the setting, and its two values with their words.
const SWITCHES: &[(&str, &str, [(&str, &str); 2])] = &[
    ("header", "sticky", [("scrolls", "Scrolls"), ("stays", "Stays")]),
    ("sidebar", "side", [("left", "Left"), ("right", "Right")]),
];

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
}

impl Part {
    pub fn setting(&self, name: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.name == name)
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
        let parts = |k: &str| -> Option<Vec<Part>> {
            Some(v.get(k)?.as_array()?.iter().filter_map(|p| {
                let strings = |x: &Value| x.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
                Some(Part {
                    name: p.get("name")?.as_str()?.to_string(),
                    label: p.get("label")?.as_str()?.to_string(),
                    on: p.get("on").and_then(Value::as_bool).unwrap_or(false),
                    holds_writing: p.get("holdsWriting").and_then(Value::as_bool).unwrap_or(false),
                    settings: p.get("settings").and_then(Value::as_array).map(|a| a.iter().filter_map(|s| Some(Setting {
                        name: s.get("name")?.as_str()?.to_string(),
                        values: s.get("values").map(strings).unwrap_or_default(),
                        default: s.get("default").and_then(Value::as_str).map(str::to_string),
                        value: s.get("value").and_then(Value::as_str).map(str::to_string),
                    })).collect()).unwrap_or_default(),
                    line: p.get("line").and_then(Value::as_u64).map(|n| n as u32),
                    close: p.get("close").and_then(Value::as_u64).map(|n| n as u32),
                    stands_for: p.get("for").and_then(Value::as_str).map(str::to_string),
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

    /// Whether a header (the built-in or one standing for it) is on.
    pub fn header_on(&self) -> bool {
        self.page.iter().any(|p| p.on && (p.name == "header" || p.stands_for.as_deref() == Some("header")))
    }
}

/// Which of Layout's two screens shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    List,
    /// The header's links.
    Links,
}

/// A header link being dragged to a new place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drag {
    pub from: usize,
    pub to: usize,
}

/// The `+ Address` form.
#[derive(Clone, Debug, Default)]
pub struct Address {
    pub name: TextEdit,
    pub url: TextEdit,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub open: bool,
    pub screen: Screen,
    /// The frame as last answered, with the changes asked since drawn on it.
    pub frame: Option<Frame>,
    frame_req: Option<i64>,
    /// Changes waiting to be asked, in order, and the one asked.
    pending: VecDeque<Value>,
    edit_req: Option<i64>,
    /// The split when Layout opened from writing only; put back when it closes.
    pub split_before: Option<f32>,
    /// The post open when Layout opened, open again when Layout closes over a block.
    pub return_to: Option<PathBuf>,
    pub hover: Option<String>,
    pub drag: Option<Drag>,
    pub address: Option<Address>,
    /// A part switched on by its › whose block (or links) open once the frame has its lines,
    /// and then once the next frame starts (`poll`).
    open_after: Option<String>,
    open_now: Option<String>,
}

/// Whether `ev` is the key that opens and closes Layout.
pub fn is_key(ev: &KeyEvent) -> bool {
    toolbar::shortcut(ev) == Some(Shortcut::Layout)
}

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

/// Asks for the frame when nothing is in flight.
pub fn refresh(s: &mut State) {
    if s.layout.frame_req.is_none() && s.layout.edit_req.is_none() {
        s.layout.frame_req = state::request(s, "rubric/frame", json!({}));
    }
}

/// Queues a change to `rubric.md` and asks it when nothing is in flight.
fn change(s: &mut State, params: Value) {
    s.layout.pending.push_back(params);
    kick(s);
}

fn kick(s: &mut State) {
    if s.layout.frame_req.is_some() || s.layout.edit_req.is_some() {
        return;
    }
    if let Some(next) = s.layout.pending.pop_front() {
        s.layout.edit_req = state::request(s, "rubric/frameEdit", next);
    }
}

/// Drops everything (another site was opened).
pub fn reset(s: &mut State) {
    s.layout = Layout::default();
}

/// Takes the server's answer when it is one of Layout's.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    if s.layout.frame_req == Some(id) {
        s.layout.frame_req = None;
        match result.as_ref().ok().and_then(Frame::parse) {
            Some(f) if s.layout.pending.is_empty() => s.layout.frame = Some(f),
            // Changes asked since are drawn on the old one until their answers are in.
            Some(_) => {}
            None => eprintln!("rubric/frame failed"),
        }
        if crate::post::open(s) {
            crate::post::frame_arrived(s);
        }
        if s.layout.pending.is_empty() && s.layout.edit_req.is_none() {
            s.layout.open_now = s.layout.open_after.take();
        }
        kick(s);
        return true;
    }
    if s.layout.edit_req == Some(id) {
        s.layout.edit_req = None;
        match result.as_ref().ok().and_then(|v| v.get("text")).and_then(Value::as_str) {
            Some(text) => {
                let text = text.to_string();
                crate::links::write_titled(s, &text, "Layout not saved");
            }
            None => {
                eprintln!("rubric/frameEdit failed: {result:?}");
                crate::draft::flash(s, "Layout not saved", crate::draft::Tone::Warn, "rubric.md was not changed.");
            }
        }
        if s.layout.pending.is_empty() {
            refresh(s);
        } else {
            kick(s);
        }
        return true;
    }
    false
}

/// At the start of each frame (`AppSpec::poll`): a part switched on by its › opens.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(part) = s.layout.open_now.take() else { return false };
    if s.layout.open {
        open_part(s, &part, tx);
    }
    true
}

/// Opens Layout in the writing pane's place and asks for the frame. A hidden pane comes back for
/// it, as it does for the theme picker.
pub fn open(s: &mut State, tx: &mut Tx) {
    if s.layout.open || s.sites.open || s.current_site.is_none() || s.waiting_for_page {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::site_theme::leave(s, tx);
    crate::drawer::close_no_focus(s, tx);
    crate::look::close_panels(s);
    s.date_picker = None;
    s.site_settings.open = false;
    if s.split >= 1.0 {
        s.layout.split_before = Some(s.split);
        toolbar::set_panes(s, toolbar::Panes::Both, tx);
    }
    if !in_rubric(s) {
        s.layout.return_to = (!s.uri.is_empty()).then(|| s.path.clone());
    }
    let l = &mut s.layout;
    l.open = true;
    l.screen = Screen::List;
    l.drag = None;
    l.address = None;
    l.hover = None;
    if s.split <= 0.0 {
        let prev_cover = s.left_cover;
        toolbar::sync_cover(s);
        state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    if s.site_pages.is_none() {
        crate::posts::request_pages(s);
    }
    refresh(s);
    tx.focus("layout", false);
}

/// Whether `rubric.md` is the open document (a block of it, opened from Layout).
pub fn in_rubric(s: &State) -> bool {
    !s.uri.is_empty() && crate::posts::site_root(s).is_some_and(|site| s.path == site.join("rubric.md"))
}

/// Whether Layout takes a column at the left over the page (page-only view).
pub fn in_column(s: &State) -> bool {
    s.layout.open && s.split <= 0.0
}

/// Closes Layout: over a block of `rubric.md` the post it opened from is open again; the view it
/// opened from comes back.
pub fn leave(s: &mut State, tx: &mut Tx) {
    if !s.layout.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    let prev_cover = s.left_cover;
    let l = &mut s.layout;
    l.open = false;
    l.screen = Screen::List;
    l.drag = None;
    l.address = None;
    l.hover = None;
    if prev_cover > 0.0 && s.split <= 0.0 {
        toolbar::sync_cover(s);
        state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    if in_rubric(s)
        && let Some(back) = s.layout.return_to.clone()
    {
        state::switch_document(s, back, tx);
    }
    if let Some(split) = s.layout.split_before.take() {
        toolbar::set_panes(s, if split <= 0.0 { toolbar::Panes::Page } else { toolbar::Panes::Write }, tx);
    }
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// Opens or closes Layout.
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if s.layout.open { leave(s, tx) } else { open(s, tx) }
}

/// Back one step: the header's links to the list.
pub fn back(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.layout.open && s.layout.screen == Screen::Links {
        s.layout.screen = Screen::List;
        s.layout.address = None;
        s.layout.drag = None;
        tx.focus("layout", false);
    } else if !s.layout.open {
        open(s, tx);
    }
}

/// A part's checkbox pressed: on writes its block (and its starter), off takes it out.
pub fn toggle_part(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(p) = s.layout.frame.as_ref().and_then(|f| f.part(name)).cloned() else { return };
    set_on(s, name, !p.on);
}

fn set_on(s: &mut State, name: &str, on: bool) {
    if let Some(f) = &mut s.layout.frame {
        // A part standing for another takes its place, and back.
        let family = f.part(name).and_then(|p| p.stands_for.clone()).unwrap_or_else(|| name.to_string());
        if on {
            for p in f.page.iter_mut().chain(&mut f.post) {
                let fam = p.stands_for.clone().unwrap_or_else(|| p.name.clone());
                if fam == family && p.name != name {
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
    change(s, json!({ "part": name, "on": on }));
}

/// A switch's value chosen.
pub fn set_setting(s: &mut State, part: &str, setting: &str, value: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(f) = &mut s.layout.frame else { return };
    let Some(p) = f.part_mut(part) else { return };
    let Some(st) = p.settings.iter_mut().find(|x| x.name == setting) else { return };
    if st.current() == Some(value) {
        return;
    }
    st.value = Some(value.to_string());
    change(s, json!({ "part": part, "settings": { setting: value } }));
}

/// A part's › pressed: the header's links, or the part's block in the writing pane. A part that
/// is off is switched on first, and opens once its block is written.
pub fn open_part(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(p) = s.layout.frame.as_ref().and_then(|f| f.part(name)).cloned() else { return };
    if !p.on {
        set_on(s, name, true);
        s.layout.open_after = Some(name.to_string());
        return;
    }
    if name == "header" || p.stands_for.as_deref() == Some("header") {
        s.layout.screen = Screen::Links;
        s.layout.drag = None;
        s.layout.address = None;
        tx.focus("layout", false);
        return;
    }
    let (Some(line), Some(close)) = (p.line, p.close) else { return };
    if !s.layout.pending.is_empty() || s.layout.edit_req.is_some() {
        return;
    }
    // From page only, the writing comes back for the block, and page only with Layout's close.
    if s.split <= 0.0 {
        s.layout.split_before.get_or_insert(s.split);
        toolbar::set_panes(s, toolbar::Panes::Both, tx);
    }
    let path = s.path.clone();
    if state::open_block(s, &p.name, &p.label, line, close, tx) {
        if !in_rubric_path(s, &path) {
            s.layout.return_to.get_or_insert(path);
        }
        s.layout.open = false;
        let prev_cover = s.left_cover;
        toolbar::sync_cover(s);
        if (s.left_cover - prev_cover).abs() > 0.5 {
            state::begin_cover_slide(s, tx.scale(), false, prev_cover);
        }
        tx.focus("editor", false);
    }
}

fn in_rubric_path(s: &State, path: &std::path::Path) -> bool {
    crate::posts::site_root(s).is_some_and(|site| path == site.join("rubric.md"))
}

/// The header's links written as `links`.
fn set_links(s: &mut State, links: Vec<Link>) {
    let on = s.layout.frame.as_ref().is_some_and(Frame::header_on);
    if let Some(f) = &mut s.layout.frame {
        f.links = links.clone();
    }
    let list: Vec<Value> = links.iter().map(|l| json!({ "label": l.label, "url": l.url })).collect();
    let mut params = json!({ "part": "header", "links": list });
    if !on {
        params["on"] = json!(true);
        if let Some(p) = s.layout.frame.as_mut().and_then(|f| f.part_mut("header")) {
            p.on = true;
        }
    }
    change(s, params);
}

fn links(s: &State) -> Vec<Link> {
    s.layout.frame.as_ref().map(|f| f.links.clone()).unwrap_or_default()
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
        Phase::Down => s.layout.drag = Some(Drag { from: at, to: at }),
        Phase::Move => s.layout.drag = Some(Drag { from: at, to }),
        Phase::Up => {
            s.layout.drag = None;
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
    match s.layout.drag {
        Some(Drag { from, to }) if from < l.len() => {
            let mut out = l;
            let x = out.remove(from);
            out.insert(to.min(out.len()), x);
            out
        }
        _ => l,
    }
}

/// `+ Address`: the form opens with its name field.
pub fn start_address(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.layout.address = Some(Address::default());
    tx.focus(NAME_FIELD, false);
}

/// Save in the form: the address joins the header at its end.
pub fn save_address(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(a) = &s.layout.address else { return };
    let (label, url) = (a.name.text.trim().to_string(), a.url.text.trim().to_string());
    if label.is_empty() || url.is_empty() {
        return;
    }
    s.layout.address = None;
    let mut l = links(s);
    l.push(Link { label: crate::post::sanitize_single_line(&label), url: address_url(&url) });
    set_links(s, l);
    tx.focus("layout", false);
}

pub fn cancel_address(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.layout.address = None;
    tx.focus("layout", false);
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

/// Layout's keys while it is open and no menu is: Esc goes back a screen, then closes; the
/// window's shortcuts work, those that take the window elsewhere closing Layout first.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.layout.open || !s.panels.is_empty() {
        return false;
    }
    if let Some(sc) = toolbar::shortcut(ev) {
        return match sc {
            Shortcut::Layout => {
                leave(s, tx);
                true
            }
            Shortcut::Themes | Shortcut::PostDetails | Shortcut::WritingZoomIn | Shortcut::WritingZoomOut | Shortcut::WritingZoomReset => true,
            Shortcut::BothPanes | Shortcut::WritingOnly | Shortcut::PageOnly | Shortcut::PageZoomIn | Shortcut::PageZoomOut | Shortcut::PageZoomReset
            | Shortcut::TogglePageWidth | Shortcut::OpenInBrowser | Shortcut::Save | Shortcut::Settings => toolbar::key(s, ev, tx),
            Shortcut::CloseWindow | Shortcut::Drawer | Shortcut::NewPost | Shortcut::Sites | Shortcut::ReloadPage | Shortcut::SiteTheme => {
                leave(s, tx);
                toolbar::key(s, ev, tx);
                true
            }
        };
    }
    if ev.key == Key::Escape && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        if s.layout.screen == Screen::Links {
            back(s, tx);
        } else {
            leave(s, tx);
        }
        return true;
    }
    // Nothing of the writing while it is under Layout.
    true
}

// ---------------------------------------------------------------------------
// The view
// ---------------------------------------------------------------------------

/// Layout over the writing pane (or in page-only view's column).
pub fn view(s: &State) -> El {
    let c = s.look.palette;
    let kit = crate::kit(&c);
    let list = match s.layout.screen {
        Screen::List => list_view(s),
        Screen::Links => links_view(s),
    };
    let close = row().key("layout-close").w(28.0).h(28.0).radius(5.0).center()
        .role("button")
        .label("Close")
        .fill(if s.layout.hover.as_deref() == Some("+close") { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            if on {
                s.layout.hover = Some("+close".into());
            } else if s.layout.hover.as_deref() == Some("+close") {
                s.layout.hover = None;
            }
        })
        .on_press_tx(leave)
        .child(icon(&icons::X, icons::PICKER).color(c.ink2));
    let top = row().key("layout-top").w_full().pb(2.0).child(el().grow(1.0)).child(close);
    let viewport = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(list);
    let mut body = col().key("layout").fill(c.pane).pt(8.0).px(8.0)
        .role("group")
        .label("Layout")
        .focusable(true)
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

fn head(name: &str, c: &crate::theme::Palette) -> El {
    row().key(format!("layout-head-{}", name.to_lowercase().replace(' ', "-"))).w_full().h(26.0).pl(12.0).center_y()
        .child(text(name.to_string()).font(fonts::caption(400.0)).color(c.ink2))
}

fn rule(key: &str, c: &crate::theme::Palette) -> El {
    row().key(key.to_string()).w_full().h(13.0).center_y().child(el().grow(1.0).h(1.0).fill(c.line))
}

/// A checkbox: a hairline square, with the check when on.
pub fn checkbox(on: bool, c: &crate::theme::Palette) -> El {
    let mut b = row().w(14.0).h(14.0).radius(3.0).center().border(1.0, if on { c.ink2 } else { c.ink3 });
    if on {
        b = b.child(icon(&icons::CHECK, 10.0).color(c.ink));
    }
    b
}

fn list_view(s: &State) -> El {
    let c = s.look.palette;
    let mut list = col().w_full().pr(4.0).pb(16.0);
    let Some(f) = &s.layout.frame else { return list };
    for (i, (name, parts)) in [("Every page", &f.page), ("Every post", &f.post)].into_iter().enumerate() {
        if i > 0 {
            list = list.child(rule("layout-rule", &c));
        }
        list = list.child(head(name, &c));
        for p in parts {
            list = list.child(part_row(s, p));
            if p.on && let Some((setting, values)) = switch_of(&p.name) {
                list = list.child(switch_view(s, p, setting, values));
            }
            if no_service(p) {
                list = list.child(
                    row().key(format!("layout-warn-{}", p.name)).w_full().pl(42.0).pr(12.0).pb(6.0).gap(6.0)
                        .child(text("No service").font(fonts::caption(400.0)).color(c.fail))
                        .child(text("Comments are not shown.").font(fonts::caption(400.0)).color(c.ink2).wrap().shrink()),
                );
            }
        }
    }
    list
}

fn part_row(s: &State, p: &Part) -> El {
    let c = s.look.palette;
    let name = p.name.clone();
    let hovered = s.layout.hover.as_deref() == Some(p.name.as_str());
    let toggle_name = name.clone();
    let mut r = row().key(format!("layout-row-{}", p.name)).w_full().h(ROW).pl(12.0).pr(6.0).gap(10.0).center_y().radius(5.0)
        .fill(if hovered { c.hover } else { c.pane.alpha(0.0) })
        .on_hover_change({
            let name = name.clone();
            move |s: &mut State, on, tx| {
                tx.color_motion(Spring::NONE);
                if on {
                    s.layout.hover = Some(name.clone());
                } else if s.layout.hover.as_deref() == Some(name.as_str()) {
                    s.layout.hover = None;
                }
            }
        })
        .child(
            row().key(format!("layout-check-{}", p.name)).grow(1.0).min_w(0.0).h_full().gap(10.0).center_y()
                .role("checkbox")
                .label(p.label.clone())
                .checked(p.on)
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_press_tx(move |s: &mut State, tx| toggle_part(s, &toggle_name, tx))
                .child(checkbox(p.on, &c))
                .child(text(p.label.clone()).font(fonts::ui(400.0)).color(c.ink).truncate().shrink()),
        );
    if p.holds_writing {
        let open_name = name.clone();
        let more = row().key(format!("layout-open-{}", p.name)).w(26.0).h(24.0).radius(5.0).center()
            .role("button")
            .label(format!("Open {}", p.label))
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press_tx(move |s: &mut State, tx| open_part(s, &open_name, tx))
            .child(icon(&icons::CHEVRON_RIGHT, icons::PICKER).color(c.ink2));
        r = r.child(more);
    }
    r
}

fn switch_view(s: &State, p: &Part, setting: &'static str, values: [(&'static str, &'static str); 2]) -> El {
    let c = s.look.palette;
    let current = p.setting(setting).and_then(Setting::current).unwrap_or(values[0].0).to_string();
    let mut sw = row().key(format!("layout-switch-{}", p.name)).w_full().h(26.0).padding(2.0).gap(2.0).radius(6.0).fill(c.hover);
    for (value, words) in values {
        let on = current == value;
        let part = p.name.clone();
        sw = sw.child(
            row().key(format!("layout-switch-{}-{value}", p.name)).grow(1.0).h_full().justify_center().center_y().radius(4.0)
                .role("radio")
                .label(words)
                .checked(on)
                .fill(if on { c.pop } else { c.pop.alpha(0.0) })
                .border(1.0, if on { c.line } else { c.line.alpha(0.0) })
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_press_tx(move |s: &mut State, tx| set_setting(s, &part, setting, value, tx))
                .child(text(words).font(fonts::caption(400.0)).color(if on { c.ink } else { c.ink2 })),
        );
    }
    row().w_full().pl(36.0).pr(6.0).pb(4.0).child(sw)
}

fn kind_icon(k: Kind) -> &'static rune::Icon {
    match k {
        Kind::Page => &icons::FILE_TEXT,
        Kind::Tag => &icons::TAG,
        Kind::Address => &icons::LINK,
    }
}

fn small_button(key: String, label: String, glyph: &'static rune::Icon, c: &crate::theme::Palette) -> El {
    row().key(key).w(26.0).h(24.0).radius(5.0).center()
        .role("button")
        .label(label)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .child(icon(glyph, icons::PICKER).color(c.ink2))
}

fn links_view(s: &State) -> El {
    let c = s.look.palette;
    let cands = candidates(s);
    let mut list = col().w_full().pr(4.0).pb(16.0).child(head("In the header", &c));
    for (n, (at, l)) in shown_links(s).into_iter().enumerate() {
        let dragging = s.layout.drag.is_some_and(|d| d.from == at);
        let grip = row().key(format!("layout-grip-{at}")).w(20.0).h(24.0).center()
            .role("button")
            .label(format!("Move {}", l.label))
            .cursor(Cursor::Grab)
            .preserve_focus_on_press(true)
            .on_drag(move |s: &mut State, d, tx| drag_link(s, at, d, tx))
            .child(icon(&icons::GRIP_VERTICAL, icons::PICKER).color(c.ink3));
        let minus = small_button(format!("layout-remove-{at}"), format!("Take out {}", l.label), &icons::MINUS, &c)
            .on_press_tx(move |s: &mut State, tx| remove_link(s, at, tx));
        list = list.child(
            row().key(format!("layout-link-{n}")).w_full().h(ROW).pl(2.0).pr(6.0).gap(6.0).center_y().radius(5.0)
                .fill(if dragging { c.hover } else { c.pane.alpha(0.0) })
                .child(grip)
                .child(icon(kind_icon(kind_of(&cands, &l.url)), icons::PICKER).color(c.ink2))
                .child(text(l.label.clone()).key(format!("layout-link-label-{n}")).font(fonts::ui(400.0)).color(c.ink).truncate().shrink().grow(1.0).min_w(0.0))
                .child(minus),
        );
    }
    let rest = not_in(&cands, &links(s));
    if !rest.is_empty() {
        list = list.child(rule("layout-rule-not-in", &c)).child(head("Not in it", &c));
        for (n, (l, k)) in rest.into_iter().enumerate() {
            let add = l.clone();
            let plus = small_button(format!("layout-add-{n}"), format!("Add {}", l.label), &icons::PLUS, &c)
                .on_press_tx(move |s: &mut State, tx| add_link(s, add.clone(), tx));
            list = list.child(
                row().key(format!("layout-out-{n}")).w_full().h(ROW).pl(28.0).pr(6.0).gap(6.0).center_y()
                    .child(icon(kind_icon(k), icons::PICKER).color(c.ink3))
                    .child(text(l.label.clone()).font(fonts::ui(400.0)).color(c.ink2).truncate().shrink().grow(1.0).min_w(0.0))
                    .child(plus),
            );
        }
    }
    list = list.child(rule("layout-rule-address", &c));
    match &s.layout.address {
        None => {
            list = list.child(
                row().key("layout-address").w_full().h(ROW).pl(12.0).pr(6.0).gap(10.0).center_y().radius(5.0)
                    .role("button")
                    .label("Address")
                    .fill(if s.layout.hover.as_deref() == Some("+address") { c.hover } else { c.pane.alpha(0.0) })
                    .cursor(Cursor::Pointer)
                    .preserve_focus_on_press(true)
                    .on_hover_change(|s: &mut State, on, tx| {
                        tx.color_motion(Spring::NONE);
                        s.layout.hover = on.then(|| "+address".to_string());
                    })
                    .on_press_tx(start_address)
                    .child(icon(&icons::PLUS, icons::PICKER).color(c.ink2))
                    .child(text("Address").font(fonts::ui(400.0)).color(c.ink)),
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
            let a = s.layout.address.get_or_insert_with(Address::default);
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
    let cancel = row().key("layout-address-cancel").h(crate::BUTTON).px(10.0).center_y().radius(6.0)
        .role("button")
        .label("Cancel")
        .border(1.0, c.line)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press_tx(cancel_address)
        .child(text("Cancel").font(fonts::caption(400.0)).color(c.ink));
    let mut save = row().key("layout-address-save").h(crate::BUTTON).px(12.0).center_y().radius(6.0)
        .role("button")
        .label("Save")
        .fill(if can { c.ink } else { c.hover })
        .preserve_focus_on_press(true)
        .child(text("Save").font(fonts::caption(400.0)).color(if can { c.ground } else { c.ink3 }));
    save = if can { save.cursor(Cursor::Pointer).on_press_tx(save_address) } else { save.disabled(true).on_press(|_: &mut State| {}) };
    col().key("layout-address-form").w_full().px(12.0).py(6.0).gap(6.0)
        .child(field_row("Name", NAME_FIELD, &a.name, "Instagram", false, &c))
        .child(field_row("Address", URL_FIELD, &a.url, "instagram.com/name", true, &c))
        .child(row().w_full().gap(8.0).child(el().grow(1.0)).child(cancel).child(save))
}

/// The bar's way back: `‹ Layout`, from the header's links or from a block in the writing pane.
pub fn bar_back(s: &State) -> Option<El> {
    let shown = (s.layout.open && s.layout.screen == Screen::Links) || (!s.layout.open && s.post.block().is_some());
    if !shown {
        return None;
    }
    let c = s.look.palette;
    let b = row().key("layout-back").h(26.0).pl(4.0).pr(8.0).gap(4.0).center_y().radius(6.0)
        .role("button")
        .label("Layout")
        .fill(if s.layout.hover.as_deref() == Some("+back") { c.hover } else { c.bg.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            if on {
                s.layout.hover = Some("+back".into());
            } else if s.layout.hover.as_deref() == Some("+back") {
                s.layout.hover = None;
            }
        })
        .on_press_tx(back)
        .child(icon(&icons::CHEVRON_LEFT, icons::TOOLBAR).color(c.ink2))
        .child(text("Layout").font(fonts::ui(400.0)).color(c.ink));
    Some(b)
}

/// The title the bar shows while Layout is open.
pub fn title(s: &State) -> Option<&'static str> {
    s.layout.open.then(|| match s.layout.screen {
        Screen::List => "Layout",
        Screen::Links => "Header",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(label: &str, url: &str) -> Link {
        Link { label: label.into(), url: url.into() }
    }

    #[test]
    fn a_frame_answer_is_read_into_its_two_groups_and_its_links() {
        let v = json!({
            "uri": "file:///s/rubric.md",
            "page": [
                { "name": "header", "label": "Header", "group": "page", "on": true, "holdsWriting": true, "line": 2, "close": 5,
                  "settings": [{ "name": "sticky", "type": "choice", "values": ["scrolls", "stays"], "default": "scrolls" }] },
                { "name": "breadcrumbs", "label": "Breadcrumbs", "group": "page", "on": false, "holdsWriting": false, "settings": [] },
            ],
            "post": [{ "name": "comments", "label": "Comments", "group": "post", "on": true, "holdsWriting": false,
                       "settings": [{ "name": "service", "type": "text" }], "line": 7 }],
            "links": [{ "label": "Posts", "url": "/posts/" }],
        });
        let f = Frame::parse(&v).unwrap();
        assert_eq!(f.page.len(), 2);
        let h = f.part("header").unwrap();
        assert!(h.on && h.holds_writing);
        assert_eq!((h.line, h.close), (Some(2), Some(5)));
        assert_eq!(h.setting("sticky").and_then(Setting::current), Some("scrolls"));
        assert!(no_service(f.part("comments").unwrap()));
        assert_eq!(f.links, vec![l("Posts", "/posts/")]);
        assert!(f.header_on());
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

//! The site's drawer (Ctrl+O or the toolbar button): lists Home, pages, tags and posts from
//! `rubric/pages` over the left 300 points of the window, sliding in and out in 140 ms. Its top is
//! the site's name (which opens the site's form) and the Sites icon; `+` beside `Pages` makes a
//! new page and `+` beside `Posts` a new post (Ctrl+N); a tag pressed shows only its posts; the
//! foot is the gear, which opens Settings. A page's or post's menu (Rename, Duplicate, Delete…
//! with its confirmation step) and a tag's (Rename) open inside the drawer, and Rename edits in
//! place.

use std::collections::HashMap;

use rune::{Cursor, Curve, Easing, Edge, El, Key, KeyEvent, ScrollSpec, Spring, TextEdit, TextStyle, Transition, Tx, col, el, icon, row, text, text_input};
use serde_json::json;

use crate::panel::{Chord, Item, Panel, Row, Taken};
use crate::tip::{self, Tip};
use crate::state::{self, PageEntry, State};
use crate::{TITLE, fonts};

/// The drawer's width in window points (matches `toolbar::LEFT_COVER`).
pub const WIDTH: f32 = 300.0;

/// Width of a post's menu inside the drawer (`WIDTH - 16`, 8-point inset on each side).
pub const MENU_WIDTH: f32 = WIDTH - 16.0;

/// Slide duration in seconds (140 ms in and 140 ms out).
pub const SLIDE_SECS: f32 = 0.14;

/// Height reserved by the drawer's foot (1-pt hairline + 6-pt top padding + the 30-point gear).
pub const FOOT_HEIGHT: f32 = 37.0;

/// The site's form (name and address) hangs under the drawer's top at this width.
pub const FORM_WIDTH: f32 = WIDTH - 16.0;

/// Panel IDs for a post's menu and its Delete confirmation step inside the drawer.
pub const POST_MENU: &str = "drawer-post-menu";
pub const POST_DELETE: &str = "drawer-post-delete";
pub const TAG_MENU: &str = "drawer-tag-menu";

/// Which post row's menu (or Delete confirmation step) is currently open inside the drawer.
#[derive(Clone, Debug, PartialEq)]
pub struct PostMenu {
    pub uri: String,
    pub title: String,
    pub draft: bool,
    pub row_rect: [f32; 4],
}

/// Where the drawer's keyboard focus is: a row (`Drawer::selected`), the site's form button at
/// the top (Up from the first row), or the palette, Parts and the gear at the foot (Tab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum At {
    #[default]
    Row,
    Header,
    Palette,
    Parts,
    Gear,
}

/// State owned by the drawer across frames.
#[derive(Clone, Debug)]
pub struct Drawer {
    pub open: bool,
    /// Index of the row with keyboard focus in `rows(s)`.
    pub selected: usize,
    /// URI of the selected row when the user moved with keys, to hold across a fresh `rubric/pages`.
    pub selected_uri: Option<String>,
    /// Index of the row under the pointer, if any.
    pub hovered: Option<usize>,
    /// Index of the row whose `···` button is hovered, if any.
    pub more_hover: Option<usize>,
    /// Whether the pointer is hovering over `+` beside `Posts`.
    pub new_hover: bool,
    /// Whether the pointer is hovering over `+` beside `Pages`.
    pub new_page_hover: bool,
    /// The tag pressed (its slug): Posts shows only its posts.
    pub tag: Option<String>,
    /// Whether the Tags group shows its tags (closed until its heading is pressed).
    pub tags_open: bool,
    /// Whether the pointer is hovering over the Tags heading.
    pub tags_hover: bool,
    /// Whether the pointer is hovering over the site's form button at the top.
    pub site_hover: bool,
    /// Whether the pointer is hovering over the Sites icon at the top.
    pub sites_hover: bool,
    /// Whether the pointer is hovering over the gear in the drawer's foot.
    pub foot_hover: bool,
    /// Whether the pointer is hovering over the palette (the site's theme) in the drawer's foot.
    pub palette_hover: bool,
    pub parts_hover: bool,
    /// Where the keyboard focus is: a row, the site's form button or the gear.
    pub at: At,
    /// The drawer's top row, as laid out (window points), for hanging the site's form.
    pub header_rect: [f32; 4],
    /// Whether the user has moved the keyboard focus since the drawer opened.
    pub moved: bool,
    /// Laid-out window rectangles of drawer rows, keyed by URI, for anchoring a post's menu.
    pub row_rects: HashMap<String, [f32; 4]>,
    /// The post whose menu or Delete step is open inside the drawer, if any.
    pub menu: Option<PostMenu>,
    /// URI of the post currently being renamed in place, if any.
    pub renaming_uri: Option<String>,
    /// Single-line editor for in-place Rename (always present so `on_edit` never panics).
    pub rename_edit: TextEdit,
    /// Closed and still sliding out over the writing, until this time on the frame clock: it
    /// stays drawn, whole and inert, so it leaves by moving and never fades.
    pub leaving: Option<f64>,
}

impl Default for Drawer {
    fn default() -> Self {
        Drawer {
            open: false,
            selected: 0,
            selected_uri: None,
            hovered: None,
            more_hover: None,
            new_hover: false,
            new_page_hover: false,
            tag: None,
            tags_open: false,
            tags_hover: false,
            site_hover: false,
            sites_hover: false,
            foot_hover: false,
            palette_hover: false,
            parts_hover: false,
            at: At::Row,
            header_rect: [0.0; 4],
            moved: false,
            row_rects: HashMap::new(),
            menu: None,
            renaming_uri: None,
            rename_edit: TextEdit::new(""),
            leaving: None,
        }
    }
}

/// Whether `id` is a panel owned by the drawer (post menu or Delete confirmation step).
pub fn owns_panel(id: &str) -> bool {
    id == POST_MENU || id == POST_DELETE || id == TAG_MENU
}

/// Whether a post menu or its Delete confirmation step is currently open inside the drawer.
pub fn menu_open(s: &State) -> bool {
    s.drawer.open && s.panels.first().is_some_and(|p| owns_panel(&p.id))
}

/// The key of the element that draws selectable row `i`.
pub fn row_key(i: usize) -> String {
    format!("drawer-row-{i}")
}

/// Rubric's row: at the top of the drawer, it opens the site's layout (`rubric.md`).
pub static RUBRIC_ROW: std::sync::LazyLock<PageEntry> = std::sync::LazyLock::new(|| PageEntry {
    uri: "rubric:".into(),
    kind: "rubric".into(),
    title: "Layout".into(),
    date: None,
    draft: false,
    tags: Vec::new(),
    url: None,
});

/// Selectable rows in display order (Layout, Home, pages, tags while their group is open, then
/// posts, only the pressed tag's when one is), preserving the server's order within each section.
pub fn rows(s: &State) -> Vec<&PageEntry> {
    let Some(site) = &s.site_pages else { return Vec::new() };
    let home = site.pages.iter().filter(|p| p.kind == "home");
    let pages = site.pages.iter().filter(|p| p.kind == "page");
    let tag = s.drawer.tag.as_deref();
    let posts = site.pages.iter().filter(move |p| p.kind == "post" && tag.is_none_or(|t| crate::tags::carries(p, t)));
    let tags = site.tags.iter().filter(|_| s.drawer.tags_open);
    std::iter::once(&*RUBRIC_ROW).chain(home).chain(pages).chain(tags).chain(posts).collect()
}

/// Opens or closes the Tags group; closing it lets go of the pressed tag.
pub fn toggle_tags(s: &mut State) {
    s.drawer.renaming_uri = None;
    if menu_open(s) {
        crate::look::close_panels(s);
    }
    s.drawer.tags_open = !s.drawer.tags_open;
    if !s.drawer.tags_open {
        s.drawer.tag = None;
    }
    s.drawer.hovered = None;
    s.drawer.more_hover = None;
    sync_selection(s);
}

/// Index in `rows(s)` of the currently open document, or 0 if not listed.
pub fn open_index(s: &State) -> usize {
    if s.uri.is_empty() {
        return 0;
    }
    if crate::rubric::is_doc(s) {
        return rows(s).iter().position(|e| e.kind == "rubric").unwrap_or(0);
    }
    let open_uri = state::unescaped(&s.uri);
    rows(s).iter().position(|e| state::unescaped(&e.uri) == open_uri).unwrap_or(0)
}

/// Keeps `s.drawer.selected` valid after `rubric/pages` updates `s.site_pages`.
pub fn sync_selection(s: &mut State) {
    // A pressed tag no post carries any more lets go.
    if let Some(t) = &s.drawer.tag
        && !s.site_pages.as_ref().is_some_and(|sp| sp.tags.iter().any(|e| e.tag_slug() == Some(t.as_str())))
    {
        s.drawer.tag = None;
    }
    let uris: Vec<String> = rows(s).into_iter().map(|e| e.uri.clone()).collect();
    if uris.is_empty() {
        s.drawer.selected = 0;
        s.drawer.selected_uri = None;
        s.drawer.hovered = None;
        s.drawer.more_hover = None;
        return;
    }
    if !s.drawer.moved {
        let idx = open_index(s);
        s.drawer.selected = idx;
        s.drawer.selected_uri = uris.get(idx).cloned();
    } else if let Some(uri) = &s.drawer.selected_uri {
        let target = state::unescaped(uri);
        if let Some(idx) = uris.iter().position(|u| state::unescaped(u) == target) {
            s.drawer.selected = idx;
        } else {
            s.drawer.selected = s.drawer.selected.min(uris.len() - 1);
            s.drawer.selected_uri = Some(uris[s.drawer.selected].clone());
        }
    } else {
        s.drawer.selected = s.drawer.selected.min(uris.len() - 1);
        s.drawer.selected_uri = Some(uris[s.drawer.selected].clone());
    }
    if s.drawer.hovered.is_some_and(|h| h >= uris.len()) {
        s.drawer.hovered = None;
    }
    if s.drawer.more_hover.is_some_and(|h| h >= uris.len()) {
        s.drawer.more_hover = None;
    }
}

/// Opens the drawer: closes panels, asks `rubric/pages`, places keyboard focus on the open row,
/// yields 300 points from the page if needed (sliding the page over 140 ms), and blurs the
/// writing field.
pub fn open(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    crate::site_theme::leave(s, tx);
    crate::parts::leave(s, tx);
    let prev_cover = s.left_cover;
    s.view_slide.set(None);
    crate::look::close_panels(s);
    s.drawer.open = true;
    s.drawer.leaving = None;
    s.drawer.hovered = None;
    s.drawer.more_hover = None;
    s.drawer.new_hover = false;
    s.drawer.tags_hover = false;
    s.drawer.site_hover = false;
    s.drawer.sites_hover = false;
    s.drawer.foot_hover = false;
    s.drawer.palette_hover = false;
    s.drawer.parts_hover = false;
    s.drawer.at = At::Row;
    s.drawer.menu = None;
    s.drawer.renaming_uri = None;
    s.drawer.moved = false;
    crate::settings::close_site_settings(s);
    state::sync_from_disk(s, Some(tx));
    sync_selection(s);
    crate::toolbar::sync_cover(s);
    state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    tx.blur();
    if let Some(c) = &s.client {
        let id = c.request("rubric/pages", json!({}));
        s.pages_req = Some(id);
    }
    if !rows(s).is_empty() {
        tx.scroll_into_view_in("drawer-scroll", row_key(s.drawer.selected));
    }
}

/// Closes the drawer without forcing focus onto `"editor"` (used when New post focuses
/// `"post-title"` or Duplicate sets its own focus).
pub fn close_no_focus(s: &mut State, tx: &mut Tx) {
    if !s.drawer.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    let prev_cover = s.left_cover;
    s.view_slide.set(None);
    if menu_open(s) {
        crate::look::close_panels(s);
    }
    s.drawer.open = false;
    s.drawer.hovered = None;
    s.drawer.more_hover = None;
    s.drawer.new_hover = false;
    s.drawer.tags_hover = false;
    s.drawer.site_hover = false;
    s.drawer.sites_hover = false;
    s.drawer.foot_hover = false;
    s.drawer.palette_hover = false;
    s.drawer.at = At::Row;
    s.drawer.menu = None;
    s.drawer.renaming_uri = None;
    crate::settings::close_site_settings(s);
    crate::toolbar::sync_cover(s);
    state::begin_cover_slide(s, tx.scale(), true, prev_cover);
    leave(s, tx);
}

/// The drawer just closed: unless the page holds it while sliding back over it, it slides out
/// over the writing for `SLIDE_SECS`, drawn whole, then goes (`left`).
pub(crate) fn leave(s: &mut State, tx: &mut Tx) {
    let held = s.view_slide.get().is_some_and(|v| v.hold_drawer);
    if held || s.split <= 0.0 {
        s.drawer.leaving = None;
        return;
    }
    s.drawer.leaving = Some(tx.clock() + f64::from(SLIDE_SECS));
    tx.wake_after(std::time::Duration::from_secs_f32(SLIDE_SECS));
}

/// The drawer's slide out has ended by `clock`: it goes. Answers whether it went.
pub fn left(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    match s.drawer.leaving {
        Some(until) if clock >= until => {
            s.drawer.leaving = None;
            true
        }
        Some(until) => {
            tx.wake_after(std::time::Duration::from_secs_f64(until - clock));
            false
        }
        None => false,
    }
}

/// Closes the drawer and returns keys to the writing when the writing pane is shown.
pub fn close(s: &mut State, tx: &mut Tx) {
    if !s.drawer.open {
        return;
    }
    close_no_focus(s, tx);
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// Toggles the drawer open or closed (Ctrl+O or the toolbar button).
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if s.drawer.open {
        close(s, tx);
    } else {
        open(s, tx);
    }
}

/// Opens the row at `index` in `rows(s)` and closes the drawer.
pub fn open_row(s: &mut State, index: usize, tx: &mut Tx) {
    s.drawer.renaming_uri = None;
    if menu_open(s) {
        crate::look::close_panels(s);
    }
    // A tag is pressed, or let go: the drawer stays.
    if let Some(slug) = rows(s).get(index).and_then(|e| e.tag_slug()).map(str::to_string) {
        s.drawer.tag = if s.drawer.tag.as_deref() == Some(slug.as_str()) { None } else { Some(slug) };
        s.drawer.at = At::Row;
        s.drawer.selected = index;
        s.drawer.moved = true;
        sync_selection(s);
        return;
    }
    if rows(s).get(index).is_some_and(|e| e.kind == "rubric") {
        close_no_focus(s, tx);
        crate::rubric::open(s, tx);
        return;
    }
    let uri = rows(s).get(index).map(|e| e.uri.clone());
    let Some(uri) = uri else {
        close(s, tx);
        return;
    };
    let Some(path) = state::uri_path(&uri) else {
        close(s, tx);
        return;
    };
    open_path(s, path, tx);
}

/// Opens the document at `path` in the writing, as a drawer row does (saving the open one
/// first), keeps the drawer's selection on it and closes the drawer. The open document's own
/// row brings its page back to the preview when the writer browsed away from it there.
/// Returns false when the open document cannot be left.
pub fn open_path(s: &mut State, path: std::path::PathBuf, tx: &mut Tx) -> bool {
    let same = !s.waiting_for_page && !s.uri.is_empty() && state::unescaped(&state::file_uri(&path)) == state::unescaped(&s.uri);
    s.switched.set(Some(std::time::Instant::now()));
    let switched = state::switch_document(s, path, tx);
    if !switched || same {
        s.switched.set(None);
    }
    if switched && same {
        state::page_to_open(s);
    }
    sync_selection(s);
    if s.drawer.open {
        close(s, tx);
    }
    switched
}

/// The platform delete key matching `part.rs`: `Backspace` (⌘⌫) on macOS, `Delete` (Ctrl+Delete) elsewhere.
fn delete_key() -> Key {
    if cfg!(target_os = "macos") { Key::Backspace } else { Key::Delete }
}

/// Whether `ev` is `Ctrl+Delete` (or `Ctrl+Backspace` on macOS/Linux).
fn is_delete_chord(ev: &KeyEvent) -> bool {
    ev.mods.cmd && !ev.mods.alt && !ev.mods.shift && matches!(ev.key, Key::Delete | Key::Backspace)
}

/// Whether `ev` is `Ctrl+D`.
fn is_duplicate_chord(ev: &KeyEvent) -> bool {
    Chord::cmd(Key::Command('d')).matches(ev)
}

/// Builds a post's menu panel (Rename, Duplicate, Delete…); a post that opens raw has no Duplicate.
pub fn post_menu_panel(raw: bool) -> Panel {
    let mut rows = vec![Row::Item(Item::new("rename", "Rename"))];
    if !raw {
        rows.push(Row::Item(Item::new("duplicate", "Duplicate").key(Key::Command('d'))));
    }
    rows.push(Row::Sep);
    rows.push(Row::Item(Item::new("delete", "Delete…").key(delete_key()).danger()));
    Panel::new(POST_MENU, "Post", MENU_WIDTH, rows)
}

/// Builds a tag's menu panel (Rename).
pub fn tag_menu_panel() -> Panel {
    Panel::new(TAG_MENU, "Tag", MENU_WIDTH, vec![Row::Item(Item::new("rename", "Rename"))])
}

/// Whether a row of this kind has a menu: a page, a post or a tag; Home has none.
fn has_menu(kind: &str) -> bool {
    matches!(kind, "page" | "post" | "tag")
}

/// Builds the Delete confirmation step panel (Keep first with Esc, Delete in the failed color).
pub fn delete_confirm_panel(draft: bool) -> Panel {
    let title = if draft { "Draft, never published" } else { "Published" };
    let mut p = Panel::new(POST_DELETE, "Delete", MENU_WIDTH, vec![
        Row::Title(title.into()),
        Row::Item(Item::new("keep", "Keep").key_chord(Chord::bare(Key::Escape))),
        Row::Sep,
        Row::Item(Item::new("confirm-delete", "Delete").danger()),
    ]);
    p.focus("keep");
    p
}

/// Places a post's menu (width `MENU_WIDTH`, inset 8 points from the drawer's edges) inside the
/// drawer directly under `row_rect`, or flipping upward above `row_rect` when placing it below
/// would cross the drawer's bottom. Guarantees the rectangle stays inside `[0, WIDTH]` ×
/// `[TITLE, TITLE + drawer_h]`.
pub fn menu_rect(row_rect: [f32; 4], drawer_h: f32, menu_h: f32) -> [f32; 4] {
    let x = 8.0;
    let w = MENU_WIDTH;
    let top = TITLE + 4.0;
    let bottom = (TITLE + drawer_h - FOOT_HEIGHT - 12.0).max(top);
    let h = menu_h.min((bottom - top).max(0.0));
    let below = row_rect[1] + row_rect[3] + 2.0;
    let y = if below + h <= bottom {
        below.max(top)
    } else {
        let above = row_rect[1] - 2.0 - h;
        above.clamp(top, (bottom - h).max(top))
    };
    [x, y, w, h]
}

/// The currently open post menu's rectangle inside the drawer.
pub fn current_menu_rect(s: &State) -> [f32; 4] {
    let drawer_h = (s.height - TITLE).max(0.0);
    let menu_h = s.panels.first().map_or(0.0, Panel::height);
    let row_rect = s.drawer.menu.as_ref().map_or([8.0, TITLE + 120.0, MENU_WIDTH, 46.0], |m| {
        s.drawer.row_rects.get(&m.uri).copied().unwrap_or(m.row_rect)
    });
    menu_rect(row_rect, drawer_h, menu_h)
}

/// Opens the menu for `rows(s)[idx]`: a page's or a post's, or a tag's (Home has none).
pub fn open_post_menu(s: &mut State, idx: usize, tx: &mut Tx) {
    let Some(entry) = rows(s).get(idx).map(|e| (*e).clone()) else { return };
    if !has_menu(&entry.kind) {
        return;
    }
    tx.color_motion(Spring::NONE);
    s.drawer.renaming_uri = None;
    s.drawer.selected = idx;
    s.drawer.selected_uri = Some(entry.uri.clone());
    s.drawer.moved = true;
    let fallback_y = TITLE + 92.0 + (idx as f32) * 46.0;
    let row_rect = s.drawer.row_rects.get(&entry.uri).copied().unwrap_or([8.0, fallback_y, MENU_WIDTH, 46.0]);
    s.drawer.menu = Some(PostMenu {
        uri: entry.uri.clone(),
        title: entry.title.clone(),
        draft: entry.draft,
        row_rect,
    });
    if entry.kind == "tag" {
        s.panels = vec![tag_menu_panel()];
        tx.blur();
        return;
    }
    let is_open = !s.waiting_for_page && state::unescaped(&entry.uri) == state::unescaped(&s.uri);
    let raw = if is_open { !s.post.is_managed() } else { state::uri_path(&entry.uri).is_some_and(|p| crate::posts::opens_raw(&p)) };
    s.panels = vec![post_menu_panel(raw)];
    tx.blur();
}

/// Opens the Delete confirmation step directly for `rows(s)[idx]` (e.g. from `Ctrl+Delete` while
/// navigating the drawer).
pub fn open_delete_for_row(s: &mut State, idx: usize, tx: &mut Tx) {
    let Some(entry) = rows(s).get(idx).map(|e| (*e).clone()) else { return };
    if entry.kind != "post" && entry.kind != "page" {
        return;
    }
    tx.color_motion(Spring::NONE);
    s.drawer.renaming_uri = None;
    let fallback_y = TITLE + 92.0 + (idx as f32) * 46.0;
    let row_rect = s.drawer.row_rects.get(&entry.uri).copied().unwrap_or([8.0, fallback_y, MENU_WIDTH, 46.0]);
    let draft = entry.draft;
    s.drawer.menu = Some(PostMenu {
        uri: entry.uri.clone(),
        title: entry.title.clone(),
        draft,
        row_rect,
    });
    s.panels = vec![delete_confirm_panel(draft)];
    tx.blur();
}

/// Closes an open post menu or Delete step while leaving the drawer open.
pub fn close_menu(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if menu_open(s) {
        s.panels.clear();
    }
    s.drawer.menu = None;
    s.drawer.more_hover = None;
}

/// Begins in-place Rename for `uri` in the drawer.
pub fn start_rename(s: &mut State, uri: String, tx: &mut Tx) {
    close_menu(s, tx);
    let tag = rows(s).iter().find(|e| e.kind == "tag" && e.uri == uri).map(|e| e.title.clone());
    let initial = if let Some(name) = tag {
        name
    } else if !s.waiting_for_page && !s.uri.is_empty() && state::unescaped(&uri) == state::unescaped(&s.uri) {
        s.post.details().map(|d| d.title.clone()).unwrap_or_default()
    } else if let Some(path) = state::uri_path(&uri)
        && let Ok(raw) = std::fs::read_to_string(&path)
    {
        let (post, _) = crate::post::split(&raw);
        post.details().map(|d| d.title.clone()).unwrap_or_default()
    } else {
        rows(s).iter()
            .find(|e| state::unescaped(&e.uri) == state::unescaped(&uri))
            .map(|e| if e.title == "Untitled" { String::new() } else { e.title.clone() })
            .unwrap_or_default()
    };
    let mut edit = TextEdit::new(initial);
    let len = edit.text.len();
    edit.set_selection(0, len);
    s.drawer.rename_edit = edit;
    s.drawer.renaming_uri = Some(uri);
    tx.focus("drawer-rename", false);
}

/// Commits the in-place Rename edit, rewriting only the post's `title` line.
pub fn commit_rename(s: &mut State, tx: &mut Tx) {
    let Some(uri) = s.drawer.renaming_uri.take() else { return };
    let new_title = crate::post::sanitize_single_line(&s.drawer.rename_edit.text);
    tx.blur();
    if let Some(slug) = uri.strip_prefix("tag:") {
        crate::tags::rename(s, slug, &new_title, tx);
    } else if let Some(path) = state::uri_path(&uri) {
        crate::posts::rename_post(s, path, &new_title, tx);
    }
}

/// Cancels an active in-place Rename without changing the post.
pub fn cancel_rename(s: &mut State, tx: &mut Tx) {
    if s.drawer.renaming_uri.take().is_some() {
        tx.blur();
    }
}

/// Key handler for the in-place Rename text input inside the drawer.
pub fn rename_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if let Some(sc) = crate::toolbar::shortcut(ev) {
        use crate::toolbar::Shortcut;
        return match sc {
            Shortcut::Drawer => {
                cancel_rename(s, tx);
                close(s, tx);
                true
            }
            Shortcut::CloseWindow => crate::toolbar::key(s, ev, tx),
            _ => true,
        };
    }
    if ev.key == Key::Tab {
        return true;
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        match ev.key {
            Key::Enter => {
                commit_rename(s, tx);
                return true;
            }
            Key::Escape => {
                cancel_rename(s, tx);
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Handles actions from `POST_MENU` and `POST_DELETE` panels.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    let Some(menu) = s.drawer.menu.clone() else {
        close_menu(s, tx);
        return;
    };
    match (id, taken) {
        (POST_MENU, Taken::Chose(row)) => match row.as_str() {
            "rename" => {
                start_rename(s, menu.uri, tx);
            }
            "duplicate" => {
                close_menu(s, tx);
                if let Some(path) = state::uri_path(&menu.uri) {
                    crate::posts::duplicate_post(s, path, tx);
                }
            }
            "delete" => {
                s.panels = vec![delete_confirm_panel(menu.draft)];
            }
            _ => close_menu(s, tx),
        },
        (TAG_MENU, Taken::Chose(row)) if row == "rename" => {
            start_rename(s, menu.uri, tx);
        }
        (POST_DELETE, Taken::Chose(row)) => match row.as_str() {
            "confirm-delete" => {
                close_menu(s, tx);
                if let Some(path) = state::uri_path(&menu.uri) {
                    crate::posts::delete_post(s, path, tx);
                }
            }
            _ => close_menu(s, tx),
        },
        (_, Taken::Closed | Taken::Passed) => close_menu(s, tx),
        _ => {}
    }
}

/// Handles every key while the drawer is open: Ctrl+O and Esc close it (or close an open post
/// menu first), Up and Down move, Return opens the selected row, Ctrl+N makes a new post, Ctrl+D
/// duplicates the selected post, Ctrl+Delete opens Delete… for it, window shortcuts still work,
/// and all other keys are consumed so typing does nothing while the drawer is open.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.drawer.open {
        return false;
    }
    tx.color_motion(Spring::NONE);
    if s.drawer.renaming_uri.is_some() {
        return rename_key(s, ev, tx);
    }
    if menu_open(s) {
        if ev.key == Key::Escape && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
            close_menu(s, tx);
            return true;
        }
        if s.panels.first().is_some_and(|p| p.id == POST_MENU) && is_delete_chord(ev) {
            act(s, POST_MENU, Taken::Chose("delete".into()), tx);
            return true;
        }
        let _ = crate::look::key(s, ev, tx);
        if s.panels.is_empty() {
            s.drawer.menu = None;
        }
        return true;
    }
    if let Some(sc) = crate::toolbar::shortcut(ev) {
        use crate::toolbar::Shortcut;
        return match sc {
            Shortcut::Drawer => {
                close(s, tx);
                true
            }
            Shortcut::NewPost => {
                crate::posts::new_post(s, tx);
                true
            }
            Shortcut::Sites => {
                crate::sites::open(s, tx);
                true
            }
            Shortcut::CloseWindow
            | Shortcut::BothPanes
            | Shortcut::WritingOnly
            | Shortcut::PageOnly
            | Shortcut::WritingZoomOut
            | Shortcut::WritingZoomIn
            | Shortcut::WritingZoomReset
            | Shortcut::PageZoomOut
            | Shortcut::PageZoomIn
            | Shortcut::PageZoomReset
            | Shortcut::TogglePageWidth
            | Shortcut::OpenInBrowser
            | Shortcut::Save
            | Shortcut::Settings => crate::toolbar::key(s, ev, tx),
            Shortcut::ReloadPage if s.page_life.stopped => crate::toolbar::key(s, ev, tx),
            Shortcut::SiteTheme => {
                crate::site_theme::open(s, tx);
                true
            }
            Shortcut::Rubric => {
                close_no_focus(s, tx);
                crate::rubric::toggle(s, tx);
                true
            }
            Shortcut::Themes | Shortcut::ReloadPage | Shortcut::PostDetails => true,
        };
    }
    if is_duplicate_chord(ev) {
        if let Some(entry) = rows(s).get(s.drawer.selected).map(|e| (*e).clone())
            && (entry.kind == "post" || entry.kind == "page")
            && let Some(path) = state::uri_path(&entry.uri)
        {
            crate::posts::duplicate_post(s, path, tx);
        }
        return true;
    }
    if is_delete_chord(ev) {
        let idx = s.drawer.selected;
        open_delete_for_row(s, idx, tx);
        return true;
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return true;
    }
    let len = rows(s).len();
    match (ev.key.clone(), s.drawer.at) {
        (Key::Escape, _) => {
            close(s, tx);
        }
        // Tab goes along the foot as it is drawn (Theme, Parts, Settings), then back to the rows.
        (Key::Tab, At::Gear) => {
            s.drawer.at = At::Row;
            s.drawer.moved = true;
        }
        (Key::Tab, At::Palette) | (Key::Right, At::Palette) => {
            s.drawer.at = At::Parts;
            s.drawer.moved = true;
        }
        (Key::Tab, At::Parts) | (Key::Right, At::Parts) => {
            s.drawer.at = At::Gear;
            s.drawer.moved = true;
        }
        (Key::Left, At::Gear) => {
            s.drawer.at = At::Parts;
            s.drawer.moved = true;
        }
        (Key::Tab, _) | (Key::Left, At::Parts) => {
            s.drawer.at = At::Palette;
            s.drawer.moved = true;
        }
        (Key::Up, At::Row) if s.drawer.selected == 0 || len == 0 => {
            s.drawer.at = At::Header;
            s.drawer.moved = true;
        }
        (Key::Up, At::Gear | At::Palette | At::Parts) if len > 0 => {
            s.drawer.at = At::Row;
            s.drawer.moved = true;
            s.drawer.selected = len - 1;
            s.drawer.selected_uri = Some(rows(s)[len - 1].uri.clone());
            tx.scroll_into_view_in("drawer-scroll", row_key(len - 1));
        }
        (Key::Up, At::Row) => {
            let next = s.drawer.selected - 1;
            select(s, next, tx);
        }
        (Key::Down, At::Header) => {
            s.drawer.at = At::Row;
            s.drawer.moved = true;
            if len > 0 {
                select(s, 0, tx);
            }
        }
        (Key::Down, At::Row) if len > 0 => {
            let next = (s.drawer.selected + 1).min(len - 1);
            select(s, next, tx);
        }
        (Key::Enter, At::Header) => {
            crate::settings::open_site_settings(s, tx);
        }
        (Key::Enter, At::Palette) => {
            crate::site_theme::open(s, tx);
        }
        (Key::Enter, At::Parts) => {
            crate::parts::toggle(s, tx);
        }
        (Key::Enter, At::Gear) => {
            crate::state::open_settings(s);
        }
        (Key::Enter, At::Row) => {
            let idx = s.drawer.selected;
            open_row(s, idx, tx);
        }
        _ => {}
    }
    true
}

/// Moves the keyboard focus to row `idx` and scrolls it into view.
fn select(s: &mut State, idx: usize, tx: &mut Tx) {
    let Some(uri) = rows(s).get(idx).map(|e| e.uri.clone()) else { return };
    s.drawer.at = At::Row;
    s.drawer.selected = idx;
    s.drawer.selected_uri = Some(uri);
    s.drawer.moved = true;
    tx.scroll_into_view_in("drawer-scroll", row_key(idx));
}

/// The current Gregorian year in UTC (exact civil-from-days conversion, zero dependencies).
pub fn current_year() -> i32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    year_from_unix_days(secs.div_euclid(86_400))
}

/// Howard Hinnant's exact civil-from-days year calculation.
pub fn year_from_unix_days(days: i64) -> i32 {
    crate::posts::date_from_unix_days(days).0
}

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

/// Formats `YYYY-MM-DD` as `12 June`, adding the year when it is not `this_year`.
pub fn format_date(iso: &str, this_year: i32) -> Option<String> {
    let mut parts = iso.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: usize = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let name = MONTHS[month - 1];
    if year == this_year {
        Some(format!("{day} {name}"))
    } else {
        Some(format!("{day} {name} {year}"))
    }
}

/// A post row's second line: formatted date, with ` · Draft` when `draft` is true.
pub fn post_sub(entry: &PageEntry, this_year: i32) -> Option<String> {
    if entry.kind != "post" {
        return None;
    }
    let date = entry.date.as_deref().and_then(|d| format_date(d, this_year));
    match (date, entry.draft) {
        (Some(d), true) => Some(format!("{d} · Draft")),
        (Some(d), false) => Some(d),
        (None, true) => Some("Draft".into()),
        (None, false) => None,
    }
}

/// The row label shown in the drawer: `Home` for `kind == "home"`, else the server's title.
pub fn row_label(entry: &PageEntry) -> &str {
    if entry.kind == "home" { "Home" } else { &entry.title }
}

/// The drawer overlay (a click-outside scrim below the toolbar, and the 300-point sliding drawer).
/// In page-only view the drawer sits in its final place under the sliding web view (and stays
/// mounted until the page finishes sliding back over it on close).
pub fn view(s: &State) -> Vec<El> {
    let held = !s.drawer.open && s.view_slide.get().is_some_and(|v| v.hold_drawer);
    let leaving = !s.drawer.open && !held && s.drawer.leaving.is_some();
    if !s.drawer.open && !held && !leaving {
        return Vec::new();
    }
    let under_page = s.split <= 0.0 || held;
    let p = s.look.palette;
    let kit = crate::kit(&p);
    let h = (s.height - TITLE).max(0.0);
    let this_year = current_year();
    let open_uri = (!s.uri.is_empty()).then(|| state::unescaped(&s.uri));

    let site_name = s.site_pages.as_ref().map(|sp| sp.site.as_str()).unwrap_or("");
    let header_on = s.drawer.at == At::Header && s.drawer.moved;
    // The site's name at the left, words only; at the right the sliders, which open the site's
    // form, a gap, and Sites.
    let name = row().key("drawer-site-name").grow(1.0).min_w(0.0).h(32.0).px(2.0).center_y()
        .child(text(site_name.to_string()).font(TextStyle::new(14.0, 400.0)).color(p.ink).truncate().shrink());
    let form_btn = crate::chrome::icon_button("drawer-site", "Site settings", &crate::icons::SETTINGS_2, s.drawer.site_hover || s.site_settings.open || header_on, &p)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.drawer.site_hover = on;
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| {
            if s.site_settings.open {
                crate::settings::close_site_settings(s);
            } else {
                crate::settings::open_site_settings(s, tx);
            }
        });
    let form_btn = tip::with::<State>(form_btn, "drawer-site", Tip::new("Site settings").side(rune::Side::Left));
    let sites_btn = crate::chrome::icon_button("drawer-sites", "Sites", &crate::icons::LIBRARY, s.drawer.sites_hover, &p)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.drawer.sites_hover = on;
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| crate::sites::open(s, tx));
    let sites_btn = tip::with::<State>(sites_btn, "drawer-sites", Tip::new("Sites").side(rune::Side::Left));
    let header = row().key("drawer-top").w_full().h(crate::chrome::BAR).gap(4.0).center_y()
        .on_layout_tx(|s: &mut State, rect, tx| {
            s.drawer.header_rect = rect;
            if !s.site_settings.open {
                tx.live_only();
            }
        })
        .child(name)
        .child(form_btn)
        .child(sites_btn);

    let mut list = col().w_full();
    if s.site_pages.is_some() {
        let all = rows(s);
        let of = |kind: &str| all.iter().enumerate().filter(|(_, e)| e.kind == kind).map(|(i, e)| (i, *e)).collect::<Vec<_>>();
        let (home, pages, tags, posts) = (of("home"), of("page"), of("tag"), of("post"));

        for (idx, entry) in of("rubric") {
            list = list.child(row_el(s, entry, idx, open_uri.as_deref(), None, &p));
        }
        list = list.child(section_rule(&p));
        for (idx, entry) in home {
            list = list.child(row_el(s, entry, idx, open_uri.as_deref(), None, &p));
        }
        list = list.child(section_rule(&p));
        list = list.child(add_head(s, "Pages", true, &p));
        for (idx, entry) in pages {
            list = list.child(row_el(s, entry, idx, open_uri.as_deref(), None, &p));
        }
        if s.site_pages.as_ref().is_some_and(|sp| !sp.tags.is_empty()) {
            list = list.child(section_rule(&p));
            list = list.child(tags_head(s, &p));
            for (idx, entry) in tags {
                list = list.child(row_el(s, entry, idx, open_uri.as_deref(), None, &p));
            }
        }
        list = list.child(section_rule(&p));
        list = list.child(add_head(s, "Posts", false, &p));
        if posts.is_empty() {
            list = list.child(
                row().key("drawer-no-posts").w_full().py(7.0).px(10.0)
                    .child(text("No posts").font(fonts::ui(400.0)).color(p.ink3)),
            );
        } else {
            for (idx, entry) in posts {
                let sub = post_sub(entry, this_year);
                list = list.child(row_el(s, entry, idx, open_uri.as_deref(), sub, &p));
            }
        }
    }

    let viewport = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(list);
    let scrolled = crate::scroll_bar(&kit, "drawer-scroll", viewport).w_full().grow(1.0).min_h(0.0);

    // The foot: a hairline, the palette at the left, which opens the site's theme, Parts beside
    // it, and the gear at the right, which opens Settings.
    let palette_on = s.drawer.at == At::Palette;
    let palette = crate::chrome::icon_button("drawer-theme", "Theme", &crate::icons::PALETTE, s.drawer.palette_hover || palette_on, &p)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.drawer.palette_hover = on;
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| crate::site_theme::open(s, tx));
    let palette = tip::with::<State>(palette, "drawer-theme", Tip::new("Theme").side(rune::Side::Right));
    let parts_on = s.drawer.at == At::Parts;
    let parts = crate::chrome::icon_button("drawer-parts", "Parts", &crate::icons::LAYOUT_GRID, s.drawer.parts_hover || parts_on, &p)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.drawer.parts_hover = on;
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| crate::parts::toggle(s, tx));
    let parts = tip::with::<State>(parts, "drawer-parts", Tip::new("Parts").side(rune::Side::Right));
    let gear_on = s.drawer.at == At::Gear;
    let gear = crate::chrome::icon_button("drawer-gear", "Settings", &crate::icons::SETTINGS, s.drawer.foot_hover || gear_on, &p)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.drawer.foot_hover = on;
        })
        .on_press(|s: &mut State, _: &mut rune::Tx| crate::state::open_settings(s));
    let gear = tip::with::<State>(gear, "drawer-gear", Tip::new("Settings").side(rune::Side::Left));
    let foot = row().key("drawer-foot").w_full().h(crate::chrome::BAR).gap(4.0).center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
        .child(palette)
        .child(parts)
        .child(el().grow(1.0))
        .child(gear);

    let mut drawer = col().key("drawer")
        .absolute(0.0, TITLE)
        .w(WIDTH)
        .h(h)
        .fill(p.pop)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.line)
        .px(crate::chrome::BAR_INSET)
        .child(col().w_full().grow(1.0).min_h(0.0).instant_changes().child(header).child(scrolled).child(foot));

    if under_page {
        drawer = drawer.transition(Transition::none()).instant_changes();
    } else if leaving {
        // It slides out by moving its whole width, drawn whole and taking nothing, and is gone
        // at once when the slide ends: Rune fades whatever leaves, so it leaves already gone.
        drawer = drawer
            .animated_changes()
            .transition(Transition::none())
            .offset(-WIDTH, 0.0)
            .offset_motion(Curve::tween(SLIDE_SECS, Easing::EASE_IN))
            .inert();
    } else {
        // It slides in from the left; what it holds lands at once. Back from leaving, it slides
        // back from where it got to.
        drawer = drawer
            .animated_changes()
            .transition(Transition::move_edge(Edge::Leading))
            .transition_motion(
                Curve::tween(SLIDE_SECS, Easing::EASE_OUT),
                Curve::tween(SLIDE_SECS, Easing::EASE_IN),
            )
            .offset(0.0, 0.0)
            .offset_motion(Curve::tween(SLIDE_SECS, Easing::EASE_OUT));
    }

    if held || leaving {
        vec![drawer]
    } else {
        let scrim = el().key("drawer-scrim")
            .absolute(0.0, TITLE)
            .w(s.width)
            .h(h)
            .transition(Transition::none())
            .on_press(|s: &mut State, tx: &mut rune::Tx| close(s, tx));
        vec![scrim, drawer]
    }
}

/// A hairline dividing two drawer sections.
fn section_rule(p: &crate::theme::Palette) -> El {
    row().w_full().py(6.0).child(el().w_full().h(1.0).fill(p.line))
}

/// The `Tags` heading: pressed, it opens or closes the group, its chevron in the rows' trailing
/// column.
fn tags_head(s: &State, p: &crate::theme::Palette) -> El {
    let open = s.drawer.tags_open;
    let glyph = if open { &crate::icons::CHEVRON_DOWN } else { &crate::icons::CHEVRON_RIGHT };
    let lit = s.drawer.tags_hover;
    let chevron = row().w(crate::chrome::ICON_BUTTON).h(crate::chrome::ICON_BUTTON).center()
        .child(icon(glyph, crate::icons::DRAWER).color(if lit { p.ink2 } else { p.ink3 }));
    row().key("drawer-tags-toggle").w_full().pl(10.0).pr(6.0).items_end().radius(6.0)
        .role("button")
        .label("Tags")
        .fill(if lit { p.hover } else { p.hover.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.drawer.tags_hover = on;
        })
        .on_press(|s: &mut State| toggle_tags(s))
        .child(text("Tags").font(fonts::small(400.0)).color(p.ink3).pb(4.0))
        .child(el().grow(1.0))
        .child(row().w(crate::chrome::TRAIL).justify_end().child(chevron))
}

/// The `Pages` or `Posts` heading, with `+` at its right for a new page or post.
fn add_head(s: &State, name: &str, page: bool, p: &crate::theme::Palette) -> El {
    let (key, label, hover) = if page {
        ("drawer-new-page", "New page", s.drawer.new_page_hover)
    } else {
        ("drawer-new-post", "New post", s.drawer.new_hover)
    };
    let add = crate::chrome::icon_button(key, label, &crate::icons::PLUS, hover, p)
        .on_hover_change(move |s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            if page {
                s.drawer.new_page_hover = on;
            } else {
                s.drawer.new_hover = on;
            }
        })
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            if page {
                crate::posts::new_page(s, tx);
            } else {
                crate::posts::new_post(s, tx);
            }
        });
    let add = tip::with::<State>(add, key, Tip::new(label).side(rune::Side::Left));
    // A heading with its `+` in the rows' trailing column.
    row().w_full().pl(10.0).pr(6.0).items_end()
        .child(text(name.to_string()).font(fonts::small(400.0)).color(p.ink3).pb(4.0))
        .child(el().grow(1.0))
        .child(row().w(crate::chrome::TRAIL).justify_end().child(add))
}

fn row_el(
    s: &State,
    entry: &PageEntry,
    idx: usize,
    open_uri: Option<&[u8]>,
    sub: Option<String>,
    p: &crate::theme::Palette,
) -> El {
    let entry_bytes = state::unescaped(&entry.uri);
    // The open page, or the tag pressed, has the row's fill.
    let is_open = if entry.kind == "rubric" {
        crate::rubric::is_doc(s)
    } else {
        open_uri.is_some_and(|u| entry_bytes == u) && !crate::rubric::is_doc(s)
            || entry.tag_slug().is_some_and(|t| s.drawer.tag.as_deref() == Some(t))
    };
    let is_post = has_menu(&entry.kind);
    let is_selected = s.drawer.selected == idx;
    let has_menu = s.drawer.menu.as_ref().is_some_and(|m| state::unescaped(&m.uri) == entry_bytes);
    let is_renaming = s.drawer.renaming_uri.as_ref().is_some_and(|u| state::unescaped(u) == entry_bytes);
    let is_hovered = !is_renaming && s.drawer.hovered == Some(idx);
    // The row the keys are on is shaded as a hovered row is: no ring (David, 2026-11-29).
    let keys_on = is_selected && !is_renaming && s.drawer.at == At::Row;

    let mut content = col().grow(1.0).min_w(0.0).gap(1.0);
    if is_renaming {
        let input = text_input(&s.drawer.rename_edit, fonts::ui(400.0))
            .key("drawer-rename")
            .label("Rename")
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .placeholder("Title", p.ink3)
            .on_edit(|s: &mut State| &mut s.drawer.rename_edit)
            .on_submit(|s: &mut State, tx| commit_rename(s, tx))
            .on_input_paste(|s: &mut State, paste, _| {
                let raw = paste.text();
                if raw.contains(['\n', '\r']) {
                    let clean = crate::post::sanitize_single_line(raw);
                    s.drawer.rename_edit.insert(&clean);
                    true
                } else {
                    false
                }
            })
            .on_input_key(rename_key);
        // The title's own line: a hairline drawn round it takes no room, so the row keeps its
        // height and the words stay where they were.
        let framed = row().w_full().radius(4.0).outline(1.0, 3.0, p.line).child(input);
        content = content.child(framed);
    } else {
        content = content.child(
            text(row_label(entry).to_string())
                .key(format!("drawer-title-{idx}"))
                .font(fonts::ui(400.0))
                .color(p.ink)
                .truncate()
                .shrink(),
        );
    }
    // A row of one line keeps its height when its `···` shows.
    let one_line = sub.is_none();
    if let Some(sub) = sub {
        content = content.child(text(sub).font(fonts::caption(400.0)).color(p.ink2).truncate().shrink());
    }

    let mut left = row().grow(1.0).min_w(0.0).pl(10.0).items_stretch()
        .child(content);
    if !is_renaming {
        left = left
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| open_row(s, idx, tx));
    }

    let uri_for_layout = entry.uri.clone();
    let mut r = row().key(row_key(idx))
        .w_full()
        .h(if one_line { crate::chrome::ROW } else { crate::chrome::ROW2 })
        .pr(6.0)
        .gap(4.0)
        .radius(6.0)
        .items_center()
        .fill(if is_open || is_hovered || has_menu || keys_on { p.hover } else { p.pop.alpha(0.0) })
        .on_layout_tx(move |s: &mut State, rect, tx| {
            s.drawer.row_rects.insert(uri_for_layout.clone(), rect);
            tx.live_only();
        })
        .on_hover_change(move |s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            if on {
                s.drawer.hovered = Some(idx);
            } else if s.drawer.hovered == Some(idx) {
                s.drawer.hovered = None;
            }
        })
        .child(left);

    let mut more_slot = None;
    if is_post && !is_renaming {
        r = r.on_secondary_press(move |s: &mut State, _, tx| open_post_menu(s, idx, tx));
        if is_hovered || has_menu {
            let more_bg = if has_menu || s.drawer.more_hover == Some(idx) { p.line } else { p.pop.alpha(0.0) };
            let more = row().key(format!("drawer-more-{idx}"))
                .w(crate::chrome::ICON_BUTTON)
                .h(crate::chrome::ICON_BUTTON)
                .radius(6.0)
                .center()
                .fill(more_bg)
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_hover_change(move |s: &mut State, on, tx| {
                    tx.color_motion(Spring::NONE);
                    if on {
                        s.drawer.more_hover = Some(idx);
                    } else if s.drawer.more_hover == Some(idx) {
                        s.drawer.more_hover = None;
                    }
                })
                .on_press(move |s: &mut State, tx: &mut rune::Tx| open_post_menu(s, idx, tx))
                .child(icon(&crate::icons::ELLIPSIS, crate::icons::DRAWER).color(p.ink2));
            more_slot = Some(more);
        }
    }

    r.child(crate::chrome::trailing(more_slot, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates_with_year_only_when_not_this_year_and_adds_draft() {
        assert_eq!(format_date("2026-06-12", 2026).as_deref(), Some("12 June"));
        assert_eq!(format_date("2026-06-02", 2026).as_deref(), Some("2 June"));
        assert_eq!(format_date("2025-11-04", 2026).as_deref(), Some("4 November 2025"));
        assert_eq!(format_date("bad", 2026), None);
        assert_eq!(format_date("2026-13-01", 2026), None);

        let entry = |kind: &str, date: Option<&str>, draft: bool| PageEntry {
            uri: "file:///x.md".into(),
            kind: kind.into(),
            title: "Walk".into(),
            date: date.map(str::to_string),
            draft,
            ..PageEntry::default()
        };
        assert_eq!(post_sub(&entry("post", Some("2026-06-12"), true), 2026).as_deref(), Some("12 June · Draft"));
        assert_eq!(post_sub(&entry("post", Some("2026-06-12"), false), 2026).as_deref(), Some("12 June"));
        assert_eq!(post_sub(&entry("post", Some("2024-02-28"), true), 2026).as_deref(), Some("28 February 2024 · Draft"));
        assert_eq!(post_sub(&entry("post", None, true), 2026).as_deref(), Some("Draft"));
        assert_eq!(post_sub(&entry("post", None, false), 2026), None);
        assert_eq!(post_sub(&entry("page", Some("2026-06-12"), true), 2026), None);
        assert_eq!(post_sub(&entry("home", Some("2026-06-12"), false), 2026), None);
    }

    #[test]
    fn unix_days_to_year_handles_epoch_and_leap_boundaries() {
        assert_eq!(year_from_unix_days(0), 1970);
        assert_eq!(year_from_unix_days(11_016), 2000);
        assert_eq!(year_from_unix_days(20_453), 2025);
        assert_eq!(year_from_unix_days(20_454), 2026);
        assert_eq!(year_from_unix_days(20_784), 2026);
    }

    #[test]
    fn post_menu_rect_stays_inside_drawer_and_flips_upward_near_bottom() {
        let h = post_menu_panel(false).height();
        let drawer_h = 660.0; // window 700 - TITLE 40

        // First post row near the top opens below the row.
        let top_row = [8.0, TITLE + 140.0, MENU_WIDTH, 46.0];
        let r_top = menu_rect(top_row, drawer_h, h);
        assert!(r_top[0] >= 0.0 && r_top[0] + r_top[2] <= WIDTH);
        assert!(r_top[1] >= top_row[1] + top_row[3], "top row menu opens below");
        assert!(r_top[1] + r_top[3] <= TITLE + drawer_h);

        // Last post row near the bottom flips above the row and stays inside the drawer.
        let bot_row = [8.0, TITLE + drawer_h - 50.0, MENU_WIDTH, 46.0];
        let r_bot = menu_rect(bot_row, drawer_h, h);
        assert!(r_bot[0] >= 0.0 && r_bot[0] + r_bot[2] <= WIDTH);
        assert!(r_bot[1] + r_bot[3] <= bot_row[1], "bottom row menu flips above");
        assert!(r_bot[1] >= TITLE);
        assert!(r_bot[1] + r_bot[3] <= TITLE + drawer_h);
    }
}

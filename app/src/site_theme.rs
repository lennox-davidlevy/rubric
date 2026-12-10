//! The site's theme picker (`Ctrl+Shift+T`, or the palette in the drawer's foot): a list of the
//! catalog's themes in the writing pane's place (in page-only view, a column the page gives up),
//! with the page beside it as the preview. Walking the list restyles the page
//! (`rubric/previewTheme`); Return or a press chooses, writing `rubric.md`'s theme line, and the
//! picker stays; Esc or its close leaves, putting back a row only looked at. Typing filters by
//! name and sentence; words that match nothing order the whole list by fit (`rubric/themes` with
//! `words`) after a pause. `Colors` is the same list for the palettes: the theme's own first,
//! choosing one writes `palette=`. The page shows the sample post while the picker is open when
//! the open post's body is thin, else the post; the control beside the close flips between them.
//! Not the app's own theme, which is `look.rs`.

use rune::{Color, Cursor, El, Key, KeyEvent, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::state::{self, State};
use crate::tip::{self, Tip};
use crate::toolbar::{self, Shortcut};
use crate::{fonts, icons};

/// A row's height, in points.
pub const ROW: f32 = 30.0;

/// Under this width the rows are the colors and the name, and the sentence shows under the row
/// looked at only.
pub const NARROW: f32 = 460.0;

/// The column the page gives up in page-only view.
pub const COLUMN: f32 = crate::toolbar::LEFT_COVER;

/// A post's body under this many words is too thin to judge a theme by: the picker opens on the
/// sample.
pub const THIN: usize = 50;

/// How long the field waits, without a key, before asking for the order by fit.
pub const PAUSE: f64 = 0.3;

/// The field's key, the list's and a row's.
pub const FIELD: &str = "site-theme-field";
pub const LIST: &str = "site-theme-list";
pub fn row_key(name: &str) -> String {
    format!("site-theme-row-{name}")
}

/// One theme of the catalog, as the list draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Its name in `themes.yaml`, the one written on the theme line.
    pub name: String,
    /// Its name as the row shows it: `gruvbox-dark` is `Gruvbox dark`.
    pub shown: String,
    pub sentence: String,
    /// Paper, ink and accent.
    pub colors: [Color; 3],
    /// Its own palette's name.
    pub palette: String,
    /// The site's own (`themes/<name>/`), not the catalog's.
    pub custom: bool,
}

/// One palette of the catalog, as the `Colors` list draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub name: String,
    pub shown: String,
    /// Paper, tint, ink, muted and accent.
    pub colors: [Color; 5],
}

/// The switch's two lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Theme,
    Colors,
}

/// What the line under the field says, when it says anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// Letters that match no theme and are no words to order by.
    NoMatch,
    /// The order by fit was asked and could not be had: the list stays whole, unordered.
    NotOrdered,
}

#[derive(Clone, Debug, Default)]
pub struct Picker {
    pub open: bool,
    /// Which list is shown.
    pub mode: Mode,
    /// Every palette, in the catalog's order.
    pub palettes: Vec<Palette>,
    /// The filter or the words to order by.
    pub field: TextEdit,
    /// Every theme, in the catalog's order.
    pub themes: Vec<Theme>,
    /// The site's theme as drawn, and its theme line's whole choice (swapped pieces with it).
    pub current: Option<String>,
    pub current_choice: Value,
    /// The rows shown, as indices into `themes` (or `palettes` in `Colors`), and the one looked at
    /// (an index into `rows`).
    pub rows: Vec<usize>,
    pub at: Option<usize>,
    /// The list asked when the picker opened, until it is answered.
    pub list_req: Option<i64>,
    /// The order by fit: the words it was asked for and its rows, once answered.
    pub order: Option<(String, Vec<usize>)>,
    /// The order by fit asked, for these words, until answered. An answer to any other is dropped.
    pub order_req: Option<(i64, String)>,
    /// The words whose order could not be had.
    pub order_failed: Option<String>,
    /// When the order by fit is asked, once the pause is over.
    pub due: Option<f64>,
    /// The last look sent with `rubric/previewTheme`: a theme choice, or `Null` for the site's.
    pub sent: Option<Value>,
    /// The sample post's address, from the list's answer; none when it gave none.
    pub sample: Option<String>,
    /// Whether the page shows the sample now (loaded by the picker, put back when it closes).
    pub sample_shown: bool,
    /// Open the picker once the site's server and page are ready: a site just made.
    pub open_when_ready: bool,
    /// Raised by each choice written. An answer asked before the last one carries a `current`
    /// older than the file, and it is not taken.
    pub writes: u64,
    /// `writes` when the list and the order by fit were asked.
    pub list_writes: u64,
    pub order_writes: u64,
    /// Raised to scroll the row looked at into view in the next frame.
    pub reveal: u64,
    /// The list's height as laid out, for Page Up and Page Down.
    pub list_h: f32,
    /// The split when the picker opened from writing only; put back when it closes, unless the
    /// view was changed while it was open.
    pub split_before: Option<f32>,
    /// The list's width as laid out, for its narrow form.
    pub width: f32,
    /// Whether the title line had the keys when the picker opened.
    pub title_had_focus: bool,
    /// The custom theme whose `···` menu (or Remove's confirmation) is open.
    pub menu: Option<String>,
    /// Each custom row's `···` as laid out, by theme, for its menu to hang from.
    pub more_rects: std::collections::HashMap<String, [f32; 4]>,
}

pub const MENU: &str = "site-theme-menu";
pub const CONFIRM: &str = "site-theme-confirm";
pub const MENU_WIDTH: f32 = 180.0;

/// Whether `ev` is the key that opens and closes the picker.
pub fn is_key(ev: &KeyEvent) -> bool {
    toolbar::shortcut(ev) == Some(Shortcut::SiteTheme)
}

/// A text's words, as white space separates them.
pub fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// A theme's name as a row shows it: its first letter capitalized and hyphens as spaces.
pub fn shown_name(name: &str) -> String {
    let spaced = name.replace('-', " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn color(colors: &Value, key: &str, or: Color) -> Color {
    colors.get(key).and_then(Value::as_str).and_then(crate::theme::Rgb::parse).map_or(or, crate::theme::Rgb::color)
}

/// The themes of a `rubric/themes` answer, in its order.
pub fn parse_themes(v: &Value) -> Vec<Theme> {
    let none = Color::TRANSPARENT;
    v.get("themes").and_then(Value::as_array).map_or_else(Vec::new, |list| {
        list.iter()
            .filter_map(|t| {
                let name = t.get("name")?.as_str()?.to_string();
                let colors = t.get("colors").cloned().unwrap_or(Value::Null);
                Some(Theme {
                    shown: shown_name(&name),
                    sentence: t.get("description").and_then(Value::as_str).unwrap_or_default().to_string(),
                    colors: [color(&colors, "paper", none), color(&colors, "ink", none), color(&colors, "accent", none)],
                    palette: t.get("palette").and_then(Value::as_str).unwrap_or_default().to_string(),
                    custom: t.get("custom").and_then(Value::as_bool).unwrap_or(false),
                    name,
                })
            })
            .collect()
    })
}

/// The palettes of a `rubric/themes` answer, in its order.
pub fn parse_palettes(v: &Value) -> Vec<Palette> {
    let none = Color::TRANSPARENT;
    v.get("palette").and_then(Value::as_array).map_or_else(Vec::new, |list| {
        list.iter()
            .filter_map(|p| {
                let name = p.get("name")?.as_str()?.to_string();
                let c = p.get("colors").cloned().unwrap_or(Value::Null);
                Some(Palette {
                    shown: shown_name(&name),
                    colors: ["paper", "tint", "ink", "muted", "accent"].map(|k| color(&c, k, none)),
                    name,
                })
            })
            .collect()
    })
}

/// The rows whose name or sentence holds `q`, in the catalog's order.
pub fn filter(themes: &[Theme], q: &str) -> Vec<usize> {
    let q = q.to_lowercase();
    themes.iter().enumerate()
        .filter(|(_, t)| t.name.to_lowercase().contains(&q) || t.shown.to_lowercase().contains(&q) || t.sentence.to_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

/// Whether typed text that matches no theme may be words to order by: a space, or four letters.
pub fn orderable(q: &str) -> bool {
    q.contains(' ') || q.chars().filter(|c| c.is_alphabetic()).count() >= 4
}

/// The text in the field, as asked and filtered by.
fn query(p: &Picker) -> String {
    p.field.text.trim().to_string()
}

/// The site's theme's own palette, if the list has it.
fn own_palette(p: &Picker) -> Option<&str> {
    let cur = p.current.as_deref()?;
    p.themes.iter().find(|t| t.name == cur).map(|t| t.palette.as_str()).filter(|n| !n.is_empty())
}

/// The palette the site is drawn in: its theme line's swap, else its theme's own.
pub fn current_palette(p: &Picker) -> Option<&str> {
    p.current_choice.get("palette").and_then(Value::as_str).or_else(|| own_palette(p))
}

/// The `Colors` rows: the theme's own palette, then every other in the catalog's order. A filter
/// keeps those whose name holds it, in the catalog's order.
fn palette_rows(p: &Picker, q: &str) -> Vec<usize> {
    if !q.is_empty() {
        let q = q.to_lowercase();
        return p.palettes.iter().enumerate()
            .filter(|(_, c)| c.name.to_lowercase().contains(&q) || c.shown.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect();
    }
    let own = own_palette(p);
    let first = p.palettes.iter().position(|c| Some(c.name.as_str()) == own);
    first.into_iter().chain((0..p.palettes.len()).filter(|&i| Some(i) != first)).collect()
}

/// Whether the `Colors` list has its own palette on top, with a rule under it.
pub fn own_on_top(p: &Picker) -> bool {
    p.mode == Mode::Colors && query(p).is_empty() && own_palette(p).is_some_and(|o| p.palettes.iter().any(|c| c.name == o))
}

/// What the line under the field says.
pub fn note(p: &Picker) -> Option<Note> {
    let q = query(p);
    if q.is_empty() {
        None
    } else if p.mode == Mode::Colors {
        p.rows.is_empty().then_some(Note::NoMatch)
    } else if p.order_failed.as_deref() == Some(q.as_str()) {
        Some(Note::NotOrdered)
    } else {
        (p.rows.is_empty() && !orderable(&q)).then_some(Note::NoMatch)
    }
}

/// Whether the rows are the order by fit for what is typed.
pub fn ordered(p: &Picker) -> bool {
    let q = query(p);
    if p.mode == Mode::Colors {
        return false;
    }
    !q.is_empty() && p.order.as_ref().is_some_and(|(w, _)| *w == q)
}

/// The rows for what is typed: every theme, those that match, the order by fit once it is had,
/// or every theme when it could not be. Words waiting for their order show nothing yet.
fn rows_for(p: &Picker) -> Vec<usize> {
    let q = query(p);
    if p.mode == Mode::Colors {
        return palette_rows(p, &q);
    }
    if q.is_empty() {
        return (0..p.themes.len()).collect();
    }
    let found = filter(&p.themes, &q);
    if !found.is_empty() || !orderable(&q) {
        return found;
    }
    match &p.order {
        Some((w, rows)) if *w == q => rows.clone(),
        _ if p.order_failed.as_deref() == Some(q.as_str()) => (0..p.themes.len()).collect(),
        _ => Vec::new(),
    }
}

/// The row of the site's theme (or palette, in `Colors`), if it is shown.
fn current_row(p: &Picker) -> Option<usize> {
    if p.mode == Mode::Colors {
        let cur = current_palette(p)?;
        return p.rows.iter().position(|&i| p.palettes.get(i).is_some_and(|c| c.name == cur));
    }
    let cur = p.current.as_deref()?;
    p.rows.iter().position(|&i| p.themes.get(i).is_some_and(|t| t.name == cur))
}

/// The theme looked at, if any (none in `Colors`).
pub fn looked_at(p: &Picker) -> Option<&Theme> {
    if p.mode == Mode::Colors {
        return None;
    }
    p.at.and_then(|a| p.rows.get(a)).and_then(|&i| p.themes.get(i))
}

/// The palette looked at in `Colors`, if any.
pub fn palette_looked_at(p: &Picker) -> Option<&Palette> {
    if p.mode != Mode::Colors {
        return None;
    }
    p.at.and_then(|a| p.rows.get(a)).and_then(|&i| p.palettes.get(i))
}

/// The key of the row looked at, if any.
fn looked_key(p: &Picker) -> Option<String> {
    match p.mode {
        Mode::Theme => looked_at(p).map(|t| row_key(&t.name)),
        Mode::Colors => palette_looked_at(p).map(|c| palette_key(&c.name)),
    }
}

/// A palette row's key.
pub fn palette_key(name: &str) -> String {
    format!("site-theme-palette-{name}")
}

/// The site's choice as the server gives it, without an empty piece.
fn site_choice(p: &Picker) -> Value {
    let mut c = p.current_choice.clone();
    if let Some(m) = c.as_object_mut() {
        m.retain(|_, v| v.as_str().is_some_and(|s| !s.is_empty()));
    }
    c
}

/// The look the row looked at stands for, as a theme choice; `Null` when it is the site's own, or
/// when nothing is looked at. A theme alone; in `Colors`, the site's theme and its other pieces
/// with the palette looked at (none for the theme's own).
fn wanted(p: &Picker) -> Value {
    let want = match p.mode {
        Mode::Theme => match looked_at(p) {
            Some(t) if p.current.as_deref() != Some(t.name.as_str()) => json!({ "name": t.name }),
            _ => return Value::Null,
        },
        Mode::Colors => match (palette_looked_at(p), p.current.as_deref()) {
            (Some(c), Some(_)) => palette_choice(p, &c.name),
            _ => return Value::Null,
        },
    };
    if want == site_choice(p) { Value::Null } else { want }
}

/// The site's choice with its palette set to `palette`, left out when it is the theme's own.
fn palette_choice(p: &Picker, palette: &str) -> Value {
    let mut c = site_choice(p);
    if !c.is_object() {
        c = json!({});
    }
    if let Some(cur) = &p.current {
        c["name"] = json!(cur);
    }
    let m = c.as_object_mut().expect("an object");
    if own_palette(p) == Some(palette) {
        m.remove("palette");
    } else {
        m.insert("palette".into(), json!(palette));
    }
    c
}

/// The rows again for what is typed. With nothing typed the site's theme is looked at; with a
/// filter or an order, the first row. The page follows.
fn refresh(s: &mut State, keep: bool) {
    let before = keep.then(|| looked_key(&s.site_theme)).flatten();
    refresh_to(s, before);
}

fn refresh_to(s: &mut State, before: Option<String>) {
    let p = &mut s.site_theme;
    p.rows = rows_for(p);
    let kept = before.and_then(|k| p.rows.iter().position(|&i| match p.mode {
        Mode::Theme => p.themes.get(i).is_some_and(|t| row_key(&t.name) == k),
        Mode::Colors => p.palettes.get(i).is_some_and(|c| palette_key(&c.name) == k),
    }));
    p.at = kept.or_else(|| if query(p).is_empty() { current_row(p).or((!p.rows.is_empty()).then_some(0)) } else { (!p.rows.is_empty()).then_some(0) });
    p.reveal += 1;
    preview(s);
}

/// The page in the look of the row looked at, or the site's own choice (pieces and all) on the
/// site's row and when nothing is looked at. Sent only when it changes.
fn preview(s: &mut State) {
    let p = &s.site_theme;
    let want = wanted(p);
    // Nothing was sent yet and the site's own look is wanted: the page already has it.
    if p.sent.is_none() && want.is_null() || p.sent.as_ref() == Some(&want) {
        return;
    }
    let params = if want.is_null() { json!({}) } else { json!({ "theme": want }) };
    s.site_theme.sent = Some(want);
    state::notify(s, "rubric/previewTheme", params);
}

/// Opens the picker in the writing pane's place, the site's theme looked at, and asks the server
/// for the list. A hidden pane comes back for it.
pub fn open(s: &mut State, tx: &mut Tx) {
    if s.site_theme.open || s.sites.open || s.current_site.is_none() || s.waiting_for_page {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::parts::leave(s, tx);
    crate::drawer::close_no_focus(s, tx);
    crate::look::close_panels(s);
    s.date_picker = None;
    crate::settings::close_site_settings(s);
    let title_had_focus = s.title_edit.focused;
    // From writing only, the page comes back beside it; from page only, the page gives up a
    // column at the left.
    if s.split >= 1.0 {
        s.site_theme.split_before = Some(s.split);
        toolbar::set_panes(s, toolbar::Panes::Both, tx);
    }
    let p = &mut s.site_theme;
    p.open = true;
    p.open_when_ready = false;
    p.mode = Mode::Theme;
    // The previous opening may have left `Colors` rows in `rows` and `at`.
    p.rows.clear();
    p.at = None;
    p.title_had_focus = title_had_focus;
    p.field = TextEdit::new("");
    p.order = None;
    p.order_req = None;
    p.order_failed = None;
    p.due = None;
    p.sent = None;
    p.sample_shown = false;
    if s.split <= 0.0 {
        let prev_cover = s.left_cover;
        toolbar::sync_cover(s);
        state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    refresh(s, false);
    s.site_theme.list_req = state::request(s, "rubric/themes", json!({ "site": true }));
    s.site_theme.list_writes = s.site_theme.writes;
    tx.focus(FIELD, false);
}

/// The list asked again: a theme of the site's own was kept or the studio left.
pub fn reload(s: &mut State) {
    if !s.site_theme.open {
        return;
    }
    s.site_theme.list_req = state::request(s, "rubric/themes", json!({ "site": true }));
    s.site_theme.list_writes = s.site_theme.writes;
    refresh(s, false);
}

/// Whether the picker takes a column at the left over the page (page-only view).
pub fn in_column(s: &State) -> bool {
    s.site_theme.open && s.split <= 0.0
}

/// Closes the picker: the page goes back to the site's theme, its last choice (a row only looked
/// at is put back), the sample's place to the page it showed, and the writing has the keys again
/// where it had them. Esc, the key again, the close, or anything that takes the window elsewhere.
pub fn leave(s: &mut State, tx: &mut Tx) {
    if !s.site_theme.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::studio::closed(s);
    // The server reads rubric.md as it draws the site again, so a choice just written is drawn.
    state::notify(s, "rubric/previewTheme", json!({}));
    show_post(s);
    let prev_cover = s.left_cover;
    let p = &mut s.site_theme;
    p.open = false;
    p.sent = None;
    p.list_req = None;
    p.order_req = None;
    p.due = None;
    if prev_cover > 0.0 && s.split <= 0.0 {
        toolbar::sync_cover(s);
        state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    if let Some(split) = s.site_theme.split_before.take() {
        toolbar::set_panes(s, if split <= 0.0 { toolbar::Panes::Page } else { toolbar::Panes::Write }, tx);
    }
    if state::maybe_open_key_sheet(s) {
        tx.focus("key-sheet-input", false);
        state::page_laid_out(s, s.page_pane, tx.scale());
    } else if s.split > 0.0 {
        tx.focus(if s.site_theme.title_had_focus && s.post.is_managed() { "post-title" } else { "editor" }, false);
    }
}

/// Return or a press: the row looked at is the site's. The theme line is written (a theme alone,
/// or the site's theme with the palette), the check moves, the page stays in that look and the
/// picker stays open. The site's own choice writes nothing. A write that fails says so and
/// leaves the site as it was.
pub fn choose(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let p = &s.site_theme;
    // Until the list answers, the site's choice is the last opening's, maybe changed since.
    if p.list_req.is_some() {
        return;
    }
    let choice = match p.mode {
        Mode::Theme => match looked_at(p) {
            Some(t) if p.current.as_deref() != Some(t.name.as_str()) => json!({ "name": t.name }),
            _ => return,
        },
        Mode::Colors => match palette_looked_at(p) {
            Some(c) if p.current.is_some() && palette_choice(p, &c.name) != site_choice(p) => palette_choice(p, &c.name),
            _ => return,
        },
    };
    let Some(site) = s.current_site.clone() else { return };
    // Another theme can bring other parts.
    crate::inline::forget(s);
    let piece = |k: &str| choice.get(k).and_then(Value::as_str).map(str::to_string);
    let name = piece("name").unwrap_or_default();
    let pieces: Vec<(String, String)> = ["palette", "pairing", "scale"].iter().filter_map(|&k| piece(k).map(|v| (k.to_string(), v))).collect();
    // With `rubric.md` open, the line changes in its open text, saved as any writing is; the file
    // under it is never written.
    let rubric = site.join("rubric.md");
    let held = !s.waiting_for_page && !s.uri.is_empty() && s.path == rubric;
    let written = if held {
        crate::settings::theme_words(&name, &pieces).map(|words| {
            let next = crate::settings::with_theme_line(&state::full_text(s), &words);
            crate::links::write(s, &next);
            state::schedule_save(s, tx);
        })
    } else {
        crate::settings::write_theme_line(&site, &name, &pieces)
    };
    if let Err(e) = written {
        crate::draft::flash(s, "Theme not saved", crate::draft::Tone::Warn, format!("rubric.md: {}", e.kind()));
        return;
    }
    let p = &mut s.site_theme;
    p.current = Some(name);
    p.current_choice = choice.clone();
    p.writes += 1;
    // The page shows the choice: it was looked at, or, chosen with a press before any look, the
    // server draws it from the line just written.
    if p.sent.as_ref() != Some(&choice) {
        state::notify(s, "rubric/previewTheme", json!({}));
    }
    s.site_theme.sent = Some(Value::Null);
    // The Colors list starts from the new theme's own palette.
    if s.site_theme.mode == Mode::Theme {
        let keep = s.site_theme.at;
        s.site_theme.rows = rows_for(&s.site_theme);
        s.site_theme.at = keep;
    }
}

/// The switch: `Theme` or `Colors`. The field empties and the site's own row is looked at.
pub fn set_mode(s: &mut State, mode: Mode, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let p = &mut s.site_theme;
    if !p.open || p.mode == mode {
        return;
    }
    p.mode = mode;
    // The rows index the other list until they are drawn again.
    p.rows.clear();
    p.at = None;
    p.field = TextEdit::new("");
    p.order = None;
    p.order_req = None;
    p.order_failed = None;
    p.due = None;
    refresh(s, false);
    tx.focus(FIELD, false);
}

/// Opens or closes the picker.
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if s.site_theme.open { leave(s, tx) } else { open(s, tx) }
}

/// Moves the look to row `at`, scrolled into view, and restyles the page. The row's shade is
/// drawn in the key's frame: no fade (sitting 20's find-out).
fn walk_to(s: &mut State, at: usize, tx: &mut Tx) {
    let p = &mut s.site_theme;
    if p.rows.is_empty() {
        return;
    }
    let at = at.min(p.rows.len() - 1);
    p.at = Some(at);
    tx.color_motion(Spring::NONE);
    if let Some(k) = looked_key(p) {
        tx.scroll_into_view_in(LIST, k);
    }
    preview(s);
}

/// The picker's keys, before the field's own editing: walking, choosing, leaving, and the
/// window's shortcuts (those that take the window elsewhere leave the picker first).
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.site_theme.open || menu_open(s) {
        return false;
    }
    crate::trace::say(|| format!("key    picker {:?} {:?}", ev.key, ev.mods));
    if let Some(sc) = toolbar::shortcut(ev) {
        return match sc {
            Shortcut::SiteTheme => {
                leave(s, tx);
                true
            }
            // Nothing of the writing while it is hidden, and the app's own themes hang from it.
            Shortcut::Themes | Shortcut::PostDetails | Shortcut::WritingZoomIn | Shortcut::WritingZoomOut | Shortcut::WritingZoomReset => true,
            // The views keep the picker (`toolbar::set_panes`): page only as its column, both
            // panes in the writing's place; writing only does nothing while it is open.
            Shortcut::BothPanes | Shortcut::WritingOnly | Shortcut::PageOnly => toolbar::key(s, ev, tx),
            Shortcut::PageZoomIn | Shortcut::PageZoomOut | Shortcut::PageZoomReset | Shortcut::TogglePageWidth | Shortcut::OpenInBrowser | Shortcut::Save | Shortcut::Settings => toolbar::key(s, ev, tx),
            Shortcut::CloseWindow | Shortcut::Drawer | Shortcut::NewPost | Shortcut::Sites | Shortcut::ReloadPage | Shortcut::Rubric => {
                leave(s, tx);
                toolbar::key(s, ev, tx);
                true
            }
        };
    }
    if s.studio.open {
        return crate::studio::key(s, ev, tx);
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    let p = &s.site_theme;
    let len = p.rows.len();
    let (at, looking) = (p.at.unwrap_or(0), p.at.is_some());
    let page = ((p.list_h / ROW).floor() as usize).max(1);
    match ev.key {
        Key::Escape => leave(s, tx),
        Key::Enter => choose(s, tx),
        // Tab goes between the switch's two lists.
        Key::Tab => set_mode(s, if s.site_theme.mode == Mode::Theme { Mode::Colors } else { Mode::Theme }, tx),
        Key::Up if len > 0 => walk_to(s, if looking { at.saturating_sub(1) } else { 0 }, tx),
        Key::Down if len > 0 => walk_to(s, if looking { at + 1 } else { 0 }, tx),
        Key::PageUp if len > 0 => walk_to(s, at.saturating_sub(page), tx),
        Key::PageDown if len > 0 => walk_to(s, at + page, tx),
        Key::Home if len > 0 => walk_to(s, 0, tx),
        Key::End if len > 0 => walk_to(s, len - 1, tx),
        Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => {}
        _ => return false,
    }
    true
}

/// The field changed: the rows follow at once; words that match nothing are asked for their order
/// once the field has rested `PAUSE`.
pub fn typed(s: &mut State, tx: &mut Tx) {
    let q = query(&s.site_theme);
    let p = &mut s.site_theme;
    p.due = None;
    if p.mode == Mode::Theme && !q.is_empty() && filter(&p.themes, &q).is_empty() && orderable(&q) && !p.order.as_ref().is_some_and(|(w, _)| *w == q) && p.order_failed.as_deref() != Some(q.as_str()) {
        // Words already asked for keep their question; any other is dropped when it answers.
        if !p.order_req.as_ref().is_some_and(|(_, w)| *w == q) {
            p.order_req = None;
            p.due = Some(tx.clock() + PAUSE);
            tx.wake_after(std::time::Duration::from_secs_f64(PAUSE));
        }
    }
    refresh(s, false);
}

/// At the start of each frame (`AppSpec::poll`): the order by fit asked once the pause is over.
pub fn poll(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    // A site just made: the picker opens once its server and page are there.
    if s.site_theme.open_when_ready && !s.site_theme.open && s.client.is_some() && !s.waiting_for_page && !s.sites.open {
        s.site_theme.open_when_ready = false;
        open(s, tx);
        return true;
    }
    let Some(due) = s.site_theme.due else { return false };
    if clock < due {
        tx.wake_after(std::time::Duration::from_secs_f64(due - clock));
        return false;
    }
    s.site_theme.due = None;
    ask_order(s);
    true
}

fn ask_order(s: &mut State) {
    let q = query(&s.site_theme);
    if !s.site_theme.open || q.is_empty() {
        return;
    }
    s.site_theme.order_failed = None;
    if let Some(id) = state::request(s, "rubric/themes", json!({ "site": true, "words": q })) {
        s.site_theme.order_req = Some((id, q));
        s.site_theme.order_writes = s.site_theme.writes;
    }
}

/// Retry, beside `Not ordered`: the order asked again at once.
pub fn retry(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    ask_order(s);
    refresh(s, false);
    tx.focus(FIELD, false);
}

/// An answer from the server: the list asked at opening, or an order by fit. Answers whether it
/// was one of the picker's (an answer to an older question is the picker's, and dropped).
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    let p = &mut s.site_theme;
    if p.list_req == Some(id) {
        p.list_req = None;
        if let Ok(v) = result {
            let fresh = p.list_writes == p.writes;
            let before = looked_key(p);
            take_list(p, v, fresh);
            p.sample = v.get("sample").and_then(Value::as_str).map(str::to_string);
            refresh_to(s, before);
            // A thin post shows little of a theme: the sample instead.
            if words(&s.edit.text) < THIN {
                show_sample(s);
            }
        }
        return true;
    }
    let Some((asked, words)) = p.order_req.clone() else { return false };
    if asked != id {
        return false;
    }
    p.order_req = None;
    let v = match result {
        Ok(v) if v.get("error").is_none() && v.get("ranked").is_some() => v,
        _ => {
            p.order_failed = Some(words);
            refresh(s, false);
            return true;
        }
    };
    let fresh = p.order_writes == p.writes;
    take_list(p, v, fresh);
    let order = parse_themes(v).iter().filter_map(|t| p.themes.iter().position(|o| o.name == t.name)).collect();
    p.order = Some((words, order));
    refresh(s, false);
    true
}

/// The page shows the sample while the picker is open, when the list gave one. With no address
/// or web view yet (a new site), the sample is loaded when they come (`sample_url`).
pub fn show_sample(s: &mut State) {
    let p = &s.site_theme;
    if !p.open || p.sample_shown || p.sample.is_none() {
        return;
    }
    s.site_theme.sample_shown = true;
    if let (Some(page), Some(url)) = (&s.page, sample_url(s)) {
        page.send(crate::page::PageCmd::Load(url));
    }
}

/// The sample's address, while the page is to show it.
pub fn sample_url(s: &State) -> Option<String> {
    let p = &s.site_theme;
    if !p.open || !p.sample_shown {
        return None;
    }
    let (path, root) = (p.sample.as_deref()?, s.page_url.as_deref()?);
    Some(format!("{}/{}", root.trim_end_matches('/'), path.trim_start_matches('/')))
}

/// The page shows the open post again, if it showed the sample.
fn show_post(s: &mut State) {
    if !s.site_theme.sample_shown {
        return;
    }
    s.site_theme.sample_shown = false;
    if let (Some(page), Some(url)) = (&s.page, toolbar::browser_url(s).or_else(|| s.page_url.clone())) {
        page.send(crate::page::PageCmd::Load(url));
    }
}

/// The control beside the close: the page flips between the sample and the open post, and holds
/// until the picker closes. The look sent stays on whichever shows.
pub fn flip_sample(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !s.site_theme.open {
        return;
    }
    if s.site_theme.sample_shown { show_post(s) } else { show_sample(s) }
}

/// Whether the page shows the sample post: the strip reads `Sample`, and a press in it moves
/// nothing.
pub fn showing_sample(s: &State) -> bool {
    s.site_theme.open && s.site_theme.sample_shown
}

fn take_list(p: &mut Picker, v: &Value, fresh: bool) {
    let themes = parse_themes(v);
    // The catalog's order is the one kept; an order by fit is its own rows.
    if p.themes.is_empty() || v.get("ranked").is_none() {
        p.themes = themes;
        let palettes = parse_palettes(v);
        if !palettes.is_empty() {
            p.palettes = palettes;
        }
    }
    if let Some(cur) = v.get("current").filter(|_| fresh) {
        p.current = cur.get("name").and_then(Value::as_str).map(str::to_string);
        p.current_choice = cur.clone();
    }
}

/// Whether the press or the key that made this frame's view may need the row looked at scrolled
/// into view: answered by the view's marker, once.
fn revealer(s: &State) -> Option<El> {
    let p = &s.site_theme;
    let name = looked_key(p)?;
    let n = p.reveal;
    Some(
        el().key(format!("site-theme-reveal-{n}")).absolute(0.0, 0.0).w(0.0).h(0.0)
            .on_mount(move |_: &mut State, tx| tx.scroll_into_view_in(LIST, name.clone())),
    )
}

/// The picker over the writing pane (or in page-only view's column): the switch, the sample's
/// control when there is a sample, and the close; the field, the line under it when it says something, and the list.
pub fn view(s: &State) -> El {
    if s.studio.open {
        return place(s, col().key("site-theme").preserve_focus_on_press(true).on_press(|_: &mut State| {})
            .on_layout(|s: &mut State, rect| s.site_theme.width = rect[2])
            .child(crate::studio::view(s)));
    }
    let c = s.look.palette;
    let kit = crate::kit(&c);
    let p = &s.site_theme;
    let narrow = p.width > 0.0 && p.width < NARROW;
    let modes = [Mode::Theme, Mode::Colors];
    let switch = crate::chrome::segmented::<State>(
        "site-theme-seg",
        &[crate::chrome::Choice::words("Theme"), crate::chrome::Choice::words("Colors")],
        usize::from(p.mode == Mode::Colors),
        narrow,
        &c,
        move |s, n, tx| set_mode(s, modes[n], tx),
    );
    let close = crate::chrome::close("site-theme-close", false, &c).on_press(leave);
    let close = tip::with::<State>(close, "site-theme-close", Tip::new("Close").side(rune::Side::Bottom));
    let mut buttons = Vec::new();
    if p.mode == Mode::Theme {
        buttons.push(crate::studio::quiet("site-theme-new", "New theme…", &c).on_press(crate::studio::open));
    }
    if p.sample.is_some() {
        let sample = crate::chrome::icon_button("site-theme-sample", "Sample", &icons::FILE_TEXT, p.sample_shown, &c).on_press(flip_sample);
        buttons.push(tip::with::<State>(sample, "site-theme-sample", Tip::new("Sample").side(rune::Side::Bottom)));
    }
    buttons.push(close);
    let top = crate::chrome::bar("site-theme-top", switch, buttons);
    let ordered = ordered(p);
    let (glyph, glyph_name) = if ordered { (&icons::ARROW_DOWN_WIDE_NARROW, "Ordered by fit") } else { (&icons::SEARCH, "Filter") };
    let hint = if p.mode == Mode::Colors { "Filter colors" } else { "Filter or describe" };
    let input = text_input(&p.field, fonts::ui(400.0))
        .key(FIELD)
        .label(hint)
        .grow(1.0)
        .min_w(0.0)
        .color(c.ink)
        .caret(c.accent, c.accent.alpha(0.25))
        .placeholder(hint, c.ink3)
        .on_edit(|s: &mut State| &mut s.site_theme.field)
        .on_input_change(typed)
        .on_input_key(key);
    let field = row().key("site-theme-field-box").w_full().h(30.0).pl(8.0).pr(9.0).gap(7.0).center_y().radius(6.0)
        .fill(c.pane).border(1.0, c.line)
        .child(icon(glyph, icons::PICKER).key("site-theme-field-icon").role("img").label(glyph_name).color(c.ink2))
        .child(input);
    let mut body = col().key("site-theme").fill(c.pane)
        // A press on the picker's ground keeps the field's keys and goes no further.
        .preserve_focus_on_press(true)
        .on_press(|_: &mut State| {})
        .on_layout(|s: &mut State, rect| s.site_theme.width = rect[2])
        .child(top)
        .child(row().w_full().px(8.0).pb(8.0).child(field));
    body = place(s, body);
    if let Some(n) = note(p) {
        let (words, ink) = match n {
            Note::NoMatch => ("No match", c.ink3),
            Note::NotOrdered => ("Not ordered", c.ink2),
        };
        let mut line = row().key("site-theme-note").w_full().h(30.0).px(8.0).pl(18.0).pr(12.0).gap(6.0).center_y()
            .child(text(words).key("site-theme-note-text").font(fonts::ui(400.0)).color(ink).grow(1.0));
        if n == Note::NotOrdered {
            let b = crate::chrome::icon_button("site-theme-retry", "Retry", &icons::ROTATE_CW, false, &c).on_press(retry);
            line = line.child(tip::with::<State>(b, "site-theme-retry", Tip::new("Retry").side(rune::Side::Left)));
        }
        body = body.child(line);
    }
    let mut list = col().w_full().px(8.0);
    let rule = own_on_top(p);
    let headed = headed(p);
    let mut last_custom = None;
    for (n, &i) in p.rows.iter().enumerate() {
        if headed
            && let Some(t) = p.themes.get(i).filter(|_| !(rule && n == 0))
            && last_custom != Some(t.custom)
        {
            last_custom = Some(t.custom);
            let words = if t.custom { "Custom" } else { "Built-in" };
            list = list.child(row().key(format!("site-theme-heading-{}", if t.custom { "custom" } else { "built-in" })).w_full().h(26.0).pl(10.0).items_end().pb(4.0)
                .child(text(words).font(fonts::caption(400.0)).color(c.ink3)));
        }
        let item = match p.mode {
            Mode::Theme => p.themes.get(i).map(|t| row_view(s, t, n, narrow)),
            Mode::Colors => p.palettes.get(i).map(|pal| palette_view(s, pal, n)),
        };
        let Some(item) = item else { continue };
        list = list.child(item);
        if rule && n == 0 {
            list = list.child(row().key("site-theme-own-rule").w_full().h(9.0).center_y().child(el().grow(1.0).h(1.0).fill(c.line)));
        }
    }
    let viewport = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(list)
        .on_layout(|s: &mut State, rect| s.site_theme.list_h = rect[3]);
    body = body.child(crate::scroll_bar(&kit, LIST, viewport).w_full().grow(1.0).min_h(0.0));
    if let Some(r) = revealer(s) {
        body = body.child(r);
    }
    body
}

/// The picker in the writing pane's place, or as a column over the page in page-only view.
fn place(s: &State, body: El) -> El {
    let c = s.look.palette;
    let body = body.fill(c.pane);
    if in_column(s) {
        body.absolute(0.0, crate::TITLE).w(COLUMN.min(s.width)).h((s.height - crate::TITLE).max(0.0)).border_sides([0.0, 1.0, 0.0, 0.0], c.line)
    } else {
        body.absolute(0.0, 0.0).w_full().h_full()
    }
}

/// Whether the theme list is in two parts under `Custom` and `Built-in`: the site has a theme of
/// its own, and the list is the whole catalog's, in its order.
pub fn headed(p: &Picker) -> bool {
    p.mode == Mode::Theme && query(p).is_empty() && p.themes.iter().any(|t| t.custom)
}

/// A row's color blocks, each 8 by 14 points, in a hairline.
fn blocks(s: &State, key: String, colors: &[Color]) -> El {
    let mut b = row().key(key).clip_rounded(3.0).radius(3.0).border(1.0, s.look.palette.line);
    for &color in colors {
        b = b.child(el().w(8.0).h(14.0).fill(color));
    }
    b
}

/// A row's last 28 points: the site's choice is checked there; every row keeps the room.
fn check_slot(s: &State, current: bool) -> El {
    let slot = row().w(crate::chrome::ICON_BUTTON).h(crate::chrome::ICON_BUTTON).center();
    if current {
        slot.child(icon(&icons::CHECK, icons::PICKER).key("site-theme-current").role("img").label("Current").color(s.look.palette.ink2))
    } else {
        slot
    }
}

fn row_view(s: &State, t: &Theme, n: usize, narrow: bool) -> El {
    let c = s.look.palette;
    let p = &s.site_theme;
    let on = p.at == Some(n);
    let mut line = row().w_full().gap(10.0).center_y()
        .child(blocks(s, format!("site-theme-colors-{}", t.name), &t.colors))
        .child(text(t.shown.clone()).font(fonts::ui(400.0)).color(c.ink));
    line = if narrow {
        line.child(el().grow(1.0))
    } else {
        line.child(text(t.sentence.clone()).font(fonts::ui(400.0)).color(c.ink3).truncate().shrink().grow(1.0).min_w(0.0))
    };
    if t.custom {
        line = line.child(more_button(s, t));
    }
    line = line.child(check_slot(s, p.current.as_deref() == Some(t.name.as_str())));
    let mut r = col().key(row_key(&t.name)).w_full().min_h(ROW).pl(10.0).pr(6.0).justify_center().gap(2.0).radius(6.0)
        .role("button")
        .label(t.shown.clone())
        .fill(if on { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            s.site_theme.at = Some(n);
            choose(s, tx);
        })
        .child(line);
    // Narrow, the sentence is under the row looked at only.
    if narrow && on && !t.sentence.is_empty() {
        r = r.pb(5.0).child(text(t.sentence.clone()).key("site-theme-sentence").font(fonts::caption(400.0)).color(c.ink3).wrap().w_full().pl(26.0));
    }
    r
}

/// A custom row's `···`: its menu hangs from it.
fn more_button(s: &State, t: &Theme) -> El {
    let c = s.look.palette;
    let lit = menu_open(s) && s.site_theme.menu.as_deref() == Some(t.name.as_str());
    let (press, at) = (t.name.clone(), t.name.clone());
    row().key(format!("site-theme-more-{}", t.name)).w(crate::chrome::ICON_BUTTON).h(crate::chrome::ICON_BUTTON).radius(6.0).center()
        .role("button")
        .label(format!("More for {}", t.shown))
        .fill(if lit { c.line } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_layout_tx(move |s: &mut State, rect, tx| {
            if s.site_theme.more_rects.get(&at) != Some(&rect) {
                s.site_theme.more_rects.insert(at.clone(), rect);
            }
            tx.live_only();
        })
        .on_press(move |s: &mut State, tx: &mut rune::Tx| open_menu(s, &press, tx))
        .child(icon(&icons::ELLIPSIS, icons::PICKER).color(c.ink2))
}

// ── a custom theme's menu ─────────────────────────────────────────────

/// A custom row's `···`: `Edit…`, and `Remove…` unless the site is drawn in it.
pub fn open_menu(s: &mut State, name: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(t) = s.site_theme.themes.iter().find(|t| t.custom && t.name == name) else { return };
    let current = s.site_theme.current.as_deref() == Some(name);
    let mut remove = crate::panel::Item::new("remove", "Remove…").danger().more();
    if current {
        remove = remove.off();
    }
    let rows = vec![
        crate::panel::Row::Item(crate::panel::Item::new("edit", "Edit…").more()),
        crate::panel::Row::Item(remove),
    ];
    s.panels = vec![crate::panel::Panel::new(MENU, t.shown.clone(), MENU_WIDTH, rows)];
    s.site_theme.menu = Some(name.to_string());
}

pub fn owns_panel(id: &str) -> bool {
    matches!(id, MENU | CONFIRM)
}

pub fn menu_open(s: &State) -> bool {
    s.site_theme.open && s.site_theme.menu.is_some() && s.panels.first().is_some_and(|p| owns_panel(&p.id))
}

pub fn close_menu(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    s.site_theme.menu = None;
    tx.focus(FIELD, false);
}

/// Where the menu opens: under its row's `···`, its right edge on the button's, and always
/// inside the picker's column (a web view beside it would cover what passes its edge).
pub fn menu_rect(s: &State) -> [f32; 4] {
    let p = &s.site_theme;
    let h = s.panels.first().map_or(0.0, crate::panel::Panel::height);
    let w = s.panels.first().map_or(MENU_WIDTH, |p| p.width);
    let column = column_width(s);
    let at = p.menu.as_ref().and_then(|m| p.more_rects.get(m)).copied().unwrap_or([column - 40.0, crate::TITLE + 40.0, 26.0, 24.0]);
    menu_place(at, w, h, column, s.height)
}

/// The picker's width: the column's, or the writing pane's when it stands in its place.
fn column_width(s: &State) -> f32 {
    if s.site_theme.width > 0.0 { s.site_theme.width } else if in_column(s) { COLUMN.min(s.width) } else { s.width }
}

/// A menu `w` by `h` under the button `at`, inside the column `[0, column)` and the window's
/// height; above the button when there is no room below.
pub fn menu_place(at: [f32; 4], w: f32, h: f32, column: f32, height: f32) -> [f32; 4] {
    let w = w.min((column - 8.0).max(0.0));
    let x = (at[0] + at[2] - w).clamp(4.0, (column - w - 4.0).max(4.0));
    let below = at[1] + at[3] + 2.0;
    let y = if below + h <= height - 4.0 { below } else { (at[1] - 2.0 - h).max(crate::TITLE) };
    [x, y, w, h]
}

/// What the menu answered: Edit… opens the studio on the theme; Remove… asks first.
pub fn act(s: &mut State, id: &str, taken: crate::panel::Taken, tx: &mut Tx) {
    use crate::panel::{Item, Panel, Row, Taken};
    let Some(name) = s.site_theme.menu.clone() else {
        crate::look::close_panels(s);
        return;
    };
    match (id, taken) {
        (MENU, Taken::Chose(row)) if row == "edit" => {
            close_menu(s, tx);
            crate::studio::edit(s, &name, tx);
        }
        (MENU, Taken::Chose(row)) if row == "remove" => {
            tx.color_motion(Spring::NONE);
            let shown = s.site_theme.themes.iter().find(|t| t.name == name).map_or_else(|| name.clone(), |t| t.shown.clone());
            let rows = vec![Row::Item(Item::new("remove", "Remove").danger()), Row::Item(Item::new("keep", "Keep"))];
            let mut p = Panel::new(CONFIRM, shown, MENU_WIDTH, rows);
            p.focus("keep");
            s.panels = vec![p];
        }
        (CONFIRM, Taken::Chose(row)) if row == "remove" => {
            close_menu(s, tx);
            crate::studio::remove(s, &name);
        }
        (CONFIRM, Taken::Chose(row)) if row == "keep" => close_menu(s, tx),
        (_, Taken::Closed | Taken::Back) => close_menu(s, tx),
        _ => {}
    }
}

fn palette_view(s: &State, pal: &Palette, n: usize) -> El {
    let c = s.look.palette;
    let p = &s.site_theme;
    let on = p.at == Some(n);
    let r = row().key(palette_key(&pal.name)).w_full().h(ROW).pl(10.0).pr(6.0).gap(10.0).center_y().radius(6.0)
        .role("button")
        .label(pal.shown.clone())
        .fill(if on { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            s.site_theme.at = Some(n);
            choose(s, tx);
        })
        .child(blocks(s, format!("site-theme-palette-colors-{}", pal.name), &pal.colors))
        .child(text(pal.shown.clone()).font(fonts::ui(400.0)).color(c.ink).grow(1.0));
    r.child(check_slot(s, current_palette(p) == Some(pal.name.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn themes() -> Vec<Theme> {
        let v = json!({ "themes": [
            { "name": "paper", "description": "Serif on warm paper, wide margins.", "colors": { "paper": "#f7f2e8", "ink": "#2a241c", "accent": "#9a4a22" } },
            { "name": "schematic", "description": "Monospaced headings on blueprint grey.", "colors": {} },
            { "name": "gruvbox-dark", "description": "A warm dark page.", "colors": {} },
        ] });
        parse_themes(&v)
    }

    #[test]
    fn a_custom_themes_menu_is_edit_and_remove_and_remove_is_off_for_the_current_one() {
        let mut s = State::open(std::path::PathBuf::from("/x/post.md"), String::new());
        s.site_theme.open = true;
        s.site_theme.themes = themes();
        s.site_theme.themes[0].custom = true;
        let name = s.site_theme.themes[0].name.clone();
        let mut tx = Tx::default();
        let built_in = s.site_theme.themes[1].name.clone();
        open_menu(&mut s, &built_in, &mut tx);
        assert!(!menu_open(&s), "a built-in theme has no menu");
        open_menu(&mut s, &name, &mut tx);
        assert!(menu_open(&s));
        let items = |s: &State| s.panels[0].rows.iter().filter_map(|r| match r { crate::panel::Row::Item(i) => Some((i.id.clone(), i.off)), _ => None }).collect::<Vec<_>>();
        assert_eq!(items(&s), [("edit".to_string(), false), ("remove".to_string(), false)]);
        s.site_theme.current = Some(name.clone());
        open_menu(&mut s, &name, &mut tx);
        assert_eq!(items(&s)[1], ("remove".to_string(), true));
    }

    #[test]
    fn the_menu_stays_inside_the_column_even_narrow() {
        for column in [COLUMN, NARROW - 1.0, 220.0] {
            // The `···` at the column's right edge, and at its left.
            for at in [[column - 34.0, 120.0, 28.0, 28.0], [6.0, 120.0, 28.0, 28.0]] {
                let [x, _, w, _] = menu_place(at, MENU_WIDTH, 70.0, column, 800.0);
                assert!(x >= 4.0 && x + w <= column - 4.0 + 0.01, "{column}: {x} + {w}");
            }
        }
        // No room below: above its button.
        let [_, y, _, h] = menu_place([200.0, 760.0, 28.0, 28.0], MENU_WIDTH, 70.0, COLUMN, 800.0);
        assert!(y + h <= 760.0);
    }

    #[test]
    fn a_filter_matches_names_as_shown_and_sentences_in_any_case() {
        let t = themes();
        assert_eq!(filter(&t, "MONO"), vec![1]);
        assert_eq!(filter(&t, "box d"), vec![2], "the name as shown, a space for its hyphen");
        assert_eq!(filter(&t, "warm"), vec![0, 2]);
        assert!(filter(&t, "qx").is_empty());
    }

    #[test]
    fn a_new_site_shows_the_sample_once_its_address_comes() {
        let mut s = State::open(std::path::PathBuf::from("/x/post.md"), String::new());
        s.site_theme.open = true;
        s.site_theme.list_req = Some(7);
        assert!(answered(&mut s, 7, &Ok(json!({ "themes": [], "sample": "/posts/rubric-sample/" }))));
        assert_eq!(crate::state::page_target(&s), None, "no address yet");
        state::serving(&mut s, "http://127.0.0.1:1415/".into());
        assert_eq!(crate::state::page_target(&s).as_deref(), Some("http://127.0.0.1:1415/posts/rubric-sample/"));
        show_post(&mut s);
        assert_eq!(crate::state::page_target(&s).as_deref(), Some("http://127.0.0.1:1415/"));
    }

    #[test]
    fn words_are_a_space_or_four_letters() {
        assert!(!orderable("qx"));
        assert!(!orderable("q1x2"));
        assert!(orderable("cozy"));
        assert!(orderable("a b"));
    }

    #[test]
    fn words_are_what_white_space_separates() {
        assert_eq!(words(""), 0);
        assert_eq!(words("  \n\t "), 0);
        assert_eq!(words("First body.\n\n::: banner\n:::\n"), 5);
        assert_eq!(words(&"word ".repeat(THIN - 1)), THIN - 1);
    }

    #[test]
    fn a_themes_colors_are_read_from_its_hex() {
        let t = themes();
        assert_eq!(t[0].colors[0], crate::theme::Rgb([0xf7, 0xf2, 0xe8]).color());
        assert_eq!(t[0].shown, "Paper");
        assert_eq!(t[2].shown, "Gruvbox dark");
    }

    #[test]
    fn reopening_after_colors_does_not_index_themes_with_a_palette_row() {
        let mut s = State::open(std::path::PathBuf::from("/x/post.md"), String::new());
        s.current_site = Some(std::path::PathBuf::from("/x"));
        s.site_theme.themes = themes();
        s.site_theme.palettes = (0..10)
            .map(|i| Palette { name: format!("pal-{i}"), shown: format!("Pal {i}"), colors: [Color::TRANSPARENT; 5] })
            .collect();
        s.site_theme.current = Some("paper".into());
        s.site_theme.current_choice = json!({ "name": "paper" });
        let mut tx = Tx::default();
        open(&mut s, &mut tx);
        set_mode(&mut s, Mode::Colors, &mut tx);
        walk_to(&mut s, 9, &mut tx);
        assert_eq!(palette_looked_at(&s.site_theme).map(|c| c.name.as_str()), Some("pal-9"));
        leave(&mut s, &mut tx);
        open(&mut s, &mut tx);
        assert_eq!(s.site_theme.mode, Mode::Theme);
        assert_eq!(looked_at(&s.site_theme).map(|t| t.name.as_str()), Some("paper"));
    }

    #[test]
    fn a_shorter_list_answer_keeps_the_looked_at_theme_without_panicking() {
        let mut s = State::open(std::path::PathBuf::from("/x/post.md"), String::new());
        s.site_theme.open = true;
        s.site_theme.themes = themes();
        s.site_theme.rows = vec![0, 1, 2];
        s.site_theme.at = Some(2);
        s.site_theme.list_req = Some(9);
        let shorter = json!({ "themes": [
            { "name": "gruvbox-dark", "description": "A warm dark page.", "colors": {} },
        ] });
        assert!(answered(&mut s, 9, &Ok(shorter)));
        assert_eq!(looked_at(&s.site_theme).map(|t| t.name.as_str()), Some("gruvbox-dark"));
    }
}

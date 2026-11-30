//! The site's theme picker (`Ctrl+Shift+T`, or the palette in the drawer's foot): a list of the
//! catalog's themes in the writing pane's place, with the page beside it as the preview. Walking
//! the list restyles the page (`rubric/previewTheme`); Return or a press chooses, writing
//! `rubric.md`'s theme line; Esc leaves the site as it was. Typing filters by name and sentence;
//! words that match nothing order the whole list by fit (`rubric/themes` with `words`) after a
//! pause. Not the app's own theme, which is `look.rs`.

use rune::{Color, Cursor, El, Key, KeyEvent, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::state::{self, State};
use crate::tip::{self, Tip};
use crate::toolbar::{self, Shortcut};
use crate::{fonts, icons};

/// A row's height, in points.
pub const ROW: f32 = 30.0;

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
    /// The filter or the words to order by.
    pub field: TextEdit,
    /// Every theme, in the catalog's order.
    pub themes: Vec<Theme>,
    /// The site's theme as drawn, and its theme line's whole choice (swapped pieces with it).
    pub current: Option<String>,
    pub current_choice: Value,
    /// The rows shown, as indices into `themes`, and the one looked at (an index into `rows`).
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
    /// The last look sent with `rubric/previewTheme`: a theme's name, or `None` for the site's.
    pub sent: Option<Option<String>>,
    /// Raised to scroll the row looked at into view in the next frame.
    pub reveal: u64,
    /// The list's height as laid out, for Page Up and Page Down.
    pub list_h: f32,
    /// The split when the picker opened with a pane hidden; put back when it closes.
    pub split_before: Option<f32>,
    /// Whether the title line had the keys when the picker opened.
    pub title_had_focus: bool,
}

/// Whether `ev` is the key that opens and closes the picker.
pub fn is_key(ev: &KeyEvent) -> bool {
    toolbar::shortcut(ev) == Some(Shortcut::SiteTheme)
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

/// What the line under the field says.
pub fn note(p: &Picker) -> Option<Note> {
    let q = query(p);
    if q.is_empty() {
        None
    } else if p.order_failed.as_deref() == Some(q.as_str()) {
        Some(Note::NotOrdered)
    } else {
        (p.rows.is_empty() && !orderable(&q)).then_some(Note::NoMatch)
    }
}

/// Whether the rows are the order by fit for what is typed.
pub fn ordered(p: &Picker) -> bool {
    let q = query(p);
    !q.is_empty() && p.order.as_ref().is_some_and(|(w, _)| *w == q)
}

/// The rows for what is typed: every theme, those that match, the order by fit once it is had,
/// or every theme when it could not be. Words waiting for their order show nothing yet.
fn rows_for(p: &Picker) -> Vec<usize> {
    let q = query(p);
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

/// The row of the site's theme, if it is shown.
fn current_row(p: &Picker) -> Option<usize> {
    let cur = p.current.as_deref()?;
    p.rows.iter().position(|&i| p.themes[i].name == cur)
}

/// The theme looked at, if any.
pub fn looked_at(p: &Picker) -> Option<&Theme> {
    p.at.and_then(|a| p.rows.get(a)).map(|&i| &p.themes[i])
}

/// The rows again for what is typed. With nothing typed the site's theme is looked at; with a
/// filter or an order, the first row. The page follows.
fn refresh(s: &mut State, keep: bool) {
    let p = &mut s.site_theme;
    let before = looked_at(p).map(|t| t.name.clone());
    p.rows = rows_for(p);
    let kept = keep.then(|| before.and_then(|n| p.rows.iter().position(|&i| p.themes[i].name == n))).flatten();
    p.at = kept.or_else(|| if query(p).is_empty() { current_row(p).or((!p.rows.is_empty()).then_some(0)) } else { (!p.rows.is_empty()).then_some(0) });
    p.reveal += 1;
    preview(s);
}

/// The page in the theme looked at: its name, or the site's own choice (pieces and all) on the
/// site's row and when nothing is looked at. Sent only when it changes.
fn preview(s: &mut State) {
    let p = &s.site_theme;
    let name = looked_at(p).map(|t| t.name.clone()).filter(|n| p.current.as_deref() != Some(n.as_str()));
    // Nothing was sent yet and the site's own look is wanted: the page already has it.
    if p.sent.is_none() && name.is_none() || p.sent.as_ref() == Some(&name) {
        return;
    }
    let params = match &name {
        Some(n) => json!({ "theme": { "name": n } }),
        None => json!({}),
    };
    s.site_theme.sent = Some(name);
    state::notify(s, "rubric/previewTheme", params);
}

/// Opens the picker in the writing pane's place, the site's theme looked at, and asks the server
/// for the list. A hidden pane comes back for it.
pub fn open(s: &mut State, tx: &mut Tx) {
    if s.site_theme.open || s.sites.open || s.current_site.is_none() || s.waiting_for_page {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::drawer::close_no_focus(s, tx);
    crate::look::close_panels(s);
    s.date_picker = None;
    s.site_settings.open = false;
    let title_had_focus = s.title_edit.focused;
    if s.split <= 0.0 || s.split >= 1.0 {
        s.site_theme.split_before = Some(s.split);
        toolbar::set_panes(s, toolbar::Panes::Both, tx);
    }
    let p = &mut s.site_theme;
    p.open = true;
    p.title_had_focus = title_had_focus;
    p.field = TextEdit::new("");
    p.order = None;
    p.order_req = None;
    p.order_failed = None;
    p.due = None;
    p.sent = None;
    refresh(s, false);
    s.site_theme.list_req = state::request(s, "rubric/themes", json!({ "site": true }));
    tx.focus(FIELD, false);
}

/// Closes the picker: the page goes back to the site's theme (written first, when `chosen` is
/// another theme), and the writing has the keys again where it had them.
fn close(s: &mut State, chosen: Option<String>, tx: &mut Tx) {
    if !s.site_theme.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    if let Some(name) = chosen.filter(|n| s.site_theme.current.as_deref() != Some(n.as_str()))
        && let Some(site) = s.current_site.clone()
    {
        match crate::settings::write_theme_line(&site, &name) {
            Ok(()) => s.site_theme.current = Some(name),
            Err(e) => crate::draft::flash(s, "Theme not saved", crate::draft::Tone::Warn, format!("rubric.md: {}", e.kind())),
        }
    }
    // After the write: the server reads rubric.md as it draws the site again, so no frame shows
    // the old theme between the one looked at and the one chosen.
    state::notify(s, "rubric/previewTheme", json!({}));
    let p = &mut s.site_theme;
    p.open = false;
    p.sent = None;
    p.list_req = None;
    p.order_req = None;
    p.due = None;
    if let Some(split) = p.split_before.take() {
        toolbar::set_panes(s, if split <= 0.0 { toolbar::Panes::Page } else { toolbar::Panes::Write }, tx);
    }
    if s.split > 0.0 {
        tx.focus(if s.site_theme.title_had_focus && s.post.is_managed() { "post-title" } else { "editor" }, false);
    }
}

/// Esc, the key again, or anything that takes the window elsewhere: the site as it was.
pub fn leave(s: &mut State, tx: &mut Tx) {
    close(s, None, tx);
}

/// Return or a press: the theme looked at is the site's.
pub fn choose(s: &mut State, tx: &mut Tx) {
    let Some(name) = looked_at(&s.site_theme).map(|t| t.name.clone()) else { return };
    close(s, Some(name), tx);
}

/// Opens or closes the picker.
pub fn toggle(s: &mut State, tx: &mut Tx) {
    if s.site_theme.open { leave(s, tx) } else { open(s, tx) }
}

/// Moves the look to row `at`, scrolled into view, and restyles the page.
fn walk_to(s: &mut State, at: usize, tx: &mut Tx) {
    let p = &mut s.site_theme;
    if p.rows.is_empty() {
        return;
    }
    let at = at.min(p.rows.len() - 1);
    p.at = Some(at);
    tx.scroll_into_view_in(LIST, row_key(&p.themes[p.rows[at]].name));
    preview(s);
}

/// The picker's keys, before the field's own editing: walking, choosing, leaving, and the
/// window's shortcuts (those that take the window elsewhere leave the picker first).
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.site_theme.open {
        return false;
    }
    if let Some(sc) = toolbar::shortcut(ev) {
        return match sc {
            Shortcut::SiteTheme => {
                leave(s, tx);
                true
            }
            // Nothing of the writing while it is hidden, and the app's own themes hang from it.
            Shortcut::Themes | Shortcut::PostDetails | Shortcut::WritingZoomIn | Shortcut::WritingZoomOut | Shortcut::WritingZoomReset | Shortcut::BothPanes => true,
            Shortcut::PageZoomIn | Shortcut::PageZoomOut | Shortcut::PageZoomReset | Shortcut::TogglePageWidth | Shortcut::OpenInBrowser | Shortcut::Save | Shortcut::Settings => toolbar::key(s, ev, tx),
            Shortcut::CloseWindow | Shortcut::Drawer | Shortcut::NewPost | Shortcut::Sites | Shortcut::WritingOnly | Shortcut::PageOnly | Shortcut::ReloadPage => {
                leave(s, tx);
                toolbar::key(s, ev, tx);
                true
            }
        };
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
        Key::Up if len > 0 => walk_to(s, if looking { at.saturating_sub(1) } else { 0 }, tx),
        Key::Down if len > 0 => walk_to(s, if looking { at + 1 } else { 0 }, tx),
        Key::PageUp if len > 0 => walk_to(s, at.saturating_sub(page), tx),
        Key::PageDown if len > 0 => walk_to(s, at + page, tx),
        Key::Home if len > 0 => walk_to(s, 0, tx),
        Key::End if len > 0 => walk_to(s, len - 1, tx),
        Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End | Key::Tab => {}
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
    if !q.is_empty() && filter(&p.themes, &q).is_empty() && orderable(&q) && !p.order.as_ref().is_some_and(|(w, _)| *w == q) && p.order_failed.as_deref() != Some(q.as_str()) {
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
            take_list(p, v);
            refresh(s, true);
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
    take_list(p, v);
    let order = parse_themes(v).iter().filter_map(|t| p.themes.iter().position(|o| o.name == t.name)).collect();
    p.order = Some((words, order));
    refresh(s, false);
    true
}

fn take_list(p: &mut Picker, v: &Value) {
    let themes = parse_themes(v);
    // The catalog's order is the one kept; an order by fit is its own rows.
    if p.themes.is_empty() || v.get("ranked").is_none() {
        p.themes = themes;
    }
    if let Some(cur) = v.get("current") {
        p.current = cur.get("name").and_then(Value::as_str).map(str::to_string);
        p.current_choice = cur.clone();
    }
}

/// Whether the press or the key that made this frame's view may need the row looked at scrolled
/// into view: answered by the view's marker, once.
fn revealer(s: &State) -> Option<El> {
    let p = &s.site_theme;
    let name = looked_at(p)?.name.clone();
    let n = p.reveal;
    Some(
        el().key(format!("site-theme-reveal-{n}")).absolute(0.0, 0.0).w(0.0).h(0.0)
            .on_mount(move |_: &mut State, tx| tx.scroll_into_view_in(LIST, row_key(&name))),
    )
}

/// The picker over the writing pane: the switch, the field, the line under it when it says
/// something, and the list.
pub fn view(s: &State) -> El {
    let c = s.look.palette;
    let kit = crate::kit(&c);
    let p = &s.site_theme;
    // The switch: Theme, and Colors, which is drawn and does nothing until it is built.
    let seg = |label: &str, on: bool| {
        row().key(format!("site-theme-seg-{}", label.to_lowercase())).grow(1.0).h_full().justify_center().center_y().radius(4.0)
            .fill(if on { c.pop } else { c.pop.alpha(0.0) })
            .border(1.0, if on { c.line } else { c.line.alpha(0.0) })
            .child(text(label.to_string()).font(fonts::ui(400.0)).color(if on { c.ink } else { c.ink3 }))
    };
    let switch = row().key("site-theme-switch").w(200.0).h(28.0).padding(2.0).gap(2.0).radius(6.0).fill(c.hover)
        .child(seg("Theme", true))
        .child(seg("Colors", false));
    let ordered = ordered(p);
    let (glyph, glyph_name) = if ordered { (&icons::ARROW_DOWN_WIDE_NARROW, "Ordered by fit") } else { (&icons::SEARCH, "Filter") };
    let input = text_input(&p.field, fonts::ui(400.0))
        .key(FIELD)
        .label("Filter or describe")
        .grow(1.0)
        .min_w(0.0)
        .color(c.ink)
        .caret(c.accent, c.accent.alpha(0.25))
        .placeholder("Filter or describe", c.ink3)
        .on_edit(|s: &mut State| &mut s.site_theme.field)
        .on_input_change(typed)
        .on_input_key(key);
    let field = row().key("site-theme-field-box").w_full().h(30.0).mt(8.0).pl(8.0).pr(9.0).gap(7.0).center_y().radius(6.0)
        .fill(c.pane).border(1.0, c.line)
        .child(icon(glyph, icons::PICKER).key("site-theme-field-icon").role("img").label(glyph_name).color(c.ink2))
        .child(input);
    let mut body = col().key("site-theme").absolute(0.0, 0.0).w_full().h_full().fill(c.pane).pt(10.0).px(8.0)
        // A press on the picker's ground keeps the field's keys and goes no further.
        .preserve_focus_on_press(true)
        .on_press(|_: &mut State| {})
        .child(switch)
        .child(field);
    if let Some(n) = note(p) {
        let (words, ink) = match n {
            Note::NoMatch => ("No match", c.ink3),
            Note::NotOrdered => ("Not ordered", c.ink2),
        };
        let mut line = row().key("site-theme-note").w_full().h(30.0).mt(6.0).pl(10.0).pr(4.0).gap(6.0).center_y()
            .child(text(words).key("site-theme-note-text").font(fonts::ui(400.0)).color(ink).grow(1.0));
        if n == Note::NotOrdered {
            let b = row().key("site-theme-retry").w(26.0).h(24.0).radius(5.0).center()
                .role("button")
                .label("Retry")
                .cursor(Cursor::Pointer)
                .preserve_focus_on_press(true)
                .on_press_tx(retry)
                .child(icon(&icons::ROTATE_CW, icons::PICKER).color(c.ink));
            line = line.child(tip::with::<State>(b, "site-theme-retry", Tip::new("Retry").side(rune::Side::Left)));
        }
        body = body.child(line);
    }
    let mut list = col().w_full().pr(4.0);
    for (n, &i) in p.rows.iter().enumerate() {
        list = list.child(row_view(s, &p.themes[i], n));
    }
    let viewport = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(list)
        .on_layout(|s: &mut State, rect| s.site_theme.list_h = rect[3]);
    body = body.child(crate::scroll_bar(&kit, LIST, viewport).w_full().grow(1.0).min_h(0.0).mt(6.0));
    if let Some(r) = revealer(s) {
        body = body.child(r);
    }
    body
}

fn row_view(s: &State, t: &Theme, n: usize) -> El {
    let c = s.look.palette;
    let p = &s.site_theme;
    let on = p.at == Some(n);
    let mut blocks = row().key(format!("site-theme-colors-{}", t.name)).clip_rounded(3.0).radius(3.0).border(1.0, c.line);
    for color in t.colors {
        blocks = blocks.child(el().w(8.0).h(14.0).fill(color));
    }
    let mut r = row().key(row_key(&t.name)).w_full().h(ROW).px(10.0).gap(10.0).center_y().radius(5.0)
        .role("button")
        .label(t.shown.clone())
        .fill(if on { c.hover } else { c.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press_tx(move |s: &mut State, tx| {
            s.site_theme.at = Some(n);
            choose(s, tx);
        })
        .child(blocks)
        .child(text(t.shown.clone()).font(fonts::ui(if on { 500.0 } else { 400.0 })).color(c.ink))
        .child(text(t.sentence.clone()).font(fonts::ui(400.0)).color(c.ink2).truncate().shrink().grow(1.0).min_w(0.0));
    if p.current.as_deref() == Some(t.name.as_str()) {
        r = r.child(icon(&icons::CHECK, icons::PICKER).key("site-theme-current").role("img").label("Current").color(c.ink2));
    }
    r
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
    fn a_filter_matches_names_as_shown_and_sentences_in_any_case() {
        let t = themes();
        assert_eq!(filter(&t, "MONO"), vec![1]);
        assert_eq!(filter(&t, "box d"), vec![2], "the name as shown, a space for its hyphen");
        assert_eq!(filter(&t, "warm"), vec![0, 2]);
        assert!(filter(&t, "qx").is_empty());
    }

    #[test]
    fn words_are_a_space_or_four_letters() {
        assert!(!orderable("qx"));
        assert!(!orderable("q1x2"));
        assert!(orderable("cozy"));
        assert!(orderable("a b"));
    }

    #[test]
    fn a_themes_colors_are_read_from_its_hex() {
        let t = themes();
        assert_eq!(t[0].colors[0], crate::theme::Rgb([0xf7, 0xf2, 0xe8]).color());
        assert_eq!(t[0].shown, "Paper");
        assert_eq!(t[2].shown, "Gruvbox dark");
    }
}

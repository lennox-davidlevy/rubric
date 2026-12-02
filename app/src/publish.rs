//! Publish: the site built to a folder by the server (`rubric/publish`), from a window of its own
//! that opens centered over the main window, as Settings does. The toolbar's `Publish` button (or
//! the View popover's row when the bar is narrow) opens and closes it.
//!
//! The main window keeps what the server answers (`Publish`, in `State`) and sends it to the
//! window as a `Snapshot`; the window sends back what was asked of it (`Ask`).

use std::path::{Path, PathBuf};

use rune::{Cursor, Cx, El, FileDialogOptions, Key, KeyEvent, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};
use serde_json::{Value, json};

use crate::fonts;
use crate::state::{self, State};
use crate::theme::{Look, Palette};
use crate::tip::{Tip, Tips};

/// The window's one size: the minimum and the maximum the same, so a tiling desktop floats it.
pub const WINDOW_WIDTH: f32 = 420.0;
pub const WINDOW_HEIGHT: f32 = 360.0;
/// Its top bar, as Settings'.
const BAR: f32 = 36.0;
/// A row of the window: the address, a page, the folder.
const ROW: f32 = 28.0;

/// Where the window opens, in physical desktop pixels: centered over the main window's content.
pub fn centered_over(content_position: (i32, i32), content_size: (u32, u32), scale: f64) -> (i32, i32) {
    let w = (f64::from(WINDOW_WIDTH) * scale).round() as i32;
    let h = (f64::from(WINDOW_HEIGHT) * scale).round() as i32;
    (
        content_position.0 + (content_size.0 as i32 - w) / 2,
        content_position.1 + ((content_size.1 as i32 - h) / 2).max(0),
    )
}

/// How the last Publish went, while the window is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Outcome {
    #[default]
    None,
    Done,
    /// Hugo's error, as one sentence.
    Failed(String),
    /// The folder holds files Rubric did not build.
    Refused,
}

/// A page that would be published with a problem.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub uri: String,
    pub title: String,
}

/// The main window's side: what the server answered, and the window's hooks (set in `main.rs`).
#[derive(Default)]
pub struct Publish {
    state_req: Option<i64>,
    run_req: Option<i64>,
    pub address: Option<String>,
    /// When the site was last published (the server's ISO time).
    pub at: Option<String>,
    pub problems: Vec<Problem>,
    pub outcome: Outcome,
    /// The window is open.
    pub open: bool,
    pub on_open: Option<Box<dyn Fn(&State)>>,
    pub on_close: Option<Box<dyn Fn()>>,
    pub on_sync: Option<Box<dyn Fn(&State)>>,
}

impl Publish {
    pub fn running(&self) -> bool {
        self.run_req.is_some()
    }
}

/// What the window asks of the main window.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Publish, to this folder first when one was typed and not yet taken.
    Publish(Option<PathBuf>),
    /// Keep this folder for the site.
    Folder(PathBuf),
    OpenFolder,
    /// `No address`: Site settings.
    Address,
    /// A page with a problem, by its uri.
    Page(String),
}

/// What the window shows, from the main window.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub look: Option<Look>,
    pub address: Option<String>,
    pub at: Option<String>,
    pub problems: Vec<Problem>,
    pub outcome: Outcome,
    pub running: bool,
    pub folder: Option<PathBuf>,
}

/// Whether there is a site to publish: one is open and its page is not still on its way.
pub fn ready(s: &State) -> bool {
    s.current_site.is_some() && !s.waiting_for_page
}

/// Whether the window is open.
pub fn open(s: &State) -> bool {
    s.publish.open
}

/// The folder Publish builds into: the one kept for the site, else its `public/`.
pub fn folder(s: &State) -> Option<PathBuf> {
    let site = crate::posts::site_root(s)?;
    Some(crate::sites::publish_folder(s, &site).unwrap_or_else(|| site.join("public")))
}

pub fn snapshot(s: &State) -> Snapshot {
    let p = &s.publish;
    Snapshot {
        look: Some(s.look.clone()),
        address: p.address.clone(),
        at: p.at.clone(),
        problems: p.problems.clone(),
        outcome: p.outcome.clone(),
        running: p.running(),
        folder: folder(s),
    }
}

/// Sends the window what it shows, while it is open.
pub fn sync(s: &State) {
    if s.publish.open
        && let Some(cb) = &s.publish.on_sync
    {
        cb(s);
    }
}

/// Opens the window (asking the server for the address, the time and the problems), or closes it
/// when open.
pub fn toggle(s: &mut State) {
    if s.publish.open {
        close(s);
        return;
    }
    if !ready(s) {
        return;
    }
    if s.settings_open {
        state::close_settings(s);
    }
    s.publish.outcome = Outcome::None;
    s.publish.state_req = state::request(s, "rubric/publishState", json!({}));
    s.publish.open = true;
    if let Some(cb) = &s.publish.on_open {
        cb(s);
    }
}

/// Closes the window from the main window.
pub fn close(s: &mut State) {
    s.publish.open = false;
    if let Some(cb) = &s.publish.on_close {
        cb();
    }
}

/// Another site: nothing of the last one's, and the window closed. The hooks stay.
pub fn reset(s: &mut State) {
    if s.publish.open {
        close(s);
    }
    let p = &mut s.publish;
    p.state_req = None;
    p.run_req = None;
    p.address = None;
    p.at = None;
    p.problems.clear();
    p.outcome = Outcome::None;
}

/// Saves the open document, then asks the server to publish to the site's folder. A save that
/// fails stops it: the toolbar's `Not saved` says so.
pub fn run(s: &mut State) {
    if s.publish.running() || !ready(s) || !state::save(s) {
        return;
    }
    let params = folder(s).map_or_else(|| json!({}), |f| json!({ "out": f.display().to_string() }));
    s.publish.outcome = Outcome::None;
    s.publish.run_req = state::request(s, "rubric/publish", params);
    sync(s);
}

/// The folder chosen for the site, kept in `sites.json`.
fn set_folder(s: &mut State, chosen: PathBuf) {
    if let Some(site) = crate::posts::site_root(s) {
        crate::sites::set_publish_folder(s, &site, chosen);
    }
    s.publish.outcome = Outcome::None;
    sync(s);
}

/// What the window asked.
pub fn asked(s: &mut State, ask: Ask, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    match ask {
        Ask::Publish(typed) => {
            if let Some(f) = typed {
                set_folder(s, f);
            }
            run(s);
        }
        Ask::Folder(f) => set_folder(s, f),
        Ask::OpenFolder => {
            if let Some(f) = folder(s) {
                crate::sites::show_folder(&f);
            }
        }
        Ask::Address => {
            close(s);
            crate::drawer::open(s, tx);
            crate::settings::open_site_settings(s, tx);
        }
        Ask::Page(uri) => {
            if let Some(path) = state::uri_path(&uri) {
                close(s);
                // The page opens in the writing's place, not behind Layout or the theme picker.
                crate::layout::leave(s, tx);
                crate::parts::leave(s, tx);
                crate::site_theme::leave(s, tx);
                state::switch_document(s, path, tx);
            }
        }
    }
}

fn problems_of(v: &Value) -> Vec<Problem> {
    v.get("problems").and_then(Value::as_array).map(|a| {
        a.iter().filter_map(|p| Some(Problem { uri: p.get("uri")?.as_str()?.to_string(), title: p.get("title")?.as_str()?.to_string() })).collect()
    }).unwrap_or_default()
}

/// Takes the answer to `rubric/publishState` or `rubric/publish`; false when `id` is neither.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    if s.publish.state_req == Some(id) {
        s.publish.state_req = None;
        if let Ok(v) = result {
            s.publish.address = v.get("address").and_then(Value::as_str).map(str::to_string);
            s.publish.at = v.get("at").and_then(Value::as_str).map(str::to_string);
            s.publish.problems = problems_of(v);
        }
        sync(s);
        return true;
    }
    if s.publish.run_req != Some(id) {
        return false;
    }
    s.publish.run_req = None;
    s.publish.outcome = match result {
        Ok(v) if v.get("refused").and_then(Value::as_bool) == Some(true) => Outcome::Refused,
        Ok(v) => match v.get("error").and_then(Value::as_str) {
            Some(e) => Outcome::Failed(sentence(e)),
            None => {
                s.publish.at = v.get("at").and_then(Value::as_str).map(str::to_string);
                s.publish.problems = problems_of(v);
                Outcome::Done
            }
        },
        Err(e) => Outcome::Failed(sentence(e)),
    };
    sync(s);
    true
}

/// An address as the window names it: no scheme, no trailing slash.
fn bare(address: &str) -> String {
    let a = address.split_once("://").map_or(address, |(_, rest)| rest);
    a.trim_end_matches('/').to_string()
}

/// Days from 1970-01-01 to a civil date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// An ISO time in UTC as seconds since 1970.
fn unix_secs(iso: &str) -> Option<i64> {
    let (date, time) = iso.split_once('T')?;
    let mut d = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.trim_end_matches('Z').split(':');
    let (h, min) = (t.next()?.parse::<i64>().ok()?, t.next()?.parse::<i64>().ok()?);
    let sec: f64 = t.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    Some(days_from_civil(y, m, day) * 86_400 + h * 3600 + min * 60 + sec as i64)
}

/// An ISO time in UTC (`2026-12-01T14:02:09.123Z`) as `9 June, 14:02` in the writer's own time,
/// with the year when it is not this one.
pub fn when(iso: &str) -> Option<String> {
    let tt: libc::time_t = unix_secs(iso)? as libc::time_t;
    // SAFETY: `tm` is plain data that `localtime_r` fills; both pointers are valid for the call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&tt, &mut tm).is_null() } {
        return None;
    }
    let day = format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday);
    let shown = crate::drawer::format_date(&day, crate::drawer::current_year())?;
    Some(format!("{shown}, {:02}:{:02}", tm.tm_hour, tm.tm_min))
}

/// Hugo's error as one sentence: its last cause, without Rubric's or Hugo's lead-in.
pub fn sentence(error: &str) -> String {
    let e = error.trim().trim_start_matches("Hugo could not build it:").trim();
    let last = e.rsplit(": ").find(|part| !part.trim().is_empty()).unwrap_or(e).trim();
    let last = last.trim_start_matches("ERROR").trim();
    let mut chars = last.chars();
    let mut out = match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect::<String>(),
        None => "Hugo stopped".to_string(),
    };
    if out.chars().count() > 90 {
        out = out.chars().take(89).collect::<String>() + "…";
    }
    out
}

/// `path` cut from the front to fit `room` points in the caption style, so its end shows.
fn fit_end(path: &str, room: f32) -> String {
    if crate::draft::ui_width(path, 12.0) <= room {
        return path.to_string();
    }
    let chars: Vec<char> = path.chars().collect();
    (1..chars.len())
        .map(|i| format!("…{}", chars[i..].iter().collect::<String>()))
        .find(|t| crate::draft::ui_width(t, 12.0) <= room)
        .unwrap_or_else(|| "…".into())
}

// The window.

/// The Publish window's own state: what the main window sent, and what is being typed or pointed
/// at here.
pub struct PublishWindow {
    pub look: Look,
    pub system_dark: bool,
    pub shown: Snapshot,
    /// The folder is being typed (no folder chooser answered).
    pub typing: bool,
    pub folder_edit: TextEdit,
    pub folder_error: Option<String>,
    pub hover: Option<String>,
    pub tips: Tips,
    pub to_main: Option<Box<dyn Fn(Ask)>>,
    pub on_hidden: Option<Box<dyn Fn()>>,
}

impl Default for PublishWindow {
    fn default() -> Self {
        let wanted = std::env::var("RUBRIC_APP_THEME").ok().filter(|v| !v.is_empty());
        PublishWindow {
            look: Look::load(crate::theme::config_dir(), wanted, crate::theme::Mode::from_env()),
            system_dark: false,
            shown: Snapshot::default(),
            typing: false,
            folder_edit: TextEdit::new(""),
            folder_error: None,
            hover: None,
            tips: Tips::default(),
            to_main: None,
            on_hidden: None,
        }
    }
}

impl crate::tip::HasTips for PublishWindow {
    fn tips(&mut self) -> &mut Tips {
        &mut self.tips
    }
}

impl PublishWindow {
    /// What the main window sent; a theme it carries is the window's too.
    pub fn apply(&mut self, mut snap: Snapshot) {
        if let Some(look) = snap.look.take() {
            self.look = look;
        }
        self.shown = snap;
    }

    /// The window closed (Esc, its close, or from the main window): nothing typed is kept, and the
    /// main window is told.
    pub fn on_closed(&mut self) {
        if let Some(cb) = &self.on_hidden {
            cb();
        }
        self.typing = false;
        self.folder_edit = TextEdit::new("");
        self.folder_error = None;
        self.hover = None;
    }

    fn ask(&self, ask: Ask) {
        if let Some(cb) = &self.to_main {
            cb(ask);
        }
    }

    /// Publish: a folder typed and not yet taken is the one published to.
    pub fn publish(&mut self, tx: &mut Tx) {
        if self.shown.running {
            return;
        }
        let raw = self.folder_edit.text.trim().to_string();
        let typed = if self.typing && !raw.is_empty() {
            match crate::sites::typed_folder(&raw) {
                Some(f) => Some(f),
                None => {
                    self.folder_error = Some(crate::sites::NOT_ABSOLUTE.into());
                    return;
                }
            }
        } else {
            None
        };
        if self.typing {
            self.typing = false;
            self.folder_error = None;
            tx.blur();
        }
        self.ask(Ask::Publish(typed));
    }

    /// `Change…`: the folder chooser, or a typed folder when no chooser answers.
    pub fn change(&mut self, tx: &mut Tx) {
        let start = self.shown.folder.clone().map(|f| if f.is_dir() { f } else { f.parent().map(Path::to_path_buf).unwrap_or(f) }).filter(|d| d.is_dir());
        let opts = FileDialogOptions { title: "Publish to".into(), directory: start, ..Default::default() };
        tx.open_folder(opts, |w: &mut PublishWindow, res, tx| match res {
            Ok(Some(path)) => w.ask(Ask::Folder(path)),
            Ok(None) => {}
            Err(_) => w.type_folder(tx),
        });
    }

    /// The folder as a field, with the keys.
    pub fn type_folder(&mut self, tx: &mut Tx) {
        self.typing = true;
        self.folder_error = None;
        let mut edit = TextEdit::new(self.shown.folder.as_deref().map(crate::sites::shorten_home).unwrap_or_default());
        let end = edit.text.len();
        edit.set_caret(end);
        self.folder_edit = edit;
        tx.focus("publish-folder-input", false);
    }

    /// Return in the typed folder: it is kept.
    fn take_typed(&mut self, tx: &mut Tx) {
        let raw = self.folder_edit.text.trim().to_string();
        if raw.is_empty() {
            self.typing = false;
            tx.blur();
            return;
        }
        match crate::sites::typed_folder(&raw) {
            Some(f) => {
                self.typing = false;
                self.folder_error = None;
                tx.blur();
                self.ask(Ask::Folder(f));
            }
            None => self.folder_error = Some(crate::sites::NOT_ABSOLUTE.into()),
        }
    }
}

/// The window's keys: Esc steps out of the typed folder, then closes; Ctrl+W closes; Return
/// publishes.
pub fn key(w: &mut PublishWindow, ev: &KeyEvent, tx: &mut Tx) -> bool {
    tx.color_motion(Spring::NONE);
    if ev.mods.cmd && !ev.mods.shift && !ev.mods.alt && ev.key == Key::Command('w') {
        w.on_closed();
        tx.close_window();
        return true;
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match ev.key {
        Key::Escape if w.typing => {
            w.typing = false;
            w.folder_error = None;
            tx.blur();
            true
        }
        Key::Escape => {
            w.on_closed();
            tx.close_window();
            true
        }
        Key::Enter if !w.typing => {
            w.publish(tx);
            true
        }
        _ => false,
    }
}

/// A row that acts when pressed, filled while the pointer is over it.
fn press_row(w: &PublishWindow, p: &Palette, key: String, label: String, ask: Ask) -> El {
    let on = w.hover.as_deref() == Some(key.as_str());
    let k = key.clone();
    row().key(key).w_full().h(ROW).px(8.0).center_y().radius(5.0)
        .role("button")
        .label(label.clone())
        .fill(if on { p.hover } else { p.pop.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .on_hover_change(move |w: &mut PublishWindow, over, tx| {
            tx.color_motion(Spring::NONE);
            if over {
                w.hover = Some(k.clone());
            } else if w.hover.as_deref() == Some(k.as_str()) {
                w.hover = None;
            }
        })
        .on_press(move |w: &mut PublishWindow| w.ask(ask.clone()))
        .child(text(label).font(fonts::ui(400.0)).color(p.ink).truncate().shrink())
}

/// A bordered button with words, as Settings' `Cancel`.
fn button(p: &Palette, key: &'static str, label: &'static str, press: impl Fn(&mut PublishWindow, &mut Tx) + 'static) -> El {
    row().key(key).h(crate::BUTTON).px(10.0).center_y().radius(6.0)
        .role("button")
        .label(label)
        .border(1.0, p.line)
        .cursor(Cursor::Pointer)
        .on_press_tx(press)
        .child(text(label).font(fonts::caption(400.0)).color(p.ink))
}

pub fn view(w: &PublishWindow, cx: &mut Cx<PublishWindow>) -> El {
    let sys_dark = cx.system_dark();
    let p = w.look.palette;
    let linux = cfg!(target_os = "linux");
    let snap = &w.shown;

    // Top bar: centered "Publish" and, on Linux, the round close, as Settings'.
    let mut bar = row().key("publish-bar").w_full().h(BAR).px(12.0).center_y().fill(p.pop)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .window_drag()
        .child(row().absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
            .child(text("Publish").font(fonts::ui(400.0)).color(p.ink)));
    if linux {
        let on = w.hover.as_deref() == Some("publish-close");
        bar = bar.child(el().grow(1.0)).child(
            row().key("publish-close").w(22.0).h(22.0).radius(11.0).center()
                .role("button")
                .label("Close")
                .fill(if on { p.line } else { p.hover })
                .cursor(Cursor::Pointer)
                .no_window_drag()
                .on_hover_change(|w: &mut PublishWindow, over, tx| {
                    tx.color_motion(Spring::NONE);
                    w.hover = over.then(|| "publish-close".into());
                })
                .on_press_tx(|w: &mut PublishWindow, tx| {
                    w.on_closed();
                    tx.close_window();
                })
                .child(icon(&crate::icons::X, crate::icons::SETTINGS_WINDOW).color(p.ink)),
        );
    }

    // The address, or `No address`, which opens Site settings; then how the last run went.
    let mut head = col().w_full().gap(2.0);
    head = head.child(match &snap.address {
        Some(a) => row().key("publish-address").w_full().h(ROW).px(8.0).center_y()
            .child(text(bare(a)).font(fonts::ui(400.0)).color(p.ink).truncate().shrink()),
        None => press_row(w, &p, "publish-no-address".into(), "No address".into(), Ask::Address),
    });
    match &snap.outcome {
        Outcome::Failed(why) => {
            head = head
                .child(row().key("publish-outcome").px(8.0).pt(6.0).child(text("Not published").font(fonts::ui(400.0)).color(p.ink)))
                .child(row().key("publish-why").w_full().px(8.0).child(text(why.clone()).font(fonts::caption(400.0)).color(p.ink2).wrap()));
        }
        Outcome::Refused => {
            head = head.child(row().key("publish-outcome").px(8.0).pt(6.0).child(text("Folder not empty").font(fonts::ui(400.0)).color(p.ink)));
        }
        Outcome::None | Outcome::Done => {
            if let Some(at) = snap.at.as_deref().and_then(when) {
                head = head.child(row().key("publish-at").px(8.0).child(text(format!("Published {at}")).font(fonts::caption(400.0)).color(p.ink2)));
            }
        }
    }

    // The pages with problems, a row each; they scroll when many.
    let mut pages = col().w_full().gap(2.0);
    for pr in &snap.problems {
        pages = pages.child(press_row(w, &p, format!("publish-page:{}", pr.uri), pr.title.clone(), Ask::Page(pr.uri.clone())));
    }
    let middle = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(pages);

    // The folder, `Change…`, and after a publish the icon that opens it; typed when no chooser answers.
    let folder_row = if w.typing {
        let input = text_input(&w.folder_edit, fonts::caption(400.0))
            .key("publish-folder-input")
            .label("Folder")
            .single_line()
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .placeholder("Folder", p.ink3)
            .on_edit(|w: &mut PublishWindow| &mut w.folder_edit)
            .on_submit(|w: &mut PublishWindow, tx| w.take_typed(tx))
            .on_input_key(key);
        row().w_full().gap(6.0).center_y()
            .child(row().grow(1.0).min_w(0.0).h(ROW).px(9.0).center_y().radius(6.0).fill(p.pane).border(1.0, p.line).child(input))
            .child(button(&p, "publish-folder-cancel", "Cancel", |w: &mut PublishWindow, tx| {
                w.typing = false;
                w.folder_error = None;
                tx.blur();
            }))
    } else {
        let open = snap.outcome == Outcome::Done;
        let shown = snap.folder.as_deref().map(crate::sites::shorten_home).unwrap_or_default();
        let room = WINDOW_WIDTH - 2.0 * 22.0 - 8.0 - 6.0 - 76.0 - if open { 34.0 } else { 0.0 };
        let mut r = row().w_full().gap(6.0).center_y().pl(8.0)
            .child(text(fit_end(&shown, room)).key("publish-folder").font(fonts::caption(400.0)).color(p.ink2).truncate().shrink().grow(1.0));
        if open {
            let b = row().key("publish-open-folder").w(28.0).h(crate::BUTTON).radius(6.0).center()
                .role("button")
                .label("Open folder")
                .border(1.0, p.line)
                .cursor(Cursor::Pointer)
                .on_press(|w: &mut PublishWindow| w.ask(Ask::OpenFolder))
                .child(icon(&crate::icons::FOLDER_OPEN, crate::icons::SETTINGS_WINDOW).color(p.ink));
            r = r.child(crate::tip::with::<PublishWindow>(b, "publish-open-folder", Tip::new("Open folder")));
        }
        r.child(button(&p, "publish-change", "Change…", |w: &mut PublishWindow, tx| w.change(tx)))
    };
    let mut folder = col().w_full().gap(4.0).child(folder_row);
    if w.typing && let Some(err) = &w.folder_error {
        folder = folder.child(row().key("publish-folder-error").pl(8.0).child(text(err.clone()).font(fonts::caption(400.0)).color(p.fail)));
    }

    // The one action, as the app's primary buttons are drawn.
    let label = if snap.running {
        "Publishing"
    } else if matches!(snap.outcome, Outcome::Failed(_)) {
        "Retry"
    } else {
        "Publish"
    };
    let mut go = row().key("publish-go").w_full().h(32.0).radius(6.0).center()
        .role("button")
        .label(label)
        .fill(if snap.running { p.hover } else { p.ink })
        .child(text(label).font(fonts::caption(400.0)).color(if snap.running { p.ink3 } else { p.ground }));
    go = if snap.running {
        go.disabled(true).on_press(|_: &mut PublishWindow| {})
    } else {
        go.cursor(Cursor::Pointer).on_press_tx(|w: &mut PublishWindow, tx| w.publish(tx))
    };

    let mut body = col().key("publish-body").w_full().grow(1.0).min_h(0.0).pt(14.0).px(22.0).pb(22.0).gap(10.0).child(head);
    if !snap.problems.is_empty() {
        body = body.child(el().w_full().h(1.0).fill(p.line));
    }
    body = body.child(middle)
        .child(el().w_full().h(1.0).fill(p.line))
        .child(folder)
        .child(go);

    let mut root = col().key("publish-window").w_full().h_full().fill(p.pop)
        .border(if linux { 1.0 } else { 0.0 }, p.line)
        .child(bar)
        .child(body);
    // The system's dark appearance, on the frame it flips.
    if w.system_dark != sys_dark {
        root = root.child(
            el().key(format!("publish-sys-dark-{sys_dark}")).absolute(0.0, 0.0).w(0.0).h(0.0)
                .on_mount(move |w: &mut PublishWindow, tx| {
                    tx.color_motion(Spring::NONE);
                    w.system_dark = sys_dark;
                    w.look.apply_system_dark(sys_dark);
                }),
        );
    }
    crate::at_once(rune_kit::root(root, crate::tip::layer::<PublishWindow>(&w.tips, &p)))
}

/// For `--window publish --snap`: the window after `outcome`, with an address unless `problems`,
/// which lists two pages and no address instead.
pub fn scene(w: &mut PublishWindow, outcome: Outcome, problems: bool) {
    w.shown = Snapshot {
        look: None,
        address: (!problems).then(|| "https://firstkitchen.blog/".into()),
        at: Some("2026-12-01T14:02:00.000Z".into()),
        problems: if problems {
            vec![
                Problem { uri: "file:///scene/burnt-rice.md".into(), title: "Burnt rice, again".into() },
                Problem { uri: "file:///scene/about.md".into(), title: "About".into() },
            ]
        } else {
            Vec::new()
        },
        outcome,
        running: false,
        folder: Some(PathBuf::from(format!("{}/Sites/first-kitchen/public", std::env::var("HOME").unwrap_or_default()))),
    };
}

/// The window's `--snap` scenes.
pub const SCENES: &[(&str, fn(&mut PublishWindow))] = &[
    ("never", |w| {
        scene(w, Outcome::None, false);
        w.shown.at = None;
    }),
    ("published", |w| scene(w, Outcome::Done, false)),
    ("problems", |w| scene(w, Outcome::None, true)),
    ("failed", |w| scene(w, Outcome::Failed(sentence("Hugo could not build it: ERROR render failed: template: _partials/parts/quote.html:3:5: can't evaluate field Size in type string")), false)),
    ("refused", |w| scene(w, Outcome::Refused, false)),
    ("publishing", |w| {
        scene(w, Outcome::None, false);
        w.shown.running = true;
    }),
    ("typed", |w| {
        scene(w, Outcome::None, false);
        w.typing = true;
        w.folder_edit = TextEdit::new("site-out");
        w.folder_error = Some(crate::sites::NOT_ABSOLUTE.into());
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hugos_error_comes_down_to_its_last_cause() {
        let e = r#"Hugo could not build it: ERROR render of "/posts/x" failed: execute of template failed: can't evaluate field Foo in type page.Page"#;
        assert_eq!(sentence(e), "Can't evaluate field Foo in type page.Page");
        assert!(sentence(&"x".repeat(200)).chars().count() <= 90);
    }

    #[test]
    fn the_servers_time_is_read_to_the_second() {
        assert_eq!(unix_secs("2020-06-09T14:02:30.500Z"), Some(1_591_711_350));
        assert_eq!(unix_secs("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_secs("not a time"), None);
    }

    #[test]
    fn an_address_is_named_without_its_scheme() {
        assert_eq!(bare("https://example.org/blog/"), "example.org/blog");
    }

    #[test]
    fn the_window_opens_centered_over_the_main_window() {
        assert_eq!(centered_over((100, 50), (1840, 1480), 2.0), (100 + (1840 - 840) / 2, 50 + (1480 - 720) / 2));
    }
}

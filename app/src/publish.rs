//! Publish: the site built to a folder by the server (`rubric/publish`), from a window of its own
//! that opens centered over the main window, as Settings does. The toolbar's `Publish` button (or
//! the View popover's row when the bar is narrow) opens and closes it. Where it goes is Site
//! settings'; this window is the act: the open draft in or out, what goes with it, the last
//! publish, and `Publish`. A build is never stopped partway: a Hugo killed mid-build leaves a
//! folder the next publish refuses.
//!
//! The main window keeps what the server answers (`Publish`, in `State`) and sends it to the
//! window as a `Snapshot`; the window sends back what was asked of it (`Ask`).

use std::path::PathBuf;
use std::time::Instant;

use rune::{Cursor, Cx, El, Key, KeyEvent, ScrollSpec, Spring, Tx, col, el, icon, row, text};

use crate::chrome;
use serde_json::{Value, json};

use crate::fonts;
use crate::state::{self, State};
use crate::theme::{Look, Palette};
use crate::tip::Tips;

/// The window's one size: the minimum and the maximum the same, so a tiling desktop floats it.
pub const WINDOW_WIDTH: f32 = 420.0;
pub const WINDOW_HEIGHT: f32 = 360.0;
/// A row of the window: a page with a problem.
const ROW: f32 = 28.0;
/// The label column.
const LABEL: f32 = 76.0;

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
    /// When the site was last published (the server's ISO time).
    pub at: Option<String>,
    pub problems: Vec<Problem>,
    /// What goes and what is left out, once the server said.
    pub counts: Option<Counts>,
    /// The open post is a draft and goes with this publish.
    pub include: bool,
    /// When the build running started.
    pub started: Option<Instant>,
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

/// How many posts and pages go, and how many drafts stay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub posts: u64,
    pub pages: u64,
    pub drafts: u64,
}

/// What the window asks of the main window.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Publish,
    OpenFolder,
    /// `Change…`: Site settings.
    Change,
    /// The open draft goes (`true`) or is left out.
    Include(bool),
    /// A page with a problem, by its uri.
    Page(String),
}

/// What the window shows, from the main window.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub look: Option<Look>,
    pub at: Option<String>,
    pub problems: Vec<Problem>,
    pub outcome: Outcome,
    pub running: bool,
    pub started: Option<Instant>,
    pub folder: Option<PathBuf>,
    /// The open post's title, when it is a draft.
    pub draft: Option<String>,
    pub include: bool,
    pub counts: Option<Counts>,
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

/// The open post's title, when its front matter says `draft: true`.
pub fn open_draft(s: &State) -> Option<String> {
    s.post.details().filter(|d| d.draft).map(|_| s.title.clone())
}

pub fn snapshot(s: &State) -> Snapshot {
    let p = &s.publish;
    Snapshot {
        look: Some(s.look.clone()),
        at: p.at.clone(),
        problems: p.problems.clone(),
        outcome: p.outcome.clone(),
        running: p.running(),
        started: p.started,
        folder: folder(s),
        draft: open_draft(s),
        include: p.include,
        counts: p.counts,
    }
}

/// Asks the server what goes, counting the open draft as going while it is included.
fn ask_state(s: &mut State) {
    let params = if s.publish.include && open_draft(s).is_some() { json!({ "include": s.uri }) } else { json!({}) };
    s.publish.state_req = state::request(s, "rubric/publishState", params);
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
    if s.site_settings.open {
        crate::settings::close_site_settings(s);
    }
    s.publish.outcome = Outcome::None;
    s.publish.include = false;
    ask_state(s);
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
    p.at = None;
    p.problems.clear();
    p.counts = None;
    p.include = false;
    p.started = None;
    p.outcome = Outcome::None;
}

/// Saves the open document, then asks the server to publish to the site's folder. An included
/// draft loses its `draft: true` first, in the same save. A save that fails stops it: the
/// toolbar's `Not saved` says so.
pub fn run(s: &mut State) {
    if s.publish.running() || !ready(s) {
        return;
    }
    if s.publish.include
        && open_draft(s).is_some()
        && let Some(fm) = s.post.front_matter_mut()
        && fm.set_draft(false)
    {
        state::details_changed_quiet(s);
    }
    if !state::save(s) {
        return;
    }
    s.publish.include = false;
    let params = folder(s).map_or_else(|| json!({}), |f| json!({ "out": f.display().to_string() }));
    s.publish.outcome = Outcome::None;
    s.publish.started = Some(Instant::now());
    s.publish.run_req = state::request(s, "rubric/publish", params);
    sync(s);
}

/// What the window asked.
pub fn asked(s: &mut State, ask: Ask, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    match ask {
        Ask::Publish => run(s),
        Ask::OpenFolder => {
            if let Some(f) = folder(s) {
                crate::sites::show_folder(&f);
            }
        }
        Ask::Change => {
            close(s);
            crate::settings::open_site_settings(s, tx);
        }
        Ask::Include(on) => {
            s.publish.include = on;
            ask_state(s);
            sync(s);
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
            s.publish.at = v.get("at").and_then(Value::as_str).map(str::to_string);
            s.publish.problems = problems_of(v);
            let n = |k: &str| v.get(k).and_then(Value::as_u64);
            s.publish.counts = match (n("posts"), n("pages"), n("drafts")) {
                (Some(posts), Some(pages), Some(drafts)) => Some(Counts { posts, pages, drafts }),
                _ => None,
            };
        }
        sync(s);
        return true;
    }
    if s.publish.run_req != Some(id) {
        return false;
    }
    s.publish.run_req = None;
    s.publish.started = None;
    s.publish.outcome = match result {
        Ok(v) if v.get("refused").and_then(Value::as_bool) == Some(true) => Outcome::Refused,
        Ok(v) => match v.get("error").and_then(Value::as_str) {
            Some(e) => Outcome::Failed(sentence(e)),
            None => {
                s.publish.at = v.get("at").and_then(Value::as_str).map(str::to_string);
                s.publish.problems = problems_of(v);
                // What goes has changed: an included draft is a post now.
                ask_state(s);
                Outcome::Done
            }
        },
        Err(e) => Outcome::Failed(sentence(e)),
    };
    sync(s);
    true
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

/// The Publish window's own state: what the main window sent, and what the pointer is over.
pub struct PublishWindow {
    pub look: Look,
    pub system_dark: bool,
    pub shown: Snapshot,
    /// The seconds the running build has taken, as last drawn.
    pub secs: u64,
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
            secs: 0,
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
        self.secs = snap.started.map_or(0, |t| t.elapsed().as_secs());
        self.shown = snap;
    }

    /// The window closed (Esc, its close, or from the main window): the main window is told.
    pub fn on_closed(&mut self) {
        if let Some(cb) = &self.on_hidden {
            cb();
        }
        self.hover = None;
    }

    fn ask(&self, ask: Ask) {
        if let Some(cb) = &self.to_main {
            cb(ask);
        }
    }

    pub fn publish(&mut self) {
        if !self.shown.running {
            self.ask(Ask::Publish);
        }
    }
}

/// While a build runs, once a second: its time goes up.
pub fn poll(w: &mut PublishWindow, _clock: f64, tx: &mut Tx) -> bool {
    let Some(started) = w.shown.started.filter(|_| w.shown.running) else { return false };
    let secs = started.elapsed().as_secs();
    tx.wake_after(std::time::Duration::from_millis(1000 - (started.elapsed().subsec_millis() as u64).min(999)));
    if secs == w.secs {
        return false;
    }
    w.secs = secs;
    true
}

/// The window's keys: Esc and Ctrl+W close; Return publishes.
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
        Key::Escape => {
            w.on_closed();
            tx.close_window();
            true
        }
        Key::Enter => {
            w.publish();
            true
        }
        _ => false,
    }
}

/// A row that acts when pressed, filled while the pointer is over it.
fn press_row(w: &PublishWindow, p: &Palette, key: String, label: String, ask: Ask) -> El {
    let on = w.hover.as_deref() == Some(key.as_str());
    let k = key.clone();
    row().key(key).w_full().h(ROW).px(8.0).center_y().radius(6.0)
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

/// A row of the window: its label in the left column, `body` beside it, a hairline under.
fn section(key: &str, label: &str, body: El, p: &Palette) -> El {
    row().key(key.to_string()).w_full().py(12.0).px(20.0).gap(12.0).items_start()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .child(row().w(LABEL).h(28.0).center_y().child(text(label.to_string()).font(fonts::caption(400.0)).color(p.ink2)))
        .child(col().grow(1.0).min_w(0.0).gap(2.0).child(body))
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What goes, in one line: `11 posts · 3 pages`.
pub fn going(c: &Counts) -> String {
    format!("{} · {}", plural(c.posts, "post", "posts"), plural(c.pages, "page", "pages"))
}

/// What stays: `2 drafts left out`, or nothing.
pub fn left_out(c: &Counts) -> Option<String> {
    (c.drafts > 0).then(|| format!("{} left out", plural(c.drafts, "draft", "drafts")))
}

pub fn view(w: &PublishWindow, cx: &mut Cx<PublishWindow>) -> El {
    let sys_dark = cx.system_dark();
    let p = w.look.palette;
    let linux = cfg!(target_os = "linux");
    let snap = &w.shown;

    let close = linux.then(|| {
        chrome::close("publish-close", w.hover.as_deref() == Some("publish-close"), &p)
            .on_hover_change(|w: &mut PublishWindow, over, tx| {
                tx.color_motion(Spring::NONE);
                w.hover = over.then(|| "publish-close".into());
            })
            .on_press_tx(|w: &mut PublishWindow, tx| {
                w.on_closed();
                tx.close_window();
            })
    });
    let bar = chrome::window_bar("publish-bar", "Publish", close, &p);

    // `To`: the folder, `Change…`, and after a publish `Open`.
    let done = snap.outcome == Outcome::Done;
    let shown = snap.folder.as_deref().map(crate::sites::shorten_home).unwrap_or_default();
    let room = WINDOW_WIDTH - 40.0 - LABEL - 12.0 - 84.0 - if done { 70.0 } else { 0.0 };
    let mut to = row().w_full().gap(6.0).center_y()
        .child(text(fit_end(&shown, room)).key("publish-folder").font(fonts::ui(400.0)).color(p.ink).truncate().shrink().grow(1.0).min_w(0.0));
    if done {
        to = to.child(chrome::secondary("publish-open-folder", "Open", None, &p).on_press(|w: &mut PublishWindow| w.ask(Ask::OpenFolder)));
    }
    to = to.child(chrome::secondary("publish-change", "Change…", None, &p).on_press(|w: &mut PublishWindow| w.ask(Ask::Change)));

    let mut body = col().key("publish-body").w_full()
        .child(section("publish-to", "To", to, &p));

    // The open post, when it is a draft: in or out.
    if let Some(title) = &snap.draft {
        let seg = chrome::segmented::<PublishWindow>(
            "publish-draft",
            &[chrome::Choice::words("Leave out"), chrome::Choice::words("Include")],
            usize::from(snap.include),
            false,
            &p,
            |w, n, _| w.ask(Ask::Include(n == 1)),
        );
        let r = row().w_full().gap(8.0).center_y()
            .child(text(title.clone()).key("publish-draft-title").font(fonts::ui(400.0)).color(p.ink).truncate().shrink().grow(1.0).min_w(0.0))
            .child(seg);
        body = body.child(section("publish-draft-row", "Draft", r, &p));
    }

    // What goes with it.
    if let Some(c) = &snap.counts {
        let mut with = col().w_full().gap(2.0)
            .child(row().h(28.0).center_y().child(text(going(c)).key("publish-going").font(fonts::ui(400.0)).color(p.ink)));
        if let Some(out) = left_out(c) {
            with = with.child(text(out).key("publish-left-out").font(fonts::caption(400.0)).color(p.ink3));
        }
        body = body.child(section("publish-with", "With it", with, &p));
    }

    // The pages that would go with a problem, a row each; they scroll when many.
    if !snap.problems.is_empty() {
        let mut pages = col().w_full().gap(2.0);
        for pr in &snap.problems {
            pages = pages.child(press_row(w, &p, format!("publish-page:{}", pr.uri), pr.title.clone(), Ask::Page(pr.uri.clone())));
        }
        body = body.child(section("publish-problems", "Problems", pages, &p));
    }

    let last = snap.at.as_deref().and_then(when).unwrap_or_else(|| "Never".into());
    body = body.child(section("publish-last", "Last", row().h(28.0).center_y().child(text(last).key("publish-at").font(fonts::ui(400.0)).color(p.ink2)), &p));

    // How it went, then the one action.
    let status: El = if snap.running {
        text(format!("Building · {} s", w.secs)).key("publish-outcome").font(fonts::ui(400.0)).color(p.ink2)
    } else {
        match &snap.outcome {
            Outcome::Done => row().key("publish-outcome").gap(6.0).center_y()
                .child(icon(&crate::icons::CHECK, crate::icons::PICKER).color(p.ink))
                .child(text("Published").font(fonts::ui(400.0)).color(p.ink)),
            Outcome::Failed(why) => col().key("publish-outcome").gap(2.0).min_w(0.0)
                .child(text("Not published").font(fonts::ui(400.0)).color(p.ink))
                .child(text(why.clone()).key("publish-why").font(fonts::caption(400.0)).color(p.ink2).wrap()),
            Outcome::Refused => text("Folder not empty").key("publish-outcome").font(fonts::ui(400.0)).color(p.ink),
            Outcome::None => el(),
        }
    };
    let label = if matches!(snap.outcome, Outcome::Failed(_)) && !snap.running { "Retry" } else { "Publish" };
    let go = chrome::primary("publish-go", label, !snap.running, &p);
    let go = if snap.running { go.on_press(|_: &mut PublishWindow| {}) } else { go.on_press(|w: &mut PublishWindow| w.publish()) };
    let foot = row().key("publish-foot").w_full().px(20.0).py(14.0).gap(12.0).center_y()
        .child(row().grow(1.0).min_w(0.0).child(status))
        .child(go);

    let mut root = col().key("publish-window").w_full().h_full().fill(p.pop)
        .border(if linux { 1.0 } else { 0.0 }, p.line)
        .child(bar)
        // The rows scroll when many; the foot and `Publish` stay in view.
        .child(col().key("publish-scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(body))
        .child(foot);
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

/// For `--window publish --snap`: the window after `outcome`, with the open post a draft when
/// `draft`, and two pages with problems when `problems`.
pub fn scene(w: &mut PublishWindow, outcome: Outcome, problems: bool) {
    w.shown = Snapshot {
        look: None,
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
        started: None,
        folder: Some(PathBuf::from(format!("{}/Sites/first-kitchen/public", std::env::var("HOME").unwrap_or_default()))),
        draft: None,
        include: false,
        counts: Some(Counts { posts: 11, pages: 3, drafts: 2 }),
    };
}

/// The window's `--snap` scenes.
pub const SCENES: &[(&str, fn(&mut PublishWindow))] = &[
    ("never", |w| {
        scene(w, Outcome::None, false);
        w.shown.at = None;
        w.shown.counts = Some(Counts { posts: 1, pages: 1, drafts: 0 });
    }),
    ("draft", |w| {
        scene(w, Outcome::None, false);
        w.shown.draft = Some("Burnt rice, again".into());
    }),
    ("draft-included", |w| {
        scene(w, Outcome::None, false);
        w.shown.draft = Some("Burnt rice, again".into());
        w.shown.include = true;
        w.shown.counts = Some(Counts { posts: 12, pages: 3, drafts: 1 });
    }),
    ("published", |w| scene(w, Outcome::Done, false)),
    ("problems", |w| scene(w, Outcome::None, true)),
    ("failed", |w| scene(w, Outcome::Failed(sentence("Hugo could not build it: ERROR render failed: template: _partials/parts/quote.html:3:5: can't evaluate field Size in type string")), false)),
    ("refused", |w| scene(w, Outcome::Refused, false)),
    ("publishing", |w| {
        scene(w, Outcome::None, false);
        w.shown.running = true;
        w.secs = 3;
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
    fn the_window_opens_centered_over_the_main_window() {
        assert_eq!(centered_over((100, 50), (1840, 1480), 2.0), (100 + (1840 - 840) / 2, 50 + (1480 - 720) / 2));
    }
}

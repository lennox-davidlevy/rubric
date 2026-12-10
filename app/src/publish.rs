//! Publish: the site built to a folder, or deployed to Vercel, by the server (`rubric/publish`), from a window of its own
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

use rune::{Align, Cursor, Cx, El, Icon, Key, KeyEvent, ScrollSpec, Side, Spring, Tx, col, el, icon, row, text};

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
/// The destination button and its menu.
const MENU_WIDTH: f32 = 168.0;
const MENU_HEIGHT: f32 = 184.0;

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

/// Where Publish sends the site. `Folder` and `Vercel` publish; the others are listed, not
/// configured yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Folder,
    Vercel,
    Cloudflare,
    Netlify,
    GitHub,
    GitLab,
    Render,
    Aws,
    Custom,
}

impl Target {
    /// Every destination, in the menu's order.
    pub const ALL: [Target; 9] = [
        Target::Folder,
        Target::Vercel,
        Target::Cloudflare,
        Target::Netlify,
        Target::GitHub,
        Target::GitLab,
        Target::Render,
        Target::Aws,
        Target::Custom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Target::Folder => "Folder",
            Target::Vercel => "Vercel",
            Target::Cloudflare => "Cloudflare",
            Target::Netlify => "Netlify",
            Target::GitHub => "GitHub",
            Target::GitLab => "GitLab",
            Target::Render => "Render",
            Target::Aws => "AWS",
            Target::Custom => "Custom",
        }
    }

    pub fn icon(self) -> &'static Icon {
        match self {
            Target::Folder => &crate::icons::FOLDER,
            Target::Vercel => crate::marks::of("vercel"),
            Target::Cloudflare => crate::marks::of("cloudflare"),
            Target::Netlify => crate::marks::of("netlify"),
            Target::GitHub => crate::marks::of("github"),
            Target::GitLab => crate::marks::of("gitlab"),
            Target::Render => crate::marks::of("render"),
            Target::Aws => crate::marks::of("aws"),
            Target::Custom => &crate::icons::SQUARE_TERMINAL,
        }
    }

    /// Its place in `ALL`.
    pub fn index(self) -> usize {
        Target::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    /// `rubric/publish` can send the site here: the folder always, Vercel with a token.
    pub fn publishes(self, vercel_ready: bool) -> bool {
        match self {
            Target::Folder => true,
            Target::Vercel => vercel_ready,
            _ => false,
        }
    }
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
    /// Published files changed since the last folder publish.
    pub folder_changed: bool,
    pub problems: Vec<Problem>,
    /// What goes and what is left out, once the server said.
    pub counts: Option<Counts>,
    /// The open post is a draft and goes with this publish.
    pub include: bool,
    /// When the build running started.
    pub started: Option<Instant>,
    pub outcome: Outcome,
    /// Where the next publish goes.
    pub target: Target,
    /// The server can deploy to Vercel: it has a token.
    pub vercel_ready: bool,
    /// The site's Vercel project, and its address and time once deployed.
    pub vercel_project: Option<String>,
    pub vercel_url: Option<String>,
    pub vercel_at: Option<String>,
    /// Published files changed since the last Vercel publish.
    pub vercel_changed: bool,
    /// A non-draft page with edits was saved and the server has not said since whether the site
    /// is behind: the dot stays as the unsaved edits had it until it does.
    pub saved_unanswered: bool,
    /// A publish finished in this run of the app.
    pub published_now: bool,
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
    /// `Open` beside the Vercel address.
    OpenUrl,
    /// `Folder` or `Vercel`.
    Target(Target),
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
    pub target: Target,
    pub vercel_ready: bool,
    pub vercel_project: Option<String>,
    pub vercel_url: Option<String>,
    pub vercel_at: Option<String>,
    pub folder_changed: bool,
    pub vercel_changed: bool,
    /// The open non-draft document has unsaved edits.
    pub dirty_open: bool,
}

impl Snapshot {
    /// `Publish` can go: nothing running, and a Vercel publish has its token.
    pub fn can_publish(&self) -> bool {
        !self.running && self.target.publishes(self.vercel_ready)
    }

    /// The selected destination was published before and has changes since.
    pub fn has_unpublished(&self) -> bool {
        match self.target {
            Target::Folder => self.at.is_some() && (self.folder_changed || self.dirty_open),
            Target::Vercel => self.vercel_at.is_some() && (self.vercel_changed || self.dirty_open),
            _ => false,
        }
    }
}

/// What the toolbar's `Publish` button says about the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Never published, or published before this run with nothing new since: `globe`.
    Quiet,
    /// Published in this run, nothing new since: `globe-check`.
    Published,
    /// Changes since the last publish: `globe-plus` and an ink outline.
    Changed,
}

pub fn toolbar_mark(s: &State) -> Mark {
    if toolbar_dot(s) {
        Mark::Changed
    } else if s.publish.published_now && !s.publish.running() {
        Mark::Published
    } else {
        Mark::Quiet
    }
}

/// Whether the toolbar's `Publish` button shows unpublished changes: true when the site's
/// most recently published destination has changes on disk or unsaved edits in a non-draft page.
pub fn toolbar_dot(s: &State) -> bool {
    if !ready(s) || s.publish.running() {
        return false;
    }
    let dirty_open = edits_unanswered(s);
    match (&s.publish.at, &s.publish.vercel_at) {
        (Some(f), Some(v)) if v >= f => s.publish.vercel_changed || dirty_open,
        (None, Some(_)) => s.publish.vercel_changed || dirty_open,
        (Some(_), _) => s.publish.folder_changed || dirty_open,
        (None, None) => false,
    }
}

/// Edits to a non-draft page that the server's status does not count yet: unsaved, or saved and
/// not answered.
fn edits_unanswered(s: &State) -> bool {
    s.publish.saved_unanswered || (!state::clean(s) && open_draft(s).is_none())
}

/// The open document was written to disk: when it held edits to a non-draft page, the dot holds
/// until the server's next `rubric/publishStatus`, which `didSave` asks for.
pub fn saved(s: &mut State, had_edits: bool) {
    if had_edits && s.client.is_some() {
        s.publish.saved_unanswered = true;
    }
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
        target: p.target,
        vercel_ready: p.vercel_ready,
        vercel_project: p.vercel_project.clone(),
        vercel_url: p.vercel_url.clone(),
        vercel_at: p.vercel_at.clone(),
        folder_changed: p.folder_changed,
        vercel_changed: p.vercel_changed,
        dirty_open: edits_unanswered(s),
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
    p.folder_changed = false;
    p.problems.clear();
    p.counts = None;
    p.include = false;
    p.started = None;
    p.outcome = Outcome::None;
    p.target = Target::Folder;
    p.vercel_ready = false;
    p.vercel_project = None;
    p.vercel_url = None;
    p.vercel_at = None;
    p.vercel_changed = false;
    p.saved_unanswered = false;
    p.published_now = false;
}

/// Saves the open document, then asks the server to publish to the site's folder or to Vercel.
/// An included draft loses its `draft: true` first, in the same save. A save that fails stops
/// it: the toolbar's `Not saved` says so. Vercel with no token does nothing.
pub fn run(s: &mut State) {
    if s.publish.running() || !ready(s) || !s.publish.target.publishes(s.publish.vercel_ready) {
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
    let params = match s.publish.target {
        Target::Vercel => json!({ "target": "vercel" }),
        _ => folder(s).map_or_else(|| json!({}), |f| json!({ "out": f.display().to_string() })),
    };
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
        Ask::OpenUrl => {
            if let Some(url) = &s.publish.vercel_url {
                crate::sites::open_url(url);
            }
        }
        Ask::Target(t) => {
            if !s.publish.running() {
                s.publish.target = t;
                s.publish.outcome = Outcome::None;
                sync(s);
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
                // The page opens in the writing's place, not behind Parts or the theme picker.
                crate::parts::leave(s, tx);
                crate::site_theme::leave(s, tx);
                // rubric.md opens whole, as Rubric, never as a post.
                if crate::posts::site_root(s).is_some_and(|root| root.join("rubric.md") == path) {
                    state::open_rubric(s, None, tx);
                } else {
                    state::switch_document(s, path, tx);
                }
            }
        }
    }
}

fn problems_of(v: &Value) -> Vec<Problem> {
    v.get("problems").and_then(Value::as_array).map(|a| {
        a.iter().filter_map(|p| Some(Problem { uri: p.get("uri")?.as_str()?.to_string(), title: p.get("title")?.as_str()?.to_string() })).collect()
    }).unwrap_or_default()
}

/// Takes the server's `rubric/publishStatus` notification; true when anything shown changed.
pub fn status_notified(s: &mut State, v: &Value) -> bool {
    let at = v.get("at").and_then(Value::as_str).map(str::to_string);
    let folder_changed = v.get("changed").and_then(Value::as_bool).unwrap_or(false);
    let vercel = v.get("vercel");
    let vercel_at = vercel.and_then(|o| o.get("at")).and_then(Value::as_str).map(str::to_string);
    let vercel_changed = vercel.and_then(|o| o.get("changed")).and_then(Value::as_bool).unwrap_or(false);
    let p = &mut s.publish;
    let diff = p.at != at || p.folder_changed != folder_changed || p.vercel_at != vercel_at || p.vercel_changed != vercel_changed || p.saved_unanswered;
    p.saved_unanswered = false;
    p.at = at;
    p.folder_changed = folder_changed;
    p.vercel_at = vercel_at;
    p.vercel_changed = vercel_changed;
    if diff {
        sync(s);
    }
    diff
}

/// Takes the answer to `rubric/publishState` or `rubric/publish`; false when `id` is neither.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    if s.publish.state_req == Some(id) {
        s.publish.state_req = None;
        if let Ok(v) = result {
            s.publish.at = v.get("at").and_then(Value::as_str).map(str::to_string);
            s.publish.folder_changed = v.get("changed").and_then(Value::as_bool).unwrap_or(false);
            s.publish.problems = problems_of(v);
            let n = |k: &str| v.get(k).and_then(Value::as_u64);
            s.publish.counts = match (n("posts"), n("pages"), n("drafts")) {
                (Some(posts), Some(pages), Some(drafts)) => Some(Counts { posts, pages, drafts }),
                _ => None,
            };
            let vercel = v.get("vercel");
            let word = |k: &str| vercel.and_then(|o| o.get(k)).and_then(Value::as_str).map(str::to_string);
            s.publish.vercel_ready = vercel.and_then(|o| o.get("ready")).and_then(Value::as_bool).unwrap_or(false);
            s.publish.vercel_project = word("project");
            s.publish.vercel_url = word("url");
            s.publish.vercel_at = word("at");
            s.publish.vercel_changed = vercel.and_then(|o| o.get("changed")).and_then(Value::as_bool).unwrap_or(false);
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
                let at = v.get("at").and_then(Value::as_str).map(str::to_string);
                if let Some(url) = v.get("url").and_then(Value::as_str) {
                    s.publish.vercel_url = Some(url.to_string());
                    s.publish.vercel_at = at;
                    s.publish.vercel_changed = false;
                    if let Some(project) = v.get("project").and_then(Value::as_str) {
                        s.publish.vercel_project = Some(project.to_string());
                    }
                } else {
                    s.publish.at = at;
                    s.publish.folder_changed = false;
                }
                s.publish.problems = problems_of(v);
                // What was saved before it went is published.
                s.publish.saved_unanswered = false;
                s.publish.published_now = true;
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

/// A URL without its scheme: `first-kitchen.vercel.app`.
pub fn host(url: &str) -> &str {
    url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url).trim_end_matches('/')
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
    /// The destination menu, open with this row lit.
    pub menu: Option<usize>,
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
            menu: None,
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
        if snap.running {
            self.menu = None;
        }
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

    /// Opens the destination menu on the one chosen, or closes it; not while a publish runs.
    pub fn toggle_menu(&mut self) {
        self.menu = if self.menu.is_some() || self.shown.running { None } else { Some(self.shown.target.index()) };
    }

    /// Chooses `t` from the menu, which closes. The window shows it at once.
    pub fn choose(&mut self, t: Target) {
        self.menu = None;
        if self.shown.running {
            return;
        }
        if self.shown.target != t {
            self.shown.target = t;
            self.shown.outcome = Outcome::None;
        }
        self.ask(Ask::Target(t));
    }

    pub fn publish(&mut self) {
        if self.shown.can_publish() {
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
    // The menu, while open, takes the keys: Escape closes it alone.
    if let Some(lit) = w.menu {
        let last = Target::ALL.len() - 1;
        let to = match ev.key {
            Key::Escape => {
                w.menu = None;
                return true;
            }
            Key::Enter => {
                w.choose(Target::ALL[lit]);
                return true;
            }
            Key::Up => lit.saturating_sub(1),
            Key::Down => (lit + 1).min(last),
            _ => return false,
        };
        w.menu = Some(to);
        tx.scroll_into_view(menu_row_key(Target::ALL[to]));
        return true;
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

fn menu_row_key(t: Target) -> String {
    format!("publish-target-{}", t.name().to_lowercase())
}

/// The destination menu's rows: each one's icon and name, a check on the one chosen, lit under
/// the pointer or the arrow keys. It scrolls in the window.
fn menu(w: &PublishWindow, lit: usize, p: &Palette) -> El {
    let mut rows = col().w_full().gap(0.0);
    for (n, t) in Target::ALL.into_iter().enumerate() {
        let chosen = t == w.shown.target;
        let mut r = row().key(menu_row_key(t)).w_full().h(28.0).px(8.0).gap(8.0).center_y().radius(5.0)
            .role("menuitem")
            .label(t.name().to_string())
            .fill(if n == lit { p.hover } else { p.pop.alpha(0.0) })
            .cursor(Cursor::Pointer)
            .on_hover_change(move |w: &mut PublishWindow, over, tx| {
                tx.color_motion(Spring::NONE);
                if over {
                    w.menu = Some(n);
                }
            })
            .on_press(move |w: &mut PublishWindow| w.choose(t))
            .child(icon(t.icon(), crate::icons::PICKER).color(p.ink))
            .child(text(t.name()).font(fonts::ui(400.0)).color(p.ink).grow(1.0).min_w(0.0));
        if chosen {
            r = r.child(icon(&crate::icons::CHECK, crate::icons::PICKER).color(p.ink));
        }
        rows = rows.child(r);
    }
    col().key("publish-menu").w(MENU_WIDTH).max_h(MENU_HEIGHT).padding(4.0).radius(6.0).fill(p.pop).border(1.0, p.line)
        .role("menu")
        .anchored("publish-target", Side::Bottom, Align::Start, 4.0)
        .anchored_round()
        .child(col().key("publish-menu-scroll").w_full().shrink().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(rows))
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
            .on_press(|w: &mut PublishWindow, tx: &mut rune::Tx| {
                w.on_closed();
                tx.close_window();
            })
    });
    let bar = chrome::window_bar("publish-bar", "Publish", close, &p);

    // `To`: the destination's button, then where it goes. A folder: its path, `Change…`, and
    // after a publish `Open`. Vercel: its address, `Open` once deployed. The rest: not configured.
    let target = snap.target;
    let open = w.menu.is_some();
    let button = row().key("publish-target").w(MENU_WIDTH).h(28.0).px(8.0).gap(8.0).center_y().radius(6.0)
        .role("button")
        .label(target.name().to_string())
        .fill(if open || w.hover.as_deref() == Some("publish-target") { p.hover } else { p.pop })
        .border(1.0, p.line)
        .cursor(if snap.running { Cursor::Default } else { Cursor::Pointer })
        .on_hover_change(|w: &mut PublishWindow, over, tx| {
            tx.color_motion(Spring::NONE);
            if over {
                w.hover = Some("publish-target".into());
            } else if w.hover.as_deref() == Some("publish-target") {
                w.hover = None;
            }
        })
        .on_press(|w: &mut PublishWindow| w.toggle_menu())
        .child(icon(target.icon(), crate::icons::PICKER).color(if snap.running { p.ink2 } else { p.ink }))
        .child(text(target.name()).font(fonts::ui(400.0)).color(if snap.running { p.ink2 } else { p.ink }).grow(1.0).min_w(0.0))
        .child(icon(&crate::icons::CHEVRON_DOWN, crate::icons::PICKER).color(p.ink2));
    let mut to = row().w_full().h(28.0).gap(6.0).center_y();
    match target {
        Target::Folder => {
            let done = snap.outcome == Outcome::Done;
            let shown = snap.folder.as_deref().map(crate::sites::shorten_home).unwrap_or_default();
            let room = WINDOW_WIDTH - 40.0 - LABEL - 12.0 - 84.0 - if done { 70.0 } else { 0.0 };
            to = to.child(text(fit_end(&shown, room)).key("publish-folder").font(fonts::ui(400.0)).color(p.ink).truncate().shrink().grow(1.0).min_w(0.0));
            if done {
                to = to.child(chrome::secondary("publish-open-folder", "Open", None, &p).on_press(|w: &mut PublishWindow| w.ask(Ask::OpenFolder)));
            }
            to = to.child(chrome::secondary("publish-change", "Change…", None, &p).on_press(|w: &mut PublishWindow| w.ask(Ask::Change)));
        }
        Target::Vercel => {
            let address = |words: String, ink| text(words).key("publish-address").font(fonts::ui(400.0)).color(ink).truncate().shrink().min_w(0.0);
            match (&snap.vercel_url, &snap.vercel_project) {
                _ if !snap.vercel_ready => to = to.child(address("No token".into(), p.ink2)),
                (Some(url), _) => {
                    to = to.child(address(host(url).to_string(), p.ink).grow(1.0))
                        .child(chrome::secondary("publish-open-url", "Open", None, &p).on_press(|w: &mut PublishWindow| w.ask(Ask::OpenUrl)));
                }
                (None, project) => {
                    let name = project.as_deref().map(|p| format!("{p}.vercel.app")).unwrap_or_default();
                    to = to.child(address(name, p.ink2).grow(1.0))
                        .child(text("Ready").key("publish-ready").font(fonts::caption(400.0)).color(p.ink3));
                }
            }
        }
        _ => to = to.child(text("Not configured").key("publish-unconfigured").font(fonts::ui(400.0)).color(p.ink2)),
    }

    let mut body = col().key("publish-body").w_full()
        .child(section("publish-to", "To", col().w_full().gap(6.0).child(button).child(to), &p));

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

    let last = match target {
        Target::Folder => snap.at.as_deref(),
        Target::Vercel => snap.vercel_at.as_deref(),
        _ => None,
    };
    let last = last.and_then(when).unwrap_or_else(|| "Never".into());
    body = body.child(section("publish-last", "Last", row().h(28.0).center_y().child(text(last).key("publish-at").font(fonts::ui(400.0)).color(p.ink2)), &p));

    // How it went, then the one action.
    let status: El = if snap.running {
        text(format!("{} · {} s", if target == Target::Folder { "Building" } else { "Publishing" }, w.secs)).key("publish-outcome").font(fonts::ui(400.0)).color(p.ink2)
    } else {
        match &snap.outcome {
            Outcome::Done => row().key("publish-outcome").gap(6.0).center_y()
                .child(icon(&crate::icons::CHECK, crate::icons::PICKER).color(p.ink))
                .child(text("Published").font(fonts::ui(400.0)).color(p.ink)),
            Outcome::Failed(why) => col().key("publish-outcome").gap(2.0).min_w(0.0)
                .child(text("Not published").font(fonts::ui(400.0)).color(p.ink))
                .child(text(why.clone()).key("publish-why").font(fonts::caption(400.0)).color(p.ink2).wrap()),
            Outcome::Refused => text("Folder not empty").key("publish-outcome").font(fonts::ui(400.0)).color(p.ink),
            Outcome::None if snap.has_unpublished() => row().key("publish-outcome").gap(6.0).center_y()
                .child(el().key("publish-changes-dot").w(6.0).h(6.0).radius(3.0).fill(p.ink))
                .child(text("Unpublished changes").font(fonts::ui(400.0)).color(p.ink2)),
            Outcome::None => el(),
        }
    };
    let label = if matches!(snap.outcome, Outcome::Failed(_)) && !snap.running { "Retry" } else { "Publish" };
    let go = chrome::primary("publish-go", label, snap.can_publish(), &p);
    let go = if snap.can_publish() { go.on_press(|w: &mut PublishWindow| w.publish()) } else { go.on_press(|_: &mut PublishWindow| {}) };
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
    let mut layer: Vec<El> = Vec::new();
    if let Some(lit) = w.menu {
        layer.push(rune_kit::scrim("publish-menu-scrim", |w: &mut PublishWindow| w.menu = None));
        layer.push(menu(w, lit, &p));
    }
    layer.extend(crate::tip::layer::<PublishWindow>(&w.tips, &p));
    crate::at_once(rune_kit::root(root, layer))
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
        target: Target::Folder,
        vercel_ready: true,
        vercel_project: Some("first-kitchen".into()),
        vercel_url: None,
        vercel_at: None,
        folder_changed: false,
        vercel_changed: false,
        dirty_open: false,
    };
}

/// `scene` with Vercel chosen.
fn vercel_scene(w: &mut PublishWindow, outcome: Outcome) {
    scene(w, outcome, false);
    w.shown.target = Target::Vercel;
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
    ("vercel", |w| vercel_scene(w, Outcome::None)),
    ("vercel-published", |w| {
        vercel_scene(w, Outcome::Done);
        w.shown.vercel_url = Some("https://first-kitchen.vercel.app".into());
        w.shown.vercel_at = Some("2026-12-04T14:02:00.000Z".into());
    }),
    ("vercel-changes", |w| {
        vercel_scene(w, Outcome::None);
        w.shown.vercel_url = Some("https://first-kitchen.vercel.app".into());
        w.shown.vercel_at = Some("2026-12-04T14:02:00.000Z".into());
        w.shown.vercel_changed = true;
    }),
    ("vercel-no-token", |w| {
        vercel_scene(w, Outcome::None);
        w.shown.vercel_ready = false;
    }),
    ("menu-open", |w| {
        vercel_scene(w, Outcome::None);
        w.menu = Some(Target::Vercel.index());
    }),
    ("cloudflare", |w| {
        scene(w, Outcome::None, false);
        w.shown.target = Target::Cloudflare;
    }),
    ("vercel-publishing", |w| {
        vercel_scene(w, Outcome::None);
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
    fn vercel_publishes_only_with_a_token_and_never_while_one_runs() {
        let folder = Snapshot::default();
        assert!(folder.can_publish(), "a folder needs no token");
        let vercel = Snapshot { target: Target::Vercel, ..Snapshot::default() };
        assert!(!vercel.can_publish());
        assert!(Snapshot { vercel_ready: true, ..vercel.clone() }.can_publish());
        assert!(!Snapshot { vercel_ready: true, running: true, ..vercel }.can_publish());
        assert!(!Snapshot { running: true, ..folder }.can_publish());
    }

    #[test]
    fn an_address_is_shown_without_its_scheme() {
        assert_eq!(host("https://first-kitchen.vercel.app/"), "first-kitchen.vercel.app");
        assert_eq!(host("http://x.test"), "x.test");
    }

    #[test]
    fn unpublished_changes_track_each_published_destination() {
        let mut s = Snapshot { target: Target::Vercel, vercel_ready: true, ..Snapshot::default() };
        assert!(!s.has_unpublished(), "never published shows no unpublished changes");
        s.vercel_at = Some("2026-12-04T14:00:00Z".into());
        assert!(!s.has_unpublished(), "clean after publish");
        s.vercel_changed = true;
        assert!(s.has_unpublished());
        s.target = Target::Folder;
        assert!(!s.has_unpublished(), "folder was never published");
        s.at = Some("2026-12-04T13:00:00Z".into());
        s.dirty_open = true;
        assert!(s.has_unpublished(), "unsaved edit in non-draft marks published folder dirty");
        s.target = Target::Cloudflare;
        assert!(!s.has_unpublished(), "unconfigured host never shows unpublished changes");
    }

    #[test]
    fn the_window_opens_centered_over_the_main_window() {
        assert_eq!(centered_over((100, 50), (1840, 1480), 2.0), (100 + (1840 - 840) / 2, 50 + (1480 - 720) / 2));
    }
}

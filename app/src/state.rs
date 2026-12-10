//! The app's one piece of state, and what happens when the writing changes.

use std::path::PathBuf;

use rune::{Span, TextEdit, Tx};

use serde_json::json;

use std::collections::HashMap;

use crate::{draft, ghost, markdown, position};

/// How long after the last change the post saves by itself, in seconds.
pub const AUTOSAVE_SECS: f64 = 1.0;

/// Curve driving `"page"`'s horizontal glide during a `ViewSlide`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlideCurve {
    /// Rune's default layout spring (view switches: Ctrl+1 / Ctrl+2 / Ctrl+3 / View popover).
    Spring,
    /// Drawer's 140 ms ease-out (opening drawer or View popover over a yielding page).
    DrawerOpen,
    /// Drawer's 140 ms ease-in (closing drawer or View popover over a yielding page).
    DrawerClose,
}

/// An in-flight slide of the native web view (a view switch between `Both`, `Write`, and `Page`,
/// or opening/closing the drawer or View popover when it shifts the page).
///
/// The web view sits on top of everything, so it always slides at the larger of its old and new
/// sizes (`slide_size`): when growing it is resized once before sliding; when shrinking it slides
/// first and is resized once at rest (`final_size`). Meanwhile, what lies under the page stays in
/// its place so no column of ground color ever shows beside or between the panes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewSlide {
    pub target_x: i32,
    pub target_y: i32,
    pub target_pane_x: i32,
    pub target_pane_w: i32,
    pub slide_size: (u32, u32),
    pub final_size: (u32, u32),
    pub final_zoom: f64,
    pub final_frame: (f32, f32),
    pub leaving: bool,
    pub on_ground: bool,
    pub offset_x: i32,
    pub curve: SlideCurve,
    pub last_pos: Option<(i32, i32)>,
    /// While covering the writing pane (e.g. Ctrl+1→Ctrl+3 or Ctrl+2→Ctrl+3), keep writing laid
    /// out at this width underneath the sliding web view until rest.
    pub under_left: Option<f32>,
    /// Lay out writing and divider immediately at their final (or held) place from Frame 0.
    pub instant_under: bool,
    /// While the page slides back over a closing drawer in page-only view, keep the drawer drawn
    /// underneath until rest.
    pub hold_drawer: bool,
    /// While the page slides back over a closing cover column, keep `page-cover` drawn underneath
    /// until rest.
    pub hold_cover: f32,
}

impl ViewSlide {
    /// Whether clearing this slide at rest needs one instant view rebuild to unmount a held
    /// writing pane, drawer, cover column, or restore a ground sheet's hairline border.
    pub fn holds_under(&self) -> bool {
        self.under_left.is_some() || self.hold_drawer || self.hold_cover > 0.0 || self.on_ground
    }
}

/// Horizontal margin reserved around a fitted page sheet on `--ground`, in points.
pub const SHEET_PAD: f32 = 16.0;
/// The smallest a page is drawn: the end of Ctrl+scroll, and `Fit`'s floor in a very narrow pane.
pub const SHEET_MIN: f32 = 0.25;
/// `Fit`'s floor, under which the pane is too narrow to matter.
pub const FIT_FLOOR: f32 = 0.1;

/// Web view geometry and zoom factor derived from the page pane rectangle and current zoom/width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSheet {
    /// Web view rectangle `[x, y, w, h]` in window points.
    pub rect: [f32; 4],
    /// Web view zoom scale (`WebView::zoom`): 1 under 100%, where the frame scales instead.
    pub zoom: f64,
    /// The frame: the page's width in points and its scale (`(0, 1)` fills the view unscaled).
    pub frame: (f32, f32),
    /// Whether the pane shows `--ground` around the web view.
    pub on_ground: bool,
}
/// What the top row shows beside the post's title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    Saved,
    Edited,
    Failed,
}

/// File metadata recorded when the app last read or wrote the open post, used by `save` to skip
/// reading the file when untouched on disk (one `stat(2)` call).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskStamp {
    pub len: u64,
    pub modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    pub ino: u64,
    #[cfg(unix)]
    pub ctime: (i64, i64),
}

impl DiskStamp {
    pub fn of(path: &std::path::Path) -> Option<DiskStamp> {
        std::fs::metadata(path).ok().map(|m| Self::from_meta(&m))
    }

    pub fn from_meta(meta: &std::fs::Metadata) -> DiskStamp {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        DiskStamp {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            ino: meta.ino(),
            #[cfg(unix)]
            ctime: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

/// One page returned by `rubric/pages`, or one of its tags (kind `tag`, uri `tag:<slug>`), so
/// the drawer's keys move over tags as over pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageEntry {
    pub uri: String,
    pub kind: String,
    pub title: String,
    pub date: Option<String>,
    pub draft: bool,
    /// A post's tags, as written.
    pub tags: Vec<String>,
    /// The page's address on the site, as the server works it out (front matter `url:`/`slug:`).
    pub url: Option<String>,
}

impl PageEntry {
    /// A tag's slug, from its `tag:<slug>` uri.
    pub fn tag_slug(&self) -> Option<&str> {
        self.uri.strip_prefix("tag:").filter(|_| self.kind == "tag")
    }
}

/// A tag's slug, as the server makes it (`tagSlug` in `src/server/pages.ts`) and Hugo's address
/// for it reads: trimmed, lowercase, each run of spaces one `-`.
pub fn tag_slug(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join("-").to_lowercase()
}

/// The site's name, its pages and its tags from `rubric/pages`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SitePages {
    pub site: String,
    pub pages: Vec<PageEntry>,
    /// The tags posts carry, in the server's order, as `tag` entries.
    pub tags: Vec<PageEntry>,
    /// The tags' own pages (`pages/tags/<slug>/_index.md`), for finding a page by its address;
    /// never drawer rows.
    pub tag_pages: Vec<PageEntry>,
}

impl SitePages {
    pub fn parse(v: &serde_json::Value) -> Option<SitePages> {
        let site = v.get("site")?.as_str()?.to_string();
        let strings = |p: &serde_json::Value, k: &str| p.get(k).and_then(|t| t.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let pages = v.get("pages")?.as_array()?.iter().filter_map(|p| {
            Some(PageEntry {
                uri: p.get("uri")?.as_str()?.to_string(),
                kind: p.get("kind")?.as_str()?.to_string(),
                title: p.get("title")?.as_str()?.to_string(),
                date: p.get("date").and_then(|d| d.as_str()).map(str::to_string),
                draft: p.get("draft").and_then(|d| d.as_bool()).unwrap_or(false),
                tags: strings(p, "tags"),
                url: p.get("url").and_then(|u| u.as_str()).map(str::to_string),
            })
        }).collect();
        let tag_pages = v.get("tags").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|t| {
            let p = t.get("page")?;
            Some(PageEntry {
                uri: p.get("uri")?.as_str()?.to_string(),
                kind: "tag".into(),
                title: p.get("title").and_then(|x| x.as_str()).unwrap_or_default().to_string(),
                draft: p.get("draft").and_then(|d| d.as_bool()).unwrap_or(false),
                url: p.get("url").and_then(|u| u.as_str()).map(str::to_string),
                ..PageEntry::default()
            })
        }).collect()).unwrap_or_default();
        // A tag no post carries any more (only its own page is left) is not listed.
        let tags = v.get("tags").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|t| {
            let count = t.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0);
            (count > 0).then_some(())?;
            Some(PageEntry {
                uri: format!("tag:{}", t.get("slug")?.as_str()?),
                kind: "tag".into(),
                title: t.get("name")?.as_str()?.to_string(),
                ..PageEntry::default()
            })
        }).collect()).unwrap_or_default();
        Some(SitePages { site, pages, tags, tag_pages })
    }
}

/// The page opened when the app starts on a site's folder: its newest post (the first post in
/// `rubric/pages`), else its home page, else the first page listed.
pub fn pick_initial(pages: &[PageEntry]) -> Option<&PageEntry> {
    pages.iter().find(|p| p.kind == "post")
        .or_else(|| pages.iter().find(|p| p.kind == "home"))
        .or_else(|| pages.first())
}

/// Why a `jev-error` diagnostic failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JevErrorKind {
    Missing,
    Refused,
    Unreachable,
}

/// Which UI submitted an in-flight `rubric/checkKey` request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCheckTarget {
    Sheet,
    Settings,
}

/// State of the first-run Jev key sheet shown over a site opened with no key.
#[derive(Clone, Debug)]
pub struct KeySheet {
    pub edit: TextEdit,
    pub revealed: bool,
    pub checking: bool,
    pub pending: Option<String>,
    pub error: Option<String>,
}

pub struct State {
    /// The Markdown file (or the site folder while `waiting_for_page` is true).
    pub path: PathBuf,
    /// Front matter kept apart from the body (`Managed`), or `Raw` when front matter cannot be
    /// parsed or uses a form the app does not write.
    pub post: crate::post::Post,
    /// The post's title line above the writing (synced with front matter `title`).
    pub title_edit: TextEdit,
    /// The body text (or the whole file when `post` is `Raw`).
    pub edit: TextEdit,
    /// The quiet details line's rectangle in window points, for hanging the Post panel.
    pub quiet_rect: [f32; 4],
    /// Whether the pointer is hovering over the quiet details line.
    pub quiet_hover: bool,
    /// Line offset (front-matter lines) at which each in-flight LSP request was sent.
    pub req_shift: HashMap<i64, u32>,
    /// LSP document version, starts at 1.
    pub version: i32,
    /// The text as last written, to know whether it is dirty.
    pub saved: String,
    /// Metadata of `path` as last read or written, to detect changes by another program before writing.
    pub disk: Option<DiskStamp>,
    /// Another program changed `path` on disk since the app last read or wrote it; nothing is
    /// written until reloaded (or the file on disk matches `saved` again).
    pub disk_conflict: bool,
    /// Path in `.rubric/unsaved/` rescued on an earlier close for the open post, shown in the
    /// status line until opened or discarded.
    pub unsaved_kept: Option<PathBuf>,
    /// Rescued file to remove from `.rubric/unsaved/` once the opened writing saves cleanly.
    pub unsaved_remove_on_save: Option<PathBuf>,
    /// 0.0 = page only, 1.0 = writing only; starts 0.5.
    pub split: f32,
    /// Right edge of what is open at the left (the View popover, or the drawer in sitting 3),
    /// in window points: the page starts past this edge plus the divider.
    pub left_cover: f32,
    /// To notice caret moves after each drawn frame.
    pub last_range: (usize, usize),
    /// file:// of `path`.
    pub uri: String,
    /// The Markdown styles, made again on each change rather than in every view.
    pub spans: Vec<Span>,
    /// Writer-facing sentence for the last failed save; stays until a save succeeds.
    pub save_error: Option<String>,
    /// A change needs an autosave deadline armed on the window's clock.
    pub save_arm: bool,
    /// Window clock time (seconds) when the pending autosave writes.
    pub save_due: Option<f64>,
    /// Whether `shut` has already run, so `on_close` + `on_quit` never double-save or double-log.
    pub shut_done: bool,
    /// Started on a site folder: waiting for `rubric/pages` to open the newest post or home page.
    pub waiting_for_page: bool,
    /// In-flight `rubric/pages` request id.
    pub pages_req: Option<i64>,
    /// Last `rubric/pages` response from the server.
    pub site_pages: Option<SitePages>,
    /// The drawer's open/selection/hover state.
    pub drawer: crate::drawer::Drawer,
    /// The site's theme picker (`site_theme.rs`).
    pub site_theme: crate::site_theme::Picker,
    /// The Theme Studio, a page of the picker.
    pub studio: crate::studio::Studio,
    /// Layout: what is around the writing (`layout.rs`).
    pub rubric: crate::rubric::Rubric,
    /// Parts: every part the site can use (`parts.rs`).
    pub parts: crate::parts::Parts,
    /// Publish's window: whether it is open, the address, the last time, the problems, and how
    /// the last run went.
    pub publish: crate::publish::Publish,
    /// When Return/click started switching to another post, until the frame that draws it.
    pub switched: std::cell::Cell<Option<std::time::Instant>>,
    /// The web view, once the window exists (task 2).
    pub page: Option<crate::page::Page>,
    /// The window's width in points, for the divider.
    pub width: f32,
    /// The page pane's last bounds sent, in physical pixels (`Cell` so `on_frame_drawn` can
    /// advance position-only slides without triggering a view rebuild).
    pub bounds: std::cell::Cell<Option<(i32, i32, u32, u32)>>,
    /// Active view-switch slide (between `Both`, `Write`, and `Page`), cleared once settled.
    pub view_slide: std::cell::Cell<Option<ViewSlide>>,
    /// The language server, once it answered initialize (task 3).
    pub client: Option<crate::lsp::Client>,
    /// The address the page last loaded (its path on the site), when it is the site's.
    pub page_at: Option<String>,
    /// A link clicked in the page, waiting for `rubric/pages` to find its document.
    pub link_pending: Option<String>,
    /// Last line sent as rubric/cursor.
    pub cursor_line: Option<u32>,
    /// The page's address from rubric/serving, loaded once.
    pub page_url: Option<String>,
    /// Why Hugo did not start or stopped, shown in the page pane with Retry.
    pub page_problem: Option<String>,
    /// Whether a `rubric/retryHugo` request is in flight.
    pub hugo_retrying: bool,
    /// The open post's URL path from rubric/page (e.g. "/posts/long/").
    pub page_path: Option<String>,
    /// The pick shown after the caret (task 4).
    pub ghost: Option<crate::ghost::Ghost>,
    /// The open page's empty blocks and their parts' starters, from `rubric/starters`.
    pub starters: Vec<crate::starters::Starter>,
    /// Changes waiting to reach the header's links in `rubric.md`.
    pub links: crate::links::Sync,
    /// The inlineCompletion asked last: its id, the document version and the line.
    pub asked: Option<(i64, i32, u32)>,
    /// The window's height in points, for the menu's place.
    pub height: f32,
    /// The `new:` line whose menu is open, and what the server said of it.
    pub view: Option<draft::Open>,
    /// A drafter chosen for one line (the line's text): it rides on that line's builds.
    pub choice: Option<(String, draft::Choice)>,
    /// Each `new:` line's status, from the server's diagnostics: line, status.
    pub drafts: Vec<(u32, draft::Status)>,
    /// Each figure line whose picture is being altered, and when it started, in ms.
    pub altering: Vec<(u32, u64)>,
    /// Figure lines with unkept ready or failed picture alterations, for the gutter and status bar.
    pub alter_marks: Vec<(u32, draft::Status)>,
    /// `jev-error` diagnostics from the server: `(body_line, kind, message)`.
    pub jev_errors: Vec<(u32, JevErrorKind, String)>,
    /// Writing problems from `textDocument/publishDiagnostics`, tracked through local edits.
    pub problems: Vec<crate::problems::Problem>,
    /// Length of `edit.text` when `problems` were last synchronized.
    pub problems_len: usize,
    /// Body line last edited while the caret stays on it: keeps bare `:::` openers quiet until the
    /// writer moves off the line.
    pub problems_typing_line: Option<u32>,
    /// Spellcheck: the misspelled words, their suggestions, and the worker that finds them.
    pub spell: crate::spell::Spell,
    /// True once Jev refuses the active key, until the key changes.
    pub jev_refused: bool,
    /// Something that just happened, said at the bottom of the writing until the time in ms.
    pub flash: Option<(draft::Said, u64)>,
    /// The time the status line counts from, in ms; set by what changes it and by the ticker.
    pub now_ms: u64,
    /// `rubric/draft` requests not answered yet.
    pub pending: HashMap<i64, draft::Asked>,
    /// When Tab asked for a line's menu, until the frame that draws it: the time is printed.
    pub looked: std::cell::Cell<Option<std::time::Instant>>,
    /// When the first request of that menu ask was sent.
    pub looked_sent: Option<std::time::Instant>,
    /// Of that time, how long the server took to answer (from sending to the later answer), in ms.
    pub looked_server_ms: f64,
    /// When each request not answered yet was sent, by its id.
    pub sent_at: HashMap<i64, std::time::Instant>,
    /// Wakes the app once a second while a draft runs or a flash shows.
    pub ticker: Option<Ticker>,
    /// The app's theme and its colors.
    pub look: crate::theme::Look,
    /// The title row's words: the post's first heading, or its file's name.
    pub title: String,
    /// The writing pane's rectangle in window points, as last laid out: menus stay inside it.
    pub pane: [f32; 4],
    /// The open panels: one, or a second beside it.
    pub panels: Vec<crate::panel::Panel>,
    /// The text of a panel's field (one at a time).
    pub field: TextEdit,
    /// Whose text `field` holds: the panel's id and the row's.
    pub field_of: Option<(String, String)>,
    /// The in-flight `rubric/part` + `rubric/draft` pair for a `:::` line before its menu opens.
    pub part_wait: Option<crate::part::Pending>,
    /// A setting changed while another change was on its way: sent once that one is answered.
    pub set_next: Option<(String, String)>,
    /// The problem tip and the settings at the caret, and what they keep.
    pub inline: crate::inline::Inline,
    /// A setting's change is on its way.
    pub setting: bool,
    /// The line Insert part… or a line of words' menu is for, and the parts it lists.
    pub insert: Option<crate::insert::Insert>,
    /// The writer's default drafter, as the server last named it.
    pub drafter: Option<String>,
    /// The tool that runs it, as the server names it.
    pub drafter_tool: Option<String>,
    /// The same in parts, for a Draft row's note.
    pub drafter_note: Option<crate::draft::Drafter>,
    /// The drafter's chooser's filter at the caret, and whether it has the keys.
    pub chooser_filter: TextEdit,
    pub chooser_filter_live: bool,
    /// The prompt the drafter's chooser took the place of (its panel's id and name, and the
    /// words typed in it), for the chooser to go back to.
    pub prompt_back: Option<(String, String, String)>,
    /// The chooser's chosen model is to be scrolled into view after this answer.
    pub chooser_reveal: bool,
    /// A panel opened by an answer has a field with the focus: the keys go to it.
    pub focus_field: bool,
    /// A site's initial post just opened from `rubric/pages`: focus `"editor"` on follow-up.
    pub focus_editor: bool,
    /// The caret was put on a line from outside the writing (a click in the page): on follow-up
    /// the writing scrolls to it when it is out of view.
    pub reveal_caret: bool,
    /// The panel's field has the keys (it was typed on, given Return or pressed); a field row
    /// that only has the focus leaves them with the writing.
    pub field_live: bool,
    /// The writing as it was when a field row without the keys took the focus.
    pub held: Option<TextEdit>,
    /// Where the panels hang: the line they opened on, from the writing field's top.
    pub anchor: Option<Anchor>,
    /// Waiting for `Tx::text_line` to place a panel opened by a secondary press before drawing it.
    pub anchor_wait: bool,
    /// The writing field's rectangle in window points, after scrolling.
    pub editor_rect: [f32; 4],
    /// Draft lines in the writing, rebuilt when text or `drafts` changes.
    pub draft_marks: Vec<crate::draft::Mark>,
    /// Each draft line's vertical box relative to `"editor"`'s top, keyed by line number.
    pub draft_boxes: HashMap<u32, DraftBox>,
    /// `(version, editor_w_tenths, editor_h_tenths, writing_zoom, marks_sig)` for which `draft_boxes` were asked.
    pub draft_boxes_for: (i32, i32, i32, u16, u64),
    /// Monotonic batch counter for `sync_draft_boxes` so in-flight `text_line` callbacks drop when superseded.
    pub draft_boxes_seq: u64,
    /// Writing zoom in percent (80..=200, default 100); persisted in `app.json`.
    pub writing_zoom: u16,
    /// Writing zoom percent last synchronized against `"editor"`'s laid-out rect and draft boxes.
    pub writing_zoom_synced: u16,
    /// Whether the web view's bounds were last set with the Draft strip showing.
    pub band_synced: bool,
    /// Screen Y (in window points) to keep the writing caret anchored at across a writing-zoom change.
    pub writing_zoom_anchor: Option<f32>,
    /// Last laid-out top Y of `"writing-body"` (used to compute scroll offset when anchoring zoom).
    pub writing_body_y: f32,
    /// Page zoom (`Fit` or 25..=150%, default 100%); persisted in `app.json`.
    pub page_zoom: crate::toolbar::PageZoom,
    /// Page layout width (`Desktop` or `Phone`, always starts `Desktop`).
    pub page_width: crate::toolbar::PageWidth,
    /// Last laid-out rectangle `[x, y, w, h]` of the `"page"` pane in window points.
    pub page_pane: [f32; 4],
    /// Window scale (physical pixels per Rune point) last seen for the page pane.
    pub page_scale: f32,
    /// Last zoom factor sent to the web view.
    pub page_zoom_sent: std::cell::Cell<f64>,
    /// Last frame (width, scale) sent to the web view.
    pub page_frame_sent: std::cell::Cell<(f32, f32)>,
    /// A scale between steps set by Ctrl+scroll, until a step is pressed. Never kept.
    pub page_free: Option<f32>,
    /// The ground and hairline colors last sent to the frame page.
    pub page_colors_sent: std::cell::RefCell<Option<(String, String)>>,
    /// What to say once the server has answered a request, by its id: a label and a fact.
    pub said_on: HashMap<i64, (String, String)>,
    /// The theme, mode, and follow-system state drawn when the list of themes opened, to go back to.
    pub theme_before: Option<(String, crate::theme::Mode, bool)>,
    /// Markdown styling in the writing pane (`Styled` or `Plain`), persisted in `app.json`.
    pub markdown_mode: crate::markdown::MarkdownMode,
    /// `Vim keys` in Settings, persisted in `app.json`; the writing's mode while on.
    pub vim_on: bool,
    pub vim: crate::vim::Vim,
    /// Last system light/dark flag observed from Rune (`Cx::system_dark()`).
    pub system_dark: bool,
    /// Full-window Site settings screen state (sitting 8).
    pub site_settings: crate::settings::SiteSettings,
    /// Cached drafting tools `(name, installed)` from `rubric/harnesses` for Settings.
    pub settings_tools: Vec<crate::draft::Tool>,
    /// Active/saved drafter preference for Settings and server initialization.
    pub settings_drafter: crate::settings::SavedDrafter,
    /// Whether `settings_drafter` was loaded from `app.json` (sent to server on connect).
    pub has_saved_drafter: bool,
    /// The model list Settings shows: the chosen tool's, once known (`settings_models_loading`
    /// until then, never another tool's).
    pub settings_models: Vec<String>,
    /// Settings' tool changed and its models have not arrived yet.
    pub settings_models_loading: bool,
    /// Each tool's models, kept once loaded (by Settings or the Draft menu's drafter panel), so
    /// going back to a tool is instant.
    pub tool_models: HashMap<String, crate::draft::Kept>,
    /// `rubric/drafter` asked for a tool's models alone (Settings opening), by request id.
    pub tool_models_reqs: HashMap<i64, String>,
    /// Why a tool's models could not be listed, by tool, for Settings to show in their place.
    pub tool_errors: HashMap<String, String>,
    /// Cached effort list from `rubric/drafter` for Settings.
    pub settings_efforts: Vec<String>,
    /// Error from `rubric/drafter`, if any.
    pub settings_drafter_error: Option<String>,
    /// In-flight `rubric/harnesses` request id for Settings.
    pub settings_harnesses_req: Option<i64>,
    /// In-flight `rubric/drafter` request id for Settings and whether it asked about a model.
    pub settings_drafter_req: Option<(i64, bool)>,
    /// In-flight `rubric/setDrafter` request id for Settings.
    pub settings_set_drafter_req: Option<i64>,
    /// Hook run when opening Settings (`Ctrl+,`).
    pub on_open_settings: Option<Box<dyn Fn(&State)>>,
    /// Closes the Settings window, as its Esc does (wired in `main`).
    pub on_close_settings: Option<Box<dyn Fn()>>,
    /// The Settings window is open: a press anywhere in this window closes it and does nothing
    /// else.
    pub settings_open: bool,
    /// Hook run when pushing updated state (theme, drafter list) to an open Settings window.
    pub on_sync_settings: Option<Box<dyn Fn(&State)>>,
    /// The page's process over the run: media off, restarted, stopped.
    pub page_life: crate::page::Life,
    /// Whether the page currently holds keyboard input (after a press inside it, until the next
    /// press in the app).
    pub page_has_keys: bool,
    /// Chromium's page: the pointer's shape over it, an open `<select>`'s rect and the input
    /// method's caret, both in the page's points, and the page's rect in window points.
    pub page_cursor: rune::Cursor,
    pub page_popup: Option<[f32; 4]>,
    pub page_ime: Option<[f32; 4]>,
    pub page_view: [f32; 4],
    /// The View toolbar button's rectangle in window points, for hanging its popover.
    pub view_btn_rect: [f32; 4],
    /// Which toolbar button the pointer is currently over.
    pub toolbar_hover: Option<crate::toolbar::Hover>,
    /// The tip that shows, if any (`tip.rs`).
    pub tips: crate::tip::Tips,
    /// Root folder of the currently open site (`None` when started with no known site on the Sites screen).
    pub current_site: Option<PathBuf>,
    /// Monotonically incremented whenever the app switches sites so stale server callbacks drop.
    pub site_gen: u64,
    /// Full-window Sites screen state (sitting 6).
    pub sites: crate::sites::Sites,
    /// Fallback text field in the Post panel's Cover row when no XDG portal FileChooser answers.
    pub cover_fallback: bool,
    /// Hook run when switching sites (and on Retry) `(old_site, new_site, site_gen)`: starts the new
    /// site's server (real app) or records the switch (headless tests).
    pub on_switch_site: Option<Box<dyn Fn(Option<PathBuf>, PathBuf, u64)>>,
    /// The site's server did not start: the status line says so and offers Retry.
    pub site_failed: bool,
    /// Text typed in the Post panel's Date field and not yet taken: it is read on Return or on
    /// leaving the field, never a keystroke at a time.
    pub date_typed: Option<String>,
    /// The Date field's month, open under it.
    pub date_picker: Option<crate::calendar::Picker>,
    /// Where the server's Jev key comes from (`rubric/jevKey`: `environment`, `file`, `none`).
    pub jev_key_source: Option<String>,
    pub jev_key_req: Option<i64>,
    /// Remembered in `app.json` (`jevKeyLater`): suppresses the first-run key sheet.
    pub jev_key_later: bool,
    /// Open first-run Jev key sheet, if any.
    pub jev_key_sheet: Option<KeySheet>,
    /// The server reported no key and the sheet should open once the site finishes loading / theme picker closes.
    pub jev_key_sheet_pending: bool,
    /// The sheet has already opened once in this session.
    pub jev_key_sheet_seen: bool,
    /// Focus `"key-sheet-input"` on the next follow_up.
    pub focus_key_sheet: bool,
    /// In-flight `rubric/checkKey` request id and its caller.
    pub check_key_req: Option<(i64, KeyCheckTarget)>,
    /// Delivers a `rubric/checkKey` answer to the Settings window.
    pub on_settings_key_check: Option<Box<dyn Fn(crate::settings::KeyCheckResult)>>,
    /// True once `rubric/harnesses` has answered at least once for this site.
    pub harnesses_loaded: bool,
}

/// The line a panel hangs from, taken when it opens: which line, where it starts in the text,
/// and the writing field's width then (a resize wraps the text again), with the line's offset
/// from the field's top and its height. Scrolling moves the field, and the panel with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub line: u32,
    pub start: usize,
    pub width: f32,
    pub dy: f32,
    pub h: f32,
}

impl Anchor {
    /// Still the caret's line, as it was laid out.
    pub fn holds(&self, line: u32, start: usize, width: f32) -> bool {
        self.line == line && self.start == start && (self.width - width).abs() < 0.5
    }
}

/// A draft line's measured box relative to `"editor"`'s top, so scrolling moves its edge and
/// label with `editor_rect[1]` without re-querying `text_line`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DraftBox {
    pub dy: f32,
    pub h: f32,
    pub wrapped: bool,
    pub text_w: f32,
    /// Byte length of the line when `text_w` was measured.
    pub start: usize,
    pub end: usize,
}

/// The caret's line and the byte it starts at.
pub fn caret_line_start(s: &State) -> (u32, usize) {
    let line = position::line_char(&s.edit.text, s.edit.focus).0;
    (line, position::line_range(&s.edit.text, line).start)
}

/// The thread that ticks: parked until `wake`, at rest again when nothing needs the time.
pub struct Ticker {
    pub on: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub thread: std::thread::Thread,
}

impl Ticker {
    pub fn rest(&self) {
        self.on.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Something on screen now changes with time.
pub fn wake(s: &State) {
    if let Some(t) = &s.ticker {
        t.on.store(true, std::sync::atomic::Ordering::Relaxed);
        t.thread.unpark();
    }
}

impl State {
    pub fn open(path: PathBuf, text: String) -> State {
        let (post, body) = crate::post::split(&text);
        let title_str = post.details().map(|d| d.title.clone()).unwrap_or_default();
        let mut title_edit = TextEdit::new(title_str);
        title_edit.set_caret(title_edit.text.len());
        let mut edit = TextEdit::new(body);
        edit.focused = true;
        edit.set_caret(0);
        let uri = file_uri(&path);
        let disk = DiskStamp::of(&path);
        let unsaved_kept = newest_unsaved(&path);
        let look = crate::theme::Look::load(None, None, None);
        let spans = markdown::spans(&edit.text, &marks(&look.palette), &[]);
        let title = display_title_for(&path, &post, &edit.text);
        let current_site = site_of(&path);
        let problems_len = edit.text.len();
        let mut s = State {
            path, post, title_edit, edit, quiet_rect: [0.0; 4], quiet_hover: false, req_shift: HashMap::new(),
            version: 1, saved: text, disk, disk_conflict: false, unsaved_kept, unsaved_remove_on_save: None, split: 0.5, left_cover: 0.0, last_range: (0, 0), uri, spans,
            save_error: None, save_arm: false, save_due: None, shut_done: false, waiting_for_page: false, pages_req: None, site_pages: None,
            drawer: crate::drawer::Drawer::default(), site_theme: crate::site_theme::Picker::default(), studio: crate::studio::Studio::default(), rubric: crate::rubric::Rubric::default(), parts: crate::parts::Parts::default(), publish: crate::publish::Publish::default(), switched: std::cell::Cell::new(None),
            page: None, width: 0.0,
            bounds: std::cell::Cell::new(None), view_slide: std::cell::Cell::new(None), client: None, cursor_line: None, page_at: None, link_pending: None, page_url: None, page_problem: None, hugo_retrying: false, page_path: None, ghost: None, starters: Vec::new(), links: crate::links::Sync::default(), asked: None, height: 0.0,
            view: None, choice: None, drafts: Vec::new(), altering: Vec::new(), alter_marks: Vec::new(), jev_errors: Vec::new(), problems: Vec::new(), problems_len, problems_typing_line: None, spell: crate::spell::Spell { misses_len: problems_len, ..Default::default() }, jev_refused: false, flash: None, now_ms: draft::now_ms(),
            pending: HashMap::new(), looked: std::cell::Cell::new(None), looked_sent: None, looked_server_ms: 0.0, sent_at: HashMap::new(), ticker: None, look, title, pane: [0.0; 4],
            panels: Vec::new(), field: TextEdit::new(""), field_of: None, part_wait: None, set_next: None, inline: crate::inline::Inline::default(), setting: false, insert: None, drafter: None, drafter_tool: None, drafter_note: None, chooser_filter: TextEdit::new(""), chooser_filter_live: false, prompt_back: None, chooser_reveal: false, focus_field: false, focus_editor: false, reveal_caret: false, field_live: false, held: None, anchor: None, anchor_wait: false, editor_rect: [0.0; 4], draft_marks: Vec::new(), draft_boxes: HashMap::new(), draft_boxes_for: (0, 0, 0, 100, 0), draft_boxes_seq: 0, writing_zoom: 100, writing_zoom_synced: 100, band_synced: false, writing_zoom_anchor: None, writing_body_y: 0.0, page_zoom: crate::toolbar::PageZoom::Percent(100), page_width: crate::toolbar::PageWidth::Desktop, page_pane: [0.0; 4], page_scale: 1.0, page_zoom_sent: std::cell::Cell::new(1.0), page_frame_sent: std::cell::Cell::new((0.0, 1.0)), page_free: None, page_colors_sent: std::cell::RefCell::new(None), said_on: HashMap::new(), theme_before: None, markdown_mode: crate::markdown::MarkdownMode::Styled, vim_on: false, vim: crate::vim::Vim::default(), system_dark: false, site_settings: crate::settings::SiteSettings::default(), settings_tools: crate::draft::Tool::known(), settings_drafter: crate::settings::SavedDrafter { harness: "claude".into(), model: None, effort: None }, has_saved_drafter: false, settings_models: Vec::new(), settings_models_loading: false, tool_models: HashMap::new(), tool_models_reqs: HashMap::new(), tool_errors: HashMap::new(), settings_efforts: vec!["low".into(), "medium".into(), "high".into()], settings_drafter_error: None, settings_harnesses_req: None, settings_drafter_req: None, settings_set_drafter_req: None, on_open_settings: None, on_close_settings: None, settings_open: false, on_sync_settings: None, page_life: crate::page::Life::default(), page_has_keys: false, page_cursor: rune::Cursor::Default, page_popup: None, page_ime: None, page_view: [0.0; 4],
            view_btn_rect: [0.0; 4], toolbar_hover: None, tips: crate::tip::Tips::default(),
            current_site, site_gen: 0, sites: crate::sites::Sites::default(), cover_fallback: false, on_switch_site: None, site_failed: false, date_typed: None, date_picker: None, jev_key_source: None, jev_key_req: None, jev_key_later: false, jev_key_sheet: None, jev_key_sheet_pending: false, jev_key_sheet_seen: false, focus_key_sheet: false, check_key_req: None, on_settings_key_check: None, harnesses_loaded: false,
        };
        s.draft_marks = draft::marks(&s);
        s
    }

    /// Started on a site's folder: waits for `rubric/pages` after the server connects, then opens
    /// the site's newest post or its home page.
    pub fn open_folder(site: PathBuf) -> State {
        let mut s = State::open(site.clone(), String::new());
        s.current_site = Some(site);
        s.uri.clear();
        s.unsaved_kept = None;
        s.waiting_for_page = true;
        // No page yet: nothing to type into, and no front matter of any post.
        s.post = crate::post::Post::Raw;
        s.edit.focused = false;
        s
    }

    /// Started with no known valid site: opens straight onto the full-window Sites screen.
    pub fn open_sites(list: Vec<crate::sites::SiteRecord>, config_dir: Option<PathBuf>) -> State {
        let mut s = State::open(PathBuf::new(), String::new());
        s.current_site = None;
        s.uri.clear();
        s.unsaved_kept = None;
        s.waiting_for_page = true;
        s.post = crate::post::Post::Raw;
        s.edit.focused = false;
        s.sites.open = true;
        s.sites.config_dir = config_dir;
        s.sites.list = list;
        crate::sites::refresh_tiles(&mut s);
        s
    }
}

impl State {
    /// Current writing zoom as a linear factor (e.g. `125` -> `1.25`).
    pub fn writing_scale(&self) -> f32 {
        self.writing_zoom as f32 / 100.0
    }
}

/// Loads saved writing and page zooms from `<config>/app.json`, rebuilding Markdown spans if
/// writing zoom differs from 100%. Width always starts at `Desktop`.
pub fn load_saved_zooms(s: &mut State, config: Option<&std::path::Path>) {
    let Some(dir) = config else { return };
    let (w, p) = crate::theme::saved_zooms(dir);
    if let Some(w) = w {
        s.writing_zoom = w;
        s.writing_zoom_synced = w;
        s.spans = spans(s);
    }
    if let Some(p) = p {
        s.page_zoom = p;
    }
    s.page_width = crate::toolbar::PageWidth::Desktop;
}

/// Loads saved app settings (`markdown`, `newSitesIn`, `drafter`, `jevKeyLater`) from `<config>/app.json`.
pub fn load_saved_settings(s: &mut State, config: Option<&std::path::Path>) {
    let Some(dir) = config else { return };
    let cfg = crate::settings::load_app_settings(dir);
    s.markdown_mode = cfg.markdown;
    set_vim_from(s, cfg.vim, Some(dir));
    s.spell.on = cfg.spellcheck;
    s.sites.default_parent = cfg.new_sites_in;
    s.jev_key_later = cfg.jev_key_later;
    if let Some(d) = cfg.drafter {
        s.settings_drafter = d;
        s.has_saved_drafter = true;
    }
    s.spans = spans(s);
}

/// Applies the OS light/dark appearance when `System` app theme is active.
pub fn apply_system_dark(s: &mut State, dark: bool) {
    s.system_dark = dark;
    if s.look.apply_system_dark(dark) {
        s.spans = spans(s);
        sync_settings(s);
    }
}

/// Applies a theme choice from the Settings window.
pub fn apply_theme_choice(s: &mut State, choice: crate::settings::ThemeChoice) {
    match choice {
        crate::settings::ThemeChoice::System => s.look.set_system(s.system_dark),
        crate::settings::ThemeChoice::Named(name) => {
            s.look.set_named(&name);
        }
    }
    s.spans = spans(s);
}

/// Applies a Markdown display mode (`Styled` or `Plain`) from the Settings window.
pub fn set_markdown_mode(s: &mut State, mode: crate::markdown::MarkdownMode) {
    if s.markdown_mode == mode {
        return;
    }
    s.markdown_mode = mode;
    s.spans = spans(s);
}

/// Turns Vim keys on (the writing in Normal, the maps of `<config>/vimrc` read again) or off
/// (plain typing).
pub fn set_vim(s: &mut State, on: bool) {
    let config = s.look.config.clone();
    set_vim_from(s, on, config.as_deref());
}

fn set_vim_from(s: &mut State, on: bool, config: Option<&std::path::Path>) {
    if s.vim_on == on {
        return;
    }
    s.vim_on = on;
    s.vim = if on { crate::vim::Vim::start(&mut s.edit) } else { crate::vim::Vim::default() };
    if on && let Some(text) = config.and_then(|d| std::fs::read_to_string(d.join("vimrc")).ok()) {
        s.vim.keymap = crate::vim::parse_vimrc(&text);
    }
    s.last_range = s.edit.range();
}

/// Turns Spellcheck on (the worker started, the text checked) or off (every mark and the
/// spelling tip gone, and the dictionary freed).
pub fn set_spellcheck(s: &mut State, on: bool) {
    if s.spell.on == on {
        return;
    }
    s.spell.on = on;
    if on {
        crate::spell::start(s);
    } else {
        crate::spell::stop(s);
    }
    s.spans = spans(s);
}

/// Another text replaced the writing: Vim starts it clean in Normal, its register kept.
pub fn vim_new_text(s: &mut State) {
    if s.vim_on {
        s.vim.open_document(&mut s.edit);
    }
}

/// Whether the writing is modal and out of Insert: typed letters are commands, the caret a
/// block, and no pick is offered.
pub fn vim_command(s: &State) -> bool {
    s.vim_on && !s.vim.inserting()
}

/// Builds a snapshot of main-window state for the Settings window.
pub fn settings_snapshot(s: &State) -> crate::settings::Snapshot {
    crate::settings::Snapshot {
        look: s.look.clone(),
        markdown: s.markdown_mode,
        vim: s.vim_on,
        spellcheck: s.spell.on,
        new_sites_in: s.sites.default_parent.clone(),
        config_dir: s.look.config.clone(),
        has_server: s.client.is_some(),
        harnesses_loaded: s.harnesses_loaded,
        tools: s.settings_tools.clone(),
        harness: s.settings_drafter.harness.clone(),
        model: s.settings_drafter.model.clone(),
        effort: s.settings_drafter.effort.clone(),
        models: s.settings_models.clone(),
        models_loading: s.settings_models_loading,
        models_by_tool: s.tool_models.clone(),
        tool_errors: s.tool_errors.clone(),
        efforts: s.settings_efforts.clone(),
        drafter_error: s.settings_drafter_error.clone(),
        key_source: s.jev_key_source.clone(),
    }
}

/// Asks the server where its Jev key comes from (on connect, Settings opening, key saved or removed).
pub fn ask_jev_key_source(s: &mut State) {
    if s.client.is_some() {
        s.jev_key_req = request(s, "rubric/jevKey", json!({}));
    }
}

/// Called after a Jev key is saved or removed: clears stale Jev errors and asks the server to
/// re-check its key source and re-ask open documents.
pub fn jev_key_changed(s: &mut State) {
    s.jev_refused = false;
    s.jev_errors.clear();
    s.jev_key_sheet = None;
    s.jev_key_sheet_pending = false;
    if s.client.is_some() {
        s.jev_key_req = request(s, "rubric/jevKey", json!({ "refresh": true }));
    }
}

/// True when `rubric/harnesses` has answered and none of the five drafting tools is installed.
pub fn no_drafting_tool(s: &State) -> bool {
    s.harnesses_loaded && !s.settings_tools.is_empty() && s.settings_tools.iter().all(|t| !t.installed)
}

/// Sends `rubric/checkKey` on behalf of the Settings window.
pub fn check_settings_key(s: &mut State, key: String) {
    if let Some(id) = request(s, "rubric/checkKey", json!({ "key": key })) {
        s.check_key_req = Some((id, KeyCheckTarget::Settings));
    }
}

/// Opens the first-run Jev key sheet if the server reported no key and the site is ready (not on
/// the Sites screen, not loading its first page, and not picking a theme).
pub fn maybe_open_key_sheet(s: &mut State) -> bool {
    if !s.jev_key_sheet_pending
        || s.jev_key_sheet.is_some()
        || s.jev_key_later
        || s.jev_key_sheet_seen
        || s.sites.open
        || s.site_theme.open
        || s.waiting_for_page
        || s.settings_open
        || s.jev_key_source.as_deref() != Some("none")
    {
        return false;
    }
    s.jev_key_sheet_pending = false;
    s.jev_key_sheet_seen = true;
    s.jev_key_sheet = Some(KeySheet {
        edit: TextEdit::new(""),
        revealed: false,
        checking: false,
        pending: None,
        error: None,
    });
    s.focus_key_sheet = true;
    true
}

/// Dismisses the first-run Jev key sheet via `Later` (or Esc) and remembers it in `app.json`.
pub fn key_sheet_later(s: &mut State, tx: &mut Tx) {
    tx.color_motion(rune::Spring::NONE);
    s.jev_key_later = true;
    s.jev_key_sheet = None;
    s.jev_key_sheet_pending = false;
    s.jev_key_sheet_seen = true;
    if let Some(cfg) = &s.look.config {
        let _ = crate::settings::save_jev_key_later(cfg, true);
    }
    page_laid_out(s, s.page_pane, tx.scale());
    if s.split > 0.0 && !s.sites.open && !s.site_theme.open {
        tx.focus("editor", false);
    }
}

/// Submits the Jev key typed in the first-run sheet, checking it with the server before keeping it.
pub fn key_sheet_save(s: &mut State, tx: &mut Tx) {
    tx.color_motion(rune::Spring::NONE);
    let val = {
        let Some(sheet) = &mut s.jev_key_sheet else { return };
        if sheet.checking {
            return;
        }
        let val = crate::post::sanitize_single_line(&sheet.edit.text).trim().to_string();
        if val.is_empty() {
            return;
        }
        sheet.error = None;
        val
    };
    if let Some(id) = request(s, "rubric/checkKey", json!({ "key": val })) {
        if let Some(sheet) = &mut s.jev_key_sheet {
            sheet.checking = true;
            sheet.pending = Some(val);
        }
        s.check_key_req = Some((id, KeyCheckTarget::Sheet));
        return;
    }
    // No server attached: save without checking and say so.
    finish_key_sheet_save(s, &val, Some("Not checked."), Some(tx));
}

/// Applies the `rubric/checkKey` response for the first-run key sheet.
pub fn apply_key_sheet_check(s: &mut State, res: crate::settings::KeyCheckResult) {
    let val = match &mut s.jev_key_sheet {
        Some(sheet) => {
            sheet.checking = false;
            sheet.pending.take()
        }
        None => return,
    };
    let Some(val) = val else { return };
    match res {
        crate::settings::KeyCheckResult::Ok => {
            finish_key_sheet_save(s, &val, None, None);
        }
        crate::settings::KeyCheckResult::Refused => {
            if let Some(sheet) = &mut s.jev_key_sheet {
                sheet.error = Some("Key refused".into());
            }
            s.focus_key_sheet = true;
        }
        crate::settings::KeyCheckResult::Unreachable(_) => {
            finish_key_sheet_save(s, &val, Some("Could not reach Jev."), None);
        }
    }
}

fn finish_key_sheet_save(s: &mut State, val: &str, notice: Option<&str>, tx: Option<&mut Tx>) {
    if let Some(cfg) = &s.look.config {
        if let Err(e) = crate::settings::write_jev_key_file(cfg, val) {
            eprintln!("jev key not saved: {e}");
            if let Some(sheet) = &mut s.jev_key_sheet {
                sheet.error = Some("Key could not be saved".into());
            }
            return;
        }
    }
    s.jev_key_source = Some("file".into());
    jev_key_changed(s);
    sync_settings(s);
    if let Some(fact) = notice {
        draft::flash(s, "Key saved", draft::Tone::Ink, fact);
    }
    if let Some(tx) = tx {
        page_laid_out(s, s.page_pane, tx.scale());
        if s.split > 0.0 && !s.sites.open && !s.site_theme.open {
            tx.focus("editor", false);
        }
    } else {
        s.focus_editor = true;
    }
}

/// Retries fetching and starting Hugo after a fetch failure or crash.
pub fn retry_hugo(s: &mut State) -> bool {
    if s.page_problem.is_none() || s.hugo_retrying || s.client.is_none() {
        return false;
    }
    s.hugo_retrying = true;
    request(s, "rubric/retryHugo", json!({}));
    true
}

/// Pushes current state to an open Settings window, if wired, and the look to an open Publish
/// window.
pub fn sync_settings(s: &State) {
    if let Some(cb) = &s.on_sync_settings {
        cb(s);
    }
    crate::publish::sync(s);
}

/// Opens Settings (`Ctrl+,`), querying `rubric/harnesses` and `rubric/drafter` if connected.
pub fn open_settings(s: &mut State) {
    if s.client.is_some() {
        s.settings_harnesses_req = request(s, "rubric/harnesses", json!({}));
        let (p, asked_model) = if s.has_saved_drafter {
            let mut p = json!({ "harness": s.settings_drafter.harness });
            if let Some(m) = &s.settings_drafter.model {
                p["model"] = json!(m);
            }
            (p, s.settings_drafter.model.is_some())
        } else {
            (json!({}), false)
        };
        s.settings_drafter_req = request(s, "rubric/drafter", p).map(|id| (id, asked_model));
        show_tool_models(s);
    }
    ask_jev_key_source(s);
    if let Some(cb) = &s.on_open_settings {
        s.settings_open = true;
        cb(s);
    }
}

/// Asks the server for the chosen drafting tool's models and the chosen model's efforts.
pub fn query_settings_drafter(s: &mut State, harness: String, model: Option<String>) {
    s.settings_drafter.harness = harness.clone();
    // Never the last tool's models under this one: its own, kept from before, or none yet.
    show_tool_models(s);
    if let Some(m) = &model {
        s.settings_drafter.model = Some(m.clone());
    }
    s.settings_drafter_error = None;
    let mut p = json!({ "harness": harness });
    let asked_model = model.is_some();
    if let Some(m) = model {
        p["model"] = json!(m);
    }
    s.settings_drafter_req = request(s, "rubric/drafter", p).map(|id| (id, asked_model));
}

/// A tool looked at in Settings: its models asked for, unless kept or asked already. Nothing
/// is chosen or sent as a choice.
pub fn load_tool_models(s: &mut State, tool: String) {
    if s.tool_models.contains_key(&tool) || s.tool_models_reqs.values().any(|t| *t == tool) {
        sync_settings(s);
        return;
    }
    if let Some(id) = request(s, "rubric/drafter", json!({ "harness": tool })) {
        s.tool_models_reqs.insert(id, tool);
    }
}

/// Settings' model list for its chosen tool: the models kept for it, or none while they load.
fn show_tool_models(s: &mut State) {
    match s.tool_models.get(&s.settings_drafter.harness) {
        Some(k) => {
            s.settings_models = k.models.clone();
            s.settings_models_loading = false;
        }
        None => {
            s.settings_models.clear();
            s.settings_models_loading = true;
        }
    }
}

/// The models in a `rubric/drafter` answer, when it has no error: kept for `tool`.
fn keep_tool_models(s: &mut State, tool: &str, v: &serde_json::Value, asked_model: bool) -> Option<Vec<String>> {
    let kept = crate::draft::Kept::parse(v)?;
    let models = kept.models.clone();
    crate::draft::Kept::keep(&mut s.tool_models, tool, kept, asked_model);
    Some(models)
}

/// Persists the chosen drafter to `app.json` and sends `rubric/setDrafter` to the server.
pub fn apply_settings_drafter(s: &mut State, harness: String, model: Option<String>, effort: Option<String>) {
    // A `rubric/drafter` asked before this choice describes the drafter before it: only its
    // models are kept, for the tool it asked about.
    if let Some((id, _)) = s.settings_drafter_req.take() {
        s.tool_models_reqs.insert(id, s.settings_drafter.harness.clone());
    }
    s.settings_drafter =crate::settings::SavedDrafter { harness: harness.clone(), model: model.clone(), effort: effort.clone() };
    s.has_saved_drafter = true;
    if let Some(cfg) = &s.look.config {
        let _ = crate::settings::save_drafter(cfg, &s.settings_drafter);
    }
    let mut p = json!({ "harness": harness });
    if let Some(m) = model {
        p["model"] = json!(m);
    }
    if let Some(e) = effort {
        p["effort"] = json!(e);
    }
    s.settings_set_drafter_req = request(s, "rubric/setDrafter", p);
}

/// The full file text: front matter (if present) joined with the body in `s.edit`.
pub fn full_text(s: &State) -> String {
    s.post.join(&s.edit.text)
}

/// Number of front-matter lines before line 0 of `s.edit`.
pub fn line_shift(s: &State) -> u32 {
    s.post.line_offset(&s.edit.text)
}

/// Whether a method is about the open document, which the site server never hears of when it
/// is the `vimrc`.
fn for_document(s: &State, method: &str) -> bool {
    s.post.is_vimrc()
        && (method.starts_with("textDocument/") || matches!(method, "rubric/cursor" | "rubric/part" | "rubric/parts" | "rubric/draft" | "rubric/alter" | "rubric/peek" | "rubric/choose"))
}

/// Tells the site server the open document is closed (never the `vimrc`, which it never had).
pub fn did_close(c: &crate::lsp::Client, s: &State) {
    if !s.post.is_vimrc() {
        c.notify("textDocument/didClose", json!({ "textDocument": { "uri": s.uri } }));
    }
}

/// Sends an LSP notification, shifting any body line numbers to whole-file lines in one place.
pub fn notify(s: &State, method: &str, params: serde_json::Value) {
    if for_document(s, method) {
        return;
    }
    let Some(c) = &s.client else { return };
    let shifted = crate::post::outgoing_to_file(method, params, line_shift(s));
    c.notify(method, shifted);
}

/// Sends an LSP request, shifting any body line numbers to whole-file lines and remembering the
/// shift for its response.
pub fn request(s: &mut State, method: &str, params: serde_json::Value) -> Option<i64> {
    if for_document(s, method) {
        return None;
    }
    let shift = line_shift(s);
    let shifted = crate::post::outgoing_to_file(method, params, shift);
    let id = s.client.as_ref()?.request(method, shifted);
    s.req_shift.insert(id, shift);
    Some(id)
}

/// Title shown in the top row: front matter's `title` (`Untitled` when empty) for managed posts,
/// or `title_of` (front matter, then first heading, then file name) for unreadable `Raw` posts.
pub fn display_title_for(path: &std::path::Path, post: &crate::post::Post, body: &str) -> String {
    if let Some(b) = post.block() {
        return b.label.clone();
    }
    if *post == crate::post::Post::Rubric {
        return "Rubric".into();
    }
    if post.is_vimrc() {
        return "vimrc".into();
    }
    match post.details() {
        Some(d) => {
            let t = d.title.trim();
            if t.is_empty() { "Untitled".into() } else { t.to_string() }
        }
        None => title_of(path, body),
    }
}

pub fn display_title(s: &State) -> String {
    display_title_for(&s.path, &s.post, &s.edit.text)
}

/// Loads `path` and `text` as the open document, resetting every piece of document state as
/// `State::open` makes it (text and undo, version at 1, pick, menus, drafts and marks, pending
/// requests) while keeping window state (server, page, look, split, sizes). Opens it on the
/// server when connected.
pub fn open_document(s: &mut State, path: PathBuf, text: String) {
    crate::look::close_panels(s);
    // A preview click still waiting for the list of pages is not this switch's.
    s.link_pending = None;
    let (post, body) = if is_vimrc(s, &path) { (crate::post::Post::Vimrc, text.clone()) } else { crate::post::split(&text) };
    let title_str = post.details().map(|d| d.title.clone()).unwrap_or_default();
    let mut title_edit = TextEdit::new(title_str);
    title_edit.set_caret(title_edit.text.len());
    let mut edit = TextEdit::new(body);
    edit.focused = s.split > 0.0 && !s.drawer.open && !s.sites.open;
    edit.set_caret(0);
    s.path = path;
    if let Some(site) = site_of(&s.path) {
        s.current_site = Some(site);
    }
    s.uri = file_uri(&s.path);
    s.disk = DiskStamp::of(&s.path);
    s.disk_conflict = false;
    s.unsaved_kept = newest_unsaved(&s.path);
    s.unsaved_remove_on_save = None;
    s.post = post;
    s.title_edit = title_edit;
    s.edit = edit;
    vim_new_text(s);
    s.quiet_rect = [0.0; 4];
    s.quiet_hover = false;
    s.req_shift.clear();
    s.version = 1;
    s.saved = text;
    s.last_range = (0, 0);
    s.cursor_line = None;
    s.page_path = None;
    s.ghost = None;
    s.starters.clear();
    s.asked = None;
    s.view = None;
    s.choice = None;
    s.drafts.clear();
    s.jev_errors.clear();
    crate::problems::clear(s);
    crate::spell::clear(s);
    s.flash = None;
    s.pending.clear();
    s.looked.set(None);
    s.looked_sent = None;
    s.looked_server_ms = 0.0;
    s.sent_at.clear();
    s.field = TextEdit::new("");
    s.field_of = None;
    s.field_live = false;
    s.held = None;
    s.anchor = None;
    s.anchor_wait = false;
    s.part_wait = None;
    s.set_next = None;
    s.setting = false;
    s.insert = None;
    s.said_on.clear();
    s.theme_before = None;
    s.save_error = None;
    s.save_arm = false;
    s.save_due = None;
    s.date_typed = None;
    s.date_picker = None;
    s.waiting_for_page = false;
    s.spans = spans(s);
    s.draft_marks = draft::marks(s);
    s.draft_boxes.clear();
    s.draft_boxes_for = (0, 0, 0, s.writing_zoom, 0);
    s.title = display_title(s);
    if let Some(t) = &s.ticker {
        t.rest();
    }
    if s.client.is_some() {
        let full = full_text(s);
        notify(s, "textDocument/didOpen", json!({
            "textDocument": { "uri": s.uri, "languageId": "markdown", "version": s.version, "text": full },
        }));
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": 0 }));
        s.cursor_line = Some(0);
    }
    ask(s);
}

/// Opens `rubric.md`'s block of `part` (its opening at `line`, its closing at `close`) in the
/// writing pane: only its inside is written, under `label`, with no details, and it saves into
/// the file as a post does. The page stays on the one it shows. With `rubric.md` already open the
/// same text is held as that block; else the open post is left as a switch leaves it.
pub fn open_block(s: &mut State, part: &str, label: &str, line: u32, close: u32, tx: &mut Tx) -> bool {
    let Some(site) = crate::posts::site_root(s) else { return false };
    let path = site.join("rubric.md");
    let page_path = s.page_path.clone();
    let open = !s.waiting_for_page && !s.uri.is_empty() && unescaped(&file_uri(&path)) == unescaped(&s.uri);
    if !open && !switch_document(s, path, tx) {
        return false;
    }
    let full = full_text(s);
    let Some((block, body)) = crate::post::split_block(&full, part, label, line, close) else { return false };
    let shift_before = line_shift(s);
    s.post = crate::post::Post::Block(block);
    let mut edit = TextEdit::new(body);
    edit.focused = s.split > 0.0;
    edit.set_caret(edit.text.len());
    s.edit = edit;
    vim_new_text(s);
    s.title_edit = TextEdit::new("");
    crate::problems::clear(s);
    crate::spell::clear(s);
    s.req_shift.clear();
    s.ghost = None;
    s.asked = None;
    s.starters.clear();
    s.last_range = s.edit.range();
    s.spans = spans(s);
    s.draft_marks = draft::marks(s);
    s.draft_boxes.clear();
    s.draft_boxes_for = (0, 0, 0, s.writing_zoom, 0);
    s.title = display_title(s);
    s.page_path = page_path;
    let at = line_shift(s) + position::line_char(&s.edit.text, s.edit.focus).0;
    if s.client.is_some() && (at != shift_before || s.cursor_line != Some(at)) {
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": at }));
        s.cursor_line = Some(at);
    }
    tx.scroll_to_y("writing", 0.0);
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
    true
}

/// What a new `vimrc` opens with.
pub const VIMRC_EXAMPLE: &str = "\" inoremap jk <Esc>\n\" nnoremap H ^\n\" nnoremap L $\n\" set timeoutlen=200\n";

/// The app's `<config>/vimrc`, when there is a config folder.
pub fn vimrc_path(s: &State) -> Option<PathBuf> {
    s.look.config.as_ref().map(|d| d.join("vimrc"))
}

fn is_vimrc(s: &State, path: &std::path::Path) -> bool {
    vimrc_path(s).is_some_and(|v| v == path)
}

/// Opens `<config>/vimrc` in the writing pane (an example when it is not there yet), the open
/// post saved and closed as a switch does. The page and the site stay as they were.
pub fn open_vimrc(s: &mut State, tx: &mut Tx) -> bool {
    let Some(path) = vimrc_path(s) else { return false };
    crate::site_theme::leave(s, tx);
    crate::parts::leave(s, tx);
    crate::drawer::close_no_focus(s, tx);
    crate::look::close_panels(s);
    s.rubric.open = false;
    s.rubric.links_from = None;
    if s.split <= 0.0 {
        crate::toolbar::set_panes(s, crate::toolbar::Panes::Both, tx);
    }
    if !s.post.is_vimrc() {
        if crate::posts::prepare_leave(s, Some(tx)).is_err() {
            return false;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => VIMRC_EXAMPLE.to_string(),
            Err(e) => {
                draft::flash(s, "vimrc not opened", draft::Tone::Warn, open_error_sentence(&e));
                return false;
            }
        };
        if let Some(c) = &s.client && !s.waiting_for_page && !s.uri.is_empty() {
            did_close(c, s);
        }
        let page_path = s.page_path.clone();
        open_document(s, path, text);
        s.page_path = page_path;
        tx.scroll_to_y("writing", 0.0);
    }
    if s.split > 0.0 {
        s.edit.focused = true;
        tx.focus("editor", false);
    }
    true
}

/// Opens `rubric.md` whole in the writing pane, from Layout: every byte in the writing, no title
/// or date, the caret at the start of `line` (else where it was when the file was already open).
/// It saves as a post does and meets a change on disk as a block does. The page stays on the one
/// it shows.
pub fn open_rubric(s: &mut State, line: Option<u32>, tx: &mut Tx) -> bool {
    let Some(site) = crate::posts::site_root(s) else { return false };
    let path = site.join("rubric.md");
    let page_path = s.page_path.clone();
    let open = !s.waiting_for_page && !s.uri.is_empty() && unescaped(&file_uri(&path)) == unescaped(&s.uri);
    if !open && !path.exists() && crate::markdown::save(&path, "").is_err() {
        return false;
    }
    if !open && !switch_document(s, path, tx) {
        return false;
    }
    let caret = match line {
        Some(l) => Some(position::line_range(&full_text(s), l).start),
        None if open && s.post == crate::post::Post::Rubric => None,
        None => Some(0),
    };
    if s.post != crate::post::Post::Rubric {
        let full = full_text(s);
        let shift_before = line_shift(s);
        let at = shift_before + position::line_char(&s.edit.text, s.edit.focus).0;
        let mut edit = TextEdit::new(full);
        edit.focused = s.split > 0.0;
        edit.set_caret(position::line_range(&edit.text, at).start);
        s.post = crate::post::Post::Rubric;
        s.edit = edit;
        vim_new_text(s);
        s.title_edit = TextEdit::new("");
        crate::problems::clear(s);
    crate::spell::clear(s);
        s.req_shift.clear();
        s.ghost = None;
        s.asked = None;
        s.starters.clear();
    }
    if let Some(c) = caret {
        s.edit.set_caret(c.min(s.edit.text.len()));
    }
    s.last_range = s.edit.range();
    s.spans = spans(s);
    s.draft_marks = draft::marks(s);
    s.draft_boxes.clear();
    s.draft_boxes_for = (0, 0, 0, s.writing_zoom, 0);
    s.title = display_title(s);
    s.page_path = page_path;
    let at = position::line_char(&s.edit.text, s.edit.focus).0;
    if s.client.is_some() && s.cursor_line != Some(at) {
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": at }));
        s.cursor_line = Some(at);
    }
    if line.is_none() {
        tx.scroll_to_y("writing", 0.0);
    } else {
        s.reveal_caret = true;
    }
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
    true
}

/// Switches from the open post to `path`: syncs clean external disk edits first, saves any unsaved
/// changes (stopping on failure or conflict so nothing is dropped), reads the new file before
/// closing the old one (flashing `Post not opened` on a read error while leaving the current post
/// open), then sends `didClose` and opens the new document with `open_document`.
pub fn switch_document(s: &mut State, path: PathBuf, tx: &mut Tx) -> bool {
    if !s.waiting_for_page && !s.uri.is_empty() && unescaped(&file_uri(&path)) == unescaped(&s.uri) {
        sync_from_disk(s, Some(tx));
        return true;
    }
    if crate::posts::prepare_leave(s, Some(tx)).is_err() {
        return false;
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("open {}: {e}", path.display());
            draft::flash(s, "Post not opened", draft::Tone::Warn, open_error_sentence(&e));
            return false;
        }
    };
    if let Some(c) = &s.client && !s.waiting_for_page && !s.uri.is_empty() {
        did_close(c, s);
    }
    open_document(s, path, text);
    tx.scroll_to_y("writing", 0.0);
    sync_draft_boxes(s, tx);
    true
}

/// Replaces the open post's writing with the rescued file from `.rubric/unsaved/`, marking the
/// post edited so the kept file is removed once this writing saves cleanly.
pub fn open_unsaved_kept(s: &mut State, tx: &mut Tx) -> bool {
    let Some(kept) = s.unsaved_kept.clone() else { return false };
    let text = match std::fs::read_to_string(&kept) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("open unsaved {}: {e}", kept.display());
            draft::flash(s, "Post not opened", draft::Tone::Warn, open_error_sentence(&e));
            s.unsaved_kept = None;
            return false;
        }
    };
    // rubric.md stays whole: its front matter is never split off.
    let (post, body) = s.post.resplit(&text);
    let title_str = post.details().map(|d| d.title.clone()).unwrap_or_default();
    let mut title_edit = TextEdit::new(title_str);
    title_edit.set_caret(title_edit.text.len());
    let mut edit = TextEdit::new(body);
    edit.focused = s.split > 0.0 && !s.drawer.open;
    edit.set_caret(0);
    crate::look::close_panels(s);
    s.post = post;
    s.title_edit = title_edit;
    s.edit = edit;
    vim_new_text(s);
    crate::problems::clear(s);
    crate::spell::clear(s);
    s.unsaved_kept = None;
    s.unsaved_remove_on_save = Some(kept);
    s.disk_conflict = false;
    s.save_error = None;
    s.version += 1;
    s.last_range = s.edit.range();
    drop_ghost(s);
    s.asked = None;
    s.spans = spans(s);
    s.draft_marks = draft::marks(s);
    s.draft_boxes.clear();
    s.draft_boxes_for = (0, 0, 0, s.writing_zoom, 0);
    s.title = display_title(s);
    if clean(s) {
        if let Some(kept) = s.unsaved_remove_on_save.take() {
            let _ = std::fs::remove_file(&kept);
        }
    } else {
        s.save_arm = true;
    }
    if s.client.is_some() && !s.waiting_for_page {
        let full = full_text(s);
        notify(s, "textDocument/didChange", json!({
            "textDocument": { "uri": s.uri, "version": s.version },
            "contentChanges": [{ "text": full }],
        }));
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": 0 }));
        s.cursor_line = Some(0);
    }
    schedule_save(s, tx);
    ask(s);
    true
}

/// Discards the rescued file in `.rubric/unsaved/` for the open post without changing the writing.
pub fn discard_unsaved_kept(s: &mut State) {
    if let Some(kept) = s.unsaved_kept.take() {
        let _ = std::fs::remove_file(&kept);
    }
}

/// Replaces the writing with `text` from disk, keeping the caret's line where it can when
/// `keep_line` is true.
fn apply_disk_text(s: &mut State, text: String, stamp: Option<DiskStamp>, keep_line: bool) {
    let (post, body) = s.post.resplit(&text);
    let (target_line, caret) = if keep_line {
        let (line, col) = position::line_char(&s.edit.text, s.edit.focus);
        let max_line = body.bytes().filter(|&b| b == b'\n').count() as u32;
        let target = line.min(max_line);
        (target, position::byte_at(&body, target, col))
    } else {
        (0, 0)
    };
    crate::look::close_panels(s);
    let title_str = post.details().map(|d| d.title.clone()).unwrap_or_default();
    let mut title_edit = TextEdit::new(title_str);
    title_edit.set_caret(title_edit.text.len());
    let mut edit = TextEdit::new(body);
    edit.focused = s.split > 0.0 && !s.drawer.open;
    edit.set_caret(caret);
    s.post = post;
    s.title_edit = title_edit;
    s.edit = edit;
    vim_new_text(s);
    crate::problems::clear(s);
    crate::spell::clear(s);
    s.saved = text;
    s.disk = stamp.or_else(|| DiskStamp::of(&s.path));
    s.disk_conflict = false;
    s.save_error = None;
    s.save_arm = false;
    s.save_due = None;
    s.version += 1;
    s.last_range = s.edit.range();
    drop_ghost(s);
    s.asked = None;
    s.spans = spans(s);
    s.draft_marks = draft::marks(s);
    s.draft_boxes.clear();
    s.draft_boxes_for = (0, 0, 0, s.writing_zoom, 0);
    s.title = display_title(s);
    if s.client.is_some() && !s.waiting_for_page {
        let full = full_text(s);
        notify(s, "textDocument/didChange", json!({
            "textDocument": { "uri": s.uri, "version": s.version },
            "contentChanges": [{ "text": full }],
        }));
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": target_line }));
        s.cursor_line = Some(target_line);
    }
    ask(s);
}

/// Replaces the writing with the file's text on disk after `Post changed on disk`.
pub fn reload_from_disk(s: &mut State) -> bool {
    let text = match std::fs::read_to_string(&s.path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("reload {}: {e}", s.path.display());
            draft::flash(s, "Post not opened", draft::Tone::Warn, open_error_sentence(&e));
            return false;
        }
    };
    apply_disk_text(s, text, None, false);
    true
}

/// Checks whether the open post changed on disk: costs one `stat(2)` when untouched. If the app's
/// writing is clean, silently takes the file's text while keeping the caret's line where it can.
/// If the app has unsaved writing, flags `disk_conflict`. Returns whether state shown by the view
/// changed.
pub fn sync_from_disk(s: &mut State, tx: Option<&mut Tx>) -> bool {
    if s.waiting_for_page || (s.disk_conflict && !clean(s)) {
        return false;
    }
    match check_disk_change(&s.path, &mut s.disk, &s.saved) {
        DiskChange::Same => false,
        DiskChange::Changed(text, stamp) => {
            if clean(s) {
                apply_disk_text(s, text, Some(stamp), true);
                if let Some(tx) = tx {
                    sync_draft_boxes(s, tx);
                }
                true
            } else {
                let changed = !s.disk_conflict || s.save_error.is_some();
                s.disk_conflict = true;
                s.save_error = None;
                s.save_arm = false;
                s.save_due = None;
                changed
            }
        }
    }
}

/// Native window activation/deactivation (`El::on_window_focus`): on focus gain, checks disk in
/// one `stat(2)` and skips view rebuild (`Tx::live_only`) when nothing changed.
pub fn window_focused(s: &mut State, focused: bool, tx: &mut Tx) {
    if !focused || !sync_from_disk(s, Some(tx)) {
        tx.live_only();
    }
}

/// Short writer-facing sentence for a file read error.
pub fn open_error_sentence(e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::NotFound => "The post is no longer on disk.".into(),
        ErrorKind::PermissionDenied => "The file could not be read.".into(),
        _ => "The file could not be read.".into(),
    }
}

/// Once a post switch finishes drawing its first frame: how long Return/click to drawn took.
pub fn switch_drawn(s: &State) -> Option<String> {
    let begun = s.switched.take()?;
    Some(format!("post drawn {:.1} ms: {}", begun.elapsed().as_secs_f64() * 1000.0, s.title))
}

/// How strong a misspelled word's underline is, beside a problem's 0.55.
const SPELL_ALPHA: f32 = 0.3;

/// The Markdown's colors from the app's theme.
pub fn marks(p: &crate::theme::Palette) -> markdown::Theme {
    markdown::Theme { dim: p.ink3, accent: p.accent, warn: p.fail }
}

/// The Markdown styles for the text as it is, scaled to `s.writing_zoom`, the `new:` lines by
/// their drafts, honoring `s.markdown_mode` (`Styled` or `Plain`).
pub fn spans(s: &State) -> Vec<Span> {
    // The `vimrc` is plain text.
    if s.post.is_vimrc() {
        return Vec::new();
    }
    let tones: Vec<(u32, draft::Tone)> = s.drafts.iter().map(|(l, st)| (*l, st.tone())).collect();
    let mut out = markdown::spans_with_mode(&s.edit.text, &marks(&s.look.palette), &tones, s.writing_scale(), s.markdown_mode);
    crate::problems::underline_spans(&s.problems, &s.edit.text, s.problems_typing_line, s.look.palette.ink.alpha(0.55), &mut out);
    crate::spell::underline_spans(s, s.look.palette.ink.alpha(SPELL_ALPHA), &mut out);
    out
}

/// Sets writing zoom to `pct` (must be in `WRITING_STEPS`), updates spans, invalidates cached
/// panel anchors, persists to `app.json`, and captures the caret's vertical screen position so
/// `writing_zoom_mounted` keeps the caret anchored in view without jumping.
pub fn set_writing_zoom(s: &mut State, pct: u16, tx: Option<&mut Tx>) -> bool {
    if !crate::toolbar::WRITING_STEPS.contains(&pct) || s.writing_zoom == pct {
        return false;
    }
    s.writing_zoom = pct;
    s.anchor = None;
    s.spans = spans(s);
    if let Some(tx) = tx {
        tx.instant();
        if s.title_edit.focused {
            s.writing_zoom_anchor = None;
            tx.scroll_to_y("writing", 0.0);
        } else if s.pane[3] > 0.0 {
            let caret = s.edit.range().1;
            let pane_top = s.pane[1];
            let pane_h = s.pane[3];
            // Reads queued here execute in `run_pick_reads` against the OLD layout right before
            // `commit_for` lays out the new font size, capturing the caret's screen Y before zoom.
            tx.text_line("editor", caret, move |s: &mut State, line, _| {
                let center = pane_top + pane_h * 0.5;
                let target = if let Some(line) = line {
                    let screen_y = line.rect[1] + line.rect[3] * 0.5;
                    if screen_y >= pane_top && screen_y <= pane_top + pane_h {
                        screen_y
                    } else {
                        center
                    }
                } else {
                    center
                };
                s.writing_zoom_anchor = Some(target);
            });
        }
    }
    if let Some(config) = &s.look.config {
        if let Err(e) = crate::theme::save_zooms(config, s.writing_zoom, s.page_zoom) {
            eprintln!("zoom not kept: {e}");
        }
    }
    true
}

/// Steps writing zoom down (`-1`), up (`1`), or resets to 100% (`0`).
pub fn step_writing_zoom(s: &mut State, delta: i8, tx: &mut Tx) -> bool {
    let next = crate::toolbar::step_writing_zoom(s.writing_zoom, delta);
    set_writing_zoom(s, next, Some(tx))
}

/// Runs inside Rune's same-frame `deliver_mounts` immediately after `"editor"`, `"post-title"`,
/// and `"post-quiet"` lay out at a new writing zoom: restores the scroll offset so the caret stays
/// anchored at its pre-zoom screen position, and refreshes `editor_rect`, `quiet_rect`, and draft
/// boxes before the frame paints (zero frames at the old size).
pub fn writing_zoom_mounted(s: &mut State, tx: &mut Tx) {
    s.writing_zoom_synced = s.writing_zoom;
    s.anchor = None;
    tx.read_layout("writing-body", |s: &mut State, rect, _| {
        if let Some(rect) = rect {
            s.writing_body_y = rect[1];
        }
    });
    tx.read_layout("editor", |s: &mut State, rect, _| {
        if let Some(rect) = rect {
            s.editor_rect = rect;
        }
    });
    tx.read_layout("post-quiet", |s: &mut State, rect, _| {
        if let Some(rect) = rect {
            s.quiet_rect = rect;
        }
    });
    if let Some(target_y) = s.writing_zoom_anchor.take() {
        let caret = s.edit.range().1;
        tx.text_line("editor", caret, move |s: &mut State, line, tx| {
            if let Some(line) = line {
                let cur_scroll = (s.pane[1] - s.writing_body_y).max(0.0);
                let new_y = line.rect[1] + line.rect[3] * 0.5;
                let next_scroll = (cur_scroll + (new_y - target_y)).max(0.0);
                let shift = next_scroll - cur_scroll;
                if shift.abs() > 0.5 {
                    tx.scroll_to_y("writing", next_scroll);
                    s.writing_body_y -= shift;
                    s.editor_rect[1] -= shift;
                    s.quiet_rect[1] -= shift;
                }
            }
        });
    }
    sync_draft_boxes(s, tx);
}

/// The app drawn in another look: the writing's colors follow.
pub fn set_look(s: &mut State, look: crate::theme::Look) {
    s.look = look;
    s.spans = spans(s);
}

/// The theme drawn changed (the list of themes moved): the writing's colors follow.
pub fn show_theme(s: &mut State, name: &str) -> bool {
    let shown = s.look.show(name);
    s.spans = spans(s);
    shown
}

/// The post's title: front matter `title:` (plain or quoted), else the first ATX heading outside
/// front matter and code fences, else its file's name.
pub fn title_of(path: &std::path::Path, text: &str) -> String {
    let mut lines = text.split('\n').peekable();
    if lines.peek().is_some_and(|l| l.trim_end() == "---") {
        lines.next();
        let mut fm = Vec::new();
        let mut closed = false;
        for l in lines.by_ref() {
            let trimmed = l.trim_end();
            if trimmed == "---" || trimmed == "..." {
                closed = true;
                break;
            }
            fm.push(trimmed);
        }
        if closed {
            for l in fm {
                if let Some(rest) = l.strip_prefix("title:") {
                    let val = unquote_yaml(rest.trim());
                    if !val.is_empty() {
                        return val;
                    }
                }
            }
        }
    }
    let mut fence = false;
    for l in lines {
        let t = l.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let n = t.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&n) && t[n..].starts_with([' ', '\t']) {
            let words = t[n..].trim().trim_end_matches('#').trim();
            if !words.is_empty() {
                return words.to_string();
            }
        }
    }
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn unquote_yaml(v: &str) -> String {
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out.trim().to_string()
    } else if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        v[1..v.len() - 1].replace("''", "'").trim().to_string()
    } else {
        v.trim().to_string()
    }
}

/// Whether the full file text (front matter + body) is as last written. Zero allocation.
pub fn clean(s: &State) -> bool {
    s.post.matches_full(&s.edit.text, &s.saved)
}

/// The saved state shown in the top row.
pub fn save_state(s: &State) -> SaveState {
    if s.save_error.is_some() || s.disk_conflict {
        SaveState::Failed
    } else if clean(s) {
        SaveState::Saved
    } else {
        SaveState::Edited
    }
}

/// Arms the autosave timer on the window's clock whenever a change queued one.
pub fn schedule_save(s: &mut State, tx: &mut Tx) {
    if s.save_arm {
        s.save_arm = false;
        s.save_due = Some(tx.clock() + AUTOSAVE_SECS);
        tx.wake_after(std::time::Duration::from_secs_f64(AUTOSAVE_SECS));
    }
}

/// App-level poll hook (`AppSpec::poll`): drives Insert part…'s search pause and autosave.
/// Does nothing and schedules no wakes while neither is due.
pub fn poll(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = crate::insert::poll(s, clock, tx);
    changed |= crate::site_theme::poll(s, clock, tx);
    changed |= crate::studio::poll(s, tx);
    changed |= crate::rubric::poll(s, tx);
    changed |= crate::parts::poll(s, clock, tx);
    changed |= crate::drawer::left(s, clock, tx);
    // Vim keys a map held, played once its time is up.
    if s.vim_on
        && let Some(due) = s.vim.due()
    {
        let now = (clock * 1000.0) as u64;
        if now >= due {
            let out = s.vim.tick(&mut s.edit, now);
            crate::editor::vim_out(s, out, tx);
            changed = true;
        } else {
            tx.wake_after(std::time::Duration::from_millis(due - now));
        }
    }
    if s.save_arm {
        s.save_arm = false;
        s.save_due = Some(clock + AUTOSAVE_SECS);
        tx.wake_after(std::time::Duration::from_secs_f64(AUTOSAVE_SECS));
    } else if let Some(due) = s.save_due {
        if clock < due {
            tx.wake_after(std::time::Duration::from_secs_f64(due - clock));
        } else {
            s.save_due = None;
            if !s.waiting_for_page && (!clean(s) || s.save_error.is_some()) {
                save(s);
                changed = true;
            }
        }
    }
    changed
}

/// The text changed: a new version, new styles, and the whole text to the server.
pub fn changed(s: &mut State) {
    // Typing is not the panels': they go (a choice that changed the text closed them already).
    crate::look::close_panels(s);
    s.part_wait = None;
    sent(s);
    moved(s);
    ask(s);
    crate::inline::sync(s);
}

/// A panel rewrote its line (a setting changed): as `changed`, with the panels left open.
pub fn rewritten(s: &mut State) {
    sent(s);
    s.last_range = s.edit.range();
    ask(s);
    crate::inline::sync(s);
}

/// Typing in the title field changed the post's title: closes open panels, updates front matter,
/// sends the whole file to the server, and arms autosave.
pub fn title_changed(s: &mut State, tx: &mut Tx) {
    crate::look::close_panels(s);
    s.part_wait = None;
    let clean = crate::post::sanitize_single_line(&s.title_edit.text);
    if clean != s.title_edit.text {
        s.title_edit.text = clean;
        let end = s.title_edit.text.len();
        s.title_edit.set_caret(end);
    }
    let text = s.title_edit.text.clone();
    if let Some(fm) = s.post.front_matter_mut() {
        fm.set_title(&text);
    }
    details_changed(s, tx);
}

/// Front matter changed (from the title field or the Post panel): updates the top row title,
/// sends the whole file to the server, keeps cursor aligned if front-matter line count changed,
/// and arms autosave without closing an open Post panel.
pub fn details_changed(s: &mut State, tx: &mut Tx) {
    details_changed_quiet(s);
    schedule_save(s, tx);
}

/// `details_changed` without a transaction: autosave is armed and the next frame's `poll` times it.
pub fn details_changed_quiet(s: &mut State) {
    s.version += 1;
    drop_ghost(s);
    s.title = display_title(s);
    if !s.waiting_for_page {
        if s.disk_conflict || (clean(s) && s.save_error.is_none()) {
            s.save_arm = false;
            s.save_due = None;
        } else {
            s.save_arm = true;
        }
    }
    if s.client.is_some() && !s.waiting_for_page {
        let full = full_text(s);
        notify(s, "textDocument/didChange", json!({
            "textDocument": { "uri": s.uri, "version": s.version },
            "contentChanges": [{ "text": full }],
        }));
        let line = position::line_char(&s.edit.text, s.edit.focus).0;
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": line }));
        s.cursor_line = Some(line);
    }
}

/// Sends the whole text at the current version to the server (front matter set outside the
/// fields, such as the site's name on its home page).
pub fn notify_full_text(s: &State) {
    if s.client.is_some() && !s.waiting_for_page {
        let full = full_text(s);
        notify(s, "textDocument/didChange", json!({
            "textDocument": { "uri": s.uri, "version": s.version },
            "contentChanges": [{ "text": full }],
        }));
    }
}

fn sent(s: &mut State) {
    s.version += 1;
    drop_ghost(s);
    crate::problems::on_edit(s);
    crate::spell::on_edit(s);
    s.spans = spans(s);
    s.draft_marks = draft::marks(s);
    s.title = display_title(s);
    if !s.waiting_for_page {
        if s.disk_conflict || (clean(s) && s.save_error.is_none()) {
            s.save_arm = false;
            s.save_due = None;
        } else {
            s.save_arm = true;
        }
    }
    if s.client.is_some() && !s.waiting_for_page {
        let full = full_text(s);
        notify(s, "textDocument/didChange", json!({
            "textDocument": { "uri": s.uri, "version": s.version },
            "contentChanges": [{ "text": full }],
        }));
    }
}

/// `"editor"` moved, scrolled or resized: records its rect and refreshes draft line boxes only
/// when the text, draft set, or editor dimensions changed (never during plain scrolling).
pub fn editor_laid_out(s: &mut State, rect: [f32; 4], tx: &mut Tx) {
    s.editor_rect = rect;
    sync_draft_boxes(s, tx);
    if s.draft_marks.is_empty() && s.panels.is_empty() && !s.anchor_wait {
        tx.live_only();
    }
}

/// Refreshes `s.draft_boxes` via `Tx::text_line` when the text, draft lines, writing zoom, or
/// editor size changed since the last query. Does nothing while idle or scrolling.
pub fn sync_draft_boxes(s: &mut State, tx: &mut Tx) {
    crate::rubric::sync_boxes(s, tx);
    let sig = marks_sig(&s.draft_marks);
    let stamp = (s.version, (s.editor_rect[2] * 10.0).round() as i32, (s.editor_rect[3] * 10.0).round() as i32, s.writing_zoom, sig);
    if s.draft_marks.is_empty() {
        s.draft_boxes.clear();
        s.draft_boxes_for = stamp;
        return;
    }
    if s.editor_rect[2] <= 0.0 || s.draft_boxes_for == stamp {
        return;
    }
    s.draft_boxes_for = stamp;
    s.draft_boxes_seq = s.draft_boxes_seq.wrapping_add(1);
    let seq = s.draft_boxes_seq;
    let keep: Vec<u32> = s.draft_marks.iter().map(|m| m.line).collect();
    s.draft_boxes.retain(|l, _| keep.contains(l));
    let scale = s.writing_scale();
    for m in s.draft_marks.clone() {
        let text_w = draft::writing_width(&s.edit.text[m.start..m.end], scale);
        let (line_no, m_start, m_end) = (m.line, m.start, m.end);
        let keep = move |s: &mut State, box_: rune::TextLine| {
            s.draft_boxes.insert(line_no, DraftBox {
                dy: box_.rect[1] - s.editor_rect[1],
                h: box_.rect[3],
                wrapped: box_.next.is_some_and(|next| next <= m_end),
                text_w,
                start: m_start,
                end: m_end,
            });
        };
        // A read asked for in an edit sees the layout from before the edit. It is kept only when
        // it fits the text as it is now; the read it asks for in turn sees the edit laid out.
        tx.text_line("editor", m_start, move |s: &mut State, box_, tx| {
            if s.draft_boxes_seq != seq {
                return;
            }
            if let Some(box_) = box_
                && fits(&s.edit.text, &box_, m_start, m_end)
            {
                keep(s, box_);
            }
            tx.text_line("editor", m_start, move |s: &mut State, box_, _| {
                if s.draft_boxes_seq == seq
                    && let Some(box_) = box_
                {
                    keep(s, box_);
                }
            });
        });
    }
}

/// Whether a measured line box for the line `start..end` fits `text`: it starts there, and its
/// next line starts either inside the line (a wrap) or right after its newline. A box measured
/// before an edit reached the layout does not.
pub fn fits(text: &str, b: &rune::TextLine, start: usize, end: usize) -> bool {
    b.start == start
        && match b.next {
            Some(next) => (next > start && next < end) || next == end + 1,
            None => end == text.len(),
        }
}

fn marks_sig(marks: &[draft::Mark]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for m in marks {
        m.line.hash(&mut h);
        m.start.hash(&mut h);
        m.end.hash(&mut h);
    }
    h.finish()
}

/// After a message from the server: a field a panel opened with takes the keys, any queued
/// autosave is armed on the window's clock, and any new or removed draft line updates its box.
pub fn follow_up(s: &mut State, tx: &mut Tx) {
    // A link clicked in the page waited for the list of pages, which has come.
    if s.pages_req.is_none()
        && let Some(path) = s.link_pending.take()
    {
        follow_link(s, &path, tx, false);
    }
    if std::mem::take(&mut s.chooser_reveal) {
        crate::draft::reveal_chosen(s, tx);
    }
    if std::mem::take(&mut s.reveal_caret) {
        reveal_caret(tx, s.edit.range().1);
    }
    crate::studio::reveal(s, tx);
    if std::mem::take(&mut s.focus_key_sheet) && s.jev_key_sheet.is_some() {
        tx.focus("key-sheet-input", false);
    } else if std::mem::take(&mut s.focus_field) {
        crate::look::give_field(s, tx);
    } else if std::mem::take(&mut s.focus_editor)
        && s.split > 0.0
        && !s.drawer.open
        && !s.sites.open
        && !s.site_settings.open
        && s.jev_key_sheet.is_none()
    {
        tx.focus("editor", false);
    }
    // Keep native X11 web view parked while the key sheet or Hugo error view is shown, and restore
    // it when they close.
    if s.page_pane[2] > 0.0 && s.view_slide.get().is_none() {
        page_laid_out(s, s.page_pane, tx.scale());
    }
    schedule_save(s, tx);
    sync_draft_boxes(s, tx);
}

/// Scrolls the writing so the line at byte `caret` shows, a third of the way down, when it is
/// out of view; a line in view moves nothing.
fn reveal_caret(tx: &mut Tx, caret: usize) {
    use std::{cell::Cell, rc::Rc};
    let view = Rc::new(Cell::new(None::<[f32; 4]>));
    let body = Rc::new(Cell::new(None::<[f32; 4]>));
    let (v, b) = (view.clone(), body.clone());
    tx.read_layout("writing", move |_: &mut State, rect, _| v.set(rect));
    tx.read_layout("writing-body", move |_: &mut State, rect, _| b.set(rect));
    tx.text_line("editor", caret, move |_: &mut State, line, tx| {
        let (Some(line), Some(view), Some(body)) = (line, view.get(), body.get()) else { return };
        let (top, bottom) = (line.rect[1], line.rect[1] + line.rect[3]);
        if top >= view[1] && bottom <= view[1] + view[3] {
            return;
        }
        let scrolled = (view[1] - body[1]).max(0.0);
        tx.scroll_to_y("writing", (scrolled + top - view[1] - view[3] / 3.0).max(0.0));
    });
}

/// The status line came up under the writing, taking `crate::STATUS` points off its bottom:
/// a caret line that was wholly in view and is now under it scrolls up just far enough to show.
/// A line the writer scrolled away from stays put.
pub fn status_shown(tx: &mut Tx, caret: usize) {
    use std::{cell::Cell, rc::Rc};
    let view = Rc::new(Cell::new(None::<[f32; 4]>));
    let body = Rc::new(Cell::new(None::<[f32; 4]>));
    let (v, b) = (view.clone(), body.clone());
    tx.read_layout("writing", move |_: &mut State, rect, _| v.set(rect));
    tx.read_layout("writing-body", move |_: &mut State, rect, _| b.set(rect));
    tx.text_line("editor", caret, move |_: &mut State, line, tx| {
        let (Some(line), Some(view), Some(body)) = (line, view.get(), body.get()) else { return };
        let (top, bottom, view_bottom) = (line.rect[1], line.rect[1] + line.rect[3], view[1] + view[3]);
        if top < view[1] || bottom <= view_bottom + 0.5 || bottom > view_bottom + crate::STATUS + 0.5 {
            return;
        }
        let scrolled = (view[1] - body[1]).max(0.0);
        tx.scroll_to_y("writing", scrolled + bottom - view_bottom);
    });
}

/// A plain click in the page on the block that starts at the file's `file_line`
/// (`rubric/clicked`): the caret goes to the start of that line, an open menu closes, the keys
/// come back to the writing and it shows the line. The text is not touched. A line in the front
/// matter or past the end does nothing. Answers whether anything changed.
pub fn page_clicked(s: &mut State, file_line: u32) -> bool {
    // Under the theme picker or Rubric's List the writing is hidden, and the sample is no one's writing.
    if s.waiting_for_page || s.site_theme.open || s.rubric.open || s.parts.open {
        return false;
    }
    let Some(line) = file_line.checked_sub(line_shift(s)) else { return false };
    if line > position::line_char(&s.edit.text, s.edit.text.len()).0 {
        return false;
    }
    crate::look::close_panels(s);
    s.edit.set_caret(position::line_range(&s.edit.text, line).start);
    s.focus_editor = true;
    s.reveal_caret = true;
    if s.page_has_keys {
        s.page_has_keys = false;
        send_page(s, vec![crate::page::PageCmd::Keys(false)]);
    }
    moved(s);
    true
}

/// Run after each drawn frame (`App::on_frame_drawn`) and after each change: a caret that
/// moved to another line tells the page, never twice for the same line.
pub fn moved(s: &mut State) -> bool {
    // A press in the writing while in Visual: Normal at the caret.
    if s.vim_on {
        s.vim.moved_elsewhere(&mut s.edit);
    }
    let range = s.edit.range();
    if range == s.last_range {
        return false;
    }
    s.last_range = range;
    // The caret went elsewhere: the panels were for where it was.
    crate::look::close_panels(s);
    let line = position::line_char(&s.edit.text, s.edit.focus).0;
    let left_word = crate::spell::moved(s);
    if s.problems_typing_line.is_some_and(|l| l != line) {
        s.problems_typing_line = None;
        s.spans = spans(s);
    } else if left_word {
        s.spans = spans(s);
    }
    if s.cursor_line != Some(line) && s.client.is_some() {
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": line }));
        s.cursor_line = Some(line);
    }
    // The caret left the pick's line, or the end of it.
    if s.ghost.as_ref().is_some_and(|g| ghost::wants(&s.edit.text, s.edit.focus) != Some(g.line)) {
        drop_ghost(s);
    }
    ask(s);
    crate::inline::sync(s);
    true
}

/// On a `:::` line with the caret at its end, ask the server for its pick; not again for the
/// same version and line while that question is unanswered.
fn ask(s: &mut State) {
    if vim_command(s) || s.post.is_vimrc() {
        return;
    }
    let Some(line) = ghost::wants(&s.edit.text, s.edit.focus) else { return };
    if s.asked.is_some_and(|(_, v, l)| v == s.version && l == line) {
        return;
    }
    if s.client.is_none() {
        return;
    }
    let (l, character) = position::line_char(&s.edit.text, s.edit.focus);
    let Some(id) = request(s, "textDocument/inlineCompletion", json!({
        "textDocument": { "uri": s.uri },
        "position": { "line": l, "character": character },
        "context": { "triggerKind": 2 },
    })) else {
        return;
    };
    s.asked = Some((id, s.version, line));
}

/// The ghost goes; a page showing another pick than the first goes back to the first.
pub fn drop_ghost(s: &mut State) {
    if let Some(g) = s.ghost.take()
        && g.chose
    {
        notify(s, "rubric/choose", json!({ "uri": s.uri, "line": g.line }));
    }
}

/// Shows pick `at` of the ghost on its line and in the page.
pub fn choose(s: &mut State, at: usize) {
    let Some(g) = s.ghost.as_mut().filter(|g| at < g.picks.len() && g.at != at) else { return };
    g.at = at;
    g.chose = true;
    let line = g.line;
    notify(s, "rubric/choose", json!({ "uri": s.uri, "line": line, "index": at }));
}

/// The ghost to draw: set, and the caret still at the end of its line.
pub fn showing(s: &State) -> Option<&ghost::Ghost> {
    s.ghost.as_ref().filter(|g| !vim_command(s) && g.version == s.version && ghost::wants(&s.edit.text, s.edit.focus) == Some(g.line))
}

/// The server answered initialize: open the document as it is now (or ask `rubric/pages` when
/// started on a site folder), and say where the caret is.
pub fn connected(s: &mut State, client: crate::lsp::Client) {
    s.site_failed = false;
    s.client = Some(client);
    if s.waiting_for_page {
        s.pages_req = request(s, "rubric/pages", json!({}));
    } else {
        let full = full_text(s);
        notify(s, "textDocument/didOpen", json!({
            "textDocument": { "uri": s.uri, "languageId": "markdown", "version": s.version, "text": full },
        }));
        let line = position::line_char(&s.edit.text, s.edit.focus).0;
        notify(s, "rubric/cursor", json!({ "uri": s.uri, "line": line }));
        s.cursor_line = Some(line);
        s.last_range = s.edit.range();
        ask(s);
    }
    if s.has_saved_drafter {
        let d = s.settings_drafter.clone();
        let mut p = json!({ "harness": d.harness });
        if let Some(m) = d.model {
            p["model"] = json!(m);
        }
        if let Some(e) = d.effort {
            p["effort"] = json!(e);
        }
        s.settings_set_drafter_req = request(s, "rubric/setDrafter", p);
    } else {
        s.settings_drafter_req = request(s, "rubric/drafter", json!({})).map(|id| (id, false));
    }
    s.settings_harnesses_req = request(s, "rubric/harnesses", json!({}));
    ask_jev_key_source(s);
    sync_settings(s);
}

/// A started client for `site` (site generation `site_gen`) is ready: it connects when that is
/// still the site being opened. One that arrives for a site already left (a quick A, B, C switch)
/// says `rubric/leave` and stops, so that site's process does not stay for nothing; not when the
/// app is back on that site, whose newer client may already be connected.
pub fn client_arrived(s: &mut State, client: crate::lsp::Client, site: &std::path::Path, site_gen: u64) {
    if s.site_gen == site_gen {
        connected(s, client);
        return;
    }
    if s.current_site.as_deref() != Some(site) {
        client.notify("rubric/leave", serde_json::Value::Null);
    }
    client.stop();
}

/// The server for site generation `site_gen` did not start: the status line offers Retry.
/// Returns whether it was still the site being opened.
pub fn site_not_started(s: &mut State, site_gen: u64) -> bool {
    if s.site_gen != site_gen || s.client.is_some() {
        return false;
    }
    s.site_failed = true;
    true
}

/// Retry on `Site not started`: starts the open site's server again.
pub fn retry_site(s: &mut State) -> bool {
    let Some(site) = s.current_site.clone().filter(|_| s.site_failed) else { return false };
    s.site_failed = false;
    s.site_gen = s.site_gen.wrapping_add(1);
    let site_gen = s.site_gen;
    if let Some(cb) = &s.on_switch_site {
        cb(None, site, site_gen);
    }
    true
}

/// What the server sent that the slice acts on. Returns whether anything the view reads may
/// have changed, so `AppHandle::update_if` skips an idle redraw for dropped messages or the
/// first half of a paired part+draft answer.
pub fn incoming(s: &mut State, m: crate::lsp::Incoming) -> bool {
    use crate::lsp::Incoming;
    match m {
        // Only the answer to the last question, for the version and line it was asked about.
        Incoming::Response { id, result } => {
            let shift = s.req_shift.remove(&id).unwrap_or_else(|| line_shift(s));
            if crate::studio::answered(s, id, &result) {
                return true;
            }
            if crate::site_theme::answered(s, id, &result) {
                return true;
            }
            if crate::links::answered(s, id, &result) {
                return true;
            }
            if crate::rubric::answered(s, id, &result) {
                return true;
            }
            if crate::parts::answered(s, id, &result) {
                return true;
            }
            if crate::publish::answered(s, id, &result) {
                return true;
            }
            if let Some((req_id, target)) = s.check_key_req
                && req_id == id
            {
                s.check_key_req = None;
                let res = match result {
                    Ok(v) => crate::settings::KeyCheckResult::parse(&v),
                    Err(e) => crate::settings::KeyCheckResult::Unreachable(e),
                };
                match target {
                    KeyCheckTarget::Sheet => {
                        apply_key_sheet_check(s, res);
                        return true;
                    }
                    KeyCheckTarget::Settings => {
                        if let Some(cb) = &s.on_settings_key_check {
                            cb(res);
                        }
                        return false;
                    }
                }
            }
            if s.jev_key_req == Some(id) {
                s.jev_key_req = None;
                let prev = s.jev_key_source.clone();
                s.jev_key_source = result.ok().and_then(|v| v.get("source").and_then(serde_json::Value::as_str).map(str::to_string));
                let mut opened = false;
                match s.jev_key_source.as_deref() {
                    Some("none") => {
                        s.jev_refused = false;
                        if !s.jev_key_later && !s.jev_key_sheet_seen {
                            s.jev_key_sheet_pending = true;
                            opened = maybe_open_key_sheet(s);
                        }
                    }
                    Some(_) => {
                        s.jev_key_sheet_pending = false;
                        if s.jev_key_sheet.is_some() {
                            s.jev_key_sheet = None;
                            opened = true;
                        }
                    }
                    None => {}
                }
                sync_settings(s);
                return opened || s.jev_key_source != prev;
            }
            if s.settings_harnesses_req == Some(id) {
                s.settings_harnesses_req = None;
                if let Ok(v) = result
                    && let Some(arr) = v.as_array()
                {
                    s.harnesses_loaded = true;
                    s.settings_tools = crate::draft::Tool::list(&serde_json::Value::Array(arr.clone()));
                    // Every other installed tool's models, so choosing one shows them at once.
                    let others: Vec<String> = s.settings_tools.iter()
                        .filter(|t| t.installed && t.name != s.settings_drafter.harness && !s.tool_models.contains_key(&t.name))
                        .map(|t| t.name.clone())
                        .collect();
                    for tool in others {
                        if let Some(id) = request(s, "rubric/drafter", json!({ "harness": tool })) {
                            s.tool_models_reqs.insert(id, tool);
                        }
                    }
                    sync_settings(s);
                    return true;
                }
                return false;
            }
            if let Some(tool) = s.tool_models_reqs.remove(&id) {
                // A listing that failed: its reason shown in the models' place, never `Loading`.
                let error = match &result {
                    Ok(v) => v.get("error").and_then(serde_json::Value::as_str).map(str::to_string),
                    Err(e) => Some(e.clone()),
                };
                if let Some(e) = error {
                    s.tool_errors.insert(tool, e);
                    sync_settings(s);
                    return false;
                }
                s.tool_errors.remove(&tool);
                if let Ok(v) = result
                    && let Some(models) = keep_tool_models(s, &tool, &v, false)
                {
                    if s.settings_models_loading && s.settings_drafter.harness == tool {
                        s.settings_models = models;
                        s.settings_models_loading = false;
                    }
                    // Settings keeps its own copy of every tool's models: choosing this tool
                    // there shows them at once.
                    sync_settings(s);
                }
                return false;
            }
            if let Some((req_id, asked_model)) = s.settings_drafter_req
                && req_id == id
            {
                s.settings_drafter_req = None;
                s.settings_models_loading = false;
                if let Ok(v) = result {
                    let text = |k: &str| v.get(k).and_then(serde_json::Value::as_str).map(str::to_string);
                    if let Some(h) = text("harness") && (!s.has_saved_drafter || s.settings_drafter.harness.is_empty()) {
                        s.settings_drafter.harness = h;
                    }
                    let asked = s.settings_drafter.harness.clone();
                    if !asked.is_empty() {
                        keep_tool_models(s, &asked, &v, asked_model);
                    }
                    let list = |k: &str| {
                        v.get(k)
                            .and_then(serde_json::Value::as_array)
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>())
                            .unwrap_or_default()
                    };
                    s.settings_models = list("models");
                    s.settings_efforts = list("efforts");
                    s.settings_drafter_error = text("error");
                    if let Some(short) = text("short") {
                        s.drafter = Some(short);
                        s.drafter_tool = text("tool");
                        s.drafter_note = v.get("note").and_then(crate::draft::Drafter::parse);
                    }
                    if !s.has_saved_drafter {
                        s.settings_drafter.model = text("model")
                            .or_else(|| text("suggested"))
                            .or_else(|| s.settings_models.first().cloned());
                    } else if s.settings_drafter.model.is_none() {
                        s.settings_drafter.model = text("model")
                            .or_else(|| text("suggested"))
                            .or_else(|| s.settings_models.first().cloned());
                    }
                    // None is the tool's own default and stays none unless the server names one;
                    // an effort the model lacks becomes its nearest step.
                    let offered = &s.settings_efforts;
                    s.settings_drafter.effort = match s.settings_drafter.effort.take() {
                        None => text("effort").filter(|e| offered.is_empty() || offered.contains(e)),
                        Some(e) if !offered.is_empty() && !offered.contains(&e) => crate::chooser::effort_for(offered, Some(&e)),
                        kept => kept,
                    };
                    sync_settings(s);
                }
                return false;
            }
            if s.settings_set_drafter_req == Some(id) {
                s.settings_set_drafter_req = None;
                if let Ok(v) = result {
                    if let Some(short) = v.get("short").and_then(serde_json::Value::as_str) {
                        s.drafter = Some(short.to_string());
                        s.drafter_tool = v.get("tool").and_then(serde_json::Value::as_str).map(str::to_string);
                        s.drafter_note = v.get("note").and_then(crate::draft::Drafter::parse);
                    }
                    if let Some(err) = v.get("error").and_then(serde_json::Value::as_str) {
                        s.settings_drafter_error = Some(err.to_string());
                    } else {
                        s.settings_drafter_error = None;
                    }
                    sync_settings(s);
                }
                return false;
            }
            if s.pages_req == Some(id) {
                s.pages_req = None;
                match result {
                    Ok(v) => {
                        if let Some(pages) = SitePages::parse(&v) {
                            let initial = pick_initial(&pages.pages).and_then(|e| uri_path(&e.uri));
                            s.site_pages = Some(pages);
                            if s.waiting_for_page {
                                if let Some(path) = initial {
                                    match std::fs::read_to_string(&path) {
                                        Ok(text) => {
                                            open_document(s, path, text);
                                            s.focus_editor = true;
                                        }
                                        Err(e) => {
                                            eprintln!("open {}: {e}", path.display());
                                            s.waiting_for_page = false;
                                        }
                                    }
                                } else {
                                    s.waiting_for_page = false;
                                }
                            }
                            crate::drawer::sync_selection(s);
                            maybe_open_key_sheet(s);
                            return true;
                        }
                    }
                    Err(e) => {
                        eprintln!("rubric/pages failed: {e}");
                        s.waiting_for_page = false;
                    }
                }
                return false;
            }
            if let Some(sent) = s.sent_at.remove(&id)
                && s.looked.get().is_some()
            {
                let start = s.looked_sent.unwrap_or(sent);
                s.looked_server_ms = start.elapsed().as_secs_f64() * 1000.0;
            }
            if let Some(about) = s.pending.remove(&id) {
                let pair = matches!(about.what, draft::What::Part(_) | draft::What::PartLook(_));
                // The drafter's lists: an answer that changes no panel draws nothing.
                let offer = matches!(about.what, draft::What::Offer | draft::What::Tools);
                let before = offer.then(|| s.panels.clone());
                let shifted = result.map(|v| crate::post::incoming_response_from_file(v, shift));
                draft::answered(s, id, about, shifted);
                if before.is_some_and(|b| b == s.panels) {
                    return false;
                }
                return !(pair && s.part_wait.is_some() && s.flash.is_none());
            }
            let Some((asked, version, line)) = s.asked else { return false };
            if id != asked {
                return false;
            }
            // Answered: a caret that leaves the line and comes back asks again.
            s.asked = None;
            if version != s.version || ghost::wants(&s.edit.text, s.edit.focus) != Some(line) {
                return false;
            }
            // The server shows the first pick again with every answer.
            s.ghost = result.ok()
                .map(|r| crate::post::incoming_completion_from_file(r, shift))
                .and_then(|r| ghost::parse(&r, line, version));
            // More than one pick opens the list of them; one pick changes no panel.
            if s.ghost.as_ref().is_some_and(|g| g.picks.len() > 1) || s.panels.iter().any(|p| p.id == crate::inline::PICKS) {
                crate::inline::changed(s);
            }
            true
        }
        Incoming::Notification { method, params } if method == "rubric/serving" => {
            if let Some(url) = params.get("url").and_then(|u| u.as_str()) {
                s.page_problem = None;
                s.hugo_retrying = false;
                serving(s, url.to_string());
            } else if let Some(p) = params.get("problem").and_then(|p| p.as_str()) {
                s.page_url = None;
                s.page_problem = Some(p.to_string());
                s.hugo_retrying = false;
                eprintln!("page: {p}");
            }
            true
        }
        Incoming::Notification { method, params } if method == "rubric/publishStatus" => {
            crate::publish::status_notified(s, &params)
        }
        Incoming::Notification { method, params } if method == "rubric/page" => {
            let for_me = params.get("uri").and_then(|u| u.as_str()).is_none_or(|u| unescaped(u) == unescaped(&s.uri));
            if for_me && let Some(url) = params.get("url").and_then(|u| u.as_str()) {
                let next = Some(url.to_string());
                if s.page_path != next {
                    s.page_path = next;
                    return true;
                }
            }
            false
        }
        Incoming::Notification { method, params } if method == "rubric/clicked" => {
            // A component on the sample page: the Theme Studio opens it. No file's.
            if params.get("sample").and_then(serde_json::Value::as_bool) == Some(true) {
                return params.get("part").and_then(serde_json::Value::as_str).is_some_and(|part| crate::studio::clicked_part(s, part));
            }
            let for_me = params.get("uri").and_then(|u| u.as_str()).map(unescaped) == Some(unescaped(&s.uri));
            let line = params.get("line").and_then(serde_json::Value::as_u64).map(|l| u32::try_from(l).unwrap_or(u32::MAX));
            // A frame part clicked: Rubric takes it, its row lit in List.
            match (params.get("part").and_then(|p| p.as_str()), line) {
                (Some(part), _) if for_me => crate::rubric::clicked(s, part, line),
                (None, Some(line)) if for_me => page_clicked(s, line),
                _ => false,
            }
        }
        Incoming::Notification { method, params } if method == "textDocument/publishDiagnostics" => {
            let for_me = params.get("uri").and_then(|u| u.as_str()).map(unescaped) == Some(unescaped(&s.uri));
            if !for_me {
                return false;
            }
            if let Some(shifted) = crate::post::incoming_notification_from_file(&method, params, line_shift(s)) {
                crate::problems::update(s, &shifted);
                draft::diagnostics(s, &shifted);
                crate::inline::changed(s);
                return true;
            }
            false
        }
        Incoming::Notification { method, params } if method == "rubric/starters" => {
            let for_me = params.get("uri").and_then(|u| u.as_str()).map(unescaped) == Some(unescaped(&s.uri));
            if !for_me {
                return false;
            }
            let next = crate::starters::parse(&params, line_shift(s));
            if next == s.starters {
                return false;
            }
            s.starters = next;
            true
        }
        // A take of a figure's picture finished: its menu, if open, asks again.
        Incoming::Notification { method, .. } if method == "rubric/studioChanged" => {
            crate::studio::changed(s);
            false
        }
        Incoming::Notification { method, .. } if method == "rubric/altered" => {
            crate::part::refresh_alter(s);
            true
        }
        Incoming::Notification { method, params } if method == "rubric/drafted" => {
            let for_me = params.get("uri").and_then(|u| u.as_str()).is_none_or(|u| unescaped(u) == unescaped(&s.uri));
            if !for_me {
                return false;
            }
            if let Some(shifted) = crate::post::incoming_notification_from_file(&method, params, line_shift(s)) {
                draft::drafted(s, &shifted);
                return true;
            }
            false
        }
        _ => false,
    }
}

/// The page's address: loaded once, whenever both it and the web view are there.
pub fn serving(s: &mut State, url: String) {
    if s.page_url.as_deref() == Some(url.as_str()) {
        return;
    }
    s.page_url = Some(url);
    if let (Some(page), Some(url)) = (&s.page, page_target(s)) {
        page.send(crate::page::PageCmd::Load(url));
    }
}

/// What the page loads when its address or web view comes: the theme picker's sample while it
/// shows it, else the site.
pub fn page_target(s: &State) -> Option<String> {
    crate::site_theme::sample_url(s).or_else(|| s.page_url.clone())
}

/// Tab asked for a line's menu: the time to its drawing starts now.
pub fn start_look(s: &mut State) {
    s.looked.set(Some(std::time::Instant::now()));
    s.looked_sent = None;
    s.looked_server_ms = 0.0;
}

/// Once the menu Tab asked for is drawn: how long it took, which menu it is and how long the
/// server took of it ("menu drawn 52.5 ms: part, server 50.8 ms"), said once.
pub fn menu_drawn(s: &State) -> Option<String> {
    let id = s.panels.first()?.id.clone();
    let asked = s.looked.take()?;
    Some(format!("menu drawn {:.1} ms: {id}, server {:.1} ms", asked.elapsed().as_secs_f64() * 1000.0, s.looked_server_ms))
}

/// The nearest folder above `path` that holds `rubric.md`.
pub fn site_of(path: &std::path::Path) -> Option<PathBuf> {
    path.ancestors().skip(1).find(|d| d.join("rubric.md").is_file()).map(std::path::Path::to_path_buf)
}

/// Ensures a file name ends with `.md`.
fn ensure_md(path: PathBuf) -> PathBuf {
    let ends_md = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("md"));
    if ends_md {
        return path;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "post".into());
    path.with_file_name(format!("{name}.md"))
}

/// Path where unsaved writing is rescued when closing with a disk conflict:
/// `<site>/.rubric/unsaved/<path inside pages, with its name>.md` (never inside `pages/`, so it
/// is never listed in the drawer, rendered by Hugo, or published). If no site root (`rubric.md`)
/// can be found, falls back to the system's temp folder.
pub fn unsaved_path(path: &std::path::Path) -> PathBuf {
    if let Some(site) = site_of(path) {
        let pages = site.join("pages");
        let rel = if let Ok(r) = path.strip_prefix(&pages) {
            r.to_path_buf()
        } else if let Ok(r) = path.strip_prefix(&site) {
            r.to_path_buf()
        } else {
            PathBuf::from(path.file_name().unwrap_or_else(|| std::ffi::OsStr::new("post.md")))
        };
        return ensure_md(site.join(".rubric").join("unsaved").join(rel));
    }
    let name = path.file_name().unwrap_or_else(|| std::ffi::OsStr::new("post.md"));
    ensure_md(std::env::temp_dir().join("rubric-unsaved").join(name))
}

/// Every rescue of the post at `path` in `.rubric/unsaved/`, oldest first: `unsaved_path(path)`,
/// then `<that name>.rescues/2.md`, `3.md`. The later ones are in a folder of their own: a name
/// beside the first (`coast-copy-2.md`) could be another post's rescue, which the app's own names
/// (`x-copy-2`, `untitled-2`) make likely.
pub fn unsaved_copies(path: &std::path::Path) -> Vec<PathBuf> {
    let base = unsaved_path(path);
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    if base.is_file() {
        found.push((1, base.clone()));
    }
    if let Ok(entries) = std::fs::read_dir(rescues_dir(&base)) {
        for e in entries.flatten() {
            let name = e.file_name();
            let Some(n) = name.to_str().and_then(|n| n.strip_suffix(".md")) else { continue };
            if n.is_empty() || n.starts_with('0') || !n.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if let Ok(k) = n.parse::<u32>() && k >= 2 && e.path().is_file() {
                found.push((k, e.path()));
            }
        }
    }
    found.sort_by_key(|(k, _)| *k);
    found.into_iter().map(|(_, p)| p).collect()
}

/// The folder holding the later rescues of the post whose first rescue is `base`.
fn rescues_dir(base: &std::path::Path) -> PathBuf {
    let mut name = base.file_name().unwrap_or_default().to_os_string();
    name.push(".rescues");
    base.with_file_name(name)
}

/// The newest rescue of the post at `path`, the one the status line offers.
pub fn newest_unsaved(path: &std::path::Path) -> Option<PathBuf> {
    unsaved_copies(path).pop()
}

/// Where the next rescue of the post at `path` goes: `unsaved_path(path)` when free, else the
/// first free `<that name>.rescues/N.md`, so an earlier rescue is never written over.
pub fn next_unsaved_path(path: &std::path::Path) -> PathBuf {
    let base = unsaved_path(path);
    if !base.exists() {
        return base;
    }
    let dir = rescues_dir(&base);
    (2..).map(|k| dir.join(format!("{k}.md"))).find(|p| !p.exists()).expect("a free name")
}

/// The window is going: unsaved writing saves first. If a disk conflict blocks saving, the app's
/// writing is rescued to `next_unsaved_path(&s.path)` (never over an earlier rescue) without overwriting the post, and its path is
/// printed; other save failures are printed and closing still completes.
pub fn shut(s: &mut State) {
    if s.shut_done {
        return;
    }
    s.shut_done = true;
    // A date typed in the Post panel and not yet read is read now, as leaving the field does.
    crate::post::leave_date(s);
    if !s.waiting_for_page && (!clean(s) || s.save_error.is_some() || s.disk_conflict) {
        if !save(s) && s.disk_conflict && !clean(s) {
            let dest = next_unsaved_path(&s.path);
            let full = full_text(s);
            let res = dest.parent()
                .map(std::fs::create_dir_all)
                .transpose()
                .and_then(|_| markdown::save(&dest, &full));
            match res {
                Ok(()) => eprintln!("unsaved writing saved to {}", dest.display()),
                Err(e) => eprintln!("could not write {}: {e}", dest.display()),
            }
        }
    }
    if !s.waiting_for_page && !s.disk_conflict && clean(s) {
        crate::posts::rename_open_if_untitled(s);
    }
    if let Some(c) = s.client.take() {
        if !s.waiting_for_page && !s.uri.is_empty() {
            did_close(&c, s);
        }
        // A theme looked at in the picker is not left on the site's pages for another editor.
        if s.site_theme.open {
            c.notify("rubric/previewTheme", json!({}));
        }
        // After the last save: the app is done with the site, so a process it started stops now
        // when no other editor is on it, Hugo with it, instead of after the idle wait.
        c.notify("rubric/leave", serde_json::Value::Null);
        c.stop();
    }
    if let Some(page) = s.page.take() {
        page.close();
    }
}

/// Tab: takes a pick showing whose pin acts, or the offer of a new part, which makes the line
/// a `new:` line; on a `new:` line it asks for the line's menu, on a part's line for the
/// part's, on a line of words for theirs, and on an empty line it offers to put a part there.
/// Always consumed.
pub fn tab(s: &mut State, tx: &mut Tx) {
    if let Some(g) = showing(s).filter(|g| g.active().pin.is_some()).cloned() {
        let pin = g.active().pin.clone().unwrap();
        // Words after a part's ":" that set nothing: its Change….
        if pin.change {
            crate::part::tab(s, true, tx);
            return;
        }
        if pin.acts || pin.build {
            ghost::accept(&mut s.edit, &g);
            changed(s);
            if pin.acts {
                return;
            }
        }
    }
    if let Some(st) = crate::starters::at(&s.edit.text, s.edit.focus, &s.starters).cloned()
        && crate::starters::fill(&mut s.edit, &st)
    {
        changed(s);
        return;
    }
    if draft::problem_status_active(s) && crate::problems::apply_fix(s) {
        return;
    }
    open_line_menu(s, false, tx);
}

/// Opens the caret's line's menu, past any pick: a `new:` line's draft menu, a part's or words'
/// menu, an empty line's insert menu, or (when `writing` is true, from a right-click) Cut, Copy,
/// Paste on a line of writing.
pub fn open_line_menu(s: &mut State, writing: bool, tx: &mut Tx) -> bool {
    draft::tab(s) || crate::part::tab(s, false, tx) || crate::insert::tab(s) || (writing && crate::insert::writing_menu(s))
}

/// Right-click in the writing at UTF-8 byte `byte`: closes any open panels, places the caret
/// unless `byte` lies inside the selection, and opens that line's menu past any pick, anchored
/// from the pressed line's box.
pub fn secondary_press(s: &mut State, byte: usize, tx: &mut Tx) {
    let was_field = s.field_live;
    crate::look::close_panels(s);
    if was_field {
        tx.focus("editor", false);
    }
    let (a, b) = s.edit.range();
    if !(a < b && byte >= a && byte <= b) {
        s.edit.set_caret(byte);
    }
    moved(s);
    if open_line_menu(s, true, tx) {
        s.anchor_wait = true;
        tx.text_line("editor", s.edit.focus, |s: &mut State, line, _| anchor_from_line(s, line));
    }
}

/// A right-click at (`x`, `y`) in the window while a line's menu is open: the menu closes, and
/// on another line of the writing in view that line's menu opens, as a right-click there does.
/// On the menu's own line, or anywhere else, the menu only closes.
pub fn secondary_outside(s: &mut State, x: f32, y: f32, tx: &mut Tx) {
    let line = crate::position::line_char(&s.edit.text, s.edit.focus).0;
    pressed_outside(s, tx);
    let inside = |r: [f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
    if !inside(s.pane) || !inside(s.editor_rect) {
        return;
    }
    tx.text_offset_at("editor", x, y, move |s: &mut State, at, tx| {
        if let Some(byte) = at
            && crate::position::line_char(&s.edit.text, byte).0 != line
        {
            secondary_press(s, byte, tx);
        }
    });
}

/// Locks a panel's anchor from a `TextLine` box so it hangs from that line on its first frame.
pub fn anchor_from_line(s: &mut State, line: Option<rune::TextLine>) {
    s.anchor_wait = false;
    let Some(line) = line else { return };
    let width = s.editor_rect[2];
    if width <= 0.0 || (s.panels.is_empty() && s.pending.is_empty()) {
        return;
    }
    let (at, start) = caret_line_start(s);
    s.anchor = Some(Anchor { line: at, start, width, dy: line.rect[1] - s.editor_rect[1], h: line.rect[3] });
}

/// The kept anchor if it still holds for the caret's line and the field's width.
pub fn keep_anchor(s: &State) -> Option<Anchor> {
    let (at, start) = caret_line_start(s);
    s.anchor.filter(|a| a.holds(at, start, s.editor_rect[2]))
}

enum DiskChange {
    Same,
    Changed(String, DiskStamp),
}

/// Compares the file on disk against what the app last read or wrote: one `stat(2)` first, and
/// reads the file only when size, mtime, ctime, or inode differs. When metadata changed without
/// changing the file's text, refreshes `*expected` so later checks stay at one `stat(2)`.
fn check_disk_change(path: &std::path::Path, expected: &mut Option<DiskStamp>, saved: &str) -> DiskChange {
    let Some(exp) = expected.as_ref() else { return DiskChange::Same };
    let Ok(meta) = std::fs::metadata(path) else { return DiskChange::Same };
    let current = DiskStamp::from_meta(&meta);
    if current == *exp {
        return DiskChange::Same;
    }
    match std::fs::read_to_string(path) {
        Ok(text) if text == saved => {
            *expected = Some(current);
            DiskChange::Same
        }
        Ok(text) => DiskChange::Changed(text, current),
        Err(_) => DiskChange::Same,
    }
}

fn write_to_disk(s: &mut State) -> bool {
    let full = full_text(s);
    let had_edits = !clean(s) && crate::publish::open_draft(s).is_none() && !s.post.is_vimrc();
    // The config folder may not be there yet.
    if s.post.is_vimrc()
        && let Some(dir) = s.path.parent()
    {
        let _ = std::fs::create_dir_all(dir);
    }
    match markdown::save(&s.path, &full) {
        Ok(()) => {
            // A saved `vimrc` maps keys at once.
            if s.post.is_vimrc() {
                s.vim.keymap = crate::vim::parse_vimrc(&full);
            }
            s.saved = full;
            s.disk = DiskStamp::of(&s.path);
            s.disk_conflict = false;
            s.save_error = None;
            if let Some(kept) = s.unsaved_remove_on_save.take() {
                let _ = std::fs::remove_file(&kept);
            }
            // The server works out from disk whether the site is behind its last publish.
            notify(s, "textDocument/didSave", json!({ "textDocument": { "uri": s.uri } }));
            crate::publish::saved(s, had_edits);
            true
        }
        Err(e) => {
            eprintln!("save failed: {e}");
            s.save_error = Some(save_error_sentence(&e));
            false
        }
    }
}

/// Writes the file whole; checks first whether another program changed it on disk (silently
/// taking the file's text when the app is clean, or leaving the file untouched and flagging
/// `disk_conflict` when the app has unsaved writing), clears any failed-save state on success,
/// or records a short writer-facing sentence and prints the error on failure. Returns whether the
/// file is saved.
pub fn save(s: &mut State) -> bool {
    if s.waiting_for_page {
        return true;
    }
    s.save_arm = false;
    s.save_due = None;
    if s.disk_conflict && !clean(s) {
        return false;
    }
    if let DiskChange::Changed(text, stamp) = check_disk_change(&s.path, &mut s.disk, &s.saved) {
        if clean(s) {
            apply_disk_text(s, text, Some(stamp), true);
            return true;
        }
        s.disk_conflict = true;
        s.save_error = None;
        return false;
    }
    write_to_disk(s)
}

/// Clears a disk conflict and writes the app's text over the file on disk at once.
pub fn overwrite_to_disk(s: &mut State) -> bool {
    if s.waiting_for_page {
        return true;
    }
    s.save_arm = false;
    s.save_due = None;
    s.disk_conflict = false;
    let ok = write_to_disk(s);
    if !ok {
        // Record the current stamp so Retry writes over this version without re-raising the same conflict.
        s.disk = DiskStamp::of(&s.path);
    }
    ok
}

/// Short writer-facing sentence for an I/O save error.
pub fn save_error_sentence(e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => "The folder can't be written.".into(),
        ErrorKind::NotFound => "The post's folder is gone.".into(),
        ErrorKind::StorageFull => "The disk is full.".into(),
        _ => {
            let raw = e.to_string();
            let clean = raw.split(" (os error ").next().unwrap_or(&raw).trim();
            if clean.is_empty() {
                "The file could not be written.".into()
            } else {
                let mut c = clean.chars();
                let mut out: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
                if !out.ends_with('.') {
                    out.push('.');
                }
                out
            }
        }
    }
}

/// Converts a `file://` URI back to a filesystem path.
pub fn uri_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = unescaped(rest);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes).ok().map(PathBuf::from)
    }
}

/// `file://` and the path, with the bytes a URI cannot hold escaped.
pub fn file_uri(path: &std::path::Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A URI with its `%XX` escapes turned back into bytes, to compare two spellings of one path.
pub fn unescaped(uri: &str) -> Vec<u8> {
    let b = uri.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| uri.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    out
}

/// Computes the layout target rect `[x, y, w, h]` of `"page"` in window points (matching `lib.rs`).
pub fn page_target_rect(s: &State) -> [f32; 4] {
    let room = (s.width - crate::DIVIDER).max(0.0);
    let left = (room * s.split).round();
    let cover_page_only = left == 0.0 && s.left_cover > 0.0;
    let cover_w = if cover_page_only {
        s.left_cover.min(s.width)
    } else {
        (s.left_cover - left - crate::DIVIDER).max(0.0)
    };
    let (x, w) = if cover_page_only {
        (cover_w, (s.width - cover_w).max(0.0))
    } else {
        (left + crate::DIVIDER + cover_w, (room - left - cover_w).max(0.0))
    };
    let wide_status = s.split <= 0.0 && crate::draft::wide_status(s);
    let h = (s.height - crate::TITLE - if wide_status { crate::STATUS } else { 0.0 }).max(0.0);
    [x, crate::TITLE, w, h]
}

/// Computes the web view's rectangle, zoom and frame inside `pane` (`[x, y, w, h]` in window
/// points) for the current `page_zoom`, `page_free` and `page_width`, under the Draft strip when
/// it shows.
///
/// - Desktop at `100%`, `125%`, `150%`: the web view zoomed, the page reflowing at the pane's width.
/// - Everything else (`Fit`, `25%`, `33%`, `50%`, a scale set by Ctrl+scroll, and Phone at any
///   zoom): the page in a frame at its real width (1200 or 390), scaled, so it never rewraps. The
///   web view fills the pane and is never zoomed; the frame page draws the ground and the sheet's
///   hairlines, and moves sideways when the sheet is wider than the pane. A step changes only the
///   frame, never the web view's size.
pub fn page_sheet(s: &State, pane: [f32; 4]) -> PageSheet {
    use crate::toolbar::PageZoom;
    // The Draft strip, when it shows, takes the pane's top; the page has what is under it.
    let pane = crate::band::below(s, pane);
    let [px, py, pw, ph] = pane;
    if pw < 1.0 || ph < 1.0 {
        return PageSheet { rect: pane, zoom: 1.0, frame: (0.0, 1.0), on_ground: false };
    }
    let rect = [px, py, pw.round().max(1.0), ph];
    if let Some(scale) = frame_scale(s, pw) {
        return PageSheet { rect, zoom: 1.0, frame: (sheet_width(s), scale), on_ground: true };
    }
    let pct = match s.page_zoom {
        PageZoom::Percent(p) => p,
        PageZoom::Fit => 100,
    };
    PageSheet { rect, zoom: pct as f32 as f64 / 100.0, frame: (0.0, 1.0), on_ground: false }
}

/// The page's real width in points: Desktop 1200, Phone 390.
pub fn sheet_width(s: &State) -> f32 {
    match s.page_width {
        crate::toolbar::PageWidth::Phone => crate::toolbar::PHONE_WIDTH,
        crate::toolbar::PageWidth::Desktop => crate::toolbar::DESKTOP_WIDTH,
    }
}

/// The pane's width in the web view's CSS pixels: on Linux GTK draws at the whole scale
/// `page::gdk_window_scale`, so at a fractional window scale (e.g. `13/12` or `1.5`) one WebKit
/// CSS pixel is one physical pixel while `pw` is in Rune points. At whole scales (`1.0`, `2.0`)
/// or off Linux this equals `pw`.
pub fn page_css_width(pw: f32, window_scale: f32) -> f32 {
    if !cfg!(target_os = "linux") || !window_scale.is_finite() || window_scale <= 0.0 {
        return pw;
    }
    let gdk = crate::page::gdk_window_scale(window_scale as f64) as f32;
    pw * (window_scale / gdk)
}

/// `Fit`'s scale in a pane `pw` points wide: the page's width within the pad, never over 100%.
pub fn fit_scale(s: &State, pw: f32) -> f32 {
    let avail_w = (page_css_width(pw, s.page_scale) - 2.0 * SHEET_PAD).max(1.0);
    (avail_w / sheet_width(s)).clamp(FIT_FLOOR, 1.0)
}

/// The frame's scale for a pane `pw` points wide (the Draft strip's room already taken), or
/// `None` for Desktop at 100% and over, where the web view is zoomed instead.
pub fn frame_scale(s: &State, pw: f32) -> Option<f32> {
    use crate::toolbar::{PageWidth, PageZoom};
    if let Some(free) = s.page_free {
        return Some(free.clamp(SHEET_MIN, 1.0));
    }
    match s.page_zoom {
        PageZoom::Fit => Some(fit_scale(s, pw)),
        PageZoom::Percent(p) if p < 100 || s.page_width == PageWidth::Phone => Some(p as f32 / 100.0),
        PageZoom::Percent(_) => None,
    }
}

/// The Draft strip came or went (`shown`): the web view takes its place under it at once. A slide
/// running then was aimed with the strip as it was, so it ends where it is and the view lands.
pub fn band_changed(s: &mut State, shown: bool, scale: f32) -> Vec<crate::page::PageCmd> {
    if s.band_synced == shown {
        return Vec::new();
    }
    s.band_synced = shown;
    s.view_slide.set(None);
    apply_page_view(s, scale)
}

/// Applies the current `page_zoom` and `page_width` to the web view's bounds and zoom level.
pub fn apply_page_view(s: &mut State, scale: f32) -> Vec<crate::page::PageCmd> {
    use crate::page::PageCmd;
    let scale = if scale > 0.0 { scale } else { 1.0 };
    s.page_scale = scale;
    let pane = if s.page_pane[2] > 0.0 && s.page_pane[3] > 0.0 { s.page_pane } else { page_target_rect(s) };
    let mut cmds = Vec::new();
    if s.sites.open || s.split >= 1.0 || pane[2] < 1.0 || pane[3] < 1.0 {
        return cmds;
    }
    let sheet = page_sheet(s, pane);
    if s.view_slide.get().is_none() {
        let px = |v: f32| (v * scale).round();
        let b = (px(sheet.rect[0]) as i32, px(sheet.rect[1]) as i32, px(sheet.rect[2]) as u32, px(sheet.rect[3]) as u32);
        let prev = s.bounds.get();
        if prev != Some(b) {
            s.bounds.set(Some(b));
            let cmd = match prev {
                Some((_, _, old_w, old_h)) if old_w == b.2 && old_h == b.3 => PageCmd::Move { x: b.0, y: b.1 },
                _ => PageCmd::Bounds { x: b.0, y: b.1, w: b.2, h: b.3 },
            };
            cmds.push(cmd);
        }
    }
    cmds.extend(view_cmds(s, sheet.zoom, sheet.frame, None));
    send_page(s, cmds)
}

/// The zoom and frame commands that bring the web view from what was last sent to `zoom` and
/// `frame`, recorded as sent. The frame goes first, so a page pulled back below 100% is never
/// drawn zoomed and scaled at once.
pub fn view_cmds(s: &State, zoom: f64, frame: (f32, f32), anchor: Option<(f32, f32)>) -> Vec<crate::page::PageCmd> {
    use crate::page::PageCmd;
    let mut cmds = Vec::new();
    let was = s.page_frame_sent.get();
    if (was.0 - frame.0).abs() > 1e-3 || (was.1 - frame.1).abs() > 1e-5 {
        s.page_frame_sent.set(frame);
        cmds.push(PageCmd::Frame { width: frame.0, scale: frame.1, anchor });
    }
    if (s.page_zoom_sent.get() - zoom).abs() > 1e-4 {
        s.page_zoom_sent.set(zoom);
        cmds.push(PageCmd::Zoom(zoom));
    }
    cmds
}

/// `view_cmds`, sent to the page.
fn send_view(s: &State, zoom: f64, frame: (f32, f32)) {
    let cmds = view_cmds(s, zoom, frame, None);
    send_page(s, cmds);
}

/// Sets page zoom, persists it in `app.json`, and updates the web view.
pub fn set_page_zoom(s: &mut State, zoom: crate::toolbar::PageZoom, scale: f32) -> Vec<crate::page::PageCmd> {
    if !crate::toolbar::PAGE_STEPS.contains(&zoom) || (s.page_zoom == zoom && s.page_free.is_none()) {
        return Vec::new();
    }
    s.page_free = None;
    s.page_zoom = zoom;
    if let Some(config) = &s.look.config {
        if let Err(e) = crate::theme::save_zooms(config, s.writing_zoom, s.page_zoom) {
            eprintln!("zoom not kept: {e}");
        }
    }
    apply_page_view(s, scale)
}

/// Steps page zoom down (`-1`), up (`1`), or resets to 100% (`0`).
pub fn step_page_zoom(s: &mut State, delta: i8, scale: f32) -> Vec<crate::page::PageCmd> {
    let from = page_zoom_shown(s);
    let next = from.step(delta);
    set_page_zoom(s, next, scale)
}

/// The step the stepper names: the one pressed, or after Ctrl+scroll the nearest to the scale.
pub fn page_zoom_shown(s: &State) -> crate::toolbar::PageZoom {
    use crate::toolbar::{PAGE_STEPS, PageZoom};
    let Some(free) = s.page_free else {
        return s.page_zoom;
    };
    let pane = crate::band::below(s, if s.page_pane[2] > 0.0 { s.page_pane } else { page_target_rect(s) });
    let value = |z: PageZoom| match z {
        PageZoom::Fit => fit_scale(s, pane[2]),
        PageZoom::Percent(p) => p as f32 / 100.0,
    };
    PAGE_STEPS
        .iter()
        .copied()
        .filter(|&z| value(z) <= 1.0 + 1e-4)
        .min_by(|&a, &b| {
            let da = (value(a) / free).ln().abs();
            let db = (value(b) / free).ln().abs();
            da.total_cmp(&db)
        })
        .unwrap_or(s.page_zoom)
}

/// Ctrl+wheel over the page, `steps` notches (down, positive, pulls back), the pointer at
/// `pointer` in window points: the page's scale moves between 25% and 100% and the place under
/// the pointer stays under it. Reaching 100% is the 100% step. Not kept across starts.
pub fn page_wheel_zoom(s: &mut State, steps: f64, pointer: (f32, f32)) -> Vec<crate::page::PageCmd> {
    use crate::toolbar::PageZoom;
    let pane = if s.page_pane[2] > 0.0 && s.page_pane[3] > 0.0 { s.page_pane } else { page_target_rect(s) };
    if s.sites.open || s.split >= 1.0 || pane[2] < 1.0 || pane[3] < 1.0 || steps == 0.0 {
        return Vec::new();
    }
    let below = crate::band::below(s, pane);
    let before = page_sheet(s, pane);
    let now = frame_scale(s, below[2]).unwrap_or(1.0);
    if steps < 0.0 && now >= 1.0 - 1e-4 {
        return Vec::new();
    }
    let next = (now.min(1.0) * 1.1f32.powf(-steps as f32)).clamp(SHEET_MIN, 1.0);
    if (next - now).abs() < 1e-4 {
        return Vec::new();
    }
    if next >= 1.0 - 1e-4 {
        s.page_free = None;
        s.page_zoom = PageZoom::Percent(100);
    } else {
        s.page_free = Some(next);
    }
    // The view is the pane before and after, unless it leaves Desktop's frame for 100%.
    let anchor = (pointer.0 - before.rect[0], pointer.1 - before.rect[1]);
    let after = page_sheet(s, pane);
    let cmds = view_cmds(s, after.zoom, after.frame, Some(anchor));
    send_page(s, cmds)
}

/// The ground and hairline the frame page draws around the sheet, sent when the theme changed.
/// Called after each drawn frame; answers what was sent.
pub fn sync_page_colors(s: &State) -> Option<crate::page::PageCmd> {
    let p = s.look.palette;
    let colors = (p.ground.hex(), p.line.hex());
    if s.page_colors_sent.borrow().as_ref() == Some(&colors) || s.page.is_none() {
        return None;
    }
    *s.page_colors_sent.borrow_mut() = Some(colors.clone());
    let cmd = crate::page::PageCmd::Colors { ground: colors.0, line: colors.1 };
    send_page(s, vec![cmd.clone()]);
    Some(cmd)
}

/// Sets page layout width (`Desktop` or `Phone`, never persisted across starts) and updates the web view.
pub fn set_page_width(s: &mut State, width: crate::toolbar::PageWidth, scale: f32) -> Vec<crate::page::PageCmd> {
    if s.page_width == width {
        return Vec::new();
    }
    s.page_width = width;
    apply_page_view(s, scale)
}

/// The web view finished loading a page: reapplies the active zoom level.
pub fn page_loaded(s: &mut State, url: &str) -> Vec<crate::page::PageCmd> {
    use crate::page::PageCmd;
    s.page_at = crate::page::frame_origin(url).map(|o| {
        let rest = &url[o.trim_end_matches('/').len()..];
        if rest.is_empty() { "/".to_string() } else { rest.to_string() }
    });
    let mut cmds = Vec::new();
    let z = s.page_zoom_sent.get();
    if (z - 1.0).abs() > 1e-4 {
        cmds.push(PageCmd::Zoom(z));
    }
    send_page(s, cmds)
}

/// The open document's address on the site: its entry's from `rubric/pages`, else the server's
/// last `rubric/page`.
pub fn open_address(s: &State) -> Option<String> {
    s.site_pages.as_ref()
        .and_then(|p| p.pages.iter().chain(&p.tag_pages).find(|e| unescaped(&e.uri) == unescaped(&s.uri)))
        .and_then(|e| e.url.clone())
        .or_else(|| s.page_path.clone())
}

/// The page shows another address than the open document's (the writer browsed away in it):
/// it is loaded with the open document's page again. Returns what was sent.
pub fn page_to_open(s: &State) -> Vec<crate::page::PageCmd> {
    let (Some(at), Some(open)) = (s.page_at.as_deref(), open_address(s)) else { return Vec::new() };
    if crate::links::norm_path(at) == crate::links::norm_path(&open) {
        return Vec::new();
    }
    match crate::toolbar::browser_url(s) {
        Some(url) => send_page(s, vec![crate::page::PageCmd::Load(url)]),
        None => Vec::new(),
    }
}

/// A link the writer clicked in the page, to `path` on the site (the page goes there). When it
/// is a document the app can open, other than the open one, the writing opens it as the drawer
/// would; when the open document cannot be left (a failed save, a change on disk), the page goes
/// back to it. Under the theme picker, Parts, Sites, Rubric and the `vimrc`, and for an address
/// with no document (a list page, a feed, a file), the page browses and the writing stays.
/// The list of pages, when it has not come yet or has no page at `path` (one made since), is
/// asked for once more and the link followed when it comes. Returns what was sent to the page.
pub fn page_link(s: &mut State, path: &str, tx: &mut Tx) -> Vec<crate::page::PageCmd> {
    follow_link(s, path, tx, true)
}

fn follow_link(s: &mut State, path: &str, tx: &mut Tx, may_ask: bool) -> Vec<crate::page::PageCmd> {
    if s.waiting_for_page || s.site_theme.open || s.parts.open || s.sites.open || s.rubric.open {
        return Vec::new();
    }
    if s.post.from_layout() || s.post.is_vimrc() {
        return Vec::new();
    }
    let ask_again = |s: &mut State| {
        if may_ask && s.client.is_some() {
            s.link_pending = Some(path.to_string());
            if s.pages_req.is_none() {
                s.pages_req = request(s, "rubric/pages", json!({}));
            }
        }
        Vec::new()
    };
    let Some(pages) = s.site_pages.as_ref() else { return ask_again(s) };
    let to = crate::links::norm_path(path);
    if open_address(s).is_some_and(|u| crate::links::norm_path(&u) == to) {
        return Vec::new();
    }
    let Some(target) = pages.pages.iter().chain(&pages.tag_pages)
        .find(|e| e.url.as_deref().is_some_and(|u| crate::links::norm_path(u) == to))
        .and_then(|e| uri_path(&e.uri))
    else {
        return ask_again(s);
    };
    if crate::drawer::open_path(s, target, tx) {
        return Vec::new();
    }
    match crate::toolbar::browser_url(s) {
        Some(url) => send_page(s, vec![crate::page::PageCmd::Load(url)]),
        None => Vec::new(),
    }
}

/// Starts a view-switch slide synchronously when `s.split` changes from `old_split` to `s.split`:
/// the web view slides at the larger of its old and new sizes (resized once at the start when
/// growing or entering from off-window, or resized once at rest when shrinking; zero resizes when
/// leaving or unchanged). Returns any initial command sent to the page.
pub fn begin_view_slide(s: &mut State, old_split: f32, scale: f32) -> Option<crate::page::PageCmd> {
    use crate::page::PageCmd;
    let scale = if scale > 0.0 { scale } else { 1.0 };
    s.page_scale = scale;
    let room = (s.width - crate::DIVIDER).max(0.0);
    let old_left = (room * old_split).round();
    let new_left = (room * s.split).round();
    let pane = page_target_rect(s);
    let px = |v: f32| (v * scale).round();
    let prev = s.bounds.get();
    if s.split >= 1.0 || pane[2] < 1.0 || pane[3] < 1.0 {
        let (w, h) = prev.map_or((1, 1), |(_, _, w, h)| (w.max(1), h.max(1)));
        let old_pane_x = if s.page_pane[2] > 0.0 { s.page_pane[0] } else { old_left + crate::DIVIDER };
        let offset_x = prev.map_or(0, |(old_x, _, _, _)| (old_x - px(old_pane_x) as i32).max(0));
        let target_x = px(s.width.max(pane[0])) as i32 + offset_x;
        let target_y = prev.map_or(px(pane[1]) as i32, |(_, old_y, _, _)| old_y);
        s.view_slide.set(Some(ViewSlide {
            target_x,
            target_y,
            target_pane_x: px(s.width.max(pane[0])) as i32,
            target_pane_w: 0,
            slide_size: (w, h),
            final_size: (w, h),
            final_zoom: s.page_zoom_sent.get(),
            final_frame: s.page_frame_sent.get(),
            leaving: true,
            on_ground: offset_x > 0 || s.page_width == crate::toolbar::PageWidth::Phone || s.page_zoom != crate::toolbar::PageZoom::Percent(100),
            offset_x,
            curve: SlideCurve::Spring,
            last_pos: prev.map(|(x, y, _, _)| (x, y)),
            under_left: None,
            instant_under: old_left <= 0.0,
            hold_drawer: false,
            hold_cover: 0.0,
        }));
        return None;
    }
    let sheet = page_sheet(s, pane);
    let new_w = px(sheet.rect[2]) as u32;
    let new_h = px(sheet.rect[3]) as u32;
    let target_x = px(sheet.rect[0]) as i32;
    let target_y = px(sheet.rect[1]) as i32;
    let target_pane_x = px(pane[0]) as i32;
    let target_pane_w = px(pane[2]) as i32;
    let offset_x = target_x - target_pane_x;
    let win_w = px(s.width) as i32;
    let was_hidden = prev.is_none_or(|(old_x, _, _, _)| old_x >= win_w);
    let start_x = if was_hidden { win_w + offset_x } else { prev.unwrap().0 };
    let (slide_w, slide_h) = if was_hidden {
        (new_w, new_h)
    } else {
        let (_, _, old_w, old_h) = prev.unwrap();
        (old_w.max(new_w), old_h.max(new_h))
    };
    let cmd = match prev {
        Some((old_x, old_y, old_w, old_h)) if old_w == slide_w && old_h == slide_h => {
            if old_x == start_x && old_y == target_y {
                None
            } else {
                Some(PageCmd::Move { x: start_x, y: target_y })
            }
        }
        _ => Some(PageCmd::Bounds { x: start_x, y: target_y, w: slide_w, h: slide_h }),
    };
    let under_left = (new_left <= 0.0 && old_left > 0.0).then_some(old_left);
    let instant_under = old_left <= 0.0 || new_left <= 0.0;
    s.bounds.set(Some((start_x, target_y, slide_w, slide_h)));
    s.view_slide.set(Some(ViewSlide {
        target_x,
        target_y,
        target_pane_x,
        target_pane_w,
        slide_size: (slide_w, slide_h),
        final_size: (new_w, new_h),
        final_zoom: sheet.zoom,
        final_frame: sheet.frame,
        leaving: false,
        on_ground: sheet.on_ground,
        offset_x,
        curve: SlideCurve::Spring,
        last_pos: Some((start_x, target_y)),
        under_left,
        instant_under,
        hold_drawer: false,
        hold_cover: 0.0,
    }));
    // Apply target zoom now only when the web view is already at its final size (growing or entering);
    // when shrinking, hold the previous zoom during the slide and apply `final_zoom` together with
    // the one-time shrinking `Bounds` at rest so the sheet never reflows at the wrong width mid-slide.
    if (slide_w, slide_h) == (new_w, new_h) {
        send_view(s, sheet.zoom, sheet.frame);
    }
    if let Some(cmd) = &cmd && let Some(page) = &s.page {
        page.send(cmd.clone());
    }
    cmd
}

/// Starts a 140 ms drawer-curve slide when opening or closing the drawer or View popover shifts
/// the page (e.g. in page-only view or when the writing pane is narrower than 300 points).
/// Does nothing when the page's target rect did not change.
pub fn begin_cover_slide(s: &mut State, scale: f32, had_drawer: bool, prev_cover: f32) -> Option<crate::page::PageCmd> {
    use crate::page::PageCmd;
    let scale = if scale > 0.0 { scale } else { 1.0 };
    s.page_scale = scale;
    let pane = page_target_rect(s);
    if s.split >= 1.0 || pane[2] < 1.0 || pane[3] < 1.0 {
        return None;
    }
    let Some((old_x, old_y, old_w, old_h)) = s.bounds.get() else {
        return None;
    };
    let sheet = page_sheet(s, pane);
    let px = |v: f32| (v * scale).round();
    let target_x = px(sheet.rect[0]) as i32;
    let target_y = px(sheet.rect[1]) as i32;
    let target_pane_x = px(pane[0]) as i32;
    let target_pane_w = px(pane[2]) as i32;
    let new_w = px(sheet.rect[2]) as u32;
    let new_h = px(sheet.rect[3]) as u32;
    if old_x == target_x && old_y == target_y && old_w == new_w && old_h == new_h {
        return None;
    }
    let opening = s.left_cover > prev_cover;
    let slide_w = old_w.max(new_w);
    let slide_h = old_h.max(new_h);
    let cmd = if slide_w != old_w || slide_h != old_h {
        Some(PageCmd::Bounds { x: old_x, y: target_y, w: slide_w, h: slide_h })
    } else if old_y != target_y {
        Some(PageCmd::Move { x: old_x, y: target_y })
    } else {
        None
    };
    s.bounds.set(Some((old_x, target_y, slide_w, slide_h)));
    s.view_slide.set(Some(ViewSlide {
        target_x,
        target_y,
        target_pane_x,
        target_pane_w,
        slide_size: (slide_w, slide_h),
        final_size: (new_w, new_h),
        final_zoom: sheet.zoom,
        final_frame: sheet.frame,
        leaving: false,
        on_ground: sheet.on_ground,
        offset_x: target_x - target_pane_x,
        curve: if opening { SlideCurve::DrawerOpen } else { SlideCurve::DrawerClose },
        last_pos: Some((old_x, target_y)),
        under_left: None,
        instant_under: true,
        hold_drawer: !opening && had_drawer && s.split <= 0.0,
        hold_cover: if !opening && prev_cover > 0.0 { prev_cover } else { 0.0 },
    }));
    if (slide_w, slide_h) == (new_w, new_h) {
        send_view(s, sheet.zoom, sheet.frame);
    }
    if let Some(cmd) = &cmd && let Some(page) = &s.page {
        page.send(cmd.clone());
    }
    cmd
}

/// Immediately parks the native web view off-window (used when entering the Sites screen, which
/// unmounts `"page"` so `page_laid_out` does not run).
pub fn park_page_now(s: &State, scale: f32) {
    use crate::page::PageCmd;
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let px = |v: f32| (v * scale).round();
    let (w, h) = s.bounds.get().map_or((1, 1), |(_, _, w, h)| (w.max(1), h.max(1)));
    let off_x = px(s.width.max(1400.0)) as i32 + 64;
    let off_y = px(s.height.max(900.0)) as i32 + 64;
    let b = (off_x, off_y, w, h);
    if s.bounds.get() == Some(b) {
        return;
    }
    s.bounds.set(Some(b));
    if let Some(page) = &s.page {
        page.send(PageCmd::Move { x: off_x, y: off_y });
    }
}

/// The page pane moved or resized: `rect` in points, `scale` pixels per point.
///
/// While a slide is active (`s.view_slide` is `Some`), `begin_view_slide` / `begin_cover_slide`
/// and `page_presented` own the web view's bounds so `on_layout` only records `page_pane`.
/// Outside a slide (divider drag, window resize, first layout), it updates bounds and zoom.
pub fn page_laid_out(s: &mut State, rect: [f32; 4], scale: f32) -> Option<crate::page::PageCmd> {
    use crate::page::PageCmd;
    s.page_pane = rect;
    if scale > 0.0 {
        s.page_scale = scale;
    }
    if s.view_slide.get().is_some() {
        return None;
    }
    let px = |v: f32| (v * scale).round();
    let hidden = s.sites.open || s.jev_key_sheet.is_some() || s.page_problem.is_some() || s.split >= 1.0 || rect[2] < 1.0 || rect[3] < 1.0;

    let (b, view) = if hidden {
        let (w, h) = s.bounds.get().map_or((1, 1), |(_, _, w, h)| (w.max(1), h.max(1)));
        let off_x = px(s.width.max(rect[0])) as i32 + 64;
        let off_y = px(s.height.max(rect[1] + rect[3])) as i32 + 64;
        ((off_x, off_y, w, h), None)
    } else {
        let sheet = page_sheet(s, rect);
        (
            (px(sheet.rect[0]) as i32, px(sheet.rect[1]) as i32, px(sheet.rect[2]) as u32, px(sheet.rect[3]) as u32),
            Some((sheet.zoom, sheet.frame)),
        )
    };
    let prev = s.bounds.get();
    let mut primary = None;
    if prev != Some(b) {
        s.bounds.set(Some(b));
        let cmd = match prev {
            Some((_, _, old_w, old_h)) if old_w == b.2 && old_h == b.3 => PageCmd::Move { x: b.0, y: b.1 },
            _ => PageCmd::Bounds { x: b.0, y: b.1, w: b.2, h: b.3 },
        };
        if let Some(page) = &s.page {
            page.send(cmd.clone());
        }
        primary = Some(cmd);
    }
    if let Some((z, frame)) = view {
        send_view(s, z, frame);
    }
    primary
}

/// Called from `App::on_frame_drawn` with `rt.presented("page")` on every frame while a slide is
/// active: sends position-only `PageCmd::Move` updates at `slide_size` until `"page"` reaches rest,
/// then sends the one-time `PageCmd::Bounds` if the page shrank (`final_size != slide_size`) and
/// clears `view_slide`.
pub fn page_presented(s: &State, rect: [f32; 4], scale: f32) -> Option<crate::page::PageCmd> {
    use crate::page::PageCmd;
    let mut slide = s.view_slide.get()?;
    let px = |v: f32| (v * scale).round();
    let pane_x = px(rect[0]) as i32;
    let pane_w = px(rect[2]) as i32;
    let (cur_x, cur_y, settled) = if slide.leaving {
        let cx = pane_x + slide.offset_x;
        let cy = slide.target_y;
        (cx, cy, pane_x >= slide.target_pane_x)
    } else if slide.on_ground {
        let cx = pane_x + ((pane_w - slide.slide_size.0 as i32) / 2).max(0);
        let cy = slide.target_y;
        let done = pane_x == slide.target_pane_x && pane_w == slide.target_pane_w;
        (cx, cy, done)
    } else {
        let cx = pane_x;
        let cy = px(crate::band::below(s, rect)[1]) as i32;
        (cx, cy, cx == slide.target_x && cy == slide.target_y)
    };
    if settled {
        let (final_x, final_y) = if slide.leaving {
            let off_x = px(s.width.max(rect[0])) as i32 + 64;
            let off_y = px(s.height.max(rect[1] + rect[3])) as i32 + 64;
            (off_x, off_y)
        } else {
            (slide.target_x, slide.target_y)
        };
        let (fw, fh) = slide.final_size;
        let resized = !slide.leaving && slide.slide_size != slide.final_size;
        s.view_slide.set(None);
        s.bounds.set(Some((final_x, final_y, fw, fh)));
        let cmd = if resized {
            Some(PageCmd::Bounds { x: final_x, y: final_y, w: fw, h: fh })
        } else if slide.last_pos != Some((final_x, final_y)) {
            Some(PageCmd::Move { x: final_x, y: final_y })
        } else {
            None
        };
        if let Some(cmd) = &cmd && let Some(page) = &s.page {
            page.send(cmd.clone());
        }
        if !slide.leaving {
            send_view(s, slide.final_zoom, slide.final_frame);
        }
        return cmd;
    }
    if slide.last_pos == Some((cur_x, cur_y)) {
        return None;
    }
    slide.last_pos = Some((cur_x, cur_y));
    s.view_slide.set(Some(slide));
    s.bounds.set(Some((cur_x, cur_y, slide.slide_size.0, slide.slide_size.1)));
    let cmd = PageCmd::Move { x: cur_x, y: cur_y };
    if let Some(page) = &s.page {
        page.send(cmd.clone());
    }
    Some(cmd)
}

/// The web view exists: it takes the last bounds the pane had (or parks immediately off-window
/// when the Sites screen is open or writing-only is active), applies any saved page zoom, and
/// loads the page's address if the server gave it first.
pub fn page_attached(s: &mut State, page: crate::page::Page, scale: f32) {
    if scale > 0.0 {
        s.page_scale = scale;
    }
    if let Some(b) = attached_bounds(s, scale) {
        page.send(crate::page::PageCmd::Bounds { x: b.0, y: b.1, w: b.2, h: b.3 });
    }
    let (fw, fs) = s.page_frame_sent.get();
    if fw > 0.0 {
        page.send(crate::page::PageCmd::Frame { width: fw, scale: fs, anchor: None });
    }
    let z = s.page_zoom_sent.get();
    if (z - 1.0).abs() > 1e-4 {
        page.send(crate::page::PageCmd::Zoom(z));
    }
    if let Some(url) = page_target(s) {
        page.send(crate::page::PageCmd::Load(url));
    }
    s.page = Some(page);
}

/// Where a page just attached goes, in pixels: off the window while it is hidden (Sites, or the
/// writing alone), as `park_page_now` puts it; else where the page was laid out.
pub fn attached_bounds(s: &State, scale: f32) -> Option<(i32, i32, u32, u32)> {
    if s.sites.open || s.split >= 1.0 {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let off_x = (s.width.max(1400.0) * scale).round() as i32 + 64;
        let off_y = (s.height.max(900.0) * scale).round() as i32 + 64;
        let (w, h) = s.bounds.get().map_or((1, 1), |(_, _, w, h)| (w.max(1), h.max(1)));
        s.bounds.set(Some((off_x, off_y, w, h)));
    }
    s.bounds.get()
}

/// Whether Chromium's page is drawn: not under Sites, the key sheet, a page problem or a stopped
/// page, and not while the writing has the window to itself, unless sliding there.
pub fn page_shown(s: &State) -> bool {
    !(s.sites.open || s.jev_key_sheet.is_some() || s.page_problem.is_some() || s.page_life.stopped)
        && (s.split < 1.0 || s.view_slide.get().is_some())
}

/// Something is open over the window that a press outside it closes: Settings, a menu or panel,
/// the drawer, its post menu or the site's form. The page swallows its press then. The site's
/// theme picker (while browsing its list) and Parts too, though a press in the page leaves them
/// open: the page is their preview. In the Theme Studio the page takes presses so clicking a
/// component on the sample opens it in the studio.
pub fn covered(s: &State) -> bool {
    s.settings_open || s.publish.open || s.site_settings.open || s.jev_key_sheet.is_some() || !(s.panels.is_empty() || crate::inline::showing(s)) || s.drawer.open || s.sites.sheet.is_some() || (s.site_theme.open && !s.studio.open) || s.parts.open
}

/// A press outside what is open: it closes, as its Esc closes it, and the press goes no further.
/// Settings first, when open; else the panels, the drawer's post menu (with the drawer, as a
/// press outside the drawer does) or the site's form. Answers whether anything closed.
pub fn pressed_outside(s: &mut State, tx: &mut Tx) -> bool {
    tx.color_motion(rune::Spring::NONE);
    if s.settings_open {
        close_settings(s);
        return true;
    }
    if s.publish.open {
        crate::publish::close(s);
        return true;
    }
    if s.site_settings.open {
        crate::settings::close_site_settings(s);
        return true;
    }
    if s.drawer.open {
        crate::drawer::close(s, tx);
        return true;
    }
    if crate::post::open(s) && s.date_picker.is_some() {
        crate::post::close_picker(s, tx);
        return true;
    }
    if crate::post::open(s) {
        crate::post::close(s, tx);
        return true;
    }
    if s.panels.is_empty() {
        return false;
    }
    let view = crate::toolbar::view_open(s);
    let prev_cover = s.left_cover;
    crate::look::outside(s, tx);
    if view {
        begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
    if s.split > 0.0 || s.site_theme.open || s.parts.open {
        tx.focus(crate::toolbar::writing_keys(s), false);
    }
    true
}

/// Closes the Settings window from this one, as its Esc does: a key half typed is dropped.
pub fn close_settings(s: &mut State) {
    s.settings_open = false;
    if let Some(cb) = &s.on_close_settings {
        cb();
    }
}

/// A press landed inside the page: it holds keys until the next press in the app, and closes
/// an open drawer or View popover.
pub fn page_pressed(s: &mut State) {
    s.page_has_keys = true;
    if s.drawer.open {
        s.drawer.open = false;
        s.drawer.hovered = None;
        s.drawer.more_hover = None;
        s.drawer.new_hover = false;
        s.drawer.site_hover = false;
        s.drawer.sites_hover = false;
        s.drawer.foot_hover = false;
        s.drawer.palette_hover = false;
        s.drawer.at = crate::drawer::At::Row;
        s.drawer.renaming_uri = None;
        s.drawer.menu = None;
        crate::settings::close_site_settings(s);
    }
    if crate::toolbar::view_open(s) || crate::post::open(s) || crate::drawer::menu_open(s) {
        crate::look::close_panels(s);
    }
    crate::toolbar::sync_cover(s);
}

/// A press in the page while something is open over the window (`covered`): it closes that, as
/// a press anywhere outside it does, and the page never sees the press nor takes the keys. The
/// theme picker is not closed by it (`pressed_outside` leaves it be), so with it alone open the
/// press does nothing.
pub fn page_pressed_covered(s: &mut State, tx: &mut Tx) {
    let prev_cover = s.left_cover;
    let had_drawer = s.drawer.open;
    pressed_outside(s, tx);
    if prev_cover > 0.0 && s.left_cover < prev_cover && s.view_slide.get().is_none() {
        begin_cover_slide(s, tx.scale(), had_drawer, prev_cover);
    }
    // The press came from the page's thread, not Rune's input: the drawer's and the page's
    // slides play only when said so.
    if s.view_slide.get().is_some() || s.drawer.leaving.is_some() {
        tx.animated();
    }
}

/// Like `page_pressed`, with `tx` so closing an open drawer or View popover over a yielding page
/// slides the page back smoothly over 140 ms.
pub fn page_pressed_tx(s: &mut State, tx: &mut Tx) {
    let prev_cover = s.left_cover;
    let had_drawer = s.drawer.open;
    page_pressed(s);
    if prev_cover > 0.0 && s.left_cover < prev_cover {
        begin_cover_slide(s, tx.scale(), had_drawer, prev_cover);
        if s.view_slide.get().is_some() {
            tx.animated();
        }
    }
}

/// A press landed anywhere in the app: if the page held keys, take them back. Answers what was
/// sent to the page.
pub fn app_pressed(s: &mut State) -> Vec<crate::page::PageCmd> {
    if !s.page_has_keys {
        return Vec::new();
    }
    s.page_has_keys = false;
    send_page(s, vec![crate::page::PageCmd::Keys(false)])
}

/// The page's process ended. The first time, media goes off and the page loads again; a death
/// within `AGAIN_MS` of that leaves it stopped, and the status line offers Reload. Answers what
/// was sent to the page.
pub fn page_died(s: &mut State, reason: &str) -> Vec<crate::page::PageCmd> {
    use crate::page::{Death, PageCmd};
    eprintln!("page: the web view's process ended ({reason})");
    match s.page_life.died(draft::now_ms()) {
        Death::Restart => {
            draft::flash(s, "Page restarted", draft::Tone::Ink, "audio and video off");
            send_page(s, vec![PageCmd::MediaOff, PageCmd::Reload])
        }
        Death::Stop => {
            s.flash = None;
            Vec::new()
        }
    }
}

/// Reload on a stopped page: it loads again, media still off. Answers what was sent.
pub fn reload_page(s: &mut State) -> Vec<crate::page::PageCmd> {
    if !s.page_life.reload(draft::now_ms()) {
        return Vec::new();
    }
    send_page(s, vec![crate::page::PageCmd::Reload])
}

fn send_page(s: &State, cmds: Vec<crate::page::PageCmd>) -> Vec<crate::page::PageCmd> {
    if let Some(page) = &s.page {
        for c in &cmds {
            page.send(c.clone());
        }
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_title_is_the_front_matter_then_the_first_heading_then_the_file_name() {
        let p = Path::new("/x/walk.md");
        assert_eq!(title_of(p, "---\ntitle: Three days on the coast path\n---\n# Heading"), "Three days on the coast path");
        assert_eq!(title_of(p, "---\ntitle: \"The long walk: part \\\"1\\\"\"\n---\n# Heading"), "The long walk: part \"1\"");
        assert_eq!(title_of(p, "---\ntitle: 'Keeper''s log'\n---\n# Heading"), "Keeper's log");
        assert_eq!(title_of(p, "---\ndate: 2026-06-12\n# not this\n---\n\n```\n# nor this\n```\n## The long walk ##\n# Later"), "The long walk");
        assert_eq!(title_of(p, "---\ntitle: \"\"\n---\n# Fallback heading"), "Fallback heading");
        assert_eq!(title_of(p, "no heading\n#tag"), "walk.md");
    }

    fn reload_key() -> rune::KeyEvent {
        rune::KeyEvent { key: rune::Key::Command('r'), mods: rune::Mods { cmd: true, shift: true, ..rune::Mods::default() } }
    }

    #[test]
    fn a_page_attached_while_hidden_goes_off_the_window_in_pixels_at_any_scale() {
        let mut s = State::open(PathBuf::from("/x/walk.md"), "# Walk\n".into());
        s.width = 1600.0;
        s.height = 1000.0;
        s.split = 1.0;
        for scale in [1.0, 2.0] {
            let (x, y, _, _) = attached_bounds(&s, scale).unwrap();
            assert!(x as f32 >= s.width * scale && y as f32 >= s.height * scale, "at {scale}: {x}, {y}");
        }
    }

    #[test]
    fn a_death_turns_media_off_and_loads_the_page_once_again() {
        use crate::page::PageCmd;
        let mut s = State::open(PathBuf::from("/x/walk.md"), "# Walk\n".into());
        assert_eq!(page_died(&mut s, "Crashed"), [PageCmd::MediaOff, PageCmd::Reload]);
        assert!(s.page_life.media_off && !s.page_life.stopped);
        let said = draft::line(&s).expect("the status line says it");
        assert_eq!(said.tone, draft::Tone::Ink);
        assert!(said.actions.is_empty(), "a flash, with nothing to do");
        assert!(!crate::draft::status_key(&mut s, &reload_key()), "nothing to reload while it runs");
    }

    #[test]
    fn a_second_death_soon_after_stops_and_offers_reload() {
        let mut s = State::open(PathBuf::from("/x/walk.md"), "# Walk\n".into());
        page_died(&mut s, "Crashed");
        assert_eq!(page_died(&mut s, "Crashed"), [], "no loop");
        assert!(s.page_life.stopped && s.page_life.media_off);
        let said = draft::line(&s).expect("the status line keeps it");
        assert_eq!(said.tone, draft::Tone::Warn);
        assert_eq!(said.actions.len(), 1);
        assert!(said.actions[0].1.as_ref().is_some_and(|k| k.matches(&reload_key())), "its one action has the key");
        let mut plain_r = reload_key();
        plain_r.mods.shift = false;
        assert!(!crate::draft::status_key(&mut s, &plain_r), "Ctrl+R is not Reload");
        assert!(crate::draft::status_key(&mut s, &reload_key()));
        assert!(!s.page_life.stopped && s.page_life.media_off, "media stays off");
        assert!(draft::line(&s).is_none());
        assert_eq!(reload_page(&mut s), [], "a page that runs is not reloaded");
        assert_eq!(page_died(&mut s, "Crashed"), [], "a death soon after Reload stops again");
    }

    #[test]
    fn reload_asks_the_page_to_load() {
        use crate::page::PageCmd;
        let mut s = State::open(PathBuf::from("/x/walk.md"), "# Walk\n".into());
        page_died(&mut s, "Crashed");
        page_died(&mut s, "Crashed");
        assert_eq!(reload_page(&mut s), [PageCmd::Reload]);
    }

    #[test]
    fn a_death_long_after_the_restart_restarts_again() {
        let mut life = crate::page::Life::default();
        assert_eq!(life.died(1_000), crate::page::Death::Restart);
        assert_eq!(life.died(1_000 + crate::page::AGAIN_MS), crate::page::Death::Restart);
        assert_eq!(life.died(1_000 + crate::page::AGAIN_MS + 9_999), crate::page::Death::Stop);
        assert!(life.media_off);
    }

    #[test]
    fn page_press_gives_page_keys_and_next_app_press_takes_them_back_once() {
        use crate::page::PageCmd;
        let mut s = State::open(PathBuf::from("/x/walk.md"), "# Walk\n".into());
        assert!(!s.page_has_keys);
        assert_eq!(app_pressed(&mut s), []);
        page_pressed(&mut s);
        assert!(s.page_has_keys);
        assert_eq!(app_pressed(&mut s), [PageCmd::Keys(false)]);
        assert!(!s.page_has_keys);
        assert_eq!(app_pressed(&mut s), [], "second app press sends nothing");
    }

    #[test]
    fn uri_path_round_trips_spaces_and_symbols_and_save_error_sentence_is_concise() {
        let p = PathBuf::from("/tmp/Blog (old)/café walk.md");
        assert_eq!(uri_path(&file_uri(&p)), Some(p));
        let perm = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "permission denied");
        let said = save_error_sentence(&perm);
        assert!(said.ends_with('.') && !said.contains("os error") && !said.to_lowercase().contains("permission denied"), "{said}");
    }

    #[test]
    fn unsaved_path_uses_site_rubric_unsaved_or_temp_and_is_never_inside_pages() {
        let dir = std::env::temp_dir().join(format!("rubric-app-unsaved-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let site = dir.join("site");
        let pages = site.join("pages");
        std::fs::create_dir_all(pages.join("posts")).unwrap();
        std::fs::write(site.join("rubric.md"), "").unwrap();

        let cases = [
            (pages.join("posts/walk.md"), site.join(".rubric/unsaved/posts/walk.md")),
            (pages.join("_index.md"), site.join(".rubric/unsaved/_index.md")),
            (pages.join("posts/nested/my.post.md"), site.join(".rubric/unsaved/posts/nested/my.post.md")),
            (pages.join("posts/no-ext"), site.join(".rubric/unsaved/posts/no-ext.md")),
        ];
        for (post, expected) in cases {
            let rescue = unsaved_path(&post);
            assert_eq!(rescue, expected);
            assert!(!rescue.starts_with(&pages), "rescue path {} must never lie inside pages/", rescue.display());
            assert!(!rescue.components().any(|c| c.as_os_str() == "pages"), "no pages/ segment in {}", rescue.display());
        }

        // Without a site root (no rubric.md), falls back to the system temp folder and stays outside pages/.
        let orphan_pages = dir.join("orphan/pages");
        let orphan_post = orphan_pages.join("posts/alone.md");
        let fallback = unsaved_path(&orphan_post);
        assert!(fallback.starts_with(std::env::temp_dir()), "fallback {} is under temp_dir", fallback.display());
        assert!(!fallback.starts_with(&orphan_pages), "fallback {} must never lie inside pages/", fallback.display());
        assert_eq!(fallback.file_name().and_then(|n| n.to_str()), Some("alone.md"));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fit_scale_uses_webkit_css_width_under_fractional_linux_scale() {
        let mut s = State::open(PathBuf::from("/tmp/fit.md"), String::new());
        s.page_zoom = crate::toolbar::PageZoom::Fit;
        // Whole scales: CSS pixels match Rune points.
        s.page_scale = 1.0;
        assert!((fit_scale(&s, 1168.77) - (1168.77 - 2.0 * SHEET_PAD) / 1200.0).abs() < 1e-5);
        s.page_scale = 2.0;
        assert!((fit_scale(&s, 1168.77) - (1168.77 - 2.0 * SHEET_PAD) / 1200.0).abs() < 1e-5);
        // Fractional Linux scale (e.g. 13/12 on 1440p where GDK rounds to 1): 1168.77pt is
        // 1266px wide in WebKit, so the 1200px desktop sheet fits at 100% without scaling.
        if cfg!(target_os = "linux") {
            let scale = 13.0 / 12.0;
            page_laid_out(&mut s, [1174.0, 40.0, 1168.77, 1241.0], scale);
            assert_eq!(s.page_scale, scale);
            assert_eq!(fit_scale(&s, 1168.77), 1.0);
            let narrow = fit_scale(&s, 600.0);
            let expected = (600.0 * scale - 2.0 * SHEET_PAD) / 1200.0;
            assert!((narrow - expected).abs() < 1e-5, "{narrow} vs {expected}");
        }
    }
}

impl crate::tip::HasTips for State {
    fn tips(&mut self) -> &mut crate::tip::Tips {
        &mut self.tips
    }
}

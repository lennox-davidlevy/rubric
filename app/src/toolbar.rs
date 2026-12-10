//! The toolbar row over both panes: drawer toggle, View popover, centered title and saved state,
//! Open in browser, and (on Linux) the close button and borderless window resize strips.

use rune::{Cursor, El, Icon, Key, KeyEvent, ResizeEdge, Side, Spring, Tx, el, icon, row, text};

use crate::tip::{self, Tip};
use crate::panel::{self, Chord, IconChoice, Item, Panel, Row, Taken};
use crate::state::State;
use crate::{TITLE, fonts};

/// The View popover's panel id.
pub const VIEW: &str = "view";
/// The View popover's width in points (`44 + 252 = 296 <= LEFT_COVER`, keeping the 300-point
/// yielded column exact while comfortably fitting `Ctrl+Alt+0` on Linux).
pub const VIEW_WIDTH: f32 = 252.0;
/// Left column yielded by the page when the View popover or drawer is open.
pub const LEFT_COVER: f32 = 300.0;
/// Desktop canvas width in points when zoomed out or in `Fit` (real desktop browser layout,
/// above every skin breakpoint including 72rem / 1152px sidenotes).
pub const DESKTOP_WIDTH: f32 = 1200.0;
/// Phone width in points (centered on `--ground` at any pane width).
pub const PHONE_WIDTH: f32 = 390.0;
/// Writing zoom steps, in percent.
pub const WRITING_STEPS: &[u16] = &[80, 90, 100, 110, 125, 150, 175, 200];

/// Page zoom setting: `Fit` (scales the full desktop/phone sheet to fit the pane width, <= 100%)
/// or a fixed percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageZoom {
    Fit,
    Percent(u16),
}

impl Default for PageZoom {
    fn default() -> Self {
        PageZoom::Percent(100)
    }
}

/// Page zoom steps from smallest to largest, with `Fit` right below `100%`. Under 100% the page is
/// a scaled frame at its real width, so nothing rewraps at any of them.
pub const PAGE_STEPS: &[PageZoom] = &[
    PageZoom::Percent(25),
    PageZoom::Percent(33),
    PageZoom::Percent(50),
    PageZoom::Fit,
    PageZoom::Percent(100),
    PageZoom::Percent(125),
    PageZoom::Percent(150),
];

impl PageZoom {
    pub fn label(self) -> String {
        match self {
            PageZoom::Fit => "Fit".into(),
            PageZoom::Percent(p) => format!("{p}%"),
        }
    }

    pub fn step(self, delta: i8) -> PageZoom {
        if delta == 0 {
            return PageZoom::Percent(100);
        }
        let idx = PAGE_STEPS.iter().position(|&z| z == self).unwrap_or_else(|| {
            PAGE_STEPS.iter().position(|&z| z == PageZoom::Percent(100)).unwrap_or(0)
        });
        let next = if delta > 0 {
            (idx + 1).min(PAGE_STEPS.len() - 1)
        } else {
            idx.saturating_sub(1)
        };
        PAGE_STEPS[next]
    }

    pub fn can_dec(self) -> bool {
        self != PAGE_STEPS[0]
    }

    pub fn can_inc(self) -> bool {
        self != PAGE_STEPS[PAGE_STEPS.len() - 1]
    }
}

/// Steps writing zoom percent down (`-1`), up (`1`), or resets to `100` (`0`).
pub fn step_writing_zoom(current: u16, delta: i8) -> u16 {
    if delta == 0 {
        return 100;
    }
    let idx = WRITING_STEPS.iter().position(|&z| z == current).unwrap_or(2);
    let next = if delta > 0 {
        (idx + 1).min(WRITING_STEPS.len() - 1)
    } else {
        idx.saturating_sub(1)
    };
    WRITING_STEPS[next]
}

/// Page layout width: full pane (`Desktop`) or 390-point phone sheet (`Phone`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PageWidth {
    #[default]
    Desktop,
    Phone,
}
/// The resize strip width at each edge and corner of the borderless Linux window, in points.
pub const EDGE: f32 = 4.0;
/// Window width at or below which the toolbar enters its narrow form (the design's 760 px).
pub const NARROW: f32 = 760.0;
/// The edited dot beside the title, and how far it sits above the title's foot so its middle is
/// the middle of the title's lowercase letters.
pub const EDITED_DOT: f32 = 6.0;
pub const EDITED_DOT_LIFT: f32 = 5.0;
/// The Publish button's width in points, as its word draws it.
pub const PUBLISH_W: f32 = 86.0;
/// Maximum title widths in wide and narrow windows, in points.
pub const TITLE_MAX: f32 = 520.0;
pub const TITLE_MIN: f32 = 300.0;

/// Which toolbar button the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hover {
    Drawer,
    View,
    Open,
    Publish,
    Gear,
    Close,
}

/// Which panes are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panes {
    Both,
    Write,
    Page,
}

/// What the toolbar fits at a window width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub show_open: bool,
    pub title_max: f32,
}

/// Every window-wide shortcut the app binds, listed once so key dispatch, tooltips, panels,
/// and the page's key forwarding (`window_chord`) never drift apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    BothPanes,
    WritingOnly,
    PageOnly,
    WritingZoomOut,
    WritingZoomIn,
    WritingZoomReset,
    PageZoomOut,
    PageZoomIn,
    PageZoomReset,
    TogglePageWidth,
    OpenInBrowser,
    CloseWindow,
    Drawer,
    Save,
    Themes,
    /// The site's theme picker (`site_theme.rs`), not the app's own themes.
    SiteTheme,
    Settings,
    ReloadPage,
    PostDetails,
    NewPost,
    Sites,
    /// Rubric (`rubric.rs`): what is around the writing, as a document.
    Rubric,
}

/// The single source of truth for window-wide shortcuts: `(action, key, shift, alt)`.
pub const SHORTCUTS: &[(Shortcut, char, bool, bool)] = &[
    (Shortcut::BothPanes, '1', false, false),
    (Shortcut::WritingOnly, '2', false, false),
    (Shortcut::PageOnly, '3', false, false),
    (Shortcut::WritingZoomOut, '-', false, false),
    (Shortcut::WritingZoomIn, '=', false, false),
    (Shortcut::WritingZoomReset, '0', false, false),
    (Shortcut::PageZoomOut, '-', false, true),
    (Shortcut::PageZoomIn, '=', false, true),
    (Shortcut::PageZoomReset, '0', false, true),
    (Shortcut::TogglePageWidth, 'm', true, false),
    (Shortcut::OpenInBrowser, 'b', true, false),
    (Shortcut::CloseWindow, 'w', false, false),
    (Shortcut::Drawer, 'o', false, false),
    (Shortcut::Save, 's', false, false),
    (Shortcut::Themes, 't', false, false),
    (Shortcut::SiteTheme, 't', true, false),
    (Shortcut::Settings, ',', false, false),
    (Shortcut::ReloadPage, 'r', true, false),
    (Shortcut::PostDetails, 'i', true, false),
    (Shortcut::NewPost, 'n', false, false),
    (Shortcut::Sites, 'o', true, false),
    (Shortcut::Rubric, 'l', true, false),
];

fn make_chord(ch: char, shift: bool, alt: bool) -> Chord {
    Chord { key: Key::Command(ch), shift, alt, bare: false }
}

/// The `Chord` for a window-wide shortcut from `SHORTCUTS`.
pub fn chord(action: Shortcut) -> Chord {
    let &(_, ch, shift, alt) = SHORTCUTS.iter().find(|(a, _, _, _)| *a == action).expect("every Shortcut is in SHORTCUTS");
    make_chord(ch, shift, alt)
}

/// Which window-wide shortcut `ev` matches, if any.
pub fn shortcut(ev: &KeyEvent) -> Option<Shortcut> {
    if let Some(found) = SHORTCUTS.iter().find_map(|&(action, ch, shift, alt)| {
        make_chord(ch, shift, alt).matches(ev).then_some(action)
    }) {
        return Some(found);
    }
    // Also accept `+` (numpad `+` or Shift+= on US keyboards) for zoom-in.
    if ev.mods.cmd && ev.key == Key::Command('+') {
        return Some(if ev.mods.alt { Shortcut::PageZoomIn } else { Shortcut::WritingZoomIn });
    }
    None
}

/// Computes whether Open in browser and Publish fit and the widest the centered title can grow
/// without crossing any button. `title_max` shrinks smoothly as the window narrows, with no jump
/// at 760.
pub fn layout(width: f32, linux: bool) -> Layout {
    // Left controls: 12 pad + 28 drawer + 4 gap + 40 view = 84; plus 12 breathing room.
    let left_clear = 96.0f32;
    // Right controls: 12 pad + (24 close + 6 gap + 28 gear + 14 gap on Linux) + 28 open; plus 12
    // breathing room. With Publish, 8 gap + its width more.
    let base = if linux { 112.0 } else { 40.0 } + 12.0;
    let full = base + 8.0 + PUBLISH_W;
    // Room reserved beside the title for the 10-point gap and the widest saved state ("Not saved").
    let saved_reserve = 74.0f32;
    // Publish's room is kept for a while below 760 after it hides, and let go at half the rate
    // the window narrows, so the title never jumps when the buttons hide and never grows as the
    // window narrows (on Linux the right side, with the gear, is the wider one).
    let ramp = 2.0 * (full - base);
    let right = if width > NARROW { full } else { base + (full - base) * ((width - (NARROW - ramp)) / ramp).clamp(0.0, 1.0) };
    let clear = left_clear.max(right);
    let avail_open = (width - 2.0 * clear - saved_reserve).max(0.0);
    let show_open = width > NARROW && avail_open > 0.0;
    let avail = (width - 2.0 * clear - saved_reserve).max(0.0);
    let title_max = avail.min(TITLE_MAX);
    Layout { show_open, title_max }
}

/// Current pane arrangement from `s.split`.
pub fn panes(s: &State) -> Panes {
    if s.split >= 1.0 {
        Panes::Write
    } else if s.split <= 0.0 {
        Panes::Page
    } else {
        Panes::Both
    }
}

/// Switches panes; `Both` always puts the divider at half and half, whatever the split was.
/// Starts a smooth view-switch slide so writing and page move together without resizing the
/// web view per frame. The View popover stays open, its chosen pane redrawn; any other menu
/// closes. The theme picker and Parts stay open: in the writing pane's place with both panes,
/// the page's column in page only; writing only does nothing while either is open, the page being
/// what is chosen.
pub fn set_panes(s: &mut State, mode: Panes, tx: &mut Tx) {
    let picker = s.site_theme.open || s.parts.open;
    if picker {
        if mode == Panes::Write {
            refresh_view_panel(s);
            return;
        }
        // The view chosen now is the one kept when the picker or Parts closes.
        s.site_theme.split_before = None;
        s.parts.split_before = None;
    }
    let old_split = s.split;
    let prev_cover = s.left_cover;
    let keep_view = view_open(s);
    if !keep_view {
        crate::look::close_panels(s);
    }
    let next = match mode {
        Panes::Both => 0.5,
        Panes::Write => 1.0,
        Panes::Page => 0.0,
    };
    let changing = (old_split - next).abs() > 1e-4;
    s.split = next;
    match mode {
        // With View open the keys stay in it; closing it gives them to the writing.
        Panes::Both | Panes::Write => {
            if !s.drawer.open && !keep_view {
                tx.focus(writing_keys(s), false);
            }
        }
        Panes::Page if picker && !keep_view => tx.focus(writing_keys(s), false),
        Panes::Page => {}
    }
    refresh_view_panel(s);
    sync_cover(s);
    if changing {
        crate::state::begin_view_slide(s, old_split, tx.scale());
    } else if (s.left_cover - prev_cover).abs() > 0.5 {
        crate::state::begin_cover_slide(s, tx.scale(), false, prev_cover);
    }
}

/// What has the keys in the writing pane's place: the theme picker's field while it is open, else
/// the writing.
pub fn writing_keys(s: &State) -> &'static str {
    if s.site_theme.open && s.studio.open {
        crate::studio::WORDS
    } else if s.site_theme.open {
        crate::site_theme::FIELD
    } else if s.rubric.open && crate::rubric::is_doc(s) {
        if s.rubric.links_from.is_some() { crate::rubric::LINKS } else { crate::rubric::LIST }
    } else if s.parts.open {
        crate::parts::FIELD
    } else {
        "editor"
    }
}

/// Whether the View popover is open.
pub fn view_open(s: &State) -> bool {
    s.panels.first().is_some_and(|p| p.id == VIEW)
}

/// The panes in the order the View popover shows them; the pane keys choose them by name.
pub const PANES_SHOWN: [Panes; 3] = [Panes::Write, Panes::Both, Panes::Page];

/// The View popover's rows (the `Band` board): `Writing | Both | Page`, Writing and Page zoom,
/// `Desktop | Phone`, and (when narrow) Open in browser and Publish under a hairline.
pub fn view_panel(s: &State) -> Panel {
    let cur = panes(s);
    let choice = |id: &str, name: &str, sc: Shortcut| IconChoice { id: id.into(), name: name.into(), key: Some(chord(sc)) };
    let mut rows = vec![
        Row::Icons {
            id: "panes".into(),
            choices: vec![
                choice("write", "Writing", Shortcut::WritingOnly),
                choice("both", "Both", Shortcut::BothPanes),
                choice("page", "Page", Shortcut::PageOnly),
            ],
            on: PANES_SHOWN.iter().position(|&p| p == cur).unwrap_or(1),
        },
        Row::Sep,
        Row::Step {
            id: "writing-zoom".into(),
            label: "Writing".into(),
            value: format!("{}%", s.writing_zoom),
            changed: s.writing_zoom != 100,
            can_dec: s.writing_zoom > WRITING_STEPS[0],
            can_inc: s.writing_zoom < WRITING_STEPS[WRITING_STEPS.len() - 1],
            key: Some(chord(Shortcut::WritingZoomReset)),
            dec_key: Some(chord(Shortcut::WritingZoomOut)),
            inc_key: Some(chord(Shortcut::WritingZoomIn)),
        },
        Row::Step {
            id: "page-zoom".into(),
            label: "Page".into(),
            value: crate::state::page_zoom_shown(s).label(),
            changed: s.page_zoom != PageZoom::Percent(100) || s.page_free.is_some(),
            can_dec: s.page_free.is_some() || s.page_zoom.can_dec(),
            can_inc: s.page_free.is_some() || s.page_zoom.can_inc(),
            key: Some(chord(Shortcut::PageZoomReset)),
            dec_key: Some(chord(Shortcut::PageZoomOut)),
            inc_key: Some(chord(Shortcut::PageZoomIn)),
        },
        Row::Sep,
        Row::Icons {
            id: "width".into(),
            choices: vec![
                IconChoice { id: "desktop".into(), name: "Desktop".into(), key: None },
                choice("phone", "Phone", Shortcut::TogglePageWidth),
            ],
            on: usize::from(s.page_width == PageWidth::Phone),
        },
    ];
    let lay = layout(s.width, cfg!(target_os = "linux"));
    if !lay.show_open {
        let mut open = Item::new("open", "Open in browser");
        open.key = Some(chord(Shortcut::OpenInBrowser));
        if browser_url(s).is_none() {
            open = open.off();
        }
        rows.push(Row::Sep);
        rows.push(Row::Item(open));
        let publish = Item::new("publish", "Publish");
        rows.push(Row::Item(if crate::publish::ready(s) { publish } else { publish.off() }));
    }
    let mut p = Panel::new(VIEW, "View", VIEW_WIDTH, rows);
    p.focus("panes");
    p
}

/// The main window's tips to draw: all but View's while its popover is open.
pub fn tip_shown(s: &State) -> &tip::Tips {
    static NONE: std::sync::LazyLock<tip::Tips> = std::sync::LazyLock::new(tip::Tips::default);
    match &s.tips.over {
        Some((at, _)) if at == "toolbar-view" && view_open(s) => &NONE,
        _ => &s.tips,
    }
}

/// The icon beside a View stepper: the pane it zooms, as the row above draws it.
pub fn step_icon(id: &str) -> Option<&'static Icon> {
    match id {
        "writing-zoom" => view_icon("write"),
        "page-zoom" => view_icon("page"),
        _ => None,
    }
}

/// The icon a View choice shows before its words: the widths only.
pub fn seg_icon(id: &str) -> Option<&'static Icon> {
    match id {
        "desktop" | "phone" => view_icon(id),
        _ => None,
    }
}

/// The View popover's icons, by their choice's id.
pub fn view_icon(id: &str) -> Option<&'static Icon> {
    match id {
        "both" => Some(&crate::icons::COLUMNS_2),
        "write" => Some(&crate::icons::FILE_TEXT),
        "page" => Some(&crate::icons::APP_WINDOW),
        "desktop" => Some(&crate::icons::MONITOR),
        "phone" => Some(&crate::icons::SMARTPHONE),
        _ => None,
    }
}

/// Refreshes the open View popover in place (preserving the focused row) after a zoom or width change.
pub fn refresh_view_panel(s: &mut State) {
    if !view_open(s) {
        return;
    }
    let active_id = s.panels[0].active_id().map(str::to_string);
    let mut fresh = view_panel(s);
    if let Some(id) = active_id {
        fresh.focus(&id);
    }
    s.panels[0] = fresh;
}

/// The View popover's rectangle `[x, y, w, h]`, hung from the View button.
pub fn view_rect(s: &State) -> [f32; 4] {
    let w = VIEW_WIDTH.min((s.width - 2.0 * panel::MARGIN).max(0.0));
    let raw_x = if s.view_btn_rect[2] > 0.0 { s.view_btn_rect[0] } else { 44.0 };
    let max_x = (s.width - panel::MARGIN - w).max(panel::MARGIN);
    let x = raw_x.min(max_x).max(panel::MARGIN);
    let h = s.panels.first().filter(|p| p.id == VIEW).map_or_else(|| view_panel(s).height(), Panel::height);
    let max_h = (s.height - TITLE - 4.0 - panel::MARGIN).max(0.0);
    [x, TITLE + 4.0, w, if max_h > 0.0 { h.min(max_h) } else { h }]
}

/// Keeps `s.left_cover` in sync with what is open at the left (at least 300 points while the
/// drawer or the View popover is open; the theme picker's column in page-only view).
pub fn sync_cover(s: &mut State) {
    s.left_cover = if s.drawer.open {
        crate::drawer::WIDTH
    } else if crate::site_theme::in_column(s) {
        crate::site_theme::COLUMN
    } else if crate::parts::in_column(s) {
        crate::parts::COLUMN
    } else if view_open(s) {
        let r = view_rect(s);
        LEFT_COVER.max(r[0] + r[2])
    } else {
        0.0
    };
}

/// Opens or closes the View popover from the toolbar button.
pub fn toggle_view(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let prev_cover = s.left_cover;
    let had_drawer = s.drawer.open;
    s.view_slide.set(None);
    if s.drawer.open {
        s.drawer.open = false;
        s.drawer.hovered = None;
    }
    if view_open(s) {
        crate::look::close_panels(s);
        if s.split > 0.0 || s.site_theme.open {
            tx.focus(writing_keys(s), false);
        }
    } else {
        crate::look::close_panels(s);
        s.panels = vec![view_panel(s)];
        sync_cover(s);
    }
    crate::state::begin_cover_slide(s, tx.scale(), had_drawer, prev_cover);
    if had_drawer {
        crate::drawer::leave(s, tx);
    }
}

/// Handles a choice, step, or dismissal from the View popover.
pub fn act(s: &mut State, taken: Taken, tx: &mut Tx) {
    match taken {
        Taken::Chose(id) => match id.as_str() {
            "both" => set_panes(s, Panes::Both, tx),
            "write" => set_panes(s, Panes::Write, tx),
            "page" => set_panes(s, Panes::Page, tx),
            // A width, like a pane or a step, leaves the popover open.
            "desktop" => {
                crate::state::set_page_width(s, PageWidth::Desktop, tx.scale());
                refresh_view_panel(s);
            }
            "phone" => {
                crate::state::set_page_width(s, PageWidth::Phone, tx.scale());
                refresh_view_panel(s);
            }
            // The Publish window, View closed behind it.
            "publish" => {
                let prev_cover = s.left_cover;
                crate::look::close_panels(s);
                crate::state::begin_cover_slide(s, tx.scale(), false, prev_cover);
                crate::publish::toggle(s);
            }
            "open" => {
                let prev_cover = s.left_cover;
                crate::look::close_panels(s);
                crate::state::begin_cover_slide(s, tx.scale(), false, prev_cover);
                open_in_browser(s, tx);
                if s.split > 0.0 || s.site_theme.open {
                    tx.focus(writing_keys(s), false);
                }
            }
            _ => {}
        },
        Taken::Set(id, n) => match id.as_str() {
            "panes" => set_panes(s, PANES_SHOWN[n.min(2)], tx),
            "width" => act(s, Taken::Chose(if n == 0 { "desktop" } else { "phone" }.into()), tx),
            _ => {}
        },
        Taken::Step(id, delta) => match id.as_str() {
            "writing-zoom" => {
                crate::state::step_writing_zoom(s, delta, tx);
                refresh_view_panel(s);
            }
            "page-zoom" => {
                crate::state::step_page_zoom(s, delta, tx.scale());
                refresh_view_panel(s);
            }
            _ => {}
        },
        Taken::Closed | Taken::Passed => {
            let prev_cover = s.left_cover;
            crate::look::close_panels(s);
            crate::state::begin_cover_slide(s, tx.scale(), false, prev_cover);
            if s.split > 0.0 || s.site_theme.open {
                tx.focus(writing_keys(s), false);
            }
        }
        _ => {}
    }
}

/// The full browser URL for the open post (`rubric/serving` + `rubric/page`), or `None` before
/// the server has reported a serving address.
pub fn browser_url(s: &State) -> Option<String> {
    let base = s.page_url.as_deref()?;
    match s.page_path.as_deref() {
        Some(path) if !path.is_empty() => {
            let root = base.trim_end_matches('/');
            if path.starts_with('/') {
                Some(format!("{root}{path}"))
            } else {
                Some(format!("{root}/{path}"))
            }
        }
        _ => Some(base.to_string()),
    }
}

/// Opens the post's live page in the system browser when the server address is known.
pub fn open_in_browser(s: &State, tx: &mut Tx) -> bool {
    let Some(url) = browser_url(s) else { return false };
    if let Err(e) = tx.open_url(&url) {
        eprintln!("open in browser failed: {e}");
    }
    true
}

/// Window-wide chords the app handles even while the page holds keys, read from `SHORTCUTS`.
pub fn window_chord(ev: &KeyEvent) -> bool {
    shortcut(ev).is_some()
}

/// Handles every window-wide shortcut in `SHORTCUTS`.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match shortcut(ev) {
        Some(Shortcut::BothPanes) => {
            set_panes(s, Panes::Both, tx);
            true
        }
        Some(Shortcut::WritingOnly) => {
            set_panes(s, Panes::Write, tx);
            true
        }
        Some(Shortcut::PageOnly) => {
            set_panes(s, Panes::Page, tx);
            true
        }
        Some(Shortcut::WritingZoomOut) if !s.sites.open => {
            crate::state::step_writing_zoom(s, -1, tx);
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::WritingZoomIn) if !s.sites.open => {
            crate::state::step_writing_zoom(s, 1, tx);
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::WritingZoomReset) if !s.sites.open => {
            crate::state::step_writing_zoom(s, 0, tx);
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::PageZoomOut) if !s.sites.open => {
            crate::state::step_page_zoom(s, -1, tx.scale());
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::PageZoomIn) if !s.sites.open => {
            crate::state::step_page_zoom(s, 1, tx.scale());
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::PageZoomReset) if !s.sites.open => {
            crate::state::step_page_zoom(s, 0, tx.scale());
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::TogglePageWidth) if !s.sites.open => {
            let next = match s.page_width {
                PageWidth::Desktop => PageWidth::Phone,
                PageWidth::Phone => PageWidth::Desktop,
            };
            crate::state::set_page_width(s, next, tx.scale());
            refresh_view_panel(s);
            true
        }
        Some(Shortcut::OpenInBrowser) => {
            open_in_browser(s, tx);
            true
        }
        Some(Shortcut::CloseWindow) => {
            tx.close_window();
            true
        }
        Some(Shortcut::Drawer) => {
            crate::drawer::toggle(s, tx);
            true
        }
        Some(Shortcut::Save) => {
            crate::state::save(s);
            true
        }
        Some(Shortcut::Themes) if s.split > 0.0 && !s.sites.open && !s.site_settings.open => {
            crate::look::open_themes(s, tx);
            true
        }
        Some(Shortcut::SiteTheme) if !s.sites.open => {
            crate::site_theme::toggle(s, tx);
            true
        }
        Some(Shortcut::Rubric) if !s.sites.open => {
            crate::rubric::toggle(s, tx);
            true
        }
        Some(Shortcut::Settings) => {
            crate::state::open_settings(s);
            true
        }
        Some(Shortcut::ReloadPage) if s.page_life.stopped => {
            crate::state::reload_page(s);
            true
        }
        Some(Shortcut::PostDetails) if s.split > 0.0 && s.post.is_managed() => {
            crate::post::toggle(s, tx);
            true
        }
        Some(Shortcut::NewPost) => {
            crate::posts::new_post(s, tx);
            true
        }
        Some(Shortcut::Sites) => {
            if s.sites.open {
                crate::sites::close(s, tx);
            } else {
                crate::sites::open(s, tx);
            }
            true
        }
        Some(
            Shortcut::Themes
            | Shortcut::SiteTheme
            | Shortcut::Rubric
            | Shortcut::ReloadPage
            | Shortcut::PostDetails
            | Shortcut::WritingZoomOut
            | Shortcut::WritingZoomIn
            | Shortcut::WritingZoomReset
            | Shortcut::PageZoomOut
            | Shortcut::PageZoomIn
            | Shortcut::PageZoomReset
            | Shortcut::TogglePageWidth,
        )
        | None => false,
    }
}

fn hover_handler(which: Hover) -> impl Fn(&mut State, bool, &mut Tx) + 'static {
    move |s: &mut State, on: bool, tx: &mut Tx| {
        tx.color_motion(Spring::NONE);
        if on {
            s.toolbar_hover = Some(which);
        } else if s.toolbar_hover == Some(which) {
            s.toolbar_hover = None;
        }
    }
}

/// Publish, at the toolbar's right: opens its window. Filled while hovered or open. Its globe
/// says where the site stands, and unpublished changes outline it in ink. The border is always
/// there, so the bar keeps its height.
pub fn publish_button(s: &State) -> El {
    use crate::publish::Mark;
    let p = s.look.palette;
    let ready = crate::publish::ready(s);
    let on = ready && (s.toolbar_hover == Some(Hover::Publish) || crate::publish::open(s));
    let mark = crate::publish::toolbar_mark(s);
    let (glyph, key) = match mark {
        Mark::Quiet => (&crate::icons::GLOBE, "toolbar-publish-globe"),
        Mark::Published => (&crate::icons::GLOBE_CHECK, "toolbar-publish-published"),
        Mark::Changed => (&crate::icons::GLOBE_PLUS, "toolbar-publish-changed"),
    };
    let ink = if ready { p.ink } else { p.ink3 };
    let b = row().key("toolbar-publish").w(PUBLISH_W).h(26.0).gap(5.0).radius(6.0).center()
        .role("button")
        .label("Publish")
        .fill(if on { p.hover } else { p.bg.alpha(0.0) })
        .border(1.0, if mark == Mark::Changed { p.ink } else { p.line })
        .no_window_drag()
        .preserve_focus_on_press(true)
        .child(el().key(key).child(icon(glyph, crate::icons::TOOLBAR).color(ink)))
        .child(text("Publish").font(fonts::caption(400.0)).color(ink));
    if ready {
        b.cursor(Cursor::Pointer)
            .on_hover_change(hover_handler(Hover::Publish))
            .on_press(|s: &mut State| crate::publish::toggle(s))
    } else {
        b.disabled(true).on_press(|_: &mut State| {})
    }
}

/// The Linux toolbar's gear, left of close: opens Settings, with its tip to its left.
pub fn settings_gear(s: &State) -> El {
    let p = s.look.palette;
    let bg = if s.toolbar_hover == Some(Hover::Gear) { p.hover } else { p.bg.alpha(0.0) };
    let gear = row().key("toolbar-settings").w(28.0).h(26.0).radius(6.0).center()
        .role("button")
        .label("Settings")
        .fill(bg)
        .cursor(Cursor::Pointer)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .on_hover_change(hover_handler(Hover::Gear))
        .on_press(|s: &mut State, _: &mut rune::Tx| crate::state::open_settings(s))
        .child(icon(&crate::icons::SETTINGS, crate::icons::TOOLBAR).color(p.ink));
    tip::with::<State>(gear, "toolbar-settings", Tip::new("Settings").key(chord(Shortcut::Settings).label()).side(Side::Left))
}

/// The Linux toolbar's close circle, with its tip to its left.
pub fn close_button(s: &State) -> El {
    let p = s.look.palette;
    let close_bg = if s.toolbar_hover == Some(Hover::Close) { p.line } else { p.hover };
    let close = row().key("toolbar-close").w(24.0).h(24.0).radius(12.0).center()
        .role("button")
        .label("Close window")
        .fill(close_bg)
        .cursor(Cursor::Pointer)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .on_hover_change(hover_handler(Hover::Close))
        .on_press(|_: &mut State, tx: &mut rune::Tx| tx.close_window())
        .child(icon(&crate::icons::X, crate::icons::TOOLBAR).color(p.ink));
    tip::with::<State>(close, "toolbar-close", Tip::new("Close window").key(chord(Shortcut::CloseWindow).label()).side(Side::Left))
}

/// The 40-point toolbar row over both panes.
pub fn bar(s: &State) -> El {
    let p = s.look.palette;
    let linux = cfg!(target_os = "linux");
    let lay = layout(s.width, linux);

    // Drawer button (28×26, radius 6). Filled while hovered or the drawer is open; tip sits
    // inside the toolbar to its right.
    let drawer_on = s.toolbar_hover == Some(Hover::Drawer) || s.drawer.open;
    let drawer_bg = if drawer_on { p.hover } else { p.bg.alpha(0.0) };
    let drawer_btn = row().key("toolbar-drawer").w(28.0).h(26.0).radius(6.0).center()
        .fill(drawer_bg)
        .cursor(Cursor::Pointer)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .on_hover_change(hover_handler(Hover::Drawer))
        .on_press(|s: &mut State, tx: &mut rune::Tx| crate::drawer::toggle(s, tx))
        .child(icon(&crate::icons::PANEL_LEFT, crate::icons::TOOLBAR).color(p.ink));
    let drawer_btn = tip::with::<State>(drawer_btn, "toolbar-drawer", Tip::new("Posts and pages").key(chord(Shortcut::Drawer).label()).side(Side::Right));

    // View button (height 26, 6 horizontal padding, icon + chevron; Lucide's chevron carries its
    // own space either side, so no gap). Filled while hovered or its popover is open.
    let view_on = s.toolbar_hover == Some(Hover::View) || view_open(s);
    let view_bg = if view_on { p.hover } else { p.bg.alpha(0.0) };
    let view_btn = row().key("toolbar-view").h(26.0).px(6.0).radius(6.0).center_y()
        .fill(view_bg)
        .cursor(Cursor::Pointer)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .on_hover_change(hover_handler(Hover::View))
        .on_layout(|s: &mut State, rect| {
            s.view_btn_rect = rect;
            if view_open(s) {
                sync_cover(s);
            }
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| toggle_view(s, tx))
        .child(icon(&crate::icons::COLUMNS_2, crate::icons::TOOLBAR).color(p.ink))
        .child(icon(&crate::icons::CHEVRON_DOWN, crate::icons::TOOLBAR).color(p.ink2));
    // Always wrapped, so opening View never moves the button; its tip is not drawn while open
    // (`tip_shown`).
    let view_btn = tip::with::<State>(view_btn, "toolbar-view", Tip::new("View").side(Side::Right));

    let left_group = row().key("toolbar-left").gap(4.0).center_y().no_window_drag()
        .child(drawer_btn)
        .child(view_btn);

    // Centered title and saved state: nothing when saved, a dot when edited, words when not saved.
    // While the theme picker is open the title is the screen's, and says nothing of saving.
    let title = if s.site_theme.open {
        "Theme".to_string()
    } else if let Some(t) = crate::parts::title(s) {
        t.to_string()
    } else {
        s.title.clone()
    };
    let mut words = row().key("title-group").gap(8.0).items_end()
        .child(text(title).key("title").font(fonts::ui(400.0)).color(p.ink).max_w(lay.title_max).truncate().shrink());
    if !s.waiting_for_page && !s.site_theme.open && !s.parts.open {
        match crate::state::save_state(s) {
            crate::state::SaveState::Saved => {}
            crate::state::SaveState::Edited => {
                words = words.child(el().key("saved").role("img").label("Edited").w(EDITED_DOT).h(EDITED_DOT).radius(EDITED_DOT / 2.0)
                    .fill(p.ink3).mb(EDITED_DOT_LIFT));
            }
            crate::state::SaveState::Failed => {
                words = words.child(text("Not saved").key("saved").font(fonts::caption(400.0)).color(p.fail));
            }
        }
    }
    let center = row().key("title-center").absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
        .child(words);

    // Right controls: Open in browser (hidden when narrow, moves to View popover) and, 14 points
    // on, Linux close circle. Both tips sit inside the toolbar to their left.
    let mut right_group = row().key("toolbar-right").gap(14.0).center_y().no_window_drag();
    if lay.show_open {
        let ready = browser_url(s).is_some();
        let open_bg = if ready && s.toolbar_hover == Some(Hover::Open) { p.hover } else { p.bg.alpha(0.0) };
        let mut open_btn = row().key("toolbar-open").w(28.0).h(26.0).radius(6.0).center()
            .fill(open_bg)
            .no_window_drag()
            .preserve_focus_on_press(true)
            .child(icon(&crate::icons::EXTERNAL_LINK, crate::icons::TOOLBAR).color(if ready { p.ink } else { p.ink3 }));
        if ready {
            open_btn = open_btn
                .cursor(Cursor::Pointer)
                .on_hover_change(hover_handler(Hover::Open))
                .on_press(|s: &mut State, tx: &mut rune::Tx| {
                    open_in_browser(s, tx);
                });
        }
        let open_btn = tip::with::<State>(open_btn, "toolbar-open", Tip::new("Open in browser").key(chord(Shortcut::OpenInBrowser).label()).side(Side::Left));
        right_group = right_group.child(row().gap(8.0).center_y().child(open_btn).child(publish_button(s)));
    }
    if linux {
        right_group = right_group.child(row().gap(6.0).center_y().child(settings_gear(s)).child(close_button(s)));
    }

    let mut bar = row().key("title-row").w_full().h(TITLE).px(12.0).center_y().fill(p.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .window_drag();
    // Top and upper-side resize strips live under the toolbar's controls, above the row's drag band.
    if linux {
        let mid_w = (s.width - 2.0 * EDGE).max(0.0);
        let side_h = (TITLE - EDGE).max(0.0);
        bar = bar
            .child(el().key("resize-nw").absolute(0.0, 0.0).w(EDGE).h(EDGE).window_resize(ResizeEdge::NorthWest))
            .child(el().key("resize-n").absolute(EDGE, 0.0).w(mid_w).h(EDGE).window_resize(ResizeEdge::North))
            .child(el().key("resize-ne").absolute((s.width - EDGE).max(0.0), 0.0).w(EDGE).h(EDGE).window_resize(ResizeEdge::NorthEast))
            .child(el().key("resize-w-top").absolute(0.0, EDGE).w(EDGE).h(side_h).window_resize(ResizeEdge::West))
            .child(el().key("resize-e-top").absolute((s.width - EDGE).max(0.0), EDGE).w(EDGE).h(side_h).window_resize(ResizeEdge::East));
    }
    bar.child(center)
        .child(left_group)
        .child(el().grow(1.0))
        .child(right_group)
}

/// Side resize strips for the borderless Linux window, placed under `panes` so a divider snapped
/// to the left or right edge stays draggable.
pub fn window_side_resize_edges(s: &State) -> Vec<El> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let side_h = (s.height - TITLE - EDGE).max(0.0);
    let right_x = (s.width - EDGE).max(0.0);
    vec![
        el().key("resize-w").absolute(0.0, TITLE).w(EDGE).h(side_h).window_resize(ResizeEdge::West),
        el().key("resize-e").absolute(right_x, TITLE).w(EDGE).h(side_h).window_resize(ResizeEdge::East),
    ]
}

/// Bottom and lower-corner resize strips for the borderless Linux window, under panels/overlays.
pub fn window_bottom_resize_edges(s: &State) -> Vec<El> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let mid_w = (s.width - 2.0 * EDGE).max(0.0);
    let right_x = (s.width - EDGE).max(0.0);
    let bottom_y = (s.height - EDGE).max(0.0);
    vec![
        el().key("resize-sw").absolute(0.0, bottom_y).w(EDGE).h(EDGE).window_resize(ResizeEdge::SouthWest),
        el().key("resize-s").absolute(EDGE, bottom_y).w(mid_w).h(EDGE).window_resize(ResizeEdge::South),
        el().key("resize-se").absolute(right_x, bottom_y).w(EDGE).h(EDGE).window_resize(ResizeEdge::SouthEast),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Each View stepper shows the icon of the pane it zooms, the one the panes' row draws.
    #[test]
    fn a_steppers_icon_is_its_panes() {
        assert!(std::ptr::eq(step_icon("writing-zoom").unwrap(), view_icon("write").unwrap()));
        assert!(std::ptr::eq(step_icon("page-zoom").unwrap(), view_icon("page").unwrap()));
        assert!(!std::ptr::eq(view_icon("write").unwrap(), view_icon("page").unwrap()));
    }

    #[test]
    fn narrow_hides_open_in_browser_and_title_shrinks_smoothly_without_jump_at_760() {
        let wide = layout(1400.0, true);
        assert!(wide.show_open);
        assert_eq!(wide.title_max, TITLE_MAX);

        let above = layout(761.0, true);
        let at = layout(760.0, true);
        let below = layout(759.0, true);
        assert!(above.show_open);
        assert!(!at.show_open);
        assert!(!below.show_open);
        assert!((above.title_max - at.title_max).abs() <= 1.01, "jump at 760: {} -> {}", above.title_max, at.title_max);
        assert!((at.title_max - below.title_max).abs() <= 1.01, "jump below 760: {} -> {}", at.title_max, below.title_max);

        // Monotonic and continuous across the whole range.
        let mut prev = layout(1000.0, true).title_max;
        for w in (360..1000).rev() {
            let cur = layout(w as f32, true).title_max;
            assert!(cur <= prev && prev - cur <= 1.01, "non-smooth at {w}: {prev} -> {cur}");
            prev = cur;
        }
        assert!(prev < TITLE_MIN && prev > 0.0);
    }

    #[test]
    fn browser_url_joins_serving_root_and_page_path() {
        let mut s = State::open(PathBuf::from("/x/post.md"), String::new());
        assert_eq!(browser_url(&s), None);
        s.page_path = Some("/posts/long/".into());
        assert_eq!(browser_url(&s), None, "dimmed with no server address yet");
        s.page_url = Some("http://127.0.0.1:1415/".into());
        assert_eq!(browser_url(&s).as_deref(), Some("http://127.0.0.1:1415/posts/long/"));
        s.page_path = None;
        assert_eq!(browser_url(&s).as_deref(), Some("http://127.0.0.1:1415/"));
    }

    #[test]
    fn window_chord_matches_each_app_chord_and_leaves_page_keys_alone() {
        use rune::Mods;
        let cmd = |c: char| KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, ..Mods::default() } };
        let cmd_shift = |c: char| KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, shift: true, ..Mods::default() } };

        let cmd_alt = |c: char| KeyEvent { key: Key::Command(c), mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() } };

        for ev in [
            cmd('1'), cmd('2'), cmd('3'), cmd('-'), cmd('='), cmd('+'), cmd('0'),
            cmd_alt('-'), cmd_alt('='), cmd_alt('+'), cmd_alt('0'), cmd_shift('m'),
            cmd_shift('b'), cmd('w'),
            cmd('o'), cmd('s'), cmd('t'), cmd_shift('t'), cmd(','), cmd_shift('r'), cmd_shift('i'), cmd('n'), cmd_shift('o'),
        ] {
            assert!(window_chord(&ev), "expected window_chord for {ev:?}");
        }

        for ev in [
            cmd('c'),
            cmd('a'),
            cmd('v'),
            cmd('b'),
            cmd('r'),
            cmd_shift('1'),
            KeyEvent { key: Key::Command('1'), mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() } },
            KeyEvent { key: Key::Text("a".into()), mods: Mods::default() },
            KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() },
            KeyEvent { key: Key::Down, mods: Mods::default() },
        ] {
            assert!(!window_chord(&ev), "unexpected window_chord for {ev:?}");
        }
    }
}

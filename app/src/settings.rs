//! App Settings (a window of its own, Ctrl+,) and Site settings (full-window screen from the
//! drawer's foot), plus persistence in `$XDG_CONFIG_HOME/rubric/app.json`, the owner-only Jev key
//! file `$XDG_CONFIG_HOME/rubric/jev.key`, and byte-preserving edits to a site's `hugo.toml`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rune::{Cursor, Cx, El, Family, FileDialogOptions, Icon, Key, KeyEvent, ResizeEdge, ScrollSpec, Spring, TextEdit, TextStyle, Transition, Tx, col, el, icon, row, text, text_input};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::markdown::MarkdownMode;
use crate::state::{self, State};
use crate::theme::{Look, Palette};
use crate::{TITLE, fonts};

/// Width of the Settings window, matching pictures 103–108.
pub const WINDOW_WIDTH: f32 = 540.0;
/// A model row's height, and the model list's inner height (92-point box less its 3-point padding).
const MODEL_ROW: f32 = 28.0;
const MODEL_VIEW: f32 = 86.0;
/// Default height of the Settings window (resting state).
pub const WINDOW_HEIGHT: f32 = 604.0;
/// Expanded height when the inline Remove key confirmation box is open.
pub const WINDOW_HEIGHT_REMOVE: f32 = 716.0;

/// Title row height of the Settings window (design: 36 pt).
const SETTINGS_BAR: f32 = 36.0;

static BACK_ICON: Icon = Icon {
    name: "rubric-site-settings-back",
    view: 12.0,
    body: r#"<path d="M7.5 2.2L3.7 6l3.8 3.8" fill="none" stroke="currentColor" stroke-width="1.3"/>"#,
};

/// The five app theme choices shown in Settings (pictures 103–104).
pub const THEME_ROWS: &[(&str, &str, &str)] = &[
    ("system", "System", "Light or dark"),
    ("paper", "Paper", "Light"),
    ("ink", "Ink", "Dark"),
    ("sepia", "Sepia", ""),
    ("fjord", "Fjord", ""),
];

/// A theme choice made inside Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Named(String),
}

/// Persisted drafter preference in `app.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDrafter {
    pub harness: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// App-level settings persisted in `$XDG_CONFIG_HOME/rubric/app.json` (beside theme and zooms).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSettings {
    pub markdown: MarkdownMode,
    pub new_sites_in: PathBuf,
    pub drafter: Option<SavedDrafter>,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            markdown: MarkdownMode::Styled,
            new_sites_in: crate::sites::default_sites_dir(),
            drafter: None,
        }
    }
}

/// Reads `markdown`, `newSitesIn`, and `drafter` from `<config>/app.json`.
pub fn load_app_settings(config: &Path) -> AppSettings {
    let mut out = AppSettings::default();
    let Some(v) = std::fs::read_to_string(config.join("app.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return out;
    };
    if let Some(m) = v.get("markdown").and_then(Value::as_str).and_then(MarkdownMode::parse) {
        out.markdown = m;
    }
    if let Some(dir) = v.get("newSitesIn").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        if let Some(d) = crate::sites::typed_folder(dir) {
            out.new_sites_in = d;
        }
    }
    if let Some(d) = v.get("drafter").and_then(|v| serde_json::from_value::<SavedDrafter>(v.clone()).ok())
        && !d.harness.trim().is_empty()
    {
        out.drafter = Some(d);
    }
    out
}

fn update_app_json(config: &Path, edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> io::Result<()> {
    crate::theme::edit_app_json(config, edit)
}

pub fn save_markdown_mode(config: &Path, mode: MarkdownMode) -> io::Result<()> {
    update_app_json(config, |m| {
        m.insert("markdown".into(), Value::String(mode.as_str().into()));
    })
}

pub fn save_new_sites_in(config: &Path, dir: &Path) -> io::Result<()> {
    update_app_json(config, |m| {
        m.insert("newSitesIn".into(), Value::String(dir.display().to_string()));
    })
}

pub fn save_drafter(config: &Path, drafter: &SavedDrafter) -> io::Result<()> {
    update_app_json(config, |m| {
        if let Ok(val) = serde_json::to_value(drafter) {
            m.insert("drafter".into(), val);
        }
    })
}

// ---------------------------------------------------------------------------
// Jev key file (`$XDG_CONFIG_HOME/rubric/jev.key`, mode 0600, never reads .env)
// ---------------------------------------------------------------------------

pub fn jev_key_path(config: &Path) -> PathBuf {
    config.join("jev.key")
}

/// Reads the trimmed key from `<config>/jev.key` without ever creating the file.
pub fn read_jev_key_file(config: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(jev_key_path(config)).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Writes `key` atomically to `<config>/jev.key` with owner-only permissions (`0600` on Unix).
pub fn write_jev_key_file(config: &Path, key: &str) -> io::Result<()> {
    let clean = key.trim();
    if clean.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "key is empty"));
    }
    std::fs::create_dir_all(config)?;
    let path = jev_key_path(config);
    let tmp = config.join(format!(".jev.key.{}.tmp", std::process::id()));
    let res = (|| -> io::Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        f.write_all(clean.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        std::fs::rename(&tmp, &path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Removes `<config>/jev.key`, succeeding if it is already absent.
pub fn remove_jev_key_file(config: &Path) -> io::Result<()> {
    match std::fs::remove_file(jev_key_path(config)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Masks a Jev key to its first four and last four characters (`jev_••••••••a91f`).
pub fn mask_jev_key(key: &str) -> String {
    let chars: Vec<char> = key.trim().chars().collect();
    if chars.len() <= 8 {
        return "••••••••".into();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••••••{tail}")
}

/// Whether `TYPESAFE_API_KEY` is present in the process environment. Never reads `.env`.
pub fn env_has_jev_key() -> bool {
    std::env::var("TYPESAFE_API_KEY").ok().is_some_and(|v| !v.trim().is_empty())
}

// ---------------------------------------------------------------------------
// Site settings (`hugo.toml` `title` & `baseURL`, plus `pages/_index.md` `title`)
// ---------------------------------------------------------------------------

/// Formats `hugo.toml`'s `baseURL` for the `Address` field (without `https://` or trailing `/`).
pub fn display_address(base_url: &str) -> String {
    let s = base_url.trim();
    if s.is_empty() || s == "/" {
        return String::new();
    }
    let no_scheme = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    no_scheme.trim_end_matches('/').to_string()
}

/// Formats what the writer typed in `Address` as `baseURL` (`https://<address>/`, or `/` when empty).
pub fn format_base_url(typed: &str) -> String {
    let clean = crate::post::sanitize_single_line(typed);
    let trimmed = clean.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".into();
    }
    // A scheme in any case (`HTTPS://`, `Http://`) is dropped.
    let lower = trimmed.to_ascii_lowercase();
    let no_scheme = ["https://", "http://"]
        .iter()
        .find(|p| lower.starts_with(*p))
        .map_or(trimmed, |p| &trimmed[p.len()..]);
    let host = no_scheme.trim_end_matches('/');
    if host.is_empty() {
        "/".into()
    } else {
        format!("https://{host}/")
    }
}

/// Reads the site's `baseURL` from `<site>/hugo.toml` in display form (no `https://`, no trailing `/`).
pub fn read_site_address(site: &Path) -> String {
    let Ok(toml) = std::fs::read_to_string(site.join("hugo.toml")) else {
        return String::new();
    };
    crate::sites::read_hugo_top_string(&toml, "baseURL")
        .map(|v| display_address(&v))
        .unwrap_or_default()
}

/// Rewrites ONLY `baseURL = ...` in `<site>/hugo.toml`, preserving every other byte.
pub fn write_site_address(site: &Path, typed: &str) -> io::Result<()> {
    write_hugo_lines(site, None, Some(typed))
}

/// Rewrites `title` (to `name`) and `baseURL` (from the typed `address`) in `<site>/hugo.toml`:
/// read once, both lines changed in one string, written once, and not at all when neither
/// differs or the file cannot be edited safely.
pub fn write_hugo_lines(site: &Path, name: Option<&str>, address: Option<&str>) -> io::Result<()> {
    let old = crate::sites::read_hugo(site)?;
    let mut new = old.clone();
    if let Some(name) = name {
        new = crate::sites::rewrite_hugo_top_string(&new, "title", name)?;
    }
    if let Some(typed) = address {
        new = crate::sites::rewrite_hugo_top_string(&new, "baseURL", &format_base_url(typed))?;
    }
    if new != old {
        crate::markdown::save(&site.join("hugo.toml"), &new)?;
    }
    Ok(())
}

/// State for the full-window Site settings screen (pictures 109–110) inside the main window.
#[derive(Clone, Debug)]
pub struct SiteSettings {
    pub open: bool,
    pub name_edit: TextEdit,
    pub address_edit: TextEdit,
    pub last_name: String,
    pub last_address: String,
    pub back_hover: bool,
    pub error: Option<String>,
}

impl Default for SiteSettings {
    fn default() -> Self {
        SiteSettings {
            open: false,
            name_edit: TextEdit::new(""),
            address_edit: TextEdit::new(""),
            last_name: String::new(),
            last_address: String::new(),
            back_hover: false,
            error: None,
        }
    }
}

/// Opens the Site settings screen from the drawer's foot, parking the native web view off-window.
pub fn open_site_settings(s: &mut State, tx: &mut Tx) {
    let Some(site) = s.current_site.clone() else { return };
    tx.color_motion(Spring::NONE);
    crate::look::close_panels(s);
    crate::drawer::close_no_focus(s, tx);
    s.view_slide.set(None);
    let name = crate::sites::read_site_name(&site);
    let addr = read_site_address(&site);
    let mut name_edit = TextEdit::new(name.clone());
    let nlen = name_edit.text.len();
    name_edit.set_caret(nlen);
    let mut address_edit = TextEdit::new(addr.clone());
    let alen = address_edit.text.len();
    address_edit.set_caret(alen);
    s.site_settings = SiteSettings {
        open: true,
        name_edit,
        address_edit,
        last_name: name,
        last_address: addr,
        back_hover: false,
        error: None,
    };
    state::park_page_now(s, tx.scale());
    tx.instant();
    tx.focus("site-settings-name", false);
}

/// The Name and Address as typed, cleaned the way they are saved.
fn typed(s: &State) -> (String, String) {
    let name = crate::post::sanitize_single_line(&s.site_settings.name_edit.text).trim().to_string();
    let addr = crate::post::sanitize_single_line(&s.site_settings.address_edit.text).trim().to_string();
    (name, addr)
}

/// Whether Name or Address differ from what is on disk. Save and Cancel show only then.
pub fn site_settings_changed(s: &State) -> bool {
    let (name, addr) = typed(s);
    (!name.is_empty() && name != s.site_settings.last_name) || addr != s.site_settings.last_address
}

/// Puts Name and Address back to what is on disk.
pub fn cancel_site_settings(s: &mut State) {
    let mut name_edit = TextEdit::new(s.site_settings.last_name.clone());
    let n = name_edit.text.len();
    name_edit.set_caret(n);
    let mut address_edit = TextEdit::new(s.site_settings.last_address.clone());
    let a = address_edit.text.len();
    address_edit.set_caret(a);
    name_edit.focused = s.site_settings.name_edit.focused;
    address_edit.focused = s.site_settings.address_edit.focused;
    s.site_settings.name_edit = name_edit;
    s.site_settings.address_edit = address_edit;
    s.site_settings.error = None;
}

/// Writes Name and Address to disk, only from Save (the button, Return or Ctrl+S). Never per
/// key: each write of hugo.toml makes Hugo reload its whole config, and Hugo 0.169 stops
/// rebuilding for good when writes keep arriving during a reload (docs/app-slice-findings.md).
///
/// hugo.toml is checked first, so a file that cannot be edited safely stops it before anything
/// is written. With the home page open, its writing is saved first (a failed save or a change on
/// disk stops it), then the name is set in memory and the whole text saved: the open document's
/// file is never rewritten from disk.
pub fn save_site_settings(s: &mut State) {
    let Some(site) = s.current_site.clone() else { return };
    let (name, addr) = typed(s);
    let name_changed = !name.is_empty() && name != s.site_settings.last_name;
    let addr_changed = addr != s.site_settings.last_address;
    if !name_changed && !addr_changed {
        return;
    }
    let fail = |s: &mut State, why: String| s.site_settings.error = Some(why);
    let new_toml = crate::sites::read_hugo(&site).and_then(|old| {
        let mut t = old.clone();
        if name_changed {
            t = crate::sites::rewrite_hugo_top_string(&t, "title", &name)?;
        }
        if addr_changed {
            t = crate::sites::rewrite_hugo_top_string(&t, "baseURL", &format_base_url(&addr))?;
        }
        Ok((old, t))
    });
    let (old_toml, new_toml) = match new_toml {
        Ok(v) => v,
        Err(e) => return fail(s, toml_error_sentence(&e)),
    };

    if name_changed {
        let index = site.join("pages/_index.md");
        let home_open = !s.waiting_for_page
            && (s.path == index || std::fs::canonicalize(&s.path).ok() == std::fs::canonicalize(&index).ok());
        if home_open {
            if (!state::clean(s) || s.save_error.is_some() || s.disk_conflict) && !state::save(s) {
                return fail(s, "The home page's writing could not be saved first.".into());
            }
            let Some(fm) = s.post.front_matter_mut() else {
                return fail(s, "The home page's front matter cannot be edited here.".into());
            };
            fm.set_title(&name);
            s.title_edit = TextEdit::new(name.clone());
            let end = s.title_edit.text.len();
            s.title_edit.set_caret(end);
            s.title = state::display_title(s);
            s.version += 1;
            if !state::save(s) || s.disk_conflict {
                return fail(s, "The home page could not be saved.".into());
            }
            state::notify_full_text(s);
        } else if let Err(e) = crate::sites::rename_home_on_disk(&site, &name) {
            return fail(s, state::save_error_sentence(&e));
        }
    }
    if new_toml != old_toml
        && let Err(e) = crate::markdown::save(&site.join("hugo.toml"), &new_toml)
    {
        return fail(s, state::save_error_sentence(&e));
    }

    s.site_settings.error = None;
    if addr_changed {
        s.site_settings.last_address = addr;
    }
    if name_changed {
        s.site_settings.last_name = name.clone();
        if let Some(sp) = &mut s.site_pages {
            sp.site = name.clone();
        }
        let cfg = s.sites.config_dir.clone();
        if s.sites.list.is_empty() {
            s.sites.list = crate::sites::load_list(cfg.as_deref());
        }
        crate::sites::upsert_site(&mut s.sites.list, site.clone(), name, crate::sites::now_secs());
        let _ = crate::sites::save_list(cfg.as_deref(), &s.sites.list);
    }
}

/// The one sentence under `Site settings not saved` for a hugo.toml that was not read or refused.
fn toml_error_sentence(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::InvalidData {
        e.to_string()
    } else {
        "hugo.toml could not be read.".into()
    }
}

/// Closes the Site settings screen and returns to the open post and live page. Unsaved edits
/// are dropped.
pub fn close_site_settings(s: &mut State, tx: &mut Tx) {
    if !s.site_settings.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    s.site_settings.open = false;
    s.site_settings.back_hover = false;
    tx.instant();
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// Key handler for the Site settings screen (and its text fields).
pub fn site_settings_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.site_settings.open {
        return false;
    }
    if let Some(sc) = crate::toolbar::shortcut(ev) {
        use crate::toolbar::Shortcut;
        return match sc {
            Shortcut::CloseWindow => {
                tx.close_window();
                true
            }
            Shortcut::Settings => {
                state::open_settings(s);
                true
            }
            Shortcut::Sites => {
                s.site_settings.open = false;
                crate::sites::open(s, tx);
                true
            }
            Shortcut::Save => {
                save_site_settings(s);
                true
            }
            Shortcut::Themes => {
                // Quick themes panel stays inside the editor; ignore on Site settings.
                true
            }
            _ => true,
        };
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        match ev.key {
            // Esc drops unsaved edits first, then leaves.
            Key::Escape => {
                if site_settings_changed(s) {
                    tx.color_motion(Spring::NONE);
                    cancel_site_settings(s);
                } else {
                    close_site_settings(s, tx);
                }
                return true;
            }
            Key::Tab => {
                if s.site_settings.name_edit.focused {
                    tx.focus("site-settings-address", false);
                } else {
                    tx.focus("site-settings-name", false);
                }
                return true;
            }
            Key::Enter => {
                tx.color_motion(Spring::NONE);
                save_site_settings(s);
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Full-window Site settings view (pictures 109–110): top bar with back to the open post,
/// centered 540-point column with `Name` and `Address` rows (no `Publishes to`).
pub fn site_settings_view(s: &State) -> (El, Vec<El>) {
    let p = s.look.palette;
    let linux = cfg!(target_os = "linux");

    let back_label = if s.title.is_empty() { "Back".to_string() } else { s.title.clone() };
    let back_btn = row().key("site-settings-back").h(26.0).pl(8.0).pr(6.0).gap(8.0).center_y().radius(6.0)
        .fill(if s.site_settings.back_hover { p.hover } else { p.bg.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .no_window_drag()
        .preserve_focus_on_press(true)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.site_settings.back_hover = on;
        })
        .on_press_tx(|s: &mut State, tx| close_site_settings(s, tx))
        .child(icon(&BACK_ICON, 12.0).color(p.ink2))
        .child(text(back_label).font(fonts::ui(400.0)).color(p.ink).max_w(260.0).truncate().shrink())
        .child(
            row().px(5.0).py(2.0).radius(4.0).border(1.0, p.line)
                .child(text("Esc").font(fonts::key()).color(p.ink2)),
        );

    let center = row().key("site-settings-title").absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
        .child(text("Site settings").font(fonts::ui(500.0)).color(p.ink));

    let mut right_group = row().gap(14.0).center_y().no_window_drag();
    if linux {
        let close_bg = if s.toolbar_hover == Some(crate::toolbar::Hover::Close) { p.line } else { p.hover };
        right_group = right_group.child(
            row().key("toolbar-close").w(24.0).h(24.0).radius(12.0).center()
                .fill(close_bg)
                .cursor(Cursor::Pointer)
                .no_window_drag()
                .preserve_focus_on_press(true)
                .on_hover_change(|s: &mut State, on, tx| {
                    tx.color_motion(Spring::NONE);
                    s.toolbar_hover = if on { Some(crate::toolbar::Hover::Close) } else { None };
                })
                .on_press_tx(|_: &mut State, tx| tx.close_window())
                .child(icon(&crate::toolbar::CLOSE_ICON, 10.0).color(p.ink)),
        );
    }

    let mut bar = row().key("site-settings-bar").w_full().h(TITLE).px(12.0).center_y().fill(p.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .window_drag();
    if linux {
        let mid_w = (s.width - 2.0 * crate::toolbar::EDGE).max(0.0);
        let side_h = (TITLE - crate::toolbar::EDGE).max(0.0);
        bar = bar
            .child(el().key("resize-nw").absolute(0.0, 0.0).w(crate::toolbar::EDGE).h(crate::toolbar::EDGE).window_resize(ResizeEdge::NorthWest))
            .child(el().key("resize-n").absolute(crate::toolbar::EDGE, 0.0).w(mid_w).h(crate::toolbar::EDGE).window_resize(ResizeEdge::North))
            .child(el().key("resize-ne").absolute((s.width - crate::toolbar::EDGE).max(0.0), 0.0).w(crate::toolbar::EDGE).h(crate::toolbar::EDGE).window_resize(ResizeEdge::NorthEast))
            .child(el().key("resize-w-top").absolute(0.0, crate::toolbar::EDGE).w(crate::toolbar::EDGE).h(side_h).window_resize(ResizeEdge::West))
            .child(el().key("resize-e-top").absolute((s.width - crate::toolbar::EDGE).max(0.0), crate::toolbar::EDGE).w(crate::toolbar::EDGE).h(side_h).window_resize(ResizeEdge::East));
    }
    let bar = bar
        .child(center)
        .child(back_btn)
        .child(el().grow(1.0))
        .child(right_group);

    let name_input = text_input(&s.site_settings.name_edit, fonts::ui(400.0))
        .key("site-settings-name")
        .label("Name")
        .single_line()
        .w_full()
        .color(p.ink)
        .caret(p.accent, p.accent.alpha(0.25))
        .placeholder("Site name", p.ink3)
        .on_edit(|s: &mut State| &mut s.site_settings.name_edit)
        .on_submit(|s: &mut State, tx| {
            tx.color_motion(Spring::NONE);
            save_site_settings(s);
        })
        .on_input_key(site_settings_key);
    let name_box = row().grow(1.0).h(30.0).px(9.0).center_y().radius(6.0).fill(p.pane)
        .border(if s.site_settings.name_edit.focused { 2.0 } else { 1.0 }, if s.site_settings.name_edit.focused { p.accent } else { p.line })
        .on_press_tx(|_: &mut State, tx| tx.focus("site-settings-name", false))
        .child(name_input);

    let mono_13 = TextStyle { family: Family::Mono, ..TextStyle::new(13.0, 400.0) };
    let addr_input = text_input(&s.site_settings.address_edit, mono_13)
        .key("site-settings-address")
        .label("Address")
        .single_line()
        .w_full()
        .color(p.ink)
        .caret(p.accent, p.accent.alpha(0.25))
        .placeholder("example.blog", p.ink3)
        .on_edit(|s: &mut State| &mut s.site_settings.address_edit)
        .on_submit(|s: &mut State, tx| {
            tx.color_motion(Spring::NONE);
            save_site_settings(s);
        })
        .on_input_key(site_settings_key);
    let addr_box = row().grow(1.0).h(30.0).px(9.0).center_y().radius(6.0).fill(p.pane)
        .border(if s.site_settings.address_edit.focused { 2.0 } else { 1.0 }, if s.site_settings.address_edit.focused { p.accent } else { p.line })
        .on_press_tx(|_: &mut State, tx| tx.focus("site-settings-address", false))
        .child(addr_input);

    let mut form = col().w_full().max_w(540.0).pt(56.0).px(24.0)
        .child(el().w_full().h(1.0).fill(p.line))
        .child(
            row().w_full().py(8.0).center_y()
                .child(text("Name").font(fonts::caption(400.0)).color(p.ink2).w(120.0))
                .child(name_box),
        )
        .child(el().w_full().h(1.0).fill(p.line))
        .child(
            row().w_full().py(8.0).center_y()
                .child(text("Address").font(fonts::caption(400.0)).color(p.ink2).w(120.0))
                .child(addr_box),
        )
        .child(el().w_full().h(1.0).fill(p.line));
    if site_settings_changed(s) {
        let cancel_btn = row().key("site-settings-cancel").h(28.0).px(10.0).center_y().radius(6.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press_tx(|s: &mut State, tx| {
                tx.color_motion(Spring::NONE);
                cancel_site_settings(s);
            })
            .child(text("Cancel").font(fonts::caption(400.0)).color(p.ink));
        let save_btn = row().key("site-settings-save").h(28.0).px(12.0).center_y().radius(6.0)
            .fill(p.accent)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press_tx(|s: &mut State, tx| {
                tx.color_motion(Spring::NONE);
                save_site_settings(s);
            })
            .child(text("Save").font(fonts::caption(500.0)).color(p.on));
        form = form.child(row().w_full().pt(12.0).gap(6.0).justify_end().child(cancel_btn).child(save_btn));
    }
    if let Some(err) = &s.site_settings.error {
        form = form.child(
            row().key("site-settings-error").w_full().pt(10.0).gap(8.0)
                .child(text("Site settings not saved").font(fonts::caption(600.0)).color(p.fail))
                .child(text(err.clone()).font(fonts::caption(400.0)).color(p.ink2).shrink().truncate()),
        );
    }

    let body = col().key("site-settings-body").w_full().grow(1.0).min_h(0.0).fill(p.pane).items_center()
        .child(form);

    let mut window = col().key("site-settings-window").w_full().h_full().fill(p.bg)
        .transition(Transition::none())
        .on_layout(|s: &mut State, rect| {
            s.width = rect[2];
            s.height = rect[3];
        });
    for edge in crate::toolbar::window_side_resize_edges(s) {
        window = window.child(edge);
    }
    window = window.child(bar).child(body);
    for edge in crate::toolbar::window_bottom_resize_edges(s) {
        window = window.child(edge);
    }
    (window, Vec::new())
}

// ---------------------------------------------------------------------------
// App Settings secondary window (pictures 103–108, Ctrl+,)
// ---------------------------------------------------------------------------

/// Snapshot pushed from the main window into the Settings window whenever Settings opens or
/// server drafter responses arrive.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub look: Look,
    pub markdown: MarkdownMode,
    pub new_sites_in: PathBuf,
    pub config_dir: Option<PathBuf>,
    pub has_server: bool,
    pub tools: Vec<(String, bool)>,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub models: Vec<String>,
    pub efforts: Vec<String>,
    pub drafter_error: Option<String>,
    /// Where the server's Jev key comes from, when it answered (`environment`, `file`, `none`).
    pub key_source: Option<String>,
}

/// Independent state owned by the Settings secondary window.
pub struct SettingsState {
    pub look: Look,
    pub system_dark: bool,
    pub markdown: MarkdownMode,
    pub config_dir: Option<PathBuf>,
    /// Whether `TYPESAFE_API_KEY` is set in the environment (never reads `.env`).
    pub env_key: bool,
    /// Key read from `<config>/jev.key`, if present.
    pub key_file: Option<String>,
    /// Where the server's Jev key comes from; `None` until it answers (or with no server).
    pub key_source: Option<String>,
    /// Asks the main window to ask the server again where its key comes from.
    pub on_key_changed: Option<Box<dyn Fn()>>,
    pub key_revealed: bool,
    pub key_editing: bool,
    pub key_edit: TextEdit,
    pub key_removing: bool,
    pub new_sites_in: PathBuf,
    pub folder_editing: bool,
    pub folder_edit: TextEdit,
    /// Why the typed folder was refused (not absolute), shown under the field.
    pub folder_error: Option<String>,
    pub has_server: bool,
    /// `(harness_name, installed)` from `rubric/harnesses`.
    pub tools: Vec<(String, bool)>,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub models: Vec<String>,
    pub efforts: Vec<String>,
    pub drafter_error: Option<String>,
    pub close_hover: bool,
    pub theme_hover: Option<usize>,
    pub model_hover: Option<usize>,
    /// Callbacks wired to the main window's `AppHandle` (or recording closures in headless tests).
    pub on_theme: Option<Box<dyn Fn(ThemeChoice)>>,
    pub on_markdown: Option<Box<dyn Fn(MarkdownMode)>>,
    pub on_drafter_query: Option<Box<dyn Fn(String, Option<String>, bool)>>,
    pub on_set_drafter: Option<Box<dyn Fn(String, Option<String>, Option<String>)>>,
    pub on_new_sites_in: Option<Box<dyn Fn(PathBuf)>>,
}

impl Default for SettingsState {
    fn default() -> Self {
        let config_dir = crate::theme::config_dir();
        let look = Look::load(config_dir.clone(), None, crate::theme::Mode::from_env());
        let app_cfg = config_dir.as_deref().map(load_app_settings).unwrap_or_default();
        let key_file = config_dir.as_deref().and_then(read_jev_key_file);
        SettingsState {
            look,
            system_dark: false,
            markdown: app_cfg.markdown,
            config_dir,
            env_key: env_has_jev_key(),
            key_file,
            key_source: None,
            on_key_changed: None,
            key_revealed: false,
            key_editing: false,
            key_edit: TextEdit::new(""),
            key_removing: false,
            new_sites_in: app_cfg.new_sites_in,
            folder_editing: false,
            folder_edit: TextEdit::new(""),
            folder_error: None,
            has_server: false,
            tools: vec![("claude".into(), true), ("opencode".into(), true)],
            harness: app_cfg.drafter.as_ref().map(|d| d.harness.clone()).unwrap_or_else(|| "claude".into()),
            model: app_cfg.drafter.as_ref().and_then(|d| d.model.clone()),
            effort: app_cfg.drafter.as_ref().and_then(|d| d.effort.clone()),
            models: Vec::new(),
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            drafter_error: None,
            close_hover: false,
            theme_hover: None,
            model_hover: None,
            on_theme: None,
            on_markdown: None,
            on_drafter_query: None,
            on_set_drafter: None,
            on_new_sites_in: None,
        }
    }
}

impl SettingsState {
    /// Creates an isolated `SettingsState` backed by `config_dir` (for tests).
    pub fn for_config(config_dir: Option<PathBuf>, env_key: bool) -> Self {
        let look = Look::load(config_dir.clone(), None, None);
        let app_cfg = config_dir.as_deref().map(load_app_settings).unwrap_or_default();
        let key_file = config_dir.as_deref().and_then(read_jev_key_file);
        SettingsState {
            look,
            system_dark: false,
            markdown: app_cfg.markdown,
            config_dir,
            env_key,
            key_file,
            key_source: None,
            on_key_changed: None,
            key_revealed: false,
            key_editing: false,
            key_edit: TextEdit::new(""),
            key_removing: false,
            new_sites_in: app_cfg.new_sites_in,
            folder_editing: false,
            folder_edit: TextEdit::new(""),
            folder_error: None,
            has_server: true,
            tools: vec![("claude".into(), true), ("opencode".into(), true)],
            harness: app_cfg.drafter.as_ref().map(|d| d.harness.clone()).unwrap_or_else(|| "claude".into()),
            model: app_cfg.drafter.as_ref().and_then(|d| d.model.clone()),
            effort: app_cfg.drafter.as_ref().and_then(|d| d.effort.clone()),
            models: Vec::new(),
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            drafter_error: None,
            close_hover: false,
            theme_hover: None,
            model_hover: None,
            on_theme: None,
            on_markdown: None,
            on_drafter_query: None,
            on_set_drafter: None,
            on_new_sites_in: None,
        }
    }

    /// Applies a snapshot pushed from the main window and refreshes the Jev key file from disk.
    pub fn apply_snapshot(&mut self, snap: Snapshot, tx: &mut Tx) {
        let moved = snap.model != self.model || snap.models != self.models;
        self.look = snap.look;
        self.markdown = snap.markdown;
        self.new_sites_in = snap.new_sites_in;
        self.config_dir = snap.config_dir;
        self.has_server = snap.has_server;
        if !snap.tools.is_empty() {
            self.tools = snap.tools;
        }
        if !snap.harness.is_empty() {
            self.harness = snap.harness;
        }
        self.model = snap.model;
        self.effort = snap.effort;
        self.models = snap.models;
        if !snap.efforts.is_empty() {
            self.efforts = snap.efforts;
        }
        self.drafter_error = snap.drafter_error;
        self.key_file = self.config_dir.as_deref().and_then(read_jev_key_file);
        self.key_source = snap.key_source;
        self.key_revealed = false;
        if moved {
            self.reveal_model(tx);
        }
    }

    /// Scrolls the model list so the chosen model's row sits in the middle of its 86-point
    /// viewport (or the list's top when none is chosen), so a choice far down a long list shows.
    pub fn reveal_model(&self, tx: &mut Tx) {
        let at = self.model.as_ref().and_then(|m| self.models.iter().position(|x| x == m));
        let y = at.map_or(0.0, |i| (i as f32 * MODEL_ROW - (MODEL_VIEW - MODEL_ROW) / 2.0).max(0.0));
        tx.scroll_to_y("settings-models-scroll", y);
    }

    /// Resets transient inline states when the Settings window closes.
    pub fn on_closed(&mut self) {
        self.key_revealed = false;
        self.key_editing = false;
        self.key_removing = false;
        self.folder_editing = false;
        self.close_hover = false;
        self.theme_hover = None;
        self.model_hover = None;
    }
}

/// Selects an app theme row (`"system"`, `"paper"`, `"ink"`, `"sepia"`, `"fjord"`), saves to
/// `app.json`, and notifies the main window.
pub fn pick_theme(s: &mut SettingsState, id: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let choice = if id == "system" {
        s.look.set_system(s.system_dark);
        ThemeChoice::System
    } else if s.look.set_named(id) {
        ThemeChoice::Named(id.to_string())
    } else {
        return;
    };
    if let Err(e) = s.look.keep() {
        eprintln!("theme not kept: {e}");
    }
    if let Some(cb) = &s.on_theme {
        cb(choice);
    }
}

/// Switches Markdown mode (`Styled` or `Plain`), saves to `app.json`, and notifies the main window.
pub fn pick_markdown(s: &mut SettingsState, mode: MarkdownMode, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.markdown == mode {
        return;
    }
    s.markdown = mode;
    if let Some(cfg) = &s.config_dir {
        if let Err(e) = save_markdown_mode(cfg, mode) {
            eprintln!("markdown mode not kept: {e}");
        }
    }
    if let Some(cb) = &s.on_markdown {
        cb(mode);
    }
}

/// Selects a drafting tool (`"claude"` or `"opencode"`), queries the server for its model list,
/// and applies it once the models arrive.
pub fn pick_tool(s: &mut SettingsState, harness: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !s.has_server || s.harness == harness {
        return;
    }
    if !s.tools.iter().any(|(n, ok)| n == harness && *ok) {
        return;
    }
    s.harness = harness.to_string();
    s.model = None;
    s.drafter_error = None;
    if let Some(cb) = &s.on_drafter_query {
        cb(harness.to_string(), None, true);
    }
}

/// Selects a model for the active drafting tool, persists to `app.json`, and sends `rubric/setDrafter`.
pub fn pick_model(s: &mut SettingsState, model: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !s.has_server || s.model.as_deref() == Some(model) {
        return;
    }
    s.model = Some(model.to_string());
    if let Some(cfg) = &s.config_dir {
        let _ = save_drafter(cfg, &SavedDrafter {
            harness: s.harness.clone(),
            model: s.model.clone(),
            effort: s.effort.clone(),
        });
    }
    if let Some(cb) = &s.on_set_drafter {
        cb(s.harness.clone(), s.model.clone(), s.effort.clone());
    }
    if let Some(cb) = &s.on_drafter_query {
        cb(s.harness.clone(), s.model.clone(), false);
    }
}

/// Selects an effort level, persists to `app.json`, and sends `rubric/setDrafter`.
pub fn pick_effort(s: &mut SettingsState, effort: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !s.has_server || s.effort.as_deref() == Some(effort) {
        return;
    }
    s.effort = Some(effort.to_string());
    if let Some(cfg) = &s.config_dir {
        let _ = save_drafter(cfg, &SavedDrafter {
            harness: s.harness.clone(),
            model: s.model.clone(),
            effort: s.effort.clone(),
        });
    }
    if let Some(cb) = &s.on_set_drafter {
        cb(s.harness.clone(), s.model.clone(), s.effort.clone());
    }
}

/// Toggles showing/hiding the Jev key from `<config>/jev.key` (never creates a file).
pub fn toggle_show_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.key_file.is_some() {
        s.key_revealed = !s.key_revealed;
    }
}

/// Opens the inline Jev key input field (picture 106).
pub fn start_change_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.key_removing = false;
    s.key_revealed = false;
    s.key_editing = true;
    s.key_edit = TextEdit::new("");
    tx.resize_window((WINDOW_WIDTH, WINDOW_HEIGHT));
    tx.focus("settings-jev-input", false);
}

/// Cancels editing the Jev key without modifying `jev.key`.
pub fn cancel_change_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.key_editing = false;
    s.key_edit = TextEdit::new("");
    tx.blur();
}

/// Saves the typed Jev key to `<config>/jev.key` at mode 0600.
pub fn commit_change_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let val = crate::post::sanitize_single_line(&s.key_edit.text).trim().to_string();
    if val.is_empty() {
        return;
    }
    if let Some(cfg) = &s.config_dir {
        if let Err(e) = write_jev_key_file(cfg, &val) {
            eprintln!("jev key not saved: {e}");
            return;
        }
    }
    s.key_file = Some(val);
    s.key_revealed = false;
    s.key_editing = false;
    s.key_edit = TextEdit::new("");
    tx.blur();
    if let Some(cb) = &s.on_key_changed {
        cb();
    }
}

/// Whether the key in use is set outside the app: the server says so, or, with no answer, the
/// app's own environment has one. Then the file's key is not the one in use.
pub fn key_outside(s: &SettingsState) -> bool {
    match s.key_source.as_deref() {
        Some(src) => src == "environment",
        None => s.env_key,
    }
}

/// Opens the inline Remove key confirmation box (pictures 107–108, Keep first).
pub fn start_remove_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.key_file.is_none() {
        return;
    }
    s.key_editing = false;
    s.key_removing = true;
    tx.resize_window((WINDOW_WIDTH, WINDOW_HEIGHT_REMOVE));
}

/// Dismisses Remove key confirmation (`Keep`), leaving `jev.key` untouched.
pub fn keep_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.key_removing = false;
    tx.resize_window((WINDOW_WIDTH, WINDOW_HEIGHT));
}

/// Deletes `<config>/jev.key` (`Remove key`).
pub fn confirm_remove_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if let Some(cfg) = &s.config_dir {
        if let Err(e) = remove_jev_key_file(cfg) {
            eprintln!("jev key not removed: {e}");
        }
    }
    s.key_file = None;
    s.key_revealed = false;
    s.key_removing = false;
    tx.resize_window((WINDOW_WIDTH, WINDOW_HEIGHT));
    if let Some(cb) = &s.on_key_changed {
        cb();
    }
}

/// Opens the native folder chooser for `New sites in`, falling back to an inline path field when
/// no XDG portal answers.
pub fn choose_new_sites_in(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let directory = if s.new_sites_in.is_dir() {
        Some(s.new_sites_in.clone())
    } else {
        s.new_sites_in.parent().filter(|p| p.is_dir()).map(Path::to_path_buf)
    };
    let opts = FileDialogOptions {
        title: "New sites in".into(),
        directory,
        ..Default::default()
    };
    tx.open_folder(opts, |s: &mut SettingsState, res, tx| match res {
        Ok(Some(folder)) => apply_new_sites_in(s, folder, tx),
        Ok(None) => {}
        Err(_) => {
            s.folder_editing = true;
            s.folder_error = None;
            let mut edit = TextEdit::new(crate::sites::shorten_home(&s.new_sites_in));
            let len = edit.text.len();
            edit.set_caret(len);
            s.folder_edit = edit;
            tx.focus("settings-folder-input", false);
        }
    });
}

/// Commits the inline fallback folder path for `New sites in`.
pub fn commit_folder_edit(s: &mut SettingsState, tx: &mut Tx) {
    let raw = crate::post::sanitize_single_line(&s.folder_edit.text);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        s.folder_editing = false;
        tx.blur();
        return;
    }
    let Some(dir) = crate::sites::typed_folder(trimmed) else {
        // Refused in the field: the text stays for the writer to finish.
        s.folder_error = Some(crate::sites::NOT_ABSOLUTE.into());
        return;
    };
    s.folder_error = None;
    apply_new_sites_in(s, dir, tx);
}

/// Applies `dir` as `New sites in`, persists to `app.json`, and notifies the main window.
pub fn apply_new_sites_in(s: &mut SettingsState, dir: PathBuf, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.new_sites_in = dir.clone();
    s.folder_editing = false;
    s.folder_edit = TextEdit::new("");
    if let Some(cfg) = &s.config_dir {
        if let Err(e) = save_new_sites_in(cfg, &dir) {
            eprintln!("newSitesIn not kept: {e}");
        }
    }
    if let Some(cb) = &s.on_new_sites_in {
        cb(dir);
    }
    tx.blur();
}

/// Keyboard handler for the Settings window.
pub fn key(s: &mut SettingsState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.cmd && !ev.mods.shift && !ev.mods.alt && matches!(ev.key, Key::Command('w') | Key::Command(',')) {
        s.on_closed();
        tx.close_window();
        return true;
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        match ev.key {
            Key::Escape => {
                if s.key_editing {
                    cancel_change_key(s, tx);
                } else if s.folder_editing {
                    s.folder_editing = false;
                    tx.blur();
                } else if s.key_removing {
                    keep_key(s, tx);
                } else {
                    s.on_closed();
                    tx.close_window();
                }
                return true;
            }
            Key::Enter if s.key_removing && !s.key_editing && !s.folder_editing => {
                // Keep is the default focused button in Remove key confirmation.
                keep_key(s, tx);
                return true;
            }
            _ => {}
        }
    }
    false
}

fn tool_label(name: &str) -> String {
    match name {
        "claude" => "Claude Code".into(),
        "opencode" => "OpenCode".into(),
        other => crate::draft::readable(other),
    }
}

fn effort_label(e: &str) -> String {
    crate::draft::readable(e)
}

/// View for the Settings secondary window (pictures 103–108).
pub fn view(s: &SettingsState, cx: &mut Cx<SettingsState>) -> El {
    let sys_dark = cx.system_dark();
    let p = s.look.palette;
    let kit = crate::kit(&p);
    let linux = cfg!(target_os = "linux");
    let mono_125 = TextStyle { family: Family::Mono, ..TextStyle::new(12.5, 400.0) };

    // Top bar: centered "Settings" + circular close button on Linux (picture 105).
    let mut bar = row().key("settings-bar").w_full().h(SETTINGS_BAR).px(12.0).center_y().fill(p.pop)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .window_drag()
        .child(
            row().absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
                .child(text("Settings").font(fonts::ui(500.0)).color(p.ink)),
        );
    if linux {
        let close_bg = if s.close_hover { p.line } else { p.hover };
        bar = bar
            .child(el().grow(1.0))
            .child(
                row().key("settings-close").w(22.0).h(22.0).radius(11.0).center()
                    .fill(close_bg)
                    .cursor(Cursor::Pointer)
                    .no_window_drag()
                    .on_hover_change(|s: &mut SettingsState, on, tx| {
                        tx.color_motion(Spring::NONE);
                        s.close_hover = on;
                    })
                    .on_press_tx(|s: &mut SettingsState, tx| {
                        s.on_closed();
                        tx.close_window();
                    })
                    .child(icon(&crate::toolbar::CLOSE_ICON, 9.0).color(p.ink)),
            );
    }

    // 1. App theme list (System, Paper, Ink, Sepia, Fjord).
    let mut theme_list = col().w_full().radius(7.0).border(1.0, p.line).padding(3.0).fill(p.pop);
    for (idx, &(id, label, note)) in THEME_ROWS.iter().enumerate() {
        let selected = if id == "system" {
            s.look.follow_system
        } else {
            !s.look.follow_system && s.look.name == id
        };
        let hovered = s.theme_hover == Some(idx);
        let bg = if selected {
            p.hover
        } else if hovered {
            p.hover.alpha(0.55)
        } else {
            p.pop.alpha(0.0)
        };
        let mut r = row().key(format!("settings-theme-{id}")).w_full().h(28.0).px(10.0).center_y().radius(5.0)
            .fill(bg)
            .cursor(Cursor::Pointer)
            .on_hover_change(move |s: &mut SettingsState, on, tx| {
                tx.color_motion(Spring::NONE);
                if on {
                    s.theme_hover = Some(idx);
                } else if s.theme_hover == Some(idx) {
                    s.theme_hover = None;
                }
            })
            .on_press_tx(move |s: &mut SettingsState, tx| pick_theme(s, id, tx))
            .child(text(label).font(fonts::ui(400.0)).color(p.ink))
            .child(el().grow(1.0));
        if !note.is_empty() {
            r = r.child(text(note).font(fonts::caption(400.0)).color(p.ink2));
        }
        theme_list = theme_list.child(r);
    }
    let theme_row = row().w_full().gap(16.0).items_start()
        .child(row().w(96.0).pt(8.0).child(text("App theme").font(fonts::caption(400.0)).color(p.ink2)))
        .child(col().grow(1.0).min_w(0.0).child(theme_list));

    // 2. Markdown (Styled / Plain).
    let md_seg = seg_control(&p, &[
        ("settings-md-styled", "Styled", s.markdown == MarkdownMode::Styled, true),
        ("settings-md-plain", "Plain", s.markdown == MarkdownMode::Plain, true),
    ], |s, idx, tx| {
        pick_markdown(s, if idx == 0 { MarkdownMode::Styled } else { MarkdownMode::Plain }, tx);
    });
    let md_row = row().w_full().gap(16.0).center_y()
        .child(text("Markdown").font(fonts::caption(400.0)).color(p.ink2).w(96.0))
        .child(md_seg);

    // 3. Drafting tool (Claude Code / OpenCode).
    let tool_choices: Vec<(String, String, bool, bool)> = s.tools.iter().map(|(name, ok)| {
        (format!("settings-tool-{name}"), tool_label(name), s.harness == *name, s.has_server && *ok)
    }).collect();
    let tool_names: Vec<String> = s.tools.iter().map(|(n, _)| n.clone()).collect();
    let mut tool_seg = row().grow(1.0).h(28.0).padding(2.0).gap(2.0).radius(6.0).fill(p.hover);
    for (idx, (key, label, active, enabled)) in tool_choices.into_iter().enumerate() {
        let name = tool_names[idx].clone();
        let mut cell = row().key(key).grow(1.0).h_full().justify_center().center_y().radius(4.0)
            .fill(if active { p.pop } else { p.pop.alpha(0.0) })
            .border(1.0, if active { p.line } else { p.line.alpha(0.0) })
            .child(text(label).font(fonts::ui(if active { 500.0 } else { 400.0 }))
                .color(if !enabled { p.ink3 } else if active { p.ink } else { p.ink2 }));
        if enabled {
            cell = cell.cursor(Cursor::Pointer)
                .on_press_tx(move |s: &mut SettingsState, tx| pick_tool(s, &name, tx));
        }
        tool_seg = tool_seg.child(cell);
    }
    let tool_row = row().w_full().gap(16.0).center_y()
        .child(text("Drafting tool").font(fonts::caption(400.0)).color(p.ink2).w(96.0))
        .child(tool_seg);

    // 4. Model list (92 pt scrollable list fitting any model name, splitting provider/model).
    let mut model_items = col().w_full();
    if s.models.is_empty() {
        let msg = if !s.has_server {
            "No site open".to_string()
        } else if let Some(err) = &s.drafter_error {
            err.clone()
        } else {
            "Default model".to_string()
        };
        model_items = model_items.child(
            row().w_full().h(28.0).px(10.0).center_y()
                .child(text(msg).font(fonts::ui(400.0)).color(p.ink3).truncate().shrink()),
        );
    } else {
        for (idx, m) in s.models.iter().enumerate() {
            let active = s.model.as_deref() == Some(m.as_str());
            let hovered = s.model_hover == Some(idx);
            let bg = if active { p.hover } else if hovered { p.hover.alpha(0.55) } else { p.pop.alpha(0.0) };
            let m_clone = m.clone();
            let mut label_row = row().grow(1.0).min_w(0.0).center_y();
            if let Some((prov, rest)) = m.split_once('/') {
                label_row = label_row
                    .child(text(format!("{prov}/")).font(fonts::ui(400.0)).color(p.ink2))
                    .child(text(rest.to_string()).font(fonts::ui(400.0)).color(p.ink).truncate().shrink());
            } else {
                label_row = label_row.child(text(m.clone()).font(fonts::ui(400.0)).color(p.ink).truncate().shrink());
            }
            let mut r = row().key(format!("settings-model-{idx}")).w_full().h(MODEL_ROW).px(10.0).gap(8.0).center_y().radius(5.0)
                .fill(bg)
                .cursor(Cursor::Pointer)
                .on_hover_change(move |s: &mut SettingsState, on, tx| {
                    tx.color_motion(Spring::NONE);
                    if on {
                        s.model_hover = Some(idx);
                    } else if s.model_hover == Some(idx) {
                        s.model_hover = None;
                    }
                })
                .on_press_tx(move |s: &mut SettingsState, tx| pick_model(s, &m_clone, tx))
                .child(label_row);
            if active {
                r = r.child(text("✓").font(fonts::caption(500.0)).color(p.accent));
            }
            model_items = model_items.child(r);
        }
    }
    let model_vp = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(model_items);
    let model_scroll = rune_kit::scroll_bar(&kit, "settings-models-list", "settings-models-scroll", model_vp).w_full().grow(1.0).min_h(0.0);
    let model_box = col().grow(1.0).min_w(0.0).h(92.0).radius(7.0).border(1.0, p.line).padding(3.0).fill(p.pop)
        .child(model_scroll);
    let model_row = row().w_full().gap(16.0).items_start()
        .child(row().w(96.0).pt(7.0).child(text("Model").font(fonts::caption(400.0)).color(p.ink2)))
        .child(model_box);

    // 5. Effort segmented control.
    let effs: Vec<String> = if s.efforts.is_empty() {
        vec!["low".into(), "medium".into(), "high".into()]
    } else {
        s.efforts.clone()
    };
    let eff_enabled = s.has_server && !s.efforts.is_empty();
    let mut effort_seg = row().grow(1.0).h(28.0).padding(2.0).gap(2.0).radius(6.0).fill(p.hover);
    for e in effs {
        let active = s.effort.as_deref() == Some(e.as_str());
        let e_clone = e.clone();
        let mut cell = row().key(format!("settings-effort-{e}")).grow(1.0).h_full().justify_center().center_y().radius(4.0)
            .fill(if active { p.pop } else { p.pop.alpha(0.0) })
            .border(1.0, if active { p.line } else { p.line.alpha(0.0) })
            .child(text(effort_label(&e)).font(fonts::ui(if active { 500.0 } else { 400.0 }))
                .color(if !eff_enabled { p.ink3 } else if active { p.ink } else { p.ink2 }));
        if eff_enabled {
            cell = cell.cursor(Cursor::Pointer)
                .on_press_tx(move |s: &mut SettingsState, tx| pick_effort(s, &e_clone, tx));
        }
        effort_seg = effort_seg.child(cell);
    }
    let effort_row = row().w_full().gap(16.0).center_y()
        .child(text("Effort").font(fonts::caption(400.0)).color(p.ink2).w(96.0))
        .child(effort_seg);

    // 6. Jev key row (pictures 103, 106, 107, 108).
    let mut key_col = col().grow(1.0).min_w(0.0).gap(8.0);
    if s.key_editing {
        let mut key_input = text_input(&s.key_edit, mono_125)
            .key("settings-jev-input")
            .label("New Jev key")
            .single_line()
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .on_edit(|s: &mut SettingsState| &mut s.key_edit)
            .on_submit(|s: &mut SettingsState, tx| commit_change_key(s, tx))
            .on_input_key(key);
        // Hidden as typed until Show.
        key_input = key_input.secure().revealed(s.key_revealed);
        let show_btn = row().key("settings-jev-show").h(28.0).px(9.0).center_y().radius(6.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_press_tx(|s: &mut SettingsState, tx| {
                tx.color_motion(Spring::NONE);
                s.key_revealed = !s.key_revealed;
            })
            .child(text(if s.key_revealed { "Hide" } else { "Show" }).font(fonts::caption(400.0)).color(p.ink));
        let input_box = row().grow(1.0).min_w(0.0).h(28.0).px(9.0).center_y().radius(6.0).fill(p.pane)
            .border(2.0, p.accent)
            .child(key_input);
        let cancel_btn = row().key("settings-jev-cancel").h(28.0).px(10.0).center_y().radius(6.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| cancel_change_key(s, tx))
            .child(text("Cancel").font(fonts::caption(400.0)).color(p.ink));
        let save_btn = row().key("settings-jev-save").h(28.0).px(12.0).center_y().radius(6.0)
            .fill(p.accent)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| commit_change_key(s, tx))
            .child(text("Save key").font(fonts::caption(500.0)).color(p.on));
        key_col = key_col.child(row().w_full().gap(6.0).center_y().child(input_box).child(show_btn).child(cancel_btn).child(save_btn));
    } else if let Some(key) = s.key_file.as_ref().filter(|_| !key_outside(s)) {
        let shown = if s.key_revealed { key.clone() } else { mask_jev_key(key) };
        let show_label = if s.key_revealed { "Hide" } else { "Show" };
        let show_btn = row().key("settings-jev-show").h(26.0).px(9.0).center_y().radius(5.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| toggle_show_key(s, tx))
            .child(text(show_label).font(fonts::caption(400.0)).color(p.ink));
        let change_btn = row().key("settings-jev-change").h(26.0).px(9.0).center_y().radius(5.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| start_change_key(s, tx))
            .child(text("Change…").font(fonts::caption(400.0)).color(p.ink));
        let remove_btn = row().key("settings-jev-remove").h(26.0).px(9.0).center_y().radius(5.0)
            .fill(if s.key_removing { p.hover } else { p.pop.alpha(0.0) })
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| start_remove_key(s, tx))
            .child(text("Remove…").font(fonts::caption(400.0)).color(p.fail));
        key_col = key_col.child(
            row().w_full().gap(6.0).center_y()
                .child(text(shown).key("settings-jev-value").font(mono_125).color(p.ink).truncate().shrink().grow(1.0))
                .child(show_btn)
                .child(change_btn)
                .child(remove_btn),
        );
    } else if key_outside(s) {
        let change_btn = row().key("settings-jev-change").h(26.0).px(9.0).center_y().radius(5.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| start_change_key(s, tx))
            .child(text("Change…").font(fonts::caption(400.0)).color(p.ink));
        key_col = key_col.child(
            row().w_full().gap(6.0).center_y()
                .child(text("Set outside the app").key("settings-jev-value").font(fonts::ui(400.0)).color(p.ink2).grow(1.0))
                .child(change_btn),
        );
    } else {
        let change_btn = row().key("settings-jev-change").h(26.0).px(9.0).center_y().radius(5.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| start_change_key(s, tx))
            .child(text("Change…").font(fonts::caption(400.0)).color(p.ink));
        key_col = key_col.child(
            row().w_full().gap(6.0).center_y()
                .child(text("Not set").key("settings-jev-value").font(fonts::ui(400.0)).color(p.ink3).grow(1.0))
                .child(change_btn),
        );
    }
    if s.key_removing {
        let keep_btn = row().key("settings-jev-keep").h(26.0).px(12.0).center_y().radius(5.0)
            .fill(p.hover)
            .border(2.0, p.accent)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| keep_key(s, tx))
            .child(text("Keep").font(fonts::caption(500.0)).color(p.ink));
        let confirm_btn = row().key("settings-jev-confirm-remove").h(26.0).px(12.0).center_y().radius(5.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| confirm_remove_key(s, tx))
            .child(text("Remove key").font(fonts::caption(500.0)).color(p.fail));
        let confirm_box = col().key("settings-jev-confirm").w_full().radius(7.0).border(1.0, p.line).pt(10.0).pr(10.0).pb(10.0).pl(12.0).gap(8.0)
            .child(text("Parts stop being suggested").font(fonts::ui(600.0)).color(p.ink))
            .child(text("Without a Jev key, Rubric ranks no parts.").font(fonts::caption(400.0)).color(p.ink2))
            .child(row().w_full().gap(6.0).child(el().grow(1.0)).child(keep_btn).child(confirm_btn));
        key_col = key_col.child(confirm_box);
    }
    let key_row = row().w_full().gap(16.0).items_start()
        .child(row().w(96.0).pt(6.0).child(text("Jev key").font(fonts::caption(400.0)).color(p.ink2)))
        .child(key_col);

    // 7. New sites in row (folder chooser with inline fallback when no portal answers).
    let sites_ctrl = if s.folder_editing {
        let folder_input = text_input(&s.folder_edit, mono_125)
            .key("settings-folder-input")
            .label("New sites in")
            .single_line()
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .on_edit(|s: &mut SettingsState| &mut s.folder_edit)
            .on_submit(|s: &mut SettingsState, tx| commit_folder_edit(s, tx))
            .on_input_key(key);
        let input_box = row().grow(1.0).min_w(0.0).h(28.0).px(9.0).center_y().radius(6.0).fill(p.pane)
            .border(2.0, if s.folder_error.is_some() { p.fail } else { p.accent })
            .child(folder_input);
        let cancel_btn = row().key("settings-folder-cancel").h(28.0).px(10.0).center_y().radius(6.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| {
                s.folder_editing = false;
                tx.blur();
            })
            .child(text("Cancel").font(fonts::caption(400.0)).color(p.ink));
        let save_btn = row().key("settings-folder-save").h(28.0).px(12.0).center_y().radius(6.0)
            .fill(p.accent)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| commit_folder_edit(s, tx))
            .child(text("Save").font(fonts::caption(500.0)).color(p.on));
        row().grow(1.0).min_w(0.0).gap(6.0).center_y().child(input_box).child(cancel_btn).child(save_btn)
    } else {
        let shown_dir = crate::sites::shorten_home(&s.new_sites_in);
        let change_btn = row().key("settings-folder-change").h(26.0).px(9.0).center_y().radius(5.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| choose_new_sites_in(s, tx))
            .child(text("Change…").font(fonts::caption(400.0)).color(p.ink));
        row().grow(1.0).min_w(0.0).gap(6.0).center_y()
            .child(text(shown_dir).key("settings-folder-value").font(mono_125).color(p.ink).truncate().shrink().grow(1.0))
            .child(change_btn)
    };
    let mut sites_row = row().w_full().gap(16.0).center_y()
        .child(text("New sites in").font(fonts::caption(400.0)).color(p.ink2).w(96.0))
        .child(sites_ctrl);
    if s.folder_editing && let Some(err) = &s.folder_error {
        sites_row = col().w_full().gap(4.0).child(sites_row).child(
            row().key("settings-folder-error").w_full().pl(112.0)
                .child(text(err.clone()).font(fonts::caption(400.0)).color(p.fail)),
        );
    }

    let body = col().w_full().pt(18.0).px(22.0).pb(22.0).gap(14.0)
        .child(theme_row)
        .child(md_row)
        .child(el().w_full().h(1.0).fill(p.line))
        .child(tool_row)
        .child(model_row)
        .child(effort_row)
        .child(el().w_full().h(1.0).fill(p.line))
        .child(key_row)
        .child(el().w_full().h(1.0).fill(p.line))
        .child(sites_row);

    let scroll = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(body);

    let mut root = col().key("settings-window").w_full().h_full().fill(p.pop)
        .border(if linux { 1.0 } else { 0.0 }, p.line)
        .child(bar)
        .child(scroll);

    // Sync system dark appearance into SettingsState on the same frame when OS theme flips.
    if s.system_dark != sys_dark {
        root = root.child(
            el().key(format!("settings-sys-dark-{sys_dark}")).absolute(0.0, 0.0).w(0.0).h(0.0)
                .on_mount(move |s: &mut SettingsState, tx| {
                    tx.color_motion(Spring::NONE);
                    s.system_dark = sys_dark;
                    s.look.apply_system_dark(sys_dark);
                }),
        );
    }

    rune_kit::root(root, Vec::new())
}

fn seg_control(
    p: &Palette,
    items: &[(&str, &str, bool, bool)],
    on_pick: impl Fn(&mut SettingsState, usize, &mut Tx) + Copy + 'static,
) -> El {
    let mut seg = row().grow(1.0).h(28.0).padding(2.0).gap(2.0).radius(6.0).fill(p.hover);
    for (idx, &(key, label, active, enabled)) in items.iter().enumerate() {
        let mut cell = row().key(key).grow(1.0).h_full().justify_center().center_y().radius(4.0)
            .fill(if active { p.pop } else { p.pop.alpha(0.0) })
            .border(1.0, if active { p.line } else { p.line.alpha(0.0) })
            .child(text(label).font(fonts::ui(if active { 500.0 } else { 400.0 }))
                .color(if !enabled { p.ink3 } else if active { p.ink } else { p.ink2 }));
        if enabled {
            cell = cell.cursor(Cursor::Pointer)
                .on_press_tx(move |s: &mut SettingsState, tx| on_pick(s, idx, tx));
        }
        seg = seg.child(cell);
    }
    seg
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_address_drops_its_scheme_in_any_case() {
        assert_eq!(format_base_url("HTTPS://LowTide.blog"), "https://LowTide.blog/");
        assert_eq!(format_base_url("Http://lowtide.blog/"), "https://lowtide.blog/");
        assert_eq!(format_base_url("lowtide.blog"), "https://lowtide.blog/");
    }
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rubric-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn app_settings_persist_in_app_json_without_clobbering_other_keys() {
        let d = temp("persist");
        crate::theme::save(&d, "system", crate::theme::Mode::Dark).unwrap();
        save_markdown_mode(&d, MarkdownMode::Plain).unwrap();
        let dir = d.join("my-sites");
        save_new_sites_in(&d, &dir).unwrap();
        save_drafter(&d, &SavedDrafter {
            harness: "opencode".into(),
            model: Some("anthropic/claude-sonnet-4-5".into()),
            effort: Some("medium".into()),
        }).unwrap();

        let loaded = load_app_settings(&d);
        assert_eq!(loaded.markdown, MarkdownMode::Plain);
        assert_eq!(loaded.new_sites_in, dir);
        assert_eq!(loaded.drafter, Some(SavedDrafter {
            harness: "opencode".into(),
            model: Some("anthropic/claude-sonnet-4-5".into()),
            effort: Some("medium".into()),
        }));
        let look = Look::load(Some(d.clone()), None, None);
        assert!(look.follow_system);
        assert_eq!(look.name, "ink");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn jev_key_file_is_mode_600_masked_to_eight_chars_and_deleted_by_remove() {
        let d = temp("jev-key");
        assert_eq!(read_jev_key_file(&d), None);
        assert!(!jev_key_path(&d).exists(), "reading never creates jev.key");

        let sample = "jev_secret_test_key_a91f";
        write_jev_key_file(&d, sample).unwrap();
        assert_eq!(read_jev_key_file(&d).as_deref(), Some(sample));
        assert_eq!(mask_jev_key(sample), "jev_••••••••a91f");
        assert_eq!(mask_jev_key("short"), "••••••••");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(jev_key_path(&d)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "jev.key must be owner read/write only");
        }

        remove_jev_key_file(&d).unwrap();
        assert!(!jev_key_path(&d).exists());
        assert_eq!(read_jev_key_file(&d), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn site_name_and_address_rewrite_only_their_two_lines_in_hugo_toml() {
        let d = temp("site-toml");
        std::fs::create_dir_all(d.join("pages")).unwrap();
        std::fs::write(d.join("pages/_index.md"), "---\n# keep comment\ntitle: \"Low Tide\"\nlayout: home\n---\n\nHome body.\n").unwrap();
        let original = "# site config\nbaseURL = \"/\"\ntitle = \"Low Tide\"\nlanguageCode = \"en-us\"\n\n[params]\n  author = \"David\"\n";
        std::fs::write(d.join("hugo.toml"), original).unwrap();

        assert_eq!(read_site_address(&d), "");
        assert_eq!(format_base_url("lowtide.blog"), "https://lowtide.blog/");
        assert_eq!(format_base_url("https://lowtide.blog/"), "https://lowtide.blog/");
        assert_eq!(display_address("https://lowtide.blog/"), "lowtide.blog");

        crate::sites::rename_site_on_disk(&d, "High Water").unwrap();
        write_site_address(&d, "highwater.blog").unwrap();

        let toml = std::fs::read_to_string(d.join("hugo.toml")).unwrap();
        assert_eq!(
            toml,
            "# site config\nbaseURL = \"https://highwater.blog/\"\ntitle = \"High Water\"\nlanguageCode = \"en-us\"\n\n[params]\n  author = \"David\"\n"
        );
        let idx = std::fs::read_to_string(d.join("pages/_index.md")).unwrap();
        assert_eq!(idx, "---\n# keep comment\ntitle: \"High Water\"\nlayout: home\n---\n\nHome body.\n");
        assert_eq!(read_site_address(&d), "highwater.blog");
        std::fs::remove_dir_all(&d).unwrap();
    }
}

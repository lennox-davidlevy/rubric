//! App Settings (a window of its own, Ctrl+,) and Site settings (full-window screen from the
//! drawer's foot), plus persistence in `$XDG_CONFIG_HOME/rubric/app.json`, the owner-only Jev key
//! file `$XDG_CONFIG_HOME/rubric/jev.key`, and byte-preserving edits to a site's `hugo.toml`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rune::{Cursor, Cx, El, Family, FileDialogOptions, Icon, Key, KeyEvent, ScrollSpec, Spring, TextEdit, TextStyle, Transition, Tx, col, el, icon, row, text, text_input};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::markdown::MarkdownMode;
use crate::state::{self, State};
use crate::theme::{Look, Palette};
use crate::{TITLE, fonts};

/// Placeholder URL opened by `Get a key` in the Jev key sheet.
pub const GET_KEY_URL: &str = "https://typesafe.ai/keys";

/// Width of the Settings window, matching pictures 103–108.
pub const WINDOW_WIDTH: f32 = 540.0;
/// The Settings window's one height, for every state: the Remove step's confirmation fits in it
/// (`settings_has_one_size_that_holds_every_state`). A window that cannot change size is floated
/// by tiling desktops.
pub const WINDOW_HEIGHT: f32 = 724.0;

/// Where the Settings window opens, in physical desktop pixels: centered over the main window's
/// content (`content_position` and `content_size` in physical pixels, `scale` its factor).
pub fn centered_over(content_position: (i32, i32), content_size: (u32, u32), scale: f64) -> (i32, i32) {
    let w = (f64::from(WINDOW_WIDTH) * scale).round() as i32;
    let h = (f64::from(WINDOW_HEIGHT) * scale).round() as i32;
    (
        content_position.0 + (content_size.0 as i32 - w) / 2,
        content_position.1 + ((content_size.1 as i32 - h) / 2).max(0),
    )
}

/// The height of a row of Settings that a field can take the place of: the key's and the
/// folder's, shown or typed in.
const ROW: f32 = 26.0;

/// A 28 by 26 point button holding one icon, with its name as its tip and accessible name;
/// `press` is what it does. Wrapped for its tip once whole, so the button keeps its press.
fn icon_button(
    p: &Palette,
    key: &'static str,
    name: &'static str,
    ic: &'static Icon,
    ink: rune::Color,
    on: bool,
    press: impl Fn(&mut SettingsState, &mut Tx) + 'static,
) -> El {
    let b = icon_body(p, key, name, ic, ink, on).h(ROW).on_press_tx(press);
    crate::tip::with::<SettingsState>(b, key, crate::tip::Tip::new(name))
}

/// The eye beside a key being typed: [`icon_button`] 28 points tall, as the field is, and
/// leaving the keys in the field when pressed.
fn typing_eye(p: &Palette, name: &'static str, on: bool, press: impl Fn(&mut SettingsState, &mut Tx) + 'static) -> El {
    let key = "settings-jev-show";
    let b = icon_body(p, key, name, &crate::icons::EYE, p.ink, on).h(ROW).preserve_focus_on_press(true).on_press_tx(press);
    crate::tip::with::<SettingsState>(b, key, crate::tip::Tip::new(name))
}

fn icon_body(p: &Palette, key: &'static str, name: &'static str, ic: &'static Icon, ink: rune::Color, on: bool) -> El {
    row().key(key).w(28.0).radius(5.0).center()
        .role("button")
        .label(name)
        .fill(if on { p.hover } else { p.pop.alpha(0.0) })
        .border(1.0, p.line)
        .cursor(Cursor::Pointer)
        .child(icon(ic, crate::icons::SETTINGS_WINDOW).color(ink))
}

/// Title row height of the Settings window (design: 36 pt).
const SETTINGS_BAR: f32 = 36.0;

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

/// Answer from `rubric/checkKey`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCheckResult {
    Ok,
    Refused,
    Unreachable(String),
}

impl KeyCheckResult {
    pub fn parse(v: &Value) -> Self {
        match v.get("status").and_then(Value::as_str) {
            Some("ok") => KeyCheckResult::Ok,
            Some("refused") => KeyCheckResult::Refused,
            _ => KeyCheckResult::Unreachable(
                v.get("message").and_then(Value::as_str).unwrap_or("no answer").to_string(),
            ),
        }
    }
}

/// App-level settings persisted in `$XDG_CONFIG_HOME/rubric/app.json` (beside theme and zooms).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSettings {
    pub markdown: MarkdownMode,
    pub new_sites_in: PathBuf,
    pub drafter: Option<SavedDrafter>,
    pub jev_key_later: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            markdown: MarkdownMode::Styled,
            new_sites_in: crate::sites::default_sites_dir(),
            drafter: None,
            jev_key_later: false,
        }
    }
}

/// Reads `markdown`, `newSitesIn`, `drafter`, and `jevKeyLater` from `<config>/app.json`.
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
    if let Some(later) = v.get("jevKeyLater").and_then(Value::as_bool) {
        out.jev_key_later = later;
    }
    out
}

fn update_app_json(config: &Path, edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> io::Result<()> {
    crate::theme::edit_app_json(config, edit)
}

pub fn save_jev_key_later(config: &Path, later: bool) -> io::Result<()> {
    update_app_json(config, |m| {
        m.insert("jevKeyLater".into(), Value::Bool(later));
    })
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

/// Writes the choice made in the picker into `<site>/rubric.md`: the theme line names `name`,
/// followed by each swapped piece in `pieces` (`palette`, `pairing` or `scale`, as
/// `palette=moss`), and nothing else (`with_theme_line`). Whole, by rename, and not at all when
/// nothing changes. A site with no `rubric.md` gets one holding the line. A name or piece that
/// is not one word of letters, digits, `-`, `_` or `.` is refused and nothing is written.
pub fn write_theme_line(site: &Path, name: &str, pieces: &[(String, String)]) -> io::Result<()> {
    let words = theme_words(name, pieces)?;
    let path = site.join("rubric.md");
    let old = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let new = with_theme_line(&old, &words);
    if new != old {
        crate::markdown::save(&path, &new)?;
    }
    Ok(())
}

/// The theme line's words for `name` and its swapped pieces (`lantern palette=moss`), or an
/// error when either is not a word the line can hold.
pub fn theme_words(name: &str, pieces: &[(String, String)]) -> io::Result<String> {
    let word = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !word(name) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a theme's name"));
    }
    let mut words = name.to_string();
    for (key, value) in pieces {
        if !matches!(key.as_str(), "palette" | "pairing" | "scale") || !word(value) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a theme's piece"));
        }
        words.push_str(&format!(" {key}={value}"));
    }
    Ok(words)
}

/// `text`, a site's `rubric.md`, with its theme line reading `::: theme <name>` (`name` may carry
/// its pieces, `lantern palette=moss`): the line the
/// server takes as the theme line (the first, outside front matter and code fences, by the rules
/// of `scan` in `src/core/scan.ts`) is replaced whole, its colons kept and any swapped piece or
/// words dropped. With none, the line and a blank line go on top, under any front matter. Every
/// other byte, line endings included, is kept.
pub fn with_theme_line(text: &str, name: &str) -> String {
    // Each line's byte range, without its `\n` or `\r\n`, as the server's `lines` splits.
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        let body = line.strip_suffix('\r').unwrap_or(line);
        lines.push((at, &text[at..at + body.len()]));
        at += line.len() + 1;
    }
    let body_from = front_matter_end(&lines);
    let mut fence: Option<(u8, usize)> = None;
    for &(start, line) in &lines[body_from..] {
        let mark = code_fence(line);
        if let Some((ch, n)) = fence {
            if mark.is_some_and(|(c, m, rest)| c == ch && m >= n && rest.trim().is_empty()) {
                fence = None;
            }
            continue;
        }
        if let Some((ch, n, rest)) = mark
            && !(ch == b'`' && rest.contains('`'))
        {
            fence = Some((ch, n));
            continue;
        }
        if let Some(colons) = theme_colons(line) {
            let end = start + line.len();
            return format!("{}{} theme {name}{}", &text[..start], &line[..colons], &text[end..]);
        }
    }
    let first = text.split('\n').next().unwrap_or("");
    let nl = if text.contains('\n') && first.ends_with('\r') { "\r\n" } else { "\n" };
    // On top of the writing: under the front matter, if any.
    let (head, rest) = match lines.get(body_from) {
        Some(&(start, _)) if body_from > 0 => text.split_at(start),
        _ if body_from > 0 => (text, ""),
        _ => ("", text),
    };
    let blank = rest.split('\n').next().unwrap_or("").trim_end_matches('\r').is_empty();
    let sep = if head.is_empty() || head.ends_with('\n') { "" } else { nl };
    if blank {
        format!("{head}{sep}::: theme {name}{nl}{rest}")
    } else {
        format!("{head}{sep}::: theme {name}{nl}{nl}{rest}")
    }
}

/// The number of lines of front matter at the top (its closing delimiter included), as the
/// server's `frontMatterEnd`: 0 with none, or with one that never closes.
fn front_matter_end(lines: &[(usize, &str)]) -> usize {
    let delim = lines.first().map_or("", |l| l.1.trim_end());
    if delim != "---" && delim != "+++" {
        return 0;
    }
    lines.iter().skip(1).position(|l| l.1.trim_end() == delim).map_or(0, |i| i + 2)
}

/// A theme line's colons (`::: theme paper` gives 3), as the server reads one: colons at the
/// line's start, then `theme` alone or followed by white space. None for any other line.
fn theme_colons(line: &str) -> Option<usize> {
    let colons = line.bytes().take_while(|&b| b == b':').count();
    if colons < 3 {
        return None;
    }
    let word = line[colons..].trim_start().strip_prefix("theme")?;
    (word.is_empty() || word.starts_with(char::is_whitespace)).then_some(colons)
}

/// A code fence as the server reads one (`CODE_FENCE`): up to three spaces, then three or more
/// backticks or tildes. Its character, its length and the rest of the line.
fn code_fence(line: &str) -> Option<(u8, usize, &str)> {
    let indent = line.bytes().take_while(|&b| b == b' ').count();
    if indent > 3 {
        return None;
    }
    let t = &line[indent..];
    let ch = *t.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let n = t.bytes().take_while(|&b| b == ch).count();
    (n >= 3).then(|| (ch, n, &t[n..]))
}

/// State for the site's form (name and address), hung under the site's name in the drawer.
#[derive(Clone, Debug)]
pub struct SiteSettings {
    pub open: bool,
    pub name_edit: TextEdit,
    pub address_edit: TextEdit,
    pub last_name: String,
    pub last_address: String,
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
            error: None,
        }
    }
}

/// Opens the site's form under the site's name in the drawer, with the caret in Name. The
/// drawer's rows stay where they are; the form covers them.
pub fn open_site_settings(s: &mut State, tx: &mut Tx) {
    let Some(site) = s.current_site.clone() else { return };
    if !s.drawer.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    crate::drawer::close_menu(s, tx);
    s.drawer.renaming_uri = None;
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
        error: None,
    };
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

/// The one sentence the site's form shows for a hugo.toml that was not read or refused.
fn toml_error_sentence(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::InvalidData {
        e.to_string()
    } else {
        "hugo.toml could not be read.".into()
    }
}

/// Closes the site's form, dropping what was typed and not saved. The drawer stays open.
pub fn close_site_settings(s: &mut State, tx: &mut Tx) {
    if !s.site_settings.open {
        return;
    }
    tx.color_motion(Spring::NONE);
    s.site_settings.open = false;
    s.site_settings.error = None;
    tx.blur();
}

/// Save from the form (the button, Return or Ctrl+S): writes what differs and closes the form,
/// or keeps it open with the refusal's sentence. With nothing changed, Return closes it.
pub fn submit_site_settings(s: &mut State, tx: &mut Tx) {
    if !site_settings_changed(s) {
        close_site_settings(s, tx);
        return;
    }
    save_site_settings(s);
    if s.site_settings.error.is_none() {
        close_site_settings(s, tx);
    }
}

/// Key handler for the site's form (and its two fields): Esc and Cancel close it, Return and
/// Ctrl+S save, Tab moves between the fields, Ctrl+O closes the drawer with it.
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
            Shortcut::Drawer => {
                close_site_settings(s, tx);
                crate::drawer::close(s, tx);
                true
            }
            Shortcut::Sites => {
                close_site_settings(s, tx);
                crate::sites::open(s, tx);
                true
            }
            Shortcut::Save => {
                submit_site_settings(s, tx);
                true
            }
            _ => true,
        };
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        match ev.key {
            Key::Escape => {
                close_site_settings(s, tx);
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
                submit_site_settings(s, tx);
                return true;
            }
            _ => {}
        }
    }
    false
}

/// The site's form under the site's name in the drawer (the design's card "Site name and
/// address"): Name, Address, then Cancel and Save, with a refused save's sentence under them.
/// Save takes no press until something differs. Drawn in the window's layer, over the rows.
pub fn site_form_view(s: &State) -> Vec<El> {
    if !s.site_settings.open || !s.drawer.open {
        return Vec::new();
    }
    let p = s.look.palette;
    let kit = crate::kit(&p);
    let field = |edit: &TextEdit, key: &'static str, label: &'static str, font: TextStyle, on_edit: fn(&mut State) -> &mut TextEdit| {
        let input = text_input(edit, font)
            .key(key)
            .label(label)
            .single_line()
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .on_edit(on_edit)
            .on_submit(|s: &mut State, tx| submit_site_settings(s, tx))
            .on_input_key(site_settings_key);
        let boxed = row().grow(1.0).min_w(0.0).h(30.0).px(9.0).center_y().radius(6.0).fill(p.pane)
            .border(1.0, p.line)
            .on_press_tx(move |_: &mut State, tx| tx.focus(key, false))
            .child(input);
        row().w_full().h(36.0).gap(8.0).center_y()
            .child(text(label).font(fonts::caption(400.0)).color(p.ink2).w(56.0))
            .child(boxed)
    };
    let name = field(&s.site_settings.name_edit, "site-settings-name", "Name", fonts::ui(400.0), |s| &mut s.site_settings.name_edit);
    let mono_13 = TextStyle { family: Family::Mono, ..TextStyle::new(13.0, 400.0) };
    let address = field(&s.site_settings.address_edit, "site-settings-address", "Address", mono_13, |s| &mut s.site_settings.address_edit);

    let changed = site_settings_changed(s);
    let cancel_btn = row().key("site-settings-cancel").h(crate::BUTTON).px(10.0).center_y().radius(6.0)
        .role("button")
        .label("Cancel")
        .fill(p.pop)
        .border(1.0, p.line)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .on_press_tx(|s: &mut State, tx| close_site_settings(s, tx))
        .child(text("Cancel").font(fonts::caption(400.0)).color(p.ink));
    let mut save_btn = row().key("site-settings-save").h(crate::BUTTON).px(12.0).center_y().radius(6.0)
        .role("button")
        .label("Save")
        .fill(if changed { p.ink } else { p.ink.alpha(0.4) })
        .preserve_focus_on_press(true)
        .child(text("Save").font(fonts::caption(400.0)).color(p.ground));
    save_btn = if changed {
        save_btn.cursor(Cursor::Pointer).on_press_tx(|s: &mut State, tx| submit_site_settings(s, tx))
    } else {
        save_btn.disabled(true).on_press(|_: &mut State| {})
    };
    let mut form = col().w_full().px(6.0).pt(4.0).pb(8.0)
        .child(name)
        .child(address)
        .child(row().w_full().pt(6.0).gap(6.0).justify_end().child(cancel_btn).child(save_btn));
    if let Some(err) = &s.site_settings.error {
        form = form.child(
            text(err.clone()).key("site-settings-error").font(fonts::caption(400.0)).color(p.fail).wrap().pt(8.0).px(4.0),
        );
    }
    let hr = s.drawer.header_rect;
    let top = if hr[3] > 0.0 { hr[1] + hr[3] + 2.0 } else { TITLE + 48.0 };
    let card = rune_kit::popover::raised(&kit, col().key("site-form").padding(4.0).child(form), 8.0)
        .fill(p.pop)
        .border(1.0, p.line)
        .absolute(8.0, top)
        .w(crate::drawer::FORM_WIDTH)
        .transition(Transition::none())
        .preserve_focus_on_press(true)
        .on_press(|_: &mut State| {});
    // A press elsewhere in the drawer closes the form, as it does a post's menu; outside the
    // drawer, the toolbar included, the drawer with it. Neither goes further.
    let h = (s.height - TITLE).max(0.0);
    let out = el().key("site-form-scrim-out")
        .absolute(0.0, 0.0)
        .w(s.width)
        .h(s.height)
        .on_press_tx(|s: &mut State, tx| crate::drawer::close(s, tx))
        .on_secondary_press(|s: &mut State, _, tx| crate::drawer::close(s, tx));
    let scrim = el().key("site-form-scrim")
        .absolute(0.0, TITLE)
        .w(crate::drawer::WIDTH)
        .h(h)
        .on_press_tx(|s: &mut State, tx| close_site_settings(s, tx))
        .on_secondary_press(|s: &mut State, _, tx| close_site_settings(s, tx));
    vec![out, scrim, card]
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
    pub harnesses_loaded: bool,
    pub tools: Vec<crate::draft::Tool>,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub models: Vec<String>,
    /// The chosen tool's models have not arrived yet.
    pub models_loading: bool,
    /// What each tool offers, kept once loaded.
    pub models_by_tool: std::collections::HashMap<String, crate::draft::Kept>,
    /// Why a tool's models could not be listed, by tool.
    pub tool_errors: std::collections::HashMap<String, String>,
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
    /// Asks the main window to check a candidate Jev key via `rubric/checkKey`.
    pub on_check_key: Option<Box<dyn Fn(String)>>,
    pub key_revealed: bool,
    pub key_editing: bool,
    pub key_edit: TextEdit,
    pub key_checking: bool,
    pub key_pending: Option<String>,
    pub key_error: Option<String>,
    pub key_notice: Option<String>,
    pub key_removing: bool,
    pub new_sites_in: PathBuf,
    pub folder_editing: bool,
    pub folder_edit: TextEdit,
    /// Why the typed folder was refused (not absolute), shown under the field.
    pub folder_error: Option<String>,
    pub has_server: bool,
    pub harnesses_loaded: bool,
    /// The drafting tools from `rubric/harnesses`.
    pub tools: Vec<crate::draft::Tool>,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub models: Vec<String>,
    /// The chosen tool's models have not arrived yet: one quiet `Loading` row.
    pub models_loading: bool,
    /// What each tool offers, kept once loaded, so choosing a tool again shows its list whole
    /// at once.
    pub models_by_tool: std::collections::HashMap<String, crate::draft::Kept>,
    /// Why a tool's models could not be listed, by tool: shown in place of a tool looked at's.
    pub tool_errors: std::collections::HashMap<String, String>,
    pub efforts: Vec<String>,
    pub drafter_error: Option<String>,
    pub close_hover: bool,
    /// The tip that shows, if any (`tip.rs`).
    pub tips: crate::tip::Tips,
    pub theme_hover: Option<usize>,
    /// The tool looked at in the chooser, when it is not the chosen one: its models shown,
    /// nothing chosen until a model is pressed.
    pub shown: Option<String>,
    /// The drafter's chooser: what the keys and the pointer lit, its filter, and whether a key
    /// is being handled from the filter.
    pub nav: crate::chooser::Nav,
    pub filter: TextEdit,
    pub in_filter: bool,
    /// The keys were put on the chosen model since Settings opened.
    pub nav_started: bool,
    /// Callbacks wired to the main window's `AppHandle` (or recording closures in headless tests).
    pub on_theme: Option<Box<dyn Fn(ThemeChoice)>>,
    pub on_markdown: Option<Box<dyn Fn(MarkdownMode)>>,
    pub on_drafter_query: Option<Box<dyn Fn(String, Option<String>)>>,
    /// Asks the main window for a tool's models, choosing nothing.
    pub on_tool_models: Option<Box<dyn Fn(String)>>,
    /// Tells the main window Settings closed.
    pub on_hidden: Option<Box<dyn Fn()>>,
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
            on_check_key: None,
            key_revealed: false,
            key_editing: false,
            key_edit: TextEdit::new(""),
            key_checking: false,
            key_pending: None,
            key_error: None,
            key_notice: None,
            key_removing: false,
            new_sites_in: app_cfg.new_sites_in,
            folder_editing: false,
            folder_edit: TextEdit::new(""),
            folder_error: None,
            has_server: false,
            harnesses_loaded: false,
            tools: crate::draft::Tool::known(),
            harness: app_cfg.drafter.as_ref().map(|d| d.harness.clone()).unwrap_or_else(|| "claude".into()),
            model: app_cfg.drafter.as_ref().and_then(|d| d.model.clone()),
            effort: app_cfg.drafter.as_ref().and_then(|d| d.effort.clone()),
            models: Vec::new(),
            models_loading: false,
            models_by_tool: std::collections::HashMap::new(),
            tool_errors: std::collections::HashMap::new(),
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            drafter_error: None,
            close_hover: false,
            tips: crate::tip::Tips::default(),
            theme_hover: None,
            shown: None,
            nav: crate::chooser::Nav::default(),
            filter: TextEdit::new(""),
            in_filter: false,
            nav_started: false,
            on_theme: None,
            on_markdown: None,
            on_drafter_query: None,
            on_tool_models: None,
            on_hidden: None,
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
            on_check_key: None,
            key_revealed: false,
            key_editing: false,
            key_edit: TextEdit::new(""),
            key_checking: false,
            key_pending: None,
            key_error: None,
            key_notice: None,
            key_removing: false,
            new_sites_in: app_cfg.new_sites_in,
            folder_editing: false,
            folder_edit: TextEdit::new(""),
            folder_error: None,
            has_server: true,
            harnesses_loaded: false,
            tools: crate::draft::Tool::known(),
            harness: app_cfg.drafter.as_ref().map(|d| d.harness.clone()).unwrap_or_else(|| "claude".into()),
            model: app_cfg.drafter.as_ref().and_then(|d| d.model.clone()),
            effort: app_cfg.drafter.as_ref().and_then(|d| d.effort.clone()),
            models: Vec::new(),
            models_loading: false,
            models_by_tool: std::collections::HashMap::new(),
            tool_errors: std::collections::HashMap::new(),
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            drafter_error: None,
            close_hover: false,
            tips: crate::tip::Tips::default(),
            theme_hover: None,
            shown: None,
            nav: crate::chooser::Nav::default(),
            filter: TextEdit::new(""),
            in_filter: false,
            nav_started: false,
            on_theme: None,
            on_markdown: None,
            on_drafter_query: None,
            on_tool_models: None,
            on_hidden: None,
            on_set_drafter: None,
            on_new_sites_in: None,
        }
    }

    /// What the window draws from a snapshot, to tell whether one changed anything.
    fn drawn(&self) -> String {
        format!("{:?} {:?}", (&self.look.palette, &self.look.name, self.look.follow_system, self.markdown, &self.new_sites_in, self.has_server, self.harnesses_loaded, &self.tools, &self.harness, &self.model),
            (&self.effort, &self.models, self.models_loading, &self.efforts, &self.drafter_error, &self.key_file, &self.key_source, self.key_revealed, self.key_checking, &self.key_error, &self.key_notice, &self.tool_errors))
    }

    /// Applies a snapshot pushed from the main window and refreshes the Jev key file from disk.
    /// False when it changed nothing drawn: the window draws nothing for it.
    pub fn apply_snapshot(&mut self, snap: Snapshot, tx: &mut Tx) -> bool {
        let before = self.drawn();
        let moved = snap.model != self.model || snap.models != self.models;
        // A tool looked at whose list just came: the keys put on its starting model, in view.
        let came = self.shown.as_ref().filter(|t| !self.models_by_tool.contains_key(*t) && snap.models_by_tool.contains_key(*t)).is_some();
        self.look = snap.look;
        self.markdown = snap.markdown;
        self.new_sites_in = snap.new_sites_in;
        self.config_dir = snap.config_dir;
        self.has_server = snap.has_server;
        self.harnesses_loaded = snap.harnesses_loaded;
        if !snap.tools.is_empty() {
            self.tools = snap.tools;
        }
        if !snap.harness.is_empty() {
            self.harness = snap.harness;
        }
        self.model = snap.model;
        self.effort = snap.effort;
        self.models = snap.models;
        self.models_loading = snap.models_loading;
        self.models_by_tool = snap.models_by_tool;
        self.tool_errors = snap.tool_errors;
        if !snap.efforts.is_empty() {
            self.efforts = snap.efforts;
        }
        self.drafter_error = snap.drafter_error;
        self.key_file = self.config_dir.as_deref().and_then(read_jev_key_file);
        self.key_source = snap.key_source;
        self.key_revealed = false;
        // Opening, the keys start on the chosen tool's chosen model, as at the caret.
        if !self.nav_started && !self.models_loading {
            let mut c = self.chooser();
            c.start();
            self.nav = c.nav;
            self.nav_started = true;
        }
        if came {
            let zone = self.nav.zone;
            let mut c = self.chooser();
            c.start();
            self.nav = crate::chooser::Nav { zone, ..c.nav };
        }
        if moved || came {
            self.reveal_model(tx);
        }
        self.drawn() != before || came
    }

    /// Scrolls the model list so the chosen model is in view; a tool looked at, or one with no
    /// model to start on, opens at the list's top.
    pub fn reveal_model(&self, tx: &mut Tx) {
        let c = self.chooser();
        match c.start_model() {
            Some(m) if !c.looking() && c.filtered().contains(&m) => tx.scroll_into_view(crate::chooser::model_key(CHOOSER, c.shown(), m)),
            _ => tx.scroll_to_y(crate::chooser::scroll_key(CHOOSER), 0.0),
        }
    }

    /// The tool whose models are shown.
    fn shown_tool(&self) -> &str {
        self.shown.as_deref().unwrap_or(&self.harness)
    }

    /// The drafter's chooser as Settings draws it.
    pub fn chooser(&self) -> crate::chooser::Chooser {
        let kept = self.models_by_tool.get(&self.harness);
        let looked = self.shown.as_ref().filter(|t| **t != self.harness);
        let models = if !self.has_server || (looked.is_none() && !self.models_loading && self.models.is_empty()) {
            Some(Vec::new())
        } else if let Some(t) = looked {
            // A tool looked at: its kept list, else its listing's error, else loading.
            self.models_by_tool.get(t).map(|k| k.models.clone()).or_else(|| self.tool_errors.contains_key(t).then(Vec::new))
        } else if self.models_loading {
            None
        } else {
            Some(self.models.clone())
        };
        let first = looked.and_then(|_| crate::chooser::first_of(models.as_ref()));
        // The chosen model's own steps when kept, else what the last answer said; none while
        // the chosen tool's models load.
        let steps = (!self.models_loading).then_some(()).map(|_| kept.and_then(|k| k.steps_for(self.model.as_deref())).cloned().unwrap_or_else(|| self.efforts.clone()));
        let empty = if !self.has_server {
            Some("No site open".to_string())
        } else if let Some(t) = looked {
            self.tool_errors.get(t).cloned()
        } else {
            self.drafter_error.clone()
        };
        crate::chooser::Chooser {
            tools: self.tools.iter().map(|t| crate::draft::Tool { installed: t.installed && self.has_server, ..t.clone() }).collect(),
            tool: self.harness.clone(),
            shown: looked.cloned().unwrap_or_default(),
            models,
            model: self.model.clone(),
            first,
            steps: if self.has_server { steps } else { None },
            effort: self.effort.clone(),
            filter: self.filter.text.clone(),
            nav: self.nav.clone(),
            empty,
            ..Default::default()
        }
    }

    /// Resets transient inline states when the Settings window closes, and tells the main
    /// window it is closed.
    pub fn on_closed(&mut self) {
        if let Some(cb) = &self.on_hidden {
            cb();
        }
        self.key_revealed = false;
        self.key_editing = false;
        self.key_checking = false;
        self.key_pending = None;
        self.key_error = None;
        self.key_notice = None;
        self.key_removing = false;
        self.folder_editing = false;
        self.close_hover = false;
        self.theme_hover = None;
        self.shown = None;
        self.nav_started = false;
        self.filter = TextEdit::new("");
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

/// Looks at a drafting tool: its models shown, at once when kept, else asked for and `Loading`
/// meanwhile. Nothing is chosen, saved or sent as a choice until a model is pressed.
pub fn pick_tool(s: &mut SettingsState, harness: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if !s.has_server || s.shown_tool() == harness {
        return;
    }
    if !s.tools.iter().any(|t| t.name == harness && t.installed) {
        return;
    }
    s.shown = (harness != s.harness).then(|| harness.to_string());
    s.filter = TextEdit::new("");
    let zone = s.nav.zone;
    let mut c = s.chooser();
    c.start();
    s.nav = crate::chooser::Nav { zone, ..c.nav };
    if !s.models_by_tool.contains_key(harness)
        && harness != s.harness
        && let Some(cb) = &s.on_tool_models
    {
        cb(harness.to_string());
    }
    s.reveal_model(tx);
}

/// Chooses a model in the tool shown, which becomes the drafting tool: the effort the nearest
/// step the model has to the one held (none stays none). Saved to `app.json` and sent with
/// `rubric/setDrafter`.
pub fn pick_model(s: &mut SettingsState, model: &str, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let tool = s.shown_tool().to_string();
    if !s.has_server || (tool == s.harness && s.model.as_deref() == Some(model)) {
        return;
    }
    if tool != s.harness
        && let Some(k) = s.models_by_tool.get(&tool)
    {
        s.models = k.models.clone();
        s.efforts = k.efforts.clone();
        s.models_loading = false;
    }
    s.harness = tool.clone();
    s.shown = None;
    s.model = Some(model.to_string());
    if let Some(steps) = s.models_by_tool.get(&s.harness).and_then(|k| k.steps.get(model)) {
        s.effort = crate::chooser::effort_for(steps, s.effort.as_deref());
    }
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
        cb(s.harness.clone(), s.model.clone());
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
    s.key_checking = false;
    s.key_pending = None;
    s.key_error = None;
    s.key_notice = None;
    s.key_edit = TextEdit::new("");
    tx.focus("settings-jev-input", false);
}

/// Cancels editing the Jev key without modifying `jev.key`.
pub fn cancel_change_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.key_editing = false;
    s.key_checking = false;
    s.key_pending = None;
    s.key_error = None;
    s.key_edit = TextEdit::new("");
    tx.blur();
}

/// Checks the typed Jev key with the server when connected, or keeps it unchecked with no server.
pub fn commit_change_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.key_checking {
        return;
    }
    let val = crate::post::sanitize_single_line(&s.key_edit.text).trim().to_string();
    if val.is_empty() {
        return;
    }
    if s.has_server
        && let Some(cb) = &s.on_check_key
    {
        s.key_checking = true;
        s.key_pending = Some(val.clone());
        s.key_error = None;
        s.key_notice = None;
        cb(val);
        return;
    }
    finish_save_key(s, val, None, tx);
}

/// Handles `rubric/checkKey` answering for a key submitted in Settings.
pub fn apply_key_check(s: &mut SettingsState, result: KeyCheckResult, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.key_checking = false;
    let Some(val) = s.key_pending.take() else {
        return;
    };
    if !s.key_editing {
        return;
    }
    match result {
        KeyCheckResult::Ok => finish_save_key(s, val, None, tx),
        KeyCheckResult::Refused => {
            s.key_error = Some("Key refused".into());
            tx.focus("settings-jev-input", false);
        }
        KeyCheckResult::Unreachable(_) => {
            finish_save_key(s, val, Some("Saved; could not reach Jev.".into()), tx);
        }
    }
}

fn finish_save_key(s: &mut SettingsState, val: String, notice: Option<String>, tx: &mut Tx) {
    if let Some(cfg) = &s.config_dir {
        if let Err(e) = write_jev_key_file(cfg, &val) {
            eprintln!("jev key not saved: {e}");
            s.key_error = Some("Key could not be saved".into());
            return;
        }
    }
    s.key_file = Some(val);
    s.key_revealed = false;
    s.key_editing = false;
    s.key_checking = false;
    s.key_error = None;
    s.key_notice = notice;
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

/// The Remove step: Keep and Remove take the key's icons' place.
pub fn start_remove_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    if s.key_file.is_none() {
        return;
    }
    s.key_editing = false;
    s.key_removing = true;
}

/// Dismisses Remove key confirmation (`Keep`), leaving `jev.key` untouched.
pub fn keep_key(s: &mut SettingsState, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    s.key_removing = false;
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
    s.key_notice = None;
    s.key_error = None;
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
    // Tab moves between Settings' controls, not inside the chooser.
    if !s.key_editing && !s.folder_editing && !s.key_removing && ev.key != Key::Tab {
        return chooser_key(s, ev, tx);
    }
    false
}

/// The drafter's chooser's elements' keys in Settings.
pub const CHOOSER: &str = "settings";

/// A key for the drafter's chooser: the arrows, Tab and Return move in it and choose; typing
/// goes to its filter when it has one. True when taken.
fn chooser_key(s: &mut SettingsState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use crate::chooser::Act;
    let mut c = s.chooser();
    let act = c.key(ev);
    s.nav = c.nav.clone();
    let taken = match act {
        Act::Typing if s.in_filter => return false,
        Act::Typing => {
            match &ev.key {
                Key::Text(t) => s.filter.insert(t),
                Key::Backspace => {
                    let end = s.filter.text.len();
                    if let Some(start) = s.filter.text[..end].char_indices().next_back().map(|(i, _)| i) {
                        s.filter.set_selection(start, end);
                        s.filter.insert("");
                    }
                }
                _ => {}
            }
            settings_filtered(s, tx);
            true
        }
        Act::Back | Act::Pass => false,
        Act::Moved => true,
        other => {
            settings_act(s, other, tx);
            true
        }
    };
    settings_follow(s, tx);
    let c = s.chooser();
    if s.nav.zone == crate::chooser::Zone::Models
        && let Some(m) = c.filtered().get(s.nav.model_at)
    {
        tx.scroll_into_view(crate::chooser::model_key(CHOOSER, c.shown(), m));
    }
    taken
}

/// The filter has the keys while its zone is lit.
fn settings_follow(s: &mut SettingsState, tx: &mut Tx) {
    if s.nav.zone == crate::chooser::Zone::Filter {
        tx.focus(crate::chooser::filter_key(CHOOSER), false);
    } else if s.in_filter {
        tx.blur();
    }
}

fn settings_filtered(s: &mut SettingsState, tx: &mut Tx) {
    s.nav.model_at = 0;
    s.nav.zone = crate::chooser::Zone::Filter;
    tx.scroll_to_y(crate::chooser::scroll_key(CHOOSER), 0.0);
    settings_follow(s, tx);
}

/// A press, a hover or a key's choice in the chooser.
fn settings_act(s: &mut SettingsState, act: crate::chooser::Act, tx: &mut Tx) {
    use crate::chooser::{Act, Zone};
    let mut c = s.chooser();
    if crate::chooser::lit(&mut c, &act, tx) {
        s.nav = c.nav;
        return;
    }
    match act {
        Act::Tool(t) => pick_tool(s, &t, tx),
        Act::Model(m) => {
            pick_model(s, &m, tx);
            s.nav.zone = Zone::Models;
        }
        Act::Effort(e) => {
            pick_effort(s, &e, tx);
            s.nav.zone = Zone::Effort;
        }
        Act::Filter => {
            s.nav.zone = Zone::Filter;
            settings_follow(s, tx);
        }
        _ => {}
    }
    let mut c = s.chooser();
    c.settle();
    s.nav = c.nav;
}

impl crate::chooser::Owner for SettingsState {
    fn act(s: &mut SettingsState, a: crate::chooser::Act, tx: &mut Tx) {
        settings_act(s, a, tx);
    }

    fn filter(s: &mut SettingsState) -> &mut TextEdit {
        &mut s.filter
    }

    fn filter_key(s: &mut SettingsState, ev: &KeyEvent, tx: &mut Tx) -> bool {
        s.in_filter = true;
        let taken = key(s, ev, tx);
        s.in_filter = false;
        taken
    }

    fn filtered(s: &mut SettingsState, tx: &mut Tx) {
        settings_filtered(s, tx);
    }
}

/// View for the Settings secondary window (pictures 103–108).
pub fn view(s: &SettingsState, cx: &mut Cx<SettingsState>) -> El {
    let sys_dark = cx.system_dark();
    let p = s.look.palette;
    let linux = cfg!(target_os = "linux");
    let mono_125 = TextStyle { family: Family::Mono, ..TextStyle::new(12.5, 400.0) };

    // Top bar: centered "Settings" + circular close button on Linux (picture 105).
    let mut bar = row().key("settings-bar").w_full().h(SETTINGS_BAR).px(12.0).center_y().fill(p.pop)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .window_drag()
        .child(
            row().absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
                .child(text("Settings").font(fonts::ui(400.0)).color(p.ink)),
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
                    .child(icon(&crate::icons::X, crate::icons::SETTINGS_WINDOW).color(p.ink)),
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

    // 3. Drafting: the drafter's chooser, the same element as at the caret.
    let no_tools = s.has_server && s.harnesses_loaded && !s.tools.is_empty() && s.tools.iter().all(|t| !t.installed);
    let mut drafting_head = row().w_full().gap(8.0).center_y()
        .child(text("Drafting").font(fonts::caption(400.0)).color(p.ink2));
    if no_tools {
        drafting_head = drafting_head.child(
            text("None installed: Claude Code, Codex, OpenCode, Antigravity or Pi.")
                .key("settings-drafting-none")
                .font(fonts::caption(400.0))
                .color(p.ink3)
                .truncate()
                .shrink(),
        );
    }
    let drafting = col().key("settings-drafting").w_full().gap(8.0)
        .child(drafting_head)
        .child(
            col().w_full().h(crate::chooser::BODY + 2.0).radius(7.0).border(1.0, p.line).fill(p.pop)
                .child(crate::chooser::view::<SettingsState>(&s.chooser(), &p, &s.filter, crate::chooser::BODY, CHOOSER)),
        );

    // 6. Jev key row (pictures 103, 106, 107, 108).
    let mut key_col = col().grow(1.0).min_w(0.0).gap(6.0);
    if s.key_editing {
        let mut key_input = text_input(&s.key_edit, mono_125)
            .key("settings-jev-input")
            .label("New Jev key")
            .single_line()
            .disabled(s.key_checking)
            .w_full()
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .on_edit(|s: &mut SettingsState| &mut s.key_edit)
            .on_input_change(|s: &mut SettingsState, _| {
                s.key_error = None;
            })
            .on_submit(|s: &mut SettingsState, tx| commit_change_key(s, tx))
            .on_input_key(key);
        // Hidden as typed until Show.
        key_input = key_input.secure().revealed(s.key_revealed);
        let show_btn = typing_eye(&p, if s.key_revealed { "Hide key" } else { "Show key" }, s.key_revealed, |s: &mut SettingsState, tx| {
                tx.color_motion(Spring::NONE);
                s.key_revealed = !s.key_revealed;
            });
        // As tall as the row it replaces (`ROW`), so nothing under it moves.
        let input_box = row().key("settings-jev-field").grow(1.0).min_w(0.0).h(ROW).px(9.0).center_y().radius(6.0).fill(p.pane)
            .border(1.0, p.line)
            .child(key_input);
        let cancel_btn = row().key("settings-jev-cancel").h(crate::BUTTON).px(10.0).center_y().radius(6.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| cancel_change_key(s, tx))
            .child(text("Cancel").font(fonts::caption(400.0)).color(p.ink));
        // Lit once something is typed; the same height either way, as Cancel and the field are.
        let typed = !s.key_edit.text.trim().is_empty() && !s.key_checking;
        let save_label = if s.key_checking { "Checking…" } else { "Save" };
        let save_btn = row().key("settings-jev-save").h(crate::BUTTON).px(12.0).center_y().radius(6.0)
            .role("button")
            .label(save_label)
            .fill(if typed { p.ink } else { p.hover })
            .preserve_focus_on_press(true)
            .child(text(save_label).font(fonts::caption(400.0)).color(if typed { p.ground } else { p.ink3 }));
        let save_btn = if typed {
            save_btn.cursor(Cursor::Pointer).on_press_tx(|s: &mut SettingsState, tx| commit_change_key(s, tx))
        } else {
            save_btn.disabled(true).on_press(|_: &mut SettingsState| {})
        };
        key_col = key_col.child(row().w_full().gap(6.0).center_y().child(input_box).child(show_btn).child(cancel_btn).child(save_btn));
        if let Some(err) = &s.key_error {
            key_col = key_col.child(text(err.clone()).key("settings-jev-error").font(fonts::caption(400.0)).color(p.fail));
        }
    } else if let Some(key) = s.key_file.as_ref().filter(|_| !key_outside(s)) {
        let shown = if s.key_revealed { key.clone() } else { mask_jev_key(key) };
        let mut key_line = row().w_full().gap(6.0).center_y()
            .child(text(shown).key("settings-jev-value").font(mono_125).color(p.ink).truncate().shrink().grow(1.0));
        if s.key_removing {
            // The Remove step: Keep and Remove in the icons' place, as tall as they are.
            // Return presses Keep: shaded as the default.
            let keep_btn = row().key("settings-jev-keep").h(crate::BUTTON).px(10.0).center_y().radius(6.0)
                .fill(p.hover)
                .border(1.0, p.line)
                .cursor(Cursor::Pointer)
                .on_press_tx(|s: &mut SettingsState, tx| keep_key(s, tx))
                .child(text("Keep").font(fonts::caption(400.0)).color(p.ink));
            let confirm_btn = row().key("settings-jev-confirm-remove").h(crate::BUTTON).px(10.0).center_y().radius(6.0)
                .border(1.0, p.line)
                .cursor(Cursor::Pointer)
                .on_press_tx(|s: &mut SettingsState, tx| confirm_remove_key(s, tx))
                .child(text("Remove").font(fonts::caption(400.0)).color(p.fail));
            key_line = key_line.child(keep_btn).child(confirm_btn);
        } else {
            let show_btn = icon_button(&p, "settings-jev-show", if s.key_revealed { "Hide key" } else { "Show key" }, &crate::icons::EYE, p.ink, s.key_revealed, |s: &mut SettingsState, tx| toggle_show_key(s, tx));
            let change_btn = icon_button(&p, "settings-jev-change", "Change key", &crate::icons::PENCIL, p.ink, false, |s: &mut SettingsState, tx| start_change_key(s, tx));
            let remove_btn = icon_button(&p, "settings-jev-remove", "Remove key", &crate::icons::TRASH_2, p.fail, false, |s: &mut SettingsState, tx| start_remove_key(s, tx));
            key_line = key_line.child(show_btn).child(change_btn).child(remove_btn);
        }
        key_col = key_col.child(key_line);
        if let Some(note) = &s.key_notice {
            key_col = key_col.child(text(note.clone()).key("settings-jev-notice").font(fonts::caption(400.0)).color(p.ink2));
        }
    } else if key_outside(s) {
        // No Change: a key saved here would not be the one in use while the environment's is.
        key_col = key_col.child(
            row().w_full().h(ROW).center_y()
                .child(text("Set outside the app").key("settings-jev-value").font(fonts::ui(400.0)).color(p.ink2).grow(1.0)),
        );
    } else {
        let change_btn = icon_button(&p, "settings-jev-change", "Change key", &crate::icons::PENCIL, p.ink, false, |s: &mut SettingsState, tx| start_change_key(s, tx));
        key_col = key_col.child(
            row().w_full().gap(6.0).center_y()
                .child(text("Not set").key("settings-jev-value").font(fonts::ui(400.0)).color(p.ink3).grow(1.0))
                .child(change_btn),
        );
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
        let input_box = row().grow(1.0).min_w(0.0).h(ROW).px(9.0).center_y().radius(6.0).fill(p.pane)
            .border(1.0, p.line)
            .child(folder_input);
        let cancel_btn = row().key("settings-folder-cancel").h(crate::BUTTON).px(10.0).center_y().radius(6.0)
            .border(1.0, p.line)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| {
                s.folder_editing = false;
                tx.blur();
            })
            .child(text("Cancel").font(fonts::caption(400.0)).color(p.ink));
        let save_btn = row().key("settings-folder-save").h(crate::BUTTON).px(12.0).center_y().radius(6.0)
            .fill(p.ink)
            .cursor(Cursor::Pointer)
            .on_press_tx(|s: &mut SettingsState, tx| commit_folder_edit(s, tx))
            .child(text("Save").font(fonts::caption(400.0)).color(p.ground));
        row().grow(1.0).min_w(0.0).gap(6.0).center_y().child(input_box).child(cancel_btn).child(save_btn)
    } else {
        let shown_dir = crate::sites::shorten_home(&s.new_sites_in);
        let change_btn = icon_button(&p, "settings-folder-change", "Change folder", &crate::icons::FOLDER, p.ink, false, |s: &mut SettingsState, tx| choose_new_sites_in(s, tx));
        row().grow(1.0).min_w(0.0).gap(6.0).center_y()
            .child(text(shown_dir).key("settings-folder-value").font(mono_125).color(p.ink).truncate().shrink().grow(1.0))
            .child(change_btn)
    };
    let mut sites_row = row().w_full().gap(16.0).center_y()
        .child(text("New sites").font(fonts::caption(400.0)).color(p.ink2).w(96.0))
        .child(sites_ctrl);
    if s.folder_editing && let Some(err) = &s.folder_error {
        sites_row = col().w_full().gap(4.0).child(sites_row).child(
            row().key("settings-folder-error").w_full().pl(112.0)
                .child(text(err.clone()).font(fonts::caption(400.0)).color(p.fail)),
        );
    }

    let body = col().key("settings-body").w_full().pt(18.0).px(22.0).pb(22.0).gap(14.0)
        .child(theme_row)
        .child(md_row)
        .child(el().w_full().h(1.0).fill(p.line))
        .child(drafting)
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

    crate::at_once(rune_kit::root(root, crate::tip::layer::<SettingsState>(&s.tips, &p)))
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
            .child(text(label).font(fonts::ui(400.0))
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

    #[test]
    fn a_rubric_md_with_no_theme_line_gets_one_on_top_and_keeps_every_byte() {
        let text = "::: sidebar side=left\n[Here](https://example.com)\n:::\n";
        assert_eq!(with_theme_line(text, "lantern"), format!("::: theme lantern\n\n{text}"));
        // A first line already blank needs no second.
        assert_eq!(with_theme_line("\n::: banner\n:::\n", "ledger"), "::: theme ledger\n\n::: banner\n:::\n");
        assert_eq!(with_theme_line("", "paper"), "::: theme paper\n");
        // Windows line endings stay Windows line endings.
        assert_eq!(with_theme_line("::: banner\r\n:::\r\n", "paper"), "::: theme paper\r\n\r\n::: banner\r\n:::\r\n");
    }

    #[test]
    fn the_theme_line_is_replaced_and_the_lines_around_it_are_kept() {
        let text = "# Notes, kept\n\n::: theme paper\n\n::: header\n- [Posts](/posts/)\n:::\n";
        assert_eq!(with_theme_line(text, "lantern"), "# Notes, kept\n\n::: theme lantern\n\n::: header\n- [Posts](/posts/)\n:::\n");
        // Its colons stay; a line with no name yet gets one.
        assert_eq!(with_theme_line("a\n:::: theme\nb", "ledger"), "a\n:::: theme ledger\nb");
        // An indented line is no theme line to the server, so it is not the one written.
        assert_eq!(with_theme_line("  ::: theme lantern\n::: theme paper\n", "ledger"), "  ::: theme lantern\n::: theme ledger\n");
        assert_eq!(with_theme_line(":::theme paper\r\nb\r\n", "ledger"), "::: theme ledger\r\nb\r\n");
    }

    #[test]
    fn front_matter_is_never_the_theme_line_and_a_new_line_goes_under_it() {
        assert_eq!(with_theme_line("---\nx: 1\n---\n::: banner\n:::\n", "ledger"), "---\nx: 1\n---\n::: theme ledger\n\n::: banner\n:::\n");
        assert_eq!(with_theme_line("---\nx: ::: theme no\n---\n\n::: theme paper\n", "ledger"), "---\nx: ::: theme no\n---\n\n::: theme ledger\n");
        assert_eq!(with_theme_line("+++\nx = 1\n+++", "ledger"), "+++\nx = 1\n+++\n::: theme ledger\n");
    }

    #[test]
    fn a_swapped_palette_and_words_go_with_the_old_theme() {
        assert_eq!(with_theme_line("::: theme terminal palette=gruvbox-dark\n\n::: banner\n:::\n", "paper"), "::: theme paper\n\n::: banner\n:::\n");
        assert_eq!(with_theme_line("::: theme warm and bookish\n", "folio"), "::: theme folio\n");
    }

    #[test]
    fn only_the_first_theme_line_outside_a_code_fence_changes() {
        let text = "```\n::: theme fenced\n```\n~~~~\n::: theme also\n~~~\n~~~~\n::: theme paper\n::: theme second\n";
        assert_eq!(
            with_theme_line(text, "lantern"),
            "```\n::: theme fenced\n```\n~~~~\n::: theme also\n~~~\n~~~~\n::: theme lantern\n::: theme second\n",
        );
        // Fences as the server reads them: four spaces, a tab, or a backtick in a backtick
        // fence's info string make none, and an indented closer of four spaces closes nothing.
        assert_eq!(with_theme_line("    ```\n::: theme paper\n", "ledger"), "    ```\n::: theme ledger\n");
        assert_eq!(with_theme_line("\t```\n::: theme paper\n", "ledger"), "\t```\n::: theme ledger\n");
        assert_eq!(with_theme_line("```a`b\n::: theme paper\n", "ledger"), "```a`b\n::: theme ledger\n");
        assert_eq!(with_theme_line("```\n    ```\n::: theme lantern\n```\n::: theme paper\n", "ledger"), "```\n    ```\n::: theme lantern\n```\n::: theme ledger\n");
        // `themes` and a part named otherwise are not the theme line.
        assert_eq!(with_theme_line("::: themes\n::: thematic\n", "paper"), "::: theme paper\n\n::: themes\n::: thematic\n");
    }

    #[test]
    fn the_theme_line_is_written_whole_and_a_missing_rubric_md_is_made() {
        let d = temp("theme-line");
        std::fs::write(d.join("rubric.md"), "::: theme paper palette=dracula\n\n::: banner\n:::\n").unwrap();
        write_theme_line(&d, "lantern", &[]).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("rubric.md")).unwrap(), "::: theme lantern\n\n::: banner\n:::\n");
        // No temporary file is left beside it.
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_file(d.join("rubric.md")).unwrap();
        write_theme_line(&d, "ledger", &[]).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("rubric.md")).unwrap(), "::: theme ledger\n");
        // A name that would break the line is refused and nothing is written.
        assert!(write_theme_line(&d, "two words", &[]).is_err());
        assert!(write_theme_line(&d, "a\nb", &[]).is_err());
        let piece = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert!(write_theme_line(&d, "ledger", &piece("palette", "a b")).is_err());
        assert!(write_theme_line(&d, "ledger", &piece("palette", "")).is_err());
        assert!(write_theme_line(&d, "ledger", &piece("look", "x")).is_err());
        assert!(write_theme_line(&d, "ledger", &piece("palette", "x=y")).is_err());
        assert_eq!(std::fs::read_to_string(d.join("rubric.md")).unwrap(), "::: theme ledger\n");
        // A palette is written after the name; the theme's own palette is no piece at all.
        std::fs::write(d.join("rubric.md"), "# kept\n\n::: theme ledger pairing=mono\n\n::: banner\n:::\n").unwrap();
        write_theme_line(&d, "ledger", &[("palette".into(), "moss".into()), ("pairing".into(), "mono".into())]).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("rubric.md")).unwrap(), "# kept\n\n::: theme ledger palette=moss pairing=mono\n\n::: banner\n:::\n");
        write_theme_line(&d, "ledger", &piece("pairing", "mono")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("rubric.md")).unwrap(), "# kept\n\n::: theme ledger pairing=mono\n\n::: banner\n:::\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rubric-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn settings_opens_centered_over_the_main_window() {
        // A 1400 by 900 point window at (100, 50), at scale 1 and at scale 2.
        assert_eq!(centered_over((100, 50), (1400, 900), 1.0), (100 + (1400 - 540) / 2, 50 + (900 - 724) / 2));
        assert_eq!(centered_over((200, 100), (2800, 1800), 2.0), (200 + (2800 - 1080) / 2, 100 + (1800 - 1448) / 2));
        // A main window shorter than Settings: its top, not above it.
        assert_eq!(centered_over((0, 0), (1400, 600), 1.0).1, 0);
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

impl crate::tip::HasTips for SettingsState {
    fn tips(&mut self) -> &mut crate::tip::Tips {
        &mut self.tips
    }
}

//! Sites (sitting 6, pictures 78–88): the persistent list of sites (`sites.json`), reading a
//! site's theme palette and newest post without starting its server, creating/opening/renaming/
//! removing sites, switching the active site (stopping the old site's process), and the full-
//! window Sites screen (`Ctrl+Shift+O` or the drawer's site header).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{Color, Cursor, El, FileDialogOptions, Key, KeyEvent, ResizeEdge, ScrollSpec, Spring, TextEdit, TextStyle, Transition, Tx, col, el, icon, row, text, text_input};
use serde::{Deserialize, Serialize};

use crate::panel::{Item, Panel, Row, Taken};
use crate::tip::{self, Tip};
use crate::state::{self, State};
use crate::theme::Palette;
use crate::{TITLE, fonts};

/// Panel id for a site tile's menu (`Rename`, `Show folder`, `Remove from list`, or `Folder missing`).
pub const TILE_MENU: &str = "sites-tile-menu";
pub const MENU_WIDTH: f32 = 220.0;
pub const MISSING_MENU_WIDTH: f32 = 240.0;

/// One site kept in `$XDG_CONFIG_HOME/rubric/sites.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteRecord {
    pub path: PathBuf,
    pub name: String,
    /// Unix timestamp in seconds when last opened.
    pub opened: u64,
    /// The folder Publish builds into, when one was chosen; `public/` in the site otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish: Option<PathBuf>,
}

/// Visual preview data for one site tile, read directly from disk without starting a server.
#[derive(Clone, Debug, PartialEq)]
pub struct TilePreview {
    pub path: PathBuf,
    pub name: String,
    pub missing: bool,
    pub updated: String,
    pub head: String,
    pub bg: Color,
    pub ink: Color,
    pub accent: Color,
    pub serif: bool,
}

/// What a chosen folder contains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderKind {
    Site(String),
    NotSite,
    Missing,
}

/// Why a manual-path fallback dialog was opened when no XDG portal FileChooser answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderPurpose {
    OpenFolder,
    FindFolder(usize),
}

/// Active modal sheet on the Sites screen.
#[derive(Clone, Debug)]
pub enum Sheet {
    NewSite {
        name: TextEdit,
        /// Parent folder (default `~/Sites`, changed via `Change…`).
        parent: PathBuf,
        /// Whether the writer explicitly chose a full folder or parent via `Change…` / manual field.
        custom_dir: Option<PathBuf>,
        /// Fallback path input when no portal answered `Change…`.
        editing_path: bool,
        path_edit: TextEdit,
        error: Option<String>,
    },
    NotASite {
        folder: PathBuf,
        error: Option<String>,
    },
    ManualFolder {
        purpose: FolderPurpose,
        edit: TextEdit,
        error: Option<String>,
    },
}

/// State owned by the Sites screen.
#[derive(Clone, Debug)]
pub struct Sites {
    pub open: bool,
    /// Config directory override (None uses `theme::config_dir()`).
    pub config_dir: Option<PathBuf>,
    /// Default base directory for New site (`~/Sites` unless overridden).
    pub default_parent: PathBuf,
    /// Persisted list of known sites (newest opened first).
    pub list: Vec<SiteRecord>,
    /// Live tile previews refreshed when Sites opens or changes.
    pub tiles: Vec<TilePreview>,
    /// Keyboard selection across tiles (`0` = New site, `1..=tiles.len()` = site tiles).
    pub selected: usize,
    /// Which tile index (`0` = New site, `1..` = site tiles) is hovered.
    pub hovered: Option<usize>,
    /// Which site tile (`0..tiles.len()`) has its `···` button hovered.
    pub more_hover: Option<usize>,
    pub open_btn_hover: bool,
    pub back_hover: bool,
    /// Tile index (`0..tiles.len()`) whose menu is open, and its laid-out anchor rect.
    pub menu_tile: Option<usize>,
    pub menu_rect: [f32; 4],
    /// Site tile rects recorded via `on_layout_tx` (`0..tiles.len()`).
    pub tile_rects: Vec<[f32; 4]>,
    /// A field's stand-in for a sheet's `on_edit` while no sheet holds that field.
    pub rename_edit: TextEdit,
    /// Active sheet (New site, Not a Rubric site, or ManualFolder portal fallback).
    pub sheet: Option<Sheet>,
    /// Whether `New site` sheet's Name field is focused (vs manual path field).
    pub sheet_error: Option<String>,
    /// The open site, taken out of the list with `Remove from list`: opening the Sites screen
    /// does not put it back.
    pub removed_open: Option<PathBuf>,
}

impl Default for Sites {
    fn default() -> Self {
        Sites {
            open: false,
            config_dir: None,
            default_parent: default_sites_dir(),
            list: Vec::new(),
            tiles: Vec::new(),
            selected: 0,
            hovered: None,
            more_hover: None,
            open_btn_hover: false,
            back_hover: false,
            menu_tile: None,
            menu_rect: [0.0; 4],
            tile_rects: Vec::new(),
            rename_edit: TextEdit::new(""),
            sheet: None,
            sheet_error: None,
            removed_open: None,
        }
    }
}

/// Default folder where New site places sites (`~/Sites`).
pub fn default_sites_dir() -> PathBuf {
    home_dir().unwrap_or_else(std::env::temp_dir).join("Sites")
}

/// The user's home directory (`$HOME`).
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// Expands a leading `~/` (or `~`) to `$HOME`.
pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home_dir().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

/// A folder typed by the writer: `~` expanded, and refused (`None`) unless the result is
/// absolute, so `my-site` or `~other/x` never lands beside wherever the app was started.
pub fn typed_folder(raw: &str) -> Option<PathBuf> {
    Some(expand_tilde(raw)).filter(|p| p.is_absolute())
}

/// What a field says under a typed folder that is not absolute.
pub const NOT_ABSOLUTE: &str = "Start the folder with / or ~/.";

/// Shortens `$HOME/...` to `~/...` for display.
pub fn shorten_home(path: &Path) -> String {
    if let Some(home) = home_dir()
        && let Ok(rel) = path.strip_prefix(&home)
    {
        if rel.as_os_str().is_empty() {
            return "~".into();
        }
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

/// Current Unix timestamp in seconds.
pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Path to `sites.json` inside `config_dir` (or `theme::config_dir()`).
pub fn list_path(config_dir: Option<&Path>) -> Option<PathBuf> {
    match config_dir {
        Some(d) => Some(d.join("sites.json")),
        None => crate::theme::config_dir().map(|d| d.join("sites.json")),
    }
}

/// Reads `sites.json`. If the file exists but does not parse, moves it aside to
/// `sites.json.corrupt` (never deleting it) and returns an empty list.
pub fn load_list(config_dir: Option<&Path>) -> Vec<SiteRecord> {
    let Some(path) = list_path(config_dir) else { return Vec::new() };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            eprintln!("sites: could not read {}: {e}", path.display());
            return Vec::new();
        }
    };
    match serde_json::from_str::<Vec<SiteRecord>>(&text) {
        Ok(mut list) => {
            dedup_and_sort(&mut list);
            list
        }
        Err(e) => {
            let aside = unique_corrupt_path(&path);
            let _ = std::fs::rename(&path, &aside);
            eprintln!("sites: {} did not parse ({e}); kept as {}", path.display(), aside.display());
            Vec::new()
        }
    }
}

fn unique_corrupt_path(path: &Path) -> PathBuf {
    let base = format!("{}.corrupt", path.file_name().unwrap_or_default().to_string_lossy());
    let first = path.with_file_name(&base);
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let cand = path.with_file_name(format!("{base}-{n}"));
        if !cand.exists() {
            return cand;
        }
        n += 1;
    }
}

/// Writes `sites.json` atomically.
pub fn save_list(config_dir: Option<&Path>, sites: &[SiteRecord]) -> io::Result<()> {
    let Some(path) = list_path(config_dir) else {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no config dir"));
    };
    // A list that could not be read (or, not parsing, could not be moved aside) is never written
    // over: the sites in it would be lost.
    match std::fs::read_to_string(&path) {
        Ok(t) if serde_json::from_str::<Vec<SiteRecord>>(&t).is_err() => {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "sites.json did not parse"));
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(sites).map_err(io::Error::other)? + "\n";
    crate::markdown::save(&path, &json)
}

fn norm_path(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b || norm_path(a) == norm_path(b)
}

fn dedup_and_sort(sites: &mut Vec<SiteRecord>) {
    sites.sort_by(|a, b| b.opened.cmp(&a.opened).then_with(|| a.name.cmp(&b.name)));
    let mut seen: Vec<PathBuf> = Vec::with_capacity(sites.len());
    sites.retain(|r| {
        let n = norm_path(&r.path);
        if seen.iter().any(|s| s == &n) {
            false
        } else {
            seen.push(n);
            true
        }
    });
}

/// Adds or updates a site in `sites` (a site added twice appears once) and keeps newest first.
pub fn upsert_site(sites: &mut Vec<SiteRecord>, path: PathBuf, name: String, opened: u64) {
    let norm = norm_path(&path);
    if let Some(existing) = sites.iter_mut().find(|r| same_path(&r.path, &norm)) {
        existing.path = norm;
        if !name.trim().is_empty() {
            existing.name = name;
        }
        existing.opened = opened.max(existing.opened);
    } else {
        sites.push(SiteRecord { path: norm, name, opened, publish: None });
    }
    dedup_and_sort(sites);
}

/// Removes a site from `sites` without touching any file on disk.
pub fn remove_site(sites: &mut Vec<SiteRecord>, path: &Path) -> bool {
    let before = sites.len();
    sites.retain(|r| !same_path(&r.path, path));
    sites.len() != before
}

/// Picks the site to open when starting with no arguments: the most recently opened site whose
/// folder still holds `rubric.md`, or `None` (which opens the Sites screen).
pub fn startup_site(sites: &[SiteRecord]) -> Option<PathBuf> {
    sites.iter()
        .find(|r| r.path.join("rubric.md").is_file())
        .map(|r| r.path.clone())
}

/// Classifies a folder for `Open folder…` and `New site`.
pub fn classify_folder(path: &Path) -> FolderKind {
    if path.join("rubric.md").is_file() {
        FolderKind::Site(read_site_name(path))
    } else if path.is_dir() {
        FolderKind::NotSite
    } else {
        FolderKind::Missing
    }
}

/// Reads a site's display name from `pages/_index.md`, else `hugo.toml`, else its folder name.
pub fn read_site_name(site: &Path) -> String {
    let index = site.join("pages/_index.md");
    if let Ok(raw) = std::fs::read_to_string(&index) {
        let (post, body) = crate::post::split(&raw);
        if let Some(d) = post.details() {
            let t = d.title.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        let fallback = state::title_of(&index, &body);
        if !fallback.is_empty() && fallback != "_index.md" {
            return fallback;
        }
    }
    if let Ok(toml) = std::fs::read_to_string(site.join("hugo.toml"))
        && let Some(t) = read_hugo_top_string(&toml, "title")
        && !t.trim().is_empty()
    {
        return t.trim().to_string();
    }
    site.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Site".into())
}

/// Reads a top-level string value (before any `[section]`) from `hugo.toml`.
pub fn read_hugo_top_string(toml: &str, key: &str) -> Option<String> {
    for raw in toml.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            break;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return parse_toml_string(v.trim());
        }
    }
    None
}

fn parse_toml_string(val: &str) -> Option<String> {
    if let Some(rest) = val.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                },
                other => out.push(other),
            }
        }
        return None;
    }
    if let Some(rest) = val.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    None
}

fn quote_toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Reads `<site>/hugo.toml`: a missing file is empty; any other error is returned, so nothing is
/// written over a file that could not be read.
pub fn read_hugo(site: &Path) -> io::Result<String> {
    match std::fs::read_to_string(site.join("hugo.toml")) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// Where the value at the start of `v` ends: after a closing quote, or before a `#` for a bare
/// value. `None` when a quoted value does not close on its line.
fn toml_value_end(v: &str) -> Option<usize> {
    let b = v.as_bytes();
    match b.first() {
        Some(b'"') => {
            let mut i = 1;
            while i < b.len() {
                match b[i] {
                    b'\\' => i += 2,
                    b'"' => return Some(i + 1),
                    _ => i += 1,
                }
            }
            None
        }
        Some(b'\'') => v[1..].find('\'').map(|i| i + 2),
        _ => Some(v.find('#').unwrap_or(v.len())),
    }
}

/// Rewrites ONLY the top-level `<key> = ...` line of a TOML file, preserving comments (a trailing
/// `# comment` on that line too), section order, line endings, and every other byte. Inserts
/// `<key> = "..."` before the first section if absent. Refuses, writing nothing, a quoted key
/// (`"title" =`) or a value over several lines, which it cannot edit safely.
pub fn rewrite_hugo_top_string(toml: &str, key: &str, value: &str) -> io::Result<String> {
    let eol = if toml.contains("\r\n") { "\r\n" } else { "\n" };
    let formatted = format!("{key} = {}", quote_toml_string(value));
    let mut out = String::with_capacity(toml.len() + formatted.len() + 4);
    let mut replaced = false;
    let mut in_section = false;
    let mut insert_pos = None;
    let mut pos = 0;

    while pos < toml.len() {
        let next = toml[pos..].find('\n').map_or(toml.len(), |i| pos + i + 1);
        let raw_line = &toml[pos..next];
        let line_eol = if raw_line.ends_with("\r\n") {
            "\r\n"
        } else if raw_line.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let body = &raw_line[..raw_line.len() - line_eol.len()];
        let trimmed = body.trim();
        if !in_section && trimmed.starts_with('[') {
            in_section = true;
            if !replaced && insert_pos.is_none() {
                insert_pos = Some(out.len());
            }
        }
        let pair = (!in_section && !trimmed.starts_with('#')).then(|| trimmed.split_once('=')).flatten();
        if let Some((k, _)) = pair
            && !replaced
            && [format!("\"{key}\""), format!("'{key}'")].iter().any(|q| k.trim() == q)
        {
            return Err(refused(&format!("hugo.toml names {key} in quotes.")));
        }
        if let Some((k, v)) = pair
            && !replaced
            && k.trim() == key
        {
            let v = v.trim_start();
            if v.starts_with("\"\"\"") || v.starts_with("'''") {
                return Err(refused(&format!("hugo.toml's {key} runs over several lines.")));
            }
            let Some(end) = toml_value_end(v) else {
                return Err(refused(&format!("hugo.toml's {key} runs over several lines.")));
            };
            let rest = v[end..].trim_end();
            let tail = if rest.trim_start().starts_with('#') { rest } else { "" };
            let after = &v[end..];
            let gap = &after[..after.len() - after.trim_start().len()];
            let indent_len = body.len() - body.trim_start().len();
            out.push_str(&body[..indent_len]);
            out.push_str(&formatted);
            if !tail.is_empty() {
                out.push_str(if gap.is_empty() { " " } else { gap });
                out.push_str(tail.trim_start());
            }
            out.push_str(line_eol);
            replaced = true;
        } else {
            out.push_str(raw_line);
        }
        pos = next;
    }

    if !replaced {
        let insertion = format!("{formatted}{eol}");
        match insert_pos {
            Some(at) => out.insert_str(at, &insertion),
            None => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push_str(eol);
                }
                out.push_str(&insertion);
            }
        }
    }
    Ok(out)
}

/// Renames a site: rewrites ONLY the home page's (`pages/_index.md`) `title:` and `hugo.toml`'s
/// top-level `title = ...`, leaving every other byte untouched. The folder keeps its name.
pub fn rename_site_on_disk(site: &Path, new_name: &str) -> io::Result<()> {
    let clean = crate::post::sanitize_single_line(new_name).trim().to_string();
    if clean.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "site name is empty"));
    }
    // hugo.toml is read and changed first: one it cannot edit safely stops the rename before
    // anything is written.
    let old_toml = read_hugo(site)?;
    let new_toml = rewrite_hugo_top_string(&old_toml, "title", &clean)?;
    rename_home_on_disk(site, &clean)?;
    if new_toml != old_toml {
        crate::markdown::save(&site.join("hugo.toml"), &new_toml)?;
    }
    Ok(())
}

/// Sets the home page's (`pages/_index.md`) `title:` on disk, making the page when it is missing.
pub fn rename_home_on_disk(site: &Path, name: &str) -> io::Result<()> {
    let index = site.join("pages/_index.md");
    if index.is_file() {
        let raw = std::fs::read_to_string(&index)?;
        let (mut post, body) = crate::post::split(&raw);
        if let Some(fm) = post.front_matter_mut() {
            fm.set_title(name);
            crate::markdown::save(&index, &post.join(&body))?;
        }
    } else {
        if let Some(parent) = index.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let fm = format!("---\ntitle: {}\n---\n", quote_toml_string(name));
        crate::markdown::save(&index, &fm)?;
    }
    Ok(())
}

fn walk_md(dir: &Path, f: &mut impl FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk_md(&p, f);
        } else if p.extension().and_then(|e| e.to_str()) == Some("md") {
            f(&p);
        }
    }
}

/// Reads the newest post's title from `<site>/pages/posts/` without starting the server.
pub fn newest_post_title(site: &Path) -> Option<String> {
    let posts_dir = site.join("pages/posts");
    let mut best: Option<(String, u64, String)> = None; // (date_key, mtime, title)
    walk_md(&posts_dir, &mut |path| {
        let Ok(raw) = std::fs::read_to_string(path) else { return };
        let (post, body) = crate::post::split(&raw);
        let (title, date) = match post.details() {
            Some(d) => {
                let t = d.title.trim();
                let title = if t.is_empty() { "Untitled".to_string() } else { t.to_string() };
                (title, d.date.clone().unwrap_or_default())
            }
            None => (state::title_of(path, &body), String::new()),
        };
        let mtime = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let replace = match &best {
            None => true,
            Some((bd, bm, _)) => (date.as_str(), mtime) > (bd.as_str(), *bm),
        };
        if replace {
            best = Some((date, mtime, title));
        }
    });
    best.map(|(_, _, t)| t)
}

/// Default repo root (`app/`'s parent), used to locate `catalogs/universal/` and `src/cli.ts`.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Helper to construct an opaque sRGB `Color`.
fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}

/// Reads a site's theme colors `(bg, ink, accent, serif)` from its catalog's generated palette
/// CSS without starting the server. Falls back to Paper if any file is absent.
pub fn read_theme_preview(site: &Path, default_catalog: Option<&Path>) -> (Color, Color, Color, bool) {
    let paper = (rgb(0.976, 0.965, 0.937), rgb(0.133, 0.118, 0.098), rgb(0.604, 0.204, 0.071), true);
    let theme_name = read_site_theme_name(site).unwrap_or_else(|| "paper".into());
    let catalog = resolve_catalog_dir(site, default_catalog);
    let Some(catalog) = catalog else { return paper };

    let (palette_name, pairing_name) = theme_pieces(&catalog, &theme_name)
        .unwrap_or_else(|| (theme_name.clone(), String::new()));
    let css_path = catalog.join("assets/css/palettes").join(format!("{palette_name}.css"));
    let Ok(css) = std::fs::read_to_string(&css_path) else { return paper };

    let bg = css_var_color(&css, "--paper").unwrap_or(paper.0);
    let ink = css_var_color(&css, "--ink").unwrap_or(paper.1);
    let accent = css_var_color(&css, "--accent").unwrap_or(paper.2);
    let serif = pairing_is_serif(&pairing_name);
    (bg, ink, accent, serif)
}

fn read_site_theme_name(site: &Path) -> Option<String> {
    if let Ok(rubric) = std::fs::read_to_string(site.join("rubric.md")) {
        for line in rubric.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix(":::") {
                let rest = rest.trim();
                if let Some(after) = rest.strip_prefix("theme").filter(|r| r.starts_with([' ', '\t']))
                    && let Some(word) = after.split_whitespace().next()
                {
                    return Some(word.to_string());
                }
            }
        }
    }
    if let Ok(toml) = std::fs::read_to_string(site.join("hugo.toml")) {
        let mut in_rubric = false;
        for raw in toml.lines() {
            let line = raw.trim();
            if line.starts_with('[') {
                in_rubric = line == "[params.rubric]";
                continue;
            }
            if in_rubric
                && let Some((k, v)) = line.split_once('=')
                && k.trim() == "theme"
                && let Some(val) = parse_toml_string(v.trim())
            {
                return Some(val);
            }
        }
    }
    None
}

fn resolve_catalog_dir(site: &Path, default_catalog: Option<&Path>) -> Option<PathBuf> {
    if let Ok(toml) = std::fs::read_to_string(site.join("hugo.toml"))
        && let Some(dir) = read_hugo_top_string(&toml, "themesDir")
        && let Some(theme) = read_hugo_top_string(&toml, "theme")
    {
        let base = if Path::new(&dir).is_absolute() { PathBuf::from(dir) } else { site.join(dir) };
        let cand = base.join(theme);
        if cand.join("assets/css/palettes").is_dir() {
            return Some(cand);
        }
    }
    if let Some(c) = default_catalog && c.join("assets/css/palettes").is_dir() {
        return Some(c.to_path_buf());
    }
    let fallback = repo_root().join("catalogs/universal");
    fallback.join("assets/css/palettes").is_dir().then_some(fallback)
}

/// A theme's palette and pairing, from the catalog's `themes.yaml`. An old name in
/// `theme-aliases.yaml` (`hyde-red: { theme: hyde, palette: hyde-red }`) is its theme's, in the
/// alias's palette when it names one.
fn theme_pieces(catalog: &Path, theme: &str) -> Option<(String, String)> {
    let themes = catalog.join("themes.yaml");
    if let Some(found) = read_theme_pieces(&themes, theme) {
        return Some(found);
    }
    let (target, palette) = read_theme_alias(&catalog.join("theme-aliases.yaml"), theme)?;
    let (own, pairing) = read_theme_pieces(&themes, &target)?;
    Some((palette.unwrap_or(own), pairing))
}

/// An old theme name's line in `theme-aliases.yaml`: its theme, and its palette if it names one.
fn read_theme_alias(yaml_path: &Path, name: &str) -> Option<(String, Option<String>)> {
    let text = std::fs::read_to_string(yaml_path).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
    let body = line.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut theme = None;
    let mut palette = None;
    for field in body.split(',') {
        let (k, v) = field.split_once(':')?;
        match k.trim() {
            "theme" => theme = Some(v.trim().to_string()),
            "palette" => palette = Some(v.trim().to_string()),
            _ => {}
        }
    }
    Some((theme?, palette))
}

fn read_theme_pieces(yaml_path: &Path, theme: &str) -> Option<(String, String)> {
    let text = std::fs::read_to_string(yaml_path).ok()?;
    let mut in_theme = false;
    let mut palette = None;
    let mut pairing = None;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !raw.starts_with([' ', '\t']) {
            if in_theme {
                break;
            }
            if let Some(name) = trimmed.strip_suffix(':') && name == theme {
                in_theme = true;
            }
            continue;
        }
        if in_theme {
            if let Some(v) = trimmed.strip_prefix("palette:") {
                palette = Some(v.trim().to_string());
            } else if let Some(v) = trimmed.strip_prefix("pairing:") {
                pairing = Some(v.trim().to_string());
            }
        }
    }
    Some((palette?, pairing.unwrap_or_default()))
}

fn css_var_color(css: &str, name: &str) -> Option<Color> {
    for raw in css.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix(name)
            && let Some(rest) = rest.trim_start().strip_prefix(':')
        {
            let val = rest.trim().trim_end_matches(';').trim();
            if let Some(c) = parse_hex_color(val) {
                return Some(c);
            }
        }
    }
    None
}

fn parse_hex_color(s: &str) -> Option<Color> {
    let hex = s.strip_prefix('#')?;
    let (r, g, b) = match hex.len() {
        6 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ),
        3 => {
            let n = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok().map(|v| v * 17);
            (n(0)?, n(1)?, n(2)?)
        }
        _ => return None,
    };
    Some(rgb(f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0))
}

fn pairing_is_serif(pairing: &str) -> bool {
    let p = pairing.to_ascii_lowercase();
    p.is_empty()
        || p.contains("serif")
        || p.contains("literata")
        || p.contains("garamond")
        || p.contains("newsreader")
        || p.contains("editorial")
        || p.contains("book")
        || p.contains("georgia")
        || p.contains("baskerville")
        || p.contains("palatino")
}

/// Builds a `TilePreview` for `rec` by reading disk files directly.
pub fn preview_of(rec: &SiteRecord, catalog: Option<&Path>) -> TilePreview {
    let missing = !rec.path.join("rubric.md").is_file();
    if missing {
        return TilePreview {
            path: rec.path.clone(),
            name: rec.name.clone(),
            missing: true,
            updated: "Folder missing".into(),
            head: rec.name.clone(),
            bg: rgb(0.45, 0.45, 0.45),
            ink: rgb(0.95, 0.95, 0.95),
            accent: rgb(0.75, 0.75, 0.75),
            serif: false,
        };
    }
    let name = read_site_name(&rec.path);
    let updated = String::new();
    let head = newest_post_title(&rec.path).unwrap_or_else(|| name.clone());
    let (bg, ink, accent, serif) = read_theme_preview(&rec.path, catalog);
    TilePreview { path: rec.path.clone(), name, missing: false, updated, head, bg, ink, accent, serif }
}

/// Refreshes `s.sites.tiles` from `s.sites.list` (also refreshing names from disk).
pub fn refresh_tiles(s: &mut State) {
    let catalog = repo_root().join("catalogs/universal");
    let cat_ref = catalog.is_dir().then_some(catalog.as_path());
    let mut tiles = Vec::with_capacity(s.sites.list.len());
    for rec in &mut s.sites.list {
        let tile = preview_of(rec, cat_ref);
        if !tile.missing && rec.name != tile.name {
            rec.name = tile.name.clone();
        }
        tiles.push(tile);
    }
    s.sites.tiles = tiles;
    s.sites.tile_rects.resize(s.sites.tiles.len(), [0.0; 4]);
    let max_sel = s.sites.tiles.len();
    if s.sites.selected > max_sel {
        s.sites.selected = max_sel;
    }
}

/// Records `site` in `s.sites.list` and persists `sites.json`.
pub fn remember_site(s: &mut State, site: &Path) {
    let name = read_site_name(site);
    let cfg = s.sites.config_dir.clone();
    if s.sites.list.is_empty() {
        s.sites.list = load_list(cfg.as_deref());
    }
    upsert_site(&mut s.sites.list, site.to_path_buf(), name, now_secs());
    let _ = save_list(cfg.as_deref(), &s.sites.list);
}

/// The folder kept for Publish for `site` in `sites.json`, if one was chosen.
pub fn publish_folder(s: &State, site: &Path) -> Option<PathBuf> {
    let from = |list: &[SiteRecord]| list.iter().find(|r| same_path(&r.path, site)).and_then(|r| r.publish.clone());
    if s.sites.list.is_empty() { from(&load_list(s.sites.config_dir.as_deref())) } else { from(&s.sites.list) }
}

/// Keeps `folder` as `site`'s Publish folder in `sites.json`.
pub fn set_publish_folder(s: &mut State, site: &Path, folder: PathBuf) {
    let cfg = s.sites.config_dir.clone();
    if s.sites.list.is_empty() {
        s.sites.list = load_list(cfg.as_deref());
    }
    if !s.sites.list.iter().any(|r| same_path(&r.path, site)) {
        upsert_site(&mut s.sites.list, site.to_path_buf(), read_site_name(site), now_secs());
    }
    if let Some(r) = s.sites.list.iter_mut().find(|r| same_path(&r.path, site)) {
        r.publish = Some(folder);
    }
    let _ = save_list(cfg.as_deref(), &s.sites.list);
}

/// Opens a folder in the OS file manager (`xdg-open` on Linux, `open` on macOS).
pub fn show_folder(path: &Path) {
    let cmd = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = spawn_reaped(Command::new(cmd).arg(path));
}

/// Opens an `http` or `https` address in the browser; anything else is not opened.
pub fn open_url(url: &str) -> bool {
    if !opens_as_url(url) {
        return false;
    }
    let cmd = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    spawn_reaped(Command::new(cmd).arg(url)).is_ok()
}

/// An address `open_url` hands to the browser: `http://` or `https://` and a host.
pub fn opens_as_url(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/') && !r.chars().any(char::is_whitespace))
}

/// An address a link in the page hands to the system browser: one `opens_as_url` takes, or
/// `mailto:` and an address with no space or control character in it.
pub fn opens_in_browser(url: &str) -> bool {
    if opens_as_url(url) {
        return true;
    }
    url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:"))
        && url.len() > 7
        && !url[7..].starts_with('-')
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Opens a link from the page in the system browser (or mail program); anything
/// `opens_in_browser` refuses is not opened.
pub fn open_in_browser(url: &str) -> bool {
    if !opens_in_browser(url) {
        return false;
    }
    let cmd = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    spawn_reaped(Command::new(cmd).arg(url)).is_ok()
}

/// Starts `cmd` and waits for it on a thread of its own, so it never lingers as a zombie and the
/// app never waits on it.
/// Returns the child's pid and the waiting thread.
pub fn spawn_reaped(cmd: &mut Command) -> io::Result<(u32, std::thread::JoinHandle<()>)> {
    let mut child = cmd.spawn()?;
    let pid = child.id();
    Ok((pid, std::thread::spawn(move || {
        let _ = child.wait();
    })))
}

/// Runs `rubric new <folder>` via `bun src/cli.ts new <folder>`, then applies `name` if non-empty.
pub fn run_new_site(repo: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    if let Some(parent) = folder.parent()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
    }
    let out = Command::new("bun")
        .arg(repo.join("src/cli.ts"))
        .arg("new")
        .arg(folder)
        .current_dir(repo)
        .output()
        .map_err(|e| format!("Could not run rubric new: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "Could not make a site in this folder.".into() } else { err });
    }
    let created = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let clean = crate::post::sanitize_single_line(name).trim().to_string();
    if !clean.is_empty() {
        let _ = rename_site_on_disk(&created, &clean);
    }
    Ok(created)
}

/// Opens the Sites screen, closing the drawer and panels and parking the native web view.
pub fn open(s: &mut State, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    crate::site_theme::leave(s, tx);
    crate::parts::leave(s, tx);
    crate::look::close_panels(s);
    crate::drawer::close_no_focus(s, tx);
    crate::settings::close_site_settings(s);
    s.view_slide.set(None);
    let cfg = s.sites.config_dir.clone();
    s.sites.list = load_list(cfg.as_deref());
    if let Some(cur) = s.current_site.clone()
        && cur.join("rubric.md").is_file()
        && !s.sites.removed_open.as_deref().is_some_and(|r| same_path(r, &cur))
    {
        upsert_site(&mut s.sites.list, cur.clone(), read_site_name(&cur), now_secs());
        let _ = save_list(cfg.as_deref(), &s.sites.list);
    }
    refresh_tiles(s);
    s.sites.open = true;
    s.sites.hovered = None;
    s.sites.more_hover = None;
    s.sites.menu_tile = None;
    s.sites.sheet = None;
    s.sites.sheet_error = None;
    // Focus the currently open site's tile if present, else tile 0 (New site).
    s.sites.selected = s.current_site.as_ref()
        .and_then(|cur| s.sites.tiles.iter().position(|t| same_path(&t.path, cur)).map(|i| i + 1))
        .unwrap_or(0);
    // Park the native web view off-window immediately (as in writing only) and snap the window
    // without crossfading writing elements over the Sites grid.
    state::park_page_now(s, tx.scale());
    tx.instant();
    tx.blur();
}

/// Closes the Sites screen and returns to the currently open post (when one is open).
pub fn close(s: &mut State, tx: &mut Tx) {
    if !s.sites.open || s.current_site.is_none() {
        return;
    }
    tx.color_motion(Spring::NONE);
    close_menu(s);
    s.sites.sheet = None;
    s.sites.open = false;
    tx.instant();
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// Closes any open tile menu on the Sites screen.
pub fn close_menu(s: &mut State) {
    if s.panels.first().is_some_and(|p| p.id == TILE_MENU) {
        s.panels.clear();
    }
    s.sites.menu_tile = None;
    s.sites.more_hover = None;
}

/// Whether a site tile menu is currently open.
pub fn menu_open(s: &State) -> bool {
    s.sites.open && s.panels.first().is_some_and(|p| p.id == TILE_MENU)
}

/// Switches the app to `target_site`: saves the open post (and runs one-time untitled rename),
/// tells the old site's server it is leaving (`rubric/leave`) and stops the old client, notifies
/// `on_switch_site` to start the new one, updates `sites.json`, and exits the Sites screen.
pub fn switch_to_site(s: &mut State, target_site: PathBuf, tx: &mut Tx) -> bool {
    let target = norm_path(&target_site);
    if !target.join("rubric.md").is_file() {
        return false;
    }
    // Choosing the already-open site simply returns to it.
    if s.current_site.as_ref().is_some_and(|cur| same_path(cur, &target)) && !s.waiting_for_page {
        close(s, tx);
        return true;
    }
    // Save open post before leaving the old site; refuse to switch if save fails or conflicts.
    if s.current_site.is_some() && !s.waiting_for_page && crate::posts::prepare_leave(s, Some(tx)).is_err() {
        close(s, tx);
        return false;
    }

    let old_site = s.current_site.clone();
    if let Some(c) = s.client.take() {
        if !s.waiting_for_page && !s.uri.is_empty() {
            crate::state::did_close(&c, s);
        }
        // Done with the old site: its process stops if no other editor (Neovim) is on it.
        c.notify("rubric/leave", serde_json::Value::Null);
        c.stop();
    }

    // Record in sites.json (a site chosen again is back in the list).
    s.sites.removed_open = None;
    let name = read_site_name(&target);
    let cfg = s.sites.config_dir.clone();
    upsert_site(&mut s.sites.list, target.clone(), name.clone(), now_secs());
    let _ = save_list(cfg.as_deref(), &s.sites.list);

    // Reset document + site-bound state and wait for the new site's `rubric/pages`.
    crate::look::close_panels(s);
    close_menu(s);
    s.sites.sheet = None;
    s.sites.open = false;
    tx.instant();
    s.current_site = Some(target.clone());
    s.site_gen = s.site_gen.wrapping_add(1);
    s.path = target.clone();
    s.uri.clear();
    s.waiting_for_page = true;
    s.site_failed = false;
    // Answers Settings is waiting on belong to the old site's server.
    s.settings_harnesses_req = None;
    s.settings_drafter_req = None;
    s.settings_set_drafter_req = None;
    s.tool_models_reqs.clear();
    s.settings_models_loading = false;
    s.jev_key_req = None;
    s.jev_key_source = None;
    s.post = crate::post::Post::Raw;
    s.pages_req = None;
    s.site_pages = None;
    crate::links::reset(s);
    crate::rubric::reset(s);
    crate::parts::reset(s);
    // The old site's address, time, problems and any answer still owed are its own.
    crate::publish::reset(s);
    s.drawer.tag = None;
    s.drawer.tags_open = false;
    s.page_url = None;
    s.page_problem = None;
    s.hugo_retrying = false;
    s.page_path = None;
    s.page_at = None;
    s.link_pending = None;
    if let Some(page) = &s.page {
        page.send(crate::page::PageCmd::Load("about:blank".into()));
    }
    s.unsaved_kept = None;
    s.unsaved_remove_on_save = None;
    s.disk_conflict = false;
    s.save_error = None;
    s.title = name;
    s.edit = TextEdit::new("");
    crate::state::vim_new_text(s);
    s.title_edit = TextEdit::new("");
    s.saved.clear();
    s.spans.clear();
    s.drafts.clear();
    s.draft_marks.clear();
    s.draft_boxes.clear();

    let site_gen = s.site_gen;
    if let Some(cb) = &s.on_switch_site {
        cb(old_site, target, site_gen);
    }
    true
}

/// Computes the target folder for `Sheet::NewSite` from `name`, `parent`, and `custom_dir`.
pub fn new_site_folder(name: &str, parent: &Path, custom_dir: Option<&Path>) -> PathBuf {
    let slug = crate::posts::slug_from_title(name);
    let folder_name = if slug.is_empty() { "new-site" } else { &slug };
    match custom_dir {
        Some(dir) => dir.to_path_buf(),
        None => parent.join(folder_name),
    }
}

/// Opens the New site sheet.
pub fn open_new_site_sheet(s: &mut State, tx: &mut Tx) {
    close_menu(s);
    s.sites.sheet = Some(Sheet::NewSite {
        name: TextEdit::new(""),
        parent: s.sites.default_parent.clone(),
        custom_dir: None,
        editing_path: false,
        path_edit: TextEdit::new(""),
        error: None,
    });
    tx.focus("sites-new-name", false);
}

/// Opens the system folder picker for `Open folder…` (falling back to an inline path field when
/// no XDG portal answers).
pub fn open_folder_dialog(s: &mut State, tx: &mut Tx) {
    close_menu(s);
    let dir = s.sites.default_parent.clone();
    let opts = FileDialogOptions {
        title: "Open site folder".into(),
        directory: dir.is_dir().then_some(dir),
        ..Default::default()
    };
    tx.open_folder(opts, |s: &mut State, res, tx| match res {
        Ok(Some(path)) => handle_folder_picked(s, FolderPurpose::OpenFolder, path, tx),
        Ok(None) => {}
        Err(_) => open_manual_folder(s, FolderPurpose::OpenFolder, tx),
    });
}

/// Opens the system folder picker for `Find folder…` on a missing site tile (with manual fallback).
pub fn find_folder_dialog(s: &mut State, idx: usize, tx: &mut Tx) {
    close_menu(s);
    let dir = s.sites.tiles.get(idx).and_then(|t| t.path.parent().map(Path::to_path_buf))
        .filter(|p| p.is_dir())
        .or_else(|| s.sites.default_parent.is_dir().then(|| s.sites.default_parent.clone()));
    let opts = FileDialogOptions {
        title: "Find site folder".into(),
        directory: dir,
        ..Default::default()
    };
    tx.open_folder(opts, move |s: &mut State, res, tx| match res {
        Ok(Some(path)) => handle_folder_picked(s, FolderPurpose::FindFolder(idx), path, tx),
        Ok(None) => {}
        Err(_) => open_manual_folder(s, FolderPurpose::FindFolder(idx), tx),
    });
}

/// Opens the folder picker for New site's `Kept in` `Change…` button (with manual fallback).
pub fn change_new_site_folder(s: &mut State, tx: &mut Tx) {
    let dir = match &s.sites.sheet {
        Some(Sheet::NewSite { parent, custom_dir, .. }) => {
            custom_dir.clone().unwrap_or_else(|| parent.clone())
        }
        _ => s.sites.default_parent.clone(),
    };
    let opts = FileDialogOptions {
        title: "Choose folder for new site".into(),
        directory: dir.is_dir().then_some(dir),
        ..Default::default()
    };
    tx.open_folder(opts, |s: &mut State, res, tx| match res {
        Ok(Some(chosen)) => {
            if let Some(Sheet::NewSite { parent, custom_dir, editing_path, error, .. }) = &mut s.sites.sheet {
                if chosen.join("rubric.md").is_file() {
                    *custom_dir = Some(chosen);
                } else {
                    *parent = chosen;
                    *custom_dir = None;
                }
                *editing_path = false;
                *error = None;
            }
        }
        Ok(None) => {}
        Err(_) => {
            if let Some(Sheet::NewSite { name, parent, custom_dir, editing_path, path_edit, .. }) = &mut s.sites.sheet {
                let cur = new_site_folder(&name.text, parent, custom_dir.as_deref());
                *path_edit = TextEdit::new(shorten_home(&cur));
                let end = path_edit.text.len();
                path_edit.set_caret(end);
                *editing_path = true;
                tx.focus("sites-new-path", false);
            }
        }
    });
}

/// Opens the inline manual-folder fallback sheet when no portal answers.
pub fn open_manual_folder(s: &mut State, purpose: FolderPurpose, tx: &mut Tx) {
    let initial = shorten_home(&s.sites.default_parent);
    let mut edit = TextEdit::new(initial);
    let end = edit.text.len();
    edit.set_caret(end);
    s.sites.sheet = Some(Sheet::ManualFolder { purpose, edit, error: None });
    tx.focus("sites-manual-folder", false);
}

/// Handles a chosen folder path from `Tx::open_folder` or the manual-path fallback.
/// The manual folder field's Open: a folder that is not absolute is refused in the field.
pub fn submit_manual_folder(s: &mut State, purpose: FolderPurpose, typed: &str, tx: &mut Tx) {
    match typed_folder(typed) {
        Some(p) => handle_folder_picked(s, purpose, p, tx),
        None => {
            if let Some(Sheet::ManualFolder { error, .. }) = &mut s.sites.sheet {
                *error = Some(NOT_ABSOLUTE.into());
            }
        }
    }
}

pub fn handle_folder_picked(s: &mut State, purpose: FolderPurpose, path: PathBuf, tx: &mut Tx) {
    match purpose {
        FolderPurpose::OpenFolder => match classify_folder(&path) {
            FolderKind::Site(_) => {
                s.sites.sheet = None;
                switch_to_site(s, path, tx);
            }
            FolderKind::NotSite => {
                s.sites.sheet = Some(Sheet::NotASite { folder: path, error: None });
            }
            FolderKind::Missing => {
                if let Some(Sheet::ManualFolder { error, .. }) = &mut s.sites.sheet {
                    *error = Some("That folder does not exist.".into());
                }
            }
        },
        FolderPurpose::FindFolder(idx) => {
            if !path.join("rubric.md").is_file() {
                s.sites.sheet = Some(Sheet::NotASite { folder: path, error: None });
                return;
            }
            let old_path = s.sites.tiles.get(idx).map(|t| t.path.clone());
            if let Some(old) = old_path {
                remove_site(&mut s.sites.list, &old);
            }
            let name = read_site_name(&path);
            let cfg = s.sites.config_dir.clone();
            upsert_site(&mut s.sites.list, path.clone(), name, now_secs());
            let _ = save_list(cfg.as_deref(), &s.sites.list);
            s.sites.sheet = None;
            refresh_tiles(s);
            switch_to_site(s, path, tx);
        }
    }
}

/// Submits the New site sheet: opens an existing site if `Already a site`, else runs `rubric new`
/// and opens the new site.
pub fn submit_new_site(s: &mut State, tx: &mut Tx) {
    let (name_str, target) = match &mut s.sites.sheet {
        Some(Sheet::NewSite { name, parent, custom_dir, editing_path, path_edit, error }) => {
            let folder = if *editing_path && !path_edit.text.trim().is_empty() {
                match typed_folder(&path_edit.text) {
                    Some(f) => f,
                    None => {
                        *error = Some(NOT_ABSOLUTE.into());
                        return;
                    }
                }
            } else {
                new_site_folder(&name.text, parent, custom_dir.as_deref())
            };
            (name.text.trim().to_string(), folder)
        }
        _ => return,
    };

    // Picture 83: folder already holds a Rubric site -> Open it.
    if target.join("rubric.md").is_file() {
        switch_to_site(s, target, tx);
        return;
    }

    let repo = repo_root();
    match run_new_site(&repo, &target, &name_str) {
        Ok(created) => {
            s.sites.sheet = None;
            // A site just made: its look is chosen first.
            if switch_to_site(s, created, tx) {
                s.site_theme.open_when_ready = true;
            }
        }
        Err(msg) => {
            if let Some(Sheet::NewSite { error, .. }) = &mut s.sites.sheet {
                *error = Some(msg);
            }
        }
    }
}

/// Runs `Make a site here` from the `Not a Rubric site` sheet (Picture 84).
pub fn make_site_here(s: &mut State, tx: &mut Tx) {
    let folder = match &s.sites.sheet {
        Some(Sheet::NotASite { folder, .. }) => folder.clone(),
        _ => return,
    };
    let repo = repo_root();
    match run_new_site(&repo, &folder, "") {
        Ok(created) => {
            s.sites.sheet = None;
            // A site just made: its look is chosen first.
            if switch_to_site(s, created, tx) {
                s.site_theme.open_when_ready = true;
            }
        }
        Err(msg) => {
            if let Some(Sheet::NotASite { error, .. }) = &mut s.sites.sheet {
                *error = Some(msg);
            }
        }
    }
}

/// Opens the site tile menu (`···`) for `s.sites.tiles[idx]`.
pub fn open_tile_menu(s: &mut State, idx: usize, tx: &mut Tx) {
    let Some(tile) = s.sites.tiles.get(idx).cloned() else { return };
    tx.color_motion(Spring::NONE);
    s.sites.sheet = None;
    s.sites.menu_tile = Some(idx);

    let panel = if tile.missing {
        let short = shorten_home(&tile.path);
        Panel::new(TILE_MENU, "Folder missing", MISSING_MENU_WIDTH, vec![
            Row::Title("Folder missing".into()),
            Row::Text(format!("{short} is gone.")),
            Row::Item(Item::new("find", "Find folder…")),
            Row::Sep,
            Row::Item(Item::new("remove", "Remove from list")),
        ])
    } else {
        Panel::new(TILE_MENU, "Site", MENU_WIDTH, vec![
            Row::Item(Item::new("show", "Show folder")),
            Row::Sep,
            Row::Item(Item::new("remove", "Remove from list")),
        ])
    };
    let w = panel.width;
    let h = panel.height();
    let tr = s.sites.tile_rects.get(idx).copied().unwrap_or([72.0, TITLE + 140.0, 234.0, 210.0]);
    let x = (tr[0] + tr[2] - w).clamp(8.0, (s.width - w - 8.0).max(8.0));
    let below = tr[1] + tr[3] + 4.0;
    let y = if below + h <= s.height - 8.0 {
        below
    } else {
        (tr[1] - h - 4.0).clamp(TITLE + 8.0, (s.height - h - 8.0).max(TITLE + 8.0))
    };
    s.sites.menu_rect = [x, y, w, h];
    s.panels = vec![panel];
}

/// Handles actions from `TILE_MENU`.
pub fn act(s: &mut State, taken: Taken, tx: &mut Tx) {
    let Some(idx) = s.sites.menu_tile else {
        close_menu(s);
        return;
    };
    let Some(tile) = s.sites.tiles.get(idx).cloned() else {
        close_menu(s);
        return;
    };
    match taken {
        Taken::Chose(row) => match row.as_str() {
            "show" => {
                close_menu(s);
                show_folder(&tile.path);
            }
            "find" => {
                find_folder_dialog(s, idx, tx);
            }
            "remove" => {
                close_menu(s);
                let cfg = s.sites.config_dir.clone();
                if s.current_site.as_deref().is_some_and(|cur| same_path(cur, &tile.path)) {
                    s.sites.removed_open = Some(tile.path.clone());
                }
                remove_site(&mut s.sites.list, &tile.path);
                let _ = save_list(cfg.as_deref(), &s.sites.list);
                refresh_tiles(s);
            }
            _ => close_menu(s),
        },
        Taken::Closed | Taken::Passed => close_menu(s),
        _ => {}
    }
}

/// Key handler for inputs inside New site / ManualFolder sheets.
pub fn sheet_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if crate::toolbar::shortcut(ev) == Some(crate::toolbar::Shortcut::CloseWindow) {
        return crate::toolbar::key(s, ev, tx);
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        match ev.key {
            Key::Escape => {
                close_sheet(s, tx);
                return true;
            }
            Key::Enter => {
                match s.sites.sheet.clone() {
                    Some(Sheet::NewSite { .. }) => submit_new_site(s, tx),
                    Some(Sheet::ManualFolder { purpose, edit, .. }) => submit_manual_folder(s, purpose, &edit.text, tx),
                    Some(Sheet::NotASite { .. }) => make_site_here(s, tx),
                    None => {}
                }
                return true;
            }
            _ => {}
        }
    }
    false
}


/// Closes the sheet open on Sites, creating and opening nothing: Esc, and its Cancel.
pub fn close_sheet(s: &mut State, tx: &mut Tx) {
    s.sites.sheet = None;
    tx.blur();
}

/// A sheet's foot: a quiet Cancel, then its primary button, at the right.
fn sheet_foot(p: &Palette, primary: El) -> El {
    let cancel = row().key("sites-sheet-cancel")
        .h(crate::BUTTON).px(14.0).radius(6.0).center()
        .border(1.0, p.line)
        .role("button").label("Cancel")
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut State, tx: &mut rune::Tx| close_sheet(s, tx))
        .child(text("Cancel").font(fonts::ui(400.0)).color(p.ink));
    row().w_full().justify_end().gap(8.0).child(cancel).child(primary)
}

/// Handles every key while the Sites screen is open.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.sites.open {
        return false;
    }
    tx.color_motion(Spring::NONE);
    if s.sites.sheet.is_some() {
        return sheet_key(s, ev, tx);
    }
    if menu_open(s) {
        if ev.key == Key::Escape && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
            close_menu(s);
            return true;
        }
        let _ = crate::look::key(s, ev, tx);
        if s.panels.is_empty() {
            s.sites.menu_tile = None;
        }
        return true;
    }
    if let Some(sc) = crate::toolbar::shortcut(ev) {
        use crate::toolbar::Shortcut;
        return match sc {
            Shortcut::CloseWindow | Shortcut::Settings => crate::toolbar::key(s, ev, tx),
            Shortcut::Sites => {
                close(s, tx);
                true
            }
            _ => true,
        };
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return true;
    }
    let total = if s.sites.tiles.is_empty() { 0 } else { s.sites.tiles.len() + 1 };
    match ev.key {
        Key::Escape => {
            close(s, tx);
        }
        Key::Left if total > 0 => {
            s.sites.selected = s.sites.selected.saturating_sub(1);
        }
        Key::Right if total > 0 => {
            s.sites.selected = (s.sites.selected + 1).min(total - 1);
        }
        Key::Up if total > 0 => {
            let cols = grid_cols(s.width);
            if s.sites.selected >= cols {
                s.sites.selected -= cols;
            }
        }
        Key::Down if total > 0 => {
            let cols = grid_cols(s.width);
            if s.sites.selected + cols < total {
                s.sites.selected += cols;
            }
        }
        Key::Enter => {
            if total == 0 || s.sites.selected == 0 {
                open_new_site_sheet(s, tx);
            } else {
                let idx = s.sites.selected - 1;
                if let Some(tile) = s.sites.tiles.get(idx).cloned() {
                    if tile.missing {
                        open_tile_menu(s, idx, tx);
                    } else {
                        switch_to_site(s, tile.path, tx);
                    }
                }
            }
        }
        _ => {}
    }
    true
}

/// Top toolbar row for the Sites screen (Picture 80 on Linux, 78/79 on Mac).
fn top_bar(s: &State) -> El {
    let p = s.look.palette;
    let linux = cfg!(target_os = "linux");

    let mut left_group = row().key("sites-bar-left").gap(4.0).center_y().no_window_drag();
    if let Some(cur) = &s.current_site {
        let name = s.site_pages.as_ref().map(|sp| sp.site.clone()).unwrap_or_else(|| read_site_name(cur));
        let back_bg = if s.sites.back_hover { p.hover } else { p.bg.alpha(0.0) };
        let back = row().key("sites-back").h(26.0).px(8.0).gap(6.0).center_y().radius(6.0)
            .fill(back_bg)
            .cursor(Cursor::Pointer)
            .no_window_drag()
            .preserve_focus_on_press(true)
            .on_hover_change(|s: &mut State, on, tx| {
                tx.color_motion(Spring::NONE);
                s.sites.back_hover = on;
            })
            .on_press(|s: &mut State, tx: &mut rune::Tx| close(s, tx))
            .child(icon(&crate::icons::CHEVRON_LEFT, crate::icons::TOOLBAR).color(p.ink2))
            .child(text(name).font(fonts::ui(400.0)).color(p.ink));
        left_group = left_group.child(tip::with::<State>(back, "sites-back", Tip::new("Back").key("Esc").side(rune::Side::Right)));
    }

    let center = row().key("sites-bar-center").absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
        .child(text("Rubric").key("sites-title").font(fonts::ui(400.0)).color(p.ink));

    let mut right_group = row().key("sites-bar-right").gap(14.0).center_y().no_window_drag();
    if linux {
        let close_btn = row().gap(6.0).center_y().child(crate::toolbar::settings_gear(s)).child(crate::toolbar::close_button(s));
        right_group = right_group.child(close_btn);
    }

    let mut bar = row().key("title-row").w_full().h(TITLE).px(12.0).center_y().fill(p.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .window_drag();
    if linux {
        let edge = crate::toolbar::EDGE;
        let mid_w = (s.width - 2.0 * edge).max(0.0);
        let side_h = (TITLE - edge).max(0.0);
        bar = bar
            .child(el().key("resize-nw").absolute(0.0, 0.0).w(edge).h(edge).window_resize(ResizeEdge::NorthWest))
            .child(el().key("resize-n").absolute(edge, 0.0).w(mid_w).h(edge).window_resize(ResizeEdge::North))
            .child(el().key("resize-ne").absolute((s.width - edge).max(0.0), 0.0).w(edge).h(edge).window_resize(ResizeEdge::NorthEast))
            .child(el().key("resize-w-top").absolute(0.0, edge).w(edge).h(side_h).window_resize(ResizeEdge::West))
            .child(el().key("resize-e-top").absolute((s.width - edge).max(0.0), edge).w(edge).h(side_h).window_resize(ResizeEdge::East));
    }
    bar.child(center)
        .child(left_group)
        .child(el().grow(1.0))
        .child(right_group)
}

/// Draws the entire Sites screen (toolbar + grid or empty state + overlays/sheets).
pub fn view(s: &State) -> (El, Vec<El>) {
    let p = s.look.palette;
    let body = if s.sites.tiles.is_empty() {
        empty_body(&p)
    } else {
        grid_body(s, &p)
    };

    let mut window = col().key("sites-window").w_full().h_full().fill(p.bg)
        .transition(Transition::none())
        .instant_changes()
        .on_any_press(|s: &mut State, _, _, _| {
            state::app_pressed(s);
        })
        .on_layout(|s: &mut State, rect| {
            s.width = rect[2];
            s.height = rect[3];
        });
    for edge in crate::toolbar::window_side_resize_edges(s) {
        window = window.child(edge);
    }
    window = window
        .child(top_bar(s))
        .child(body);
    for edge in crate::toolbar::window_bottom_resize_edges(s) {
        window = window.child(edge);
    }

    let mut layer = Vec::new();
    if let Some(sheet) = &s.sites.sheet {
        layer.push(rune_kit::scrim_tx("sites-sheet-scrim", |s: &mut State, tx| {
            s.sites.sheet = None;
            tx.blur();
        }));
        layer.push(sheet_view(s, sheet, &p));
    }
    if menu_open(s) {
        layer.push(rune_kit::scrim_tx("sites-menu-scrim", |s: &mut State, _| {
            close_menu(s);
        }));
        layer.push(crate::panel_view(s, &s.panels[0], 0, s.sites.menu_rect, None));
    }
    (window, layer)
}

fn empty_body(p: &Palette) -> El {
    let new_btn = row().key("sites-empty-new")
        .h(crate::BUTTON).px(18.0).radius(7.0).center()
        .fill(p.ink)
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut State, tx: &mut rune::Tx| open_new_site_sheet(s, tx))
        .child(text("New site").font(fonts::ui(400.0)).color(p.ground));

    let open_btn = row().key("sites-open-folder")
        .h(28.0).px(12.0).radius(6.0).center()
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut State, tx: &mut rune::Tx| open_folder_dialog(s, tx))
        .child(text("Open folder…").font(fonts::ui(400.0)).color(p.ink2));

    col().key("sites-empty").w_full().grow(1.0).min_h(0.0).fill(p.pane).center().gap(10.0)
        .child(new_btn)
        .child(open_btn)
}

/// How many tiles a row of the Sites grid holds at window width `width`.
pub fn grid_cols(width: f32) -> usize {
    if width >= 960.0 { 4 } else if width >= 680.0 { 3 } else { 2 }
}

fn grid_body(s: &State, p: &Palette) -> El {
    let kit = crate::kit(p);
    let pad_x = 72.0f32.min(((s.width - 600.0) * 0.25).max(24.0));
    let cols = grid_cols(s.width);
    let gap_x = 32.0;
    let avail = (s.width - 2.0 * pad_x).max(200.0);
    let tile_w = ((avail - gap_x * (cols - 1) as f32) / cols as f32).max(150.0);
    let card_h = (tile_w * 10.0 / 16.0).round();

    let open_btn = row().key("sites-open-folder")
        .w(30.0).h(28.0).radius(6.0).center()
        .fill(if s.sites.open_btn_hover { p.hover } else { p.pane.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            s.sites.open_btn_hover = on;
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| open_folder_dialog(s, tx))
        .role("button")
        .label("Open folder")
        .child(icon(&crate::icons::FOLDER, crate::icons::TOOLBAR).color(p.ink));
    let open_btn = tip::with::<State>(open_btn, "sites-open-folder", Tip::new("Open folder").side(rune::Side::Left));

    let top_actions = row().w_full().justify_end().child(open_btn);

    // Total cards: index 0 = New site, 1..=tiles.len() = site tiles.
    let total = 1 + s.sites.tiles.len();
    let mut rows_col = col().w_full().gap(36.0);
    for chunk_start in (0..total).step_by(cols) {
        let mut r = row().w_full().gap(gap_x).items_start();
        for c in 0..cols {
            let slot = chunk_start + c;
            if slot < total {
                if slot == 0 {
                    r = r.child(new_site_tile(s, p, tile_w, card_h));
                } else {
                    let idx = slot - 1;
                    r = r.child(site_tile(s, &s.sites.tiles[idx], idx, p, tile_w, card_h));
                }
            } else {
                r = r.child(el().w(tile_w));
            }
        }
        rows_col = rows_col.child(r);
    }

    let content = col().w_full().pt(22.0).px(pad_x).pb(56.0).gap(22.0)
        .child(top_actions)
        .child(rows_col);
    let viewport = col().w_full().grow(1.0).min_h(0.0).fill(p.pane)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content);
    crate::scroll_bar(&kit, "sites-scroll", viewport).w_full().grow(1.0).min_h(0.0)
}

fn new_site_tile(s: &State, p: &Palette, w: f32, card_h: f32) -> El {
    let hovered = s.sites.hovered == Some(0);
    let selected = s.sites.selected == 0;
    let card = row().key("site-tile-new")
        .w(w).h(card_h).radius(6.0).center()
        .fill(if hovered { p.hover } else { p.pane.alpha(0.0) })
        .border(1.0, p.ink3)
        .border_dash(4.0, 4.0)
        .cursor(Cursor::Pointer)
        .on_hover_change(|s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            if on { s.sites.hovered = Some(0); } else if s.sites.hovered == Some(0) { s.sites.hovered = None; }
        })
        .on_press(|s: &mut State, tx: &mut rune::Tx| open_new_site_sheet(s, tx))
        .child(icon(&crate::icons::PLUS, crate::icons::TILE).color(p.ink2));
    col().w(w).gap(10.0).child(ring("site-ring-new", selected, p, tip::with::<State>(card.role("button").label("New site"), "site-tile-new", Tip::new("New site"))))
}

/// The tile with the keys: a 1-point ink hairline 2 points outside it, on the window's ground,
/// where ink shows whatever the site's colors (David, 2026-11-29: never a colored ring). Drawn
/// clear on every tile, so the keys moving moves nothing.
fn ring(key: &str, on: bool, p: &Palette, tile: El) -> El {
    row().key(key.to_string()).mx(-3.0).my(-3.0).padding(3.0).radius(9.0)
        .border(1.0, if on { p.ink } else { p.ink.alpha(0.0) })
        .child(tile)
}

fn site_tile(s: &State, tile: &TilePreview, idx: usize, p: &Palette, w: f32, card_h: f32) -> El {
    let slot = idx + 1;
    let is_current = s.current_site.as_ref().is_some_and(|cur| same_path(cur, &tile.path));
    let is_selected = s.sites.selected == slot;
    let is_hovered = s.sites.hovered == Some(slot);
    let has_menu = s.sites.menu_tile == Some(idx);

    let head_font = if tile.serif {
        TextStyle { family: fonts::WRITING, ..TextStyle::new(16.0, 600.0).lh(19.0) }
    } else {
        TextStyle::new(16.0, 600.0).lh(19.0)
    };
    let mut card = col().key(format!("site-card-{idx}"))
        .w(w).h(card_h).radius(6.0)
        .py(14.0).px(16.0)
        .fill(tile.bg)
        .border(1.0, if tile.missing { p.ink3 } else { p.line })
        .cursor(Cursor::Pointer);
    if tile.missing {
        card = card.border_dash(4.0, 4.0);
    }
    card = card
        .child(
            row().w_full()
                .child(text(tile.name.clone()).font(TextStyle::new(8.5, 400.0)).color(tile.ink.alpha(0.7)).truncate().shrink())
                .child(el().grow(1.0))
                .child(text("Home · About").font(TextStyle::new(8.5, 400.0)).color(tile.ink.alpha(0.7))),
        )
        .child(
            col().w_full().pt(12.0)
                .child(text(tile.head.clone()).font(head_font).color(tile.ink).truncate().shrink()),
        )
        .child(el().w(28.0).h(2.0).fill(tile.accent).my(9.0))
        .child(el().w_full().h(3.0).fill(tile.ink.alpha(0.18)).mb(5.0))
        .child(el().w_full().h(3.0).fill(tile.ink.alpha(0.18)).mb(5.0))
        .child(el().w(w * 0.5).h(3.0).fill(tile.ink.alpha(0.18)));

    let path_for_press = tile.path.clone();
    let missing = tile.missing;
    card = card.on_press(move |s: &mut State, tx: &mut rune::Tx| {
        if missing {
            open_tile_menu(s, idx, tx);
        } else {
            switch_to_site(s, path_for_press.clone(), tx);
        }
    });

    let mut meta_left = col().grow(1.0).min_w(0.0).gap(2.0);
    // The open site: a check after its name.
    let mut name_row = row().w_full().gap(6.0).center_y()
        .child(text(tile.name.clone()).font(fonts::ui(400.0)).color(p.ink).truncate().shrink());
    if is_current {
        name_row = name_row.child(
            el().key(format!("site-current-{idx}")).role("image").label("Open").child(icon(&crate::icons::CHECK, crate::icons::STATUS).color(p.ink)),
        );
    }
    meta_left = meta_left.child(name_row);

    if !tile.updated.is_empty() {
        meta_left = meta_left.child(
            text(tile.updated.clone())
                .font(fonts::caption(400.0))
                .color(if tile.missing { p.fail } else { p.ink2 })
                .truncate()
                .shrink(),
        );
    }

    let mut meta = row().w_full().items_start().gap(8.0).child(meta_left);
    if is_hovered || has_menu || tile.missing {
        let more_bg = if has_menu || s.sites.more_hover == Some(idx) { p.hover } else { p.pane.alpha(0.0) };
        let more = row().key(format!("sites-more-{idx}"))
            .w(24.0).h(24.0).radius(5.0).center()
            .fill(more_bg)
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true)
            .on_hover_change(move |s: &mut State, on, tx| {
                tx.color_motion(Spring::NONE);
                if on { s.sites.more_hover = Some(idx); } else if s.sites.more_hover == Some(idx) { s.sites.more_hover = None; }
            })
            .on_press(move |s: &mut State, tx: &mut rune::Tx| open_tile_menu(s, idx, tx))
            .child(icon(&crate::icons::ELLIPSIS, crate::icons::DRAWER).color(p.ink2));
        meta = meta.child(more);
    }

    col().key(format!("site-tile-{idx}")).w(w).gap(10.0)
        .on_layout_tx(move |s: &mut State, rect, tx| {
            if s.sites.tile_rects.len() <= idx {
                s.sites.tile_rects.resize(idx + 1, [0.0; 4]);
            }
            s.sites.tile_rects[idx] = rect;
            tx.live_only();
        })
        .on_hover_change(move |s: &mut State, on, tx| {
            tx.color_motion(Spring::NONE);
            if on { s.sites.hovered = Some(slot); } else if s.sites.hovered == Some(slot) { s.sites.hovered = None; }
        })
        .on_secondary_press(move |s: &mut State, _, tx| open_tile_menu(s, idx, tx))
        .child(ring(&format!("site-ring-{idx}"), is_selected, p, card))
        .child(meta)
}

fn sheet_view(s: &State, sheet: &Sheet, p: &Palette) -> El {
    let kit = crate::kit(p);
    let w = 380.0f32.min((s.width - 32.0).max(260.0));
    let x = ((s.width - w) * 0.5).max(16.0).round();
    let y = (TITLE + 110.0).min((s.height - 260.0).max(TITLE + 16.0));

    let inner = match sheet {
        Sheet::NewSite { name, parent, custom_dir, editing_path, path_edit, error } => {
            let folder = if *editing_path && !path_edit.text.trim().is_empty() {
                expand_tilde(&path_edit.text)
            } else {
                new_site_folder(&name.text, parent, custom_dir.as_deref())
            };
            let existing = folder.join("rubric.md").is_file().then(|| read_site_name(&folder));

            let name_input = text_input(name, fonts::ui(400.0))
                .key("sites-new-name")
                .label("Name")
                .w_full()
                .color(p.ink)
                .caret(p.accent, p.accent.alpha(0.25))
                .placeholder("Site name", p.ink3)
                .on_edit(|s: &mut State| match &mut s.sites.sheet {
                    Some(Sheet::NewSite { name, .. }) => name,
                    _ => &mut s.sites.rename_edit,
                })
                .on_submit(|s: &mut State, tx| submit_new_site(s, tx))
                .on_input_key(sheet_key);
            let name_row = row().w_full().gap(10.0).center_y()
                .child(text("Name").font(fonts::caption(400.0)).color(p.ink2).w(54.0))
                .child(
                    row().grow(1.0).h(32.0).px(10.0).center_y().radius(6.0)
                        .fill(p.pane).border(1.0, p.line)
                        .child(name_input),
                );

            let kept_box = if *editing_path {
                let p_input = text_input(path_edit, fonts::ui(400.0))
                    .key("sites-new-path")
                    .label("Kept in")
                    .w_full()
                    .color(p.ink)
                    .caret(p.accent, p.accent.alpha(0.25))
                    .on_edit(|s: &mut State| match &mut s.sites.sheet {
                        Some(Sheet::NewSite { path_edit, .. }) => path_edit,
                        _ => &mut s.sites.rename_edit,
                    })
                    .on_submit(|s: &mut State, tx| submit_new_site(s, tx))
                    .on_input_key(sheet_key);
                // As tall as the box it replaces.
                row().grow(1.0).h(34.0).px(10.0).center_y().radius(6.0)
                    .fill(p.pane).border(1.0, p.line)
                    .child(p_input)
            } else {
                let change_btn = row().key("sites-new-change")
                    .h(crate::BUTTON).px(8.0).radius(5.0).center()
                    .fill(p.pop).border(1.0, p.line)
                    .cursor(Cursor::Pointer)
                    .on_press(|s: &mut State, tx: &mut rune::Tx| change_new_site_folder(s, tx))
                    .child(text("Change…").font(fonts::caption(400.0)).color(p.ink));
                row().grow(1.0).h(34.0).pl(10.0).pr(5.0).gap(8.0).center_y().radius(6.0)
                    .fill(p.pane).border(1.0, p.line)
                    .child(text(shorten_home(&folder)).font(fonts::caption(400.0)).color(p.ink).truncate().shrink())
                    .child(el().grow(1.0))
                    .child(change_btn)
            };
            let kept_row = row().w_full().gap(10.0).center_y()
                .child(text("Kept in").font(fonts::caption(400.0)).color(p.ink2).w(54.0))
                .child(kept_box);

            let mut c = col().w_full().padding(16.0).gap(12.0)
                .child(text("New site").font(fonts::ui(400.0)).color(p.ink))
                .child(name_row)
                .child(kept_row);

            if let Some(site_name) = existing {
                let open_btn = row().key("sites-new-submit")
                    .h(crate::BUTTON).px(14.0).radius(6.0).center()
                    .fill(p.ink).cursor(Cursor::Pointer)
                    .on_press(|s: &mut State, tx: &mut rune::Tx| submit_new_site(s, tx))
                    .child(text(format!("Open {site_name}")).key("sites-new-submit-text").font(fonts::ui(400.0)).color(p.ground));
                c = c
                    .child(el().w_full().h(1.0).fill(p.line))
                    .child(text("Already a site").font(fonts::ui(400.0)).color(p.ink))
                    .child(text(format!("This folder holds {site_name}.")).font(fonts::caption(400.0)).color(p.ink2))
                    .child(sheet_foot(p, open_btn));
            } else {
                if let Some(err) = error {
                    c = c.child(text(err.clone()).font(fonts::caption(400.0)).color(p.fail).wrap());
                }
                let create_btn = row().key("sites-new-submit")
                    .h(crate::BUTTON).px(14.0).radius(6.0).center()
                    .fill(p.ink).cursor(Cursor::Pointer)
                    .on_press(|s: &mut State, tx: &mut rune::Tx| submit_new_site(s, tx))
                    .child(text("Create").key("sites-new-submit-text").font(fonts::ui(400.0)).color(p.ground));
                c = c.child(sheet_foot(p, create_btn));
            }
            c
        }
        Sheet::NotASite { folder, error } => {
            let short = shorten_home(folder);
            let make_btn = row().key("sites-make-here")
                .h(crate::BUTTON).px(14.0).radius(6.0).center()
                .fill(p.ink).cursor(Cursor::Pointer)
                .on_press(|s: &mut State, tx: &mut rune::Tx| make_site_here(s, tx))
                .child(text("Make a site here").font(fonts::ui(400.0)).color(p.ground));
            let mut c = col().w_full().padding(16.0).gap(10.0)
                .child(text("Not a Rubric site").font(fonts::ui(400.0)).color(p.ink))
                .child(text(format!("{short} holds no site.")).font(fonts::caption(400.0)).color(p.ink2).wrap());
            if let Some(err) = error {
                c = c.child(text(err.clone()).font(fonts::caption(400.0)).color(p.fail).wrap());
            }
            c.child(sheet_foot(p, make_btn).pt(4.0))
        }
        Sheet::ManualFolder { purpose, edit, error } => {
            let title = match purpose {
                FolderPurpose::OpenFolder => "Open folder",
                FolderPurpose::FindFolder(_) => "Find folder",
            };
            let input = text_input(edit, fonts::ui(400.0))
                .key("sites-manual-folder")
                .label(title)
                .w_full()
                .color(p.ink)
                .caret(p.accent, p.accent.alpha(0.25))
                .placeholder("~/Sites/my-site", p.ink3)
                .on_edit(|s: &mut State| match &mut s.sites.sheet {
                    Some(Sheet::ManualFolder { edit, .. }) => edit,
                    _ => &mut s.sites.rename_edit,
                })
                .on_submit(|s: &mut State, tx| {
                    if let Some(Sheet::ManualFolder { purpose, edit, .. }) = s.sites.sheet.clone() {
                        submit_manual_folder(s, purpose, &edit.text, tx);
                    }
                })
                .on_input_key(sheet_key);
            let open_btn = row().key("sites-manual-submit")
                .h(crate::BUTTON).px(14.0).radius(6.0).center()
                .fill(p.ink).cursor(Cursor::Pointer)
                .on_press(|s: &mut State, tx: &mut rune::Tx| {
                    if let Some(Sheet::ManualFolder { purpose, edit, .. }) = s.sites.sheet.clone() {
                        submit_manual_folder(s, purpose, &edit.text, tx);
                    }
                })
                .child(text("Open").font(fonts::ui(400.0)).color(p.ground));
            let mut c = col().w_full().padding(16.0).gap(10.0)
                .child(text(title).font(fonts::ui(400.0)).color(p.ink))
                .child(
                    row().w_full().h(32.0).px(10.0).center_y().radius(6.0)
                        .fill(p.pane).border(1.0, p.line)
                        .child(input),
                );
            if let Some(err) = error {
                c = c.child(text(err.clone()).font(fonts::caption(400.0)).color(p.fail).wrap());
            }
            c.child(sheet_foot(p, open_btn).pt(4.0))
        }
    };

    rune_kit::popover::raised(&kit, col().key("sites-sheet").w_full().child(inner), 10.0)
        .fill(p.pop)
        .border(1.0, p.line)
        .absolute(x, y)
        .w(w)
        .transition(Transition::none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_addresses_go_to_the_browser() {
        assert!(opens_as_url("https://first-kitchen.vercel.app"));
        assert!(opens_as_url("http://localhost:1415/"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "https://", "https:///x", "first-kitchen.vercel.app", "-https://x", "https://a b", ""] {
            assert!(!opens_as_url(bad), "{bad}");
            assert!(!open_url(bad), "{bad}");
        }
    }

    #[test]
    fn page_links_open_http_https_and_mailto_only() {
        for good in ["https://dumbbunny.io", "http://example.com/x", "mailto:me@example.com", "MAILTO:me@example.com?subject=Hi"] {
            assert!(opens_in_browser(good), "{good}");
        }
        for bad in ["mailto:", "mailto:a b", "mailto:-x", "tel:+15551234", "javascript:alert(1)", "file:///etc/passwd", "dumbbunny.io", "mailto:a\nb"] {
            assert!(!opens_in_browser(bad), "{bad}");
            assert!(!open_in_browser(bad), "{bad}");
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("rubric-sites-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn list_read_written_deduped_and_corrupt_file_moved_aside_never_deleted() {
        let cfg = temp_dir("list");
        let a = cfg.join("site-a");
        let b = cfg.join("site-b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();

        let mut list = Vec::new();
        upsert_site(&mut list, a.clone(), "Alpha".into(), 100);
        upsert_site(&mut list, b.clone(), "Beta".into(), 200);
        upsert_site(&mut list, a.clone(), "Alpha Renamed".into(), 300);
        assert_eq!(list.len(), 2, "a site added twice is there once");
        assert_eq!(list[0].name, "Alpha Renamed");
        assert_eq!(list[1].name, "Beta");

        save_list(Some(&cfg), &list).unwrap();
        let loaded = load_list(Some(&cfg));
        assert_eq!(loaded, list);

        // Corrupt JSON is moved aside (kept, never deleted), returning an empty list.
        let p = cfg.join("sites.json");
        std::fs::write(&p, "{ not valid json").unwrap();
        let after = load_list(Some(&cfg));
        assert!(after.is_empty());
        assert!(!p.exists());
        let aside = cfg.join("sites.json.corrupt");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), "{ not valid json");

        std::fs::remove_dir_all(&cfg).unwrap();
    }

    #[test]
    fn a_list_without_a_publish_folder_reads_and_one_with_it_round_trips() {
        let cfg = temp_dir("publish");
        std::fs::write(cfg.join("sites.json"), r#"[{"path":"/x/site","name":"Old","opened":5}]"#).unwrap();
        let mut list = load_list(Some(&cfg));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].publish, None);
        list[0].publish = Some(PathBuf::from("/x/out"));
        save_list(Some(&cfg), &list).unwrap();
        assert_eq!(load_list(Some(&cfg))[0].publish, Some(PathBuf::from("/x/out")));
        std::fs::remove_dir_all(&cfg).unwrap();
    }

    #[test]
    fn a_sites_list_that_cannot_be_read_is_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let cfg = temp_dir("list-unreadable");
        let p = cfg.join("sites.json");
        let kept = "[{\"path\":\"/somewhere/site\",\"name\":\"Kept\",\"opened\":1}]\n";
        std::fs::write(&p, kept).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(std::fs::read_to_string(&p).is_err(), "the test needs a file it cannot read (not root)");
        let loaded = load_list(Some(&cfg));
        assert!(loaded.is_empty());
        let mut list = loaded;
        upsert_site(&mut list, cfg.join("other"), "Other".into(), 2);
        assert!(save_list(Some(&cfg), &list).is_err());
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), kept);

        // One that does not parse and stayed in place is not written over either.
        std::fs::write(&p, "{ not valid").unwrap();
        assert!(save_list(Some(&cfg), &list).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not valid");
        std::fs::remove_dir_all(&cfg).unwrap();
    }

    #[test]
    fn a_typed_folder_must_be_absolute_after_the_tilde() {
        assert_eq!(typed_folder("my-site"), None);
        assert_eq!(typed_folder("~other/site"), None);
        assert_eq!(typed_folder("/srv/site"), Some(PathBuf::from("/srv/site")));
        if let Some(home) = home_dir().filter(|h| h.is_absolute()) {
            assert_eq!(typed_folder("~/Sites/x"), Some(home.join("Sites/x")));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_command_started_for_show_folder_is_waited_for() {
        let (pid, handle) = spawn_reaped(Command::new("true").arg("x")).unwrap();
        handle.join().unwrap();
        // Waited for: no zombie left, so its /proc entry is gone.
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
    }

    #[test]
    fn a_tile_reads_its_site_and_theme_without_a_server_and_a_missing_folder_says_so() {
        let root = temp_dir("preview");
        let site = root.join("low-tide");
        std::fs::create_dir_all(site.join("pages/posts")).unwrap();
        std::fs::write(site.join("rubric.md"), "::: theme terminal\n").unwrap();
        std::fs::write(site.join("hugo.toml"), "baseURL = \"/\"\ntitle = \"Low Tide\"\n").unwrap();
        std::fs::write(site.join("pages/_index.md"), "---\ntitle: \"Low Tide\"\n---\n").unwrap();
        std::fs::write(site.join("pages/posts/p1.md"), "---\ntitle: \"Three days\"\ndate: 2026-06-12\n---\n\nHi.\n").unwrap();

        let catalog = repo_root().join("catalogs/universal");
        let rec = SiteRecord { path: site.clone(), name: "Low Tide".into(), opened: 1, publish: None };
        let tile = preview_of(&rec, Some(&catalog));
        assert!(!tile.missing);
        assert_eq!(tile.name, "Low Tide");
        assert_eq!(tile.head, "Three days");
        assert!(tile.updated.is_empty(), "a site that is there says nothing under its name");
        // Terminal theme has a dark background (< 0.25 luma).
        assert!(tile.bg.r < 0.25 && tile.bg.g < 0.25 && tile.bg.b < 0.25, "terminal palette bg: {:?}", tile.bg);

        // A missing folder is marked missing, and says so under its name.
        let gone = SiteRecord { path: root.join("deleted-site"), name: "Gone".into(), opened: 1, publish: None };
        let gone_tile = preview_of(&gone, Some(&catalog));
        assert!(gone_tile.missing);
        assert!(!gone_tile.updated.is_empty());

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_old_theme_name_reads_as_its_theme_in_its_palette() {
        let cat = temp_dir("aliases");
        std::fs::write(cat.join("themes.yaml"), "hyde:\n  palette: hyde\n  pairing: pt-abril\ncactus:\n  palette: cactus-white\n  pairing: jetbrains-mono\n").unwrap();
        std::fs::write(cat.join("theme-aliases.yaml"), "# old names\nhyde-red: { theme: hyde, palette: hyde-red }\ncactus-white: { theme: cactus }\n").unwrap();
        let pieces = |n: &str| theme_pieces(&cat, n);
        assert_eq!(pieces("hyde"), Some(("hyde".into(), "pt-abril".into())));
        assert_eq!(pieces("hyde-red"), Some(("hyde-red".into(), "pt-abril".into())));
        assert_eq!(pieces("cactus-white"), Some(("cactus-white".into(), "jetbrains-mono".into())));
        assert_eq!(pieces("nothing"), None);
        std::fs::remove_dir_all(&cat).unwrap();
    }

    #[test]
    fn rename_site_rewrites_only_the_two_titles_and_keeps_every_other_byte() {
        let root = temp_dir("rename");
        let site = root.join("my-site");
        std::fs::create_dir_all(site.join("pages")).unwrap();
        std::fs::write(site.join("rubric.md"), "").unwrap();
        std::fs::write(
            site.join("pages/_index.md"),
            "---\n# keep comment\ntitle: \"Old Name\"\nhide: [pager]\n---\n\nWelcome home.\n",
        ).unwrap();
        std::fs::write(
            site.join("hugo.toml"),
            "# header comment\nbaseURL = \"https://example.org/\"\ntitle = \"Old Name\"\n\n[params.rubric]\ntheme = \"paper\"\n",
        ).unwrap();

        rename_site_on_disk(&site, "New Harbor").unwrap();

        assert_eq!(
            std::fs::read_to_string(site.join("pages/_index.md")).unwrap(),
            "---\n# keep comment\ntitle: \"New Harbor\"\nhide: [pager]\n---\n\nWelcome home.\n",
        );
        assert_eq!(
            std::fs::read_to_string(site.join("hugo.toml")).unwrap(),
            "# header comment\nbaseURL = \"https://example.org/\"\ntitle = \"New Harbor\"\n\n[params.rubric]\ntheme = \"paper\"\n",
        );
        assert!(site.is_dir(), "folder keeps its name");
        std::fs::remove_dir_all(&root).unwrap();
    }
}

//! Making, renaming, duplicating, and trashing posts (sitting 5).
//!
//! File operations live as pure functions of paths and front matter so unit tests cover them
//! directly in temp sites; state helpers wire them to saving, the server (`didClose`/`didOpen`/
//! `rubric/pages`), and the drawer.

use std::io;
use std::path::{Path, PathBuf};

use rune::{TextEdit, Tx};
use serde_json::json;

use crate::post::{self, Post};
use crate::state::{self, State};

/// Exact civil `(year, month, day)` from Unix days (Howard Hinnant's algorithm, zero deps).
pub fn date_from_unix_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((y + i64::from(m <= 2)) as i32, m as u32, d as u32)
}

/// Today's date in ISO `YYYY-MM-DD`: the writer's own day (local time), not UTC's, so an evening
/// post is never dated tomorrow.
pub fn today_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    local_day(secs)
}

/// The local calendar day of Unix time `secs`, through `localtime_r`; UTC's day if it fails.
pub fn local_day(secs: i64) -> String {
    let t: libc::time_t = secs as libc::time_t;
    // SAFETY: `tm` is plain data that `localtime_r` fills; both pointers are valid for the call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    if ok {
        return format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday);
    }
    let (y, m, d) = date_from_unix_days(secs.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Turns a post title into a lowercase ASCII hyphenated file stem.
/// Accented Latin characters fold to ASCII; apostrophes inside words are dropped; runs of
/// punctuation and whitespace collapse to a single `-`.
pub fn slug_from_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_hyphen = true;
    for ch in title.chars() {
        if matches!(ch, '\'' | '\u{2019}' | '\u{2018}') {
            continue;
        }
        if let Some(folded) = fold_latin(ch) {
            for b in folded.bytes() {
                out.push(b as char);
            }
            prev_hyphen = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_hyphen = false;
        } else if !prev_hyphen {
            out.push('-');
            prev_hyphen = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn fold_latin(c: char) -> Option<&'static str> {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą'
        | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => Some("a"),
        'æ' | 'Æ' => Some("ae"),
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' | 'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => Some("c"),
        'ď' | 'đ' | 'ð' | 'Ď' | 'Đ' | 'Ð' => Some("d"),
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě'
        | 'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => Some("e"),
        'ĝ' | 'ğ' | 'ġ' | 'ģ' | 'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => Some("g"),
        'ĥ' | 'ħ' | 'Ĥ' | 'Ħ' => Some("h"),
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı'
        | 'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => Some("i"),
        'ĵ' | 'Ĵ' => Some("j"),
        'ķ' | 'Ķ' => Some("k"),
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' | 'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => Some("l"),
        'ñ' | 'ń' | 'ņ' | 'ň' | 'Ñ' | 'Ń' | 'Ņ' | 'Ň' => Some("n"),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő'
        | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => Some("o"),
        'œ' | 'Œ' => Some("oe"),
        'ŕ' | 'ŗ' | 'ř' | 'Ŕ' | 'Ŗ' | 'Ř' => Some("r"),
        'ś' | 'ŝ' | 'ş' | 'š' | 'Ś' | 'Ŝ' | 'Ş' | 'Š' => Some("s"),
        'ß' | 'ẞ' => Some("ss"),
        'ţ' | 'ť' | 'ŧ' | 'Ţ' | 'Ť' | 'Ŧ' => Some("t"),
        'þ' | 'Þ' => Some("th"),
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų'
        | 'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => Some("u"),
        'ŵ' | 'Ŵ' => Some("w"),
        'ý' | 'ÿ' | 'ŷ' | 'Ý' | 'Ÿ' | 'Ŷ' => Some("y"),
        'ź' | 'ż' | 'ž' | 'Ź' | 'Ż' | 'Ž' => Some("z"),
        _ => None,
    }
}

/// Returns `<dir>/<stem>.md`, or `<dir>/<stem>-2.md`, `<dir>/<stem>-3.md`, … if already taken.
pub fn unique_md(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.md"));
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let cand = dir.join(format!("{stem}-{n}.md"));
        if !cand.exists() {
            return cand;
        }
        n += 1;
    }
}

/// Whether a file stem is `untitled` or `untitled-<digits>` (a new post not yet named).
pub fn is_untitled_stem(stem: &str) -> bool {
    if stem == "untitled" {
        return true;
    }
    stem.strip_prefix("untitled-")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// Creates a new draft post in `<site>/pages/posts/untitled.md` (`untitled-2.md`, …) with
/// `title: ""`, `date: <today>`, and `draft: true`.
pub fn create_new(site: &Path, today: &str) -> io::Result<(PathBuf, String)> {
    let dir = site.join("pages").join("posts");
    std::fs::create_dir_all(&dir)?;
    let path = unique_md(&dir, "untitled");
    let text = format!("---\ntitle: \"\"\ndate: {today}\ndraft: true\n---\n\n");
    crate::markdown::save(&path, &text)?;
    Ok((path, text))
}

/// Creates a new draft page in `<site>/pages/untitled.md` (`untitled-2.md`, …) with `title: ""`,
/// `draft: true` and no date.
pub fn create_new_page(site: &Path) -> io::Result<(PathBuf, String)> {
    let dir = site.join("pages");
    std::fs::create_dir_all(&dir)?;
    let path = unique_md(&dir, "untitled");
    let text = "---\ntitle: \"\"\ndraft: true\n---\n\n".to_string();
    crate::markdown::save(&path, &text)?;
    Ok((path, text))
}

/// Whether `dir` is a site's `pages/` folder (beside its `rubric.md`).
fn is_pages_dir(dir: &Path) -> bool {
    dir.file_name().and_then(|n| n.to_str()) == Some("pages")
        && dir.parent().is_some_and(|site| site.join("rubric.md").is_file())
}

/// Renames a new post or page once to the slug of its title when first left with a title, only
/// while it still lives in `posts/` or `pages/` under `untitled*.md` and is still a draft. Returns `Ok(Some(new_path))`
/// when renamed, `Ok(None)` when no rename applies.
pub fn rename_untitled_on_leave(path: &Path, post: &Post) -> io::Result<Option<PathBuf>> {
    let Some(parent) = path.parent() else { return Ok(None) };
    let in_posts = parent.file_name().and_then(|n| n.to_str()) == Some("posts");
    if !in_posts && !is_pages_dir(parent) {
        return Ok(None);
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { return Ok(None) };
    if !is_untitled_stem(stem) {
        return Ok(None);
    }
    let Some(details) = post.details() else { return Ok(None) };
    if !details.draft || details.title.trim().is_empty() {
        return Ok(None);
    }
    let slug = slug_from_title(&details.title);
    if slug.is_empty() || is_untitled_stem(&slug) {
        return Ok(None);
    }
    let dest = unique_md(parent, &slug);
    std::fs::rename(path, &dest)?;
    Ok(Some(dest))
}

/// Rewrites only the `title` line of `path`'s front matter on disk, leaving every other byte
/// untouched. Returns `Ok(None)` if the file has unreadable front matter (`Post::Raw`).
pub fn rename_title(path: &Path, new_title: &str) -> io::Result<Option<String>> {
    let raw = std::fs::read_to_string(path)?;
    let (mut post, body) = post::split(&raw);
    let Some(fm) = post.front_matter_mut() else {
        return Ok(None);
    };
    fm.set_title(new_title);
    let full = post.join(&body);
    crate::markdown::save(path, &full)?;
    Ok(Some(full))
}

/// Whether the post at `path` opens raw (its front matter cannot be read), so has no Duplicate.
pub fn opens_raw(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| !post::split(&t).0.is_managed())
}

/// Duplicates `path` beside it as `<name>-copy.md` (`<name>-copy-2.md`, …), setting `draft: true`,
/// appending ` copy` to its title, and dropping `slug`, `url` and `aliases` so the copy has an
/// address of its own. Uses `source_text` when provided, otherwise reads `path`. A post that
/// opens raw is refused: its copy would not be a draft.
pub fn duplicate(path: &Path, source_text: Option<&str>) -> io::Result<(PathBuf, String)> {
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "post has no parent folder"))?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("post");
    let raw = match source_text {
        Some(t) => t.to_string(),
        None => std::fs::read_to_string(path)?,
    };
    let (mut post, body) = post::split(&raw);
    let full = if let Some(fm) = post.front_matter_mut() {
        let base = fm.details.title.trim();
        let next_title = if base.is_empty() {
            "Untitled copy".to_string()
        } else {
            format!("{base} copy")
        };
        fm.set_title(&next_title);
        fm.set_draft(true);
        for key in ["slug", "url", "aliases"] {
            fm.drop_key_block(key);
        }
        post.join(&body)
    } else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Its front matter cannot be read."));
    };
    let dest = unique_md(parent, &format!("{stem}-copy"));
    crate::markdown::save(&dest, &full)?;
    Ok((dest, full))
}

/// Moves `path` to `<site>/.rubric/trash/<name>.md` (appending `-2`, `-3`, … if already taken),
/// never unlinking the file.
pub fn trash(site: &Path, path: &Path) -> io::Result<PathBuf> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("post");
    trash_as(site, path, stem)
}

/// Moves `path` into `<site>/.rubric/trash/` as `<stem>.md` (or `<stem>-2.md` and so on).
fn trash_as(site: &Path, path: &Path, stem: &str) -> io::Result<PathBuf> {
    let dir = site.join(".rubric").join("trash");
    std::fs::create_dir_all(&dir)?;
    let dest = unique_md(&dir, stem);
    match std::fs::rename(path, &dest) {
        Ok(()) => Ok(dest),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            std::fs::copy(path, &dest)?;
            std::fs::remove_file(path)?;
            Ok(dest)
        }
        Err(e) => Err(e),
    }
}

/// Resolves the open site's root folder (holding `rubric.md`).
pub fn site_root(s: &State) -> Option<PathBuf> {
    if s.waiting_for_page && s.path.join("rubric.md").is_file() {
        return Some(s.path.clone());
    }
    if let Some(root) = state::site_of(&s.path) {
        return Some(root);
    }
    // The `vimrc` is outside every site: the one it was opened from.
    if s.post.is_vimrc() && s.current_site.is_some() {
        return s.current_site.clone();
    }
    s.site_pages.as_ref()
        .and_then(|sp| sp.pages.first())
        .and_then(|p| state::uri_path(&p.uri))
        .and_then(|p| state::site_of(&p))
}

/// Requests a fresh `rubric/pages` list from the server when connected.
pub fn request_pages(s: &mut State) {
    if let Some(c) = &s.client {
        let id = c.request("rubric/pages", json!({}));
        s.pages_req = Some(id);
    }
}

/// Prepares the currently open post before leaving it: syncs clean disk edits, saves any unsaved
/// changes (stopping on failure or conflict), and applies the one-time untitled-draft rename if
/// applicable (closing the old URI and opening/closing the new URI on the server).
///
/// Returns `Ok(())` when safe to leave, `Err(())` when leaving is refused (save error or conflict).
pub fn prepare_leave(s: &mut State, tx: Option<&mut Tx>) -> Result<(), ()> {
    if s.waiting_for_page {
        return Ok(());
    }
    state::sync_from_disk(s, tx);
    if (!state::clean(s) || s.save_error.is_some() || s.disk_conflict) && !state::save(s) {
        return Err(());
    }
    rename_open_if_untitled(s);
    Ok(())
}

/// Applies the one-time rename on leave for the currently open post if it is still `untitled*.md`
/// and a draft with a non-empty title. Notifies the server (`didClose` old, `didOpen` new) so the
/// server removes the old `content/` file and draws the new one.
pub fn rename_open_if_untitled(s: &mut State) -> Option<PathBuf> {
    if s.waiting_for_page || s.disk_conflict || !state::clean(s) {
        return None;
    }
    match rename_untitled_on_leave(&s.path, &s.post) {
        Ok(Some(new_path)) => {
            if let Some(site) = site_root(s)
                && let (Some(url), Some(to)) = (crate::links::page_url(&site, &s.path), crate::links::page_url(&site, &new_path))
            {
                let label = state::display_title(s);
                crate::links::queue(s, crate::links::Op::Rewrite { url, to, was: None, label });
            }
            let old_uri = s.uri.clone();
            let new_uri = state::file_uri(&new_path);
            let full = state::full_text(s);
            s.path = new_path.clone();
            s.uri = new_uri.clone();
            s.disk = state::DiskStamp::of(&s.path);
            if let Some(c) = &s.client {
                if !old_uri.is_empty() {
                    c.notify("textDocument/didClose", json!({ "textDocument": { "uri": old_uri } }));
                }
                c.notify("textDocument/didOpen", json!({
                    "textDocument": { "uri": new_uri, "languageId": "markdown", "version": 1, "text": full },
                }));
            }
            // Its new address, for a link to it clicked in the page.
            request_pages(s);
            Some(new_path)
        }
        Ok(None) => None,
        Err(e) => {
            eprintln!("rename untitled post failed: {e}");
            None
        }
    }
}

/// Creates a new draft post (`Ctrl+N` or `+ New post`), closes the drawer, opens it, and places
/// the caret in the title field.
pub fn new_post(s: &mut State, tx: &mut Tx) -> bool {
    let Some(site) = site_root(s) else {
        crate::draft::flash(s, "Post not created", crate::draft::Tone::Warn, "Open a site to add a post.");
        return false;
    };
    if prepare_leave(s, Some(tx)).is_err() {
        return false;
    }
    let today = today_iso();
    let (path, text) = match create_new(&site, &today) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("new post failed: {e}");
            crate::draft::flash(s, "Post not created", crate::draft::Tone::Warn, state::save_error_sentence(&e));
            return false;
        }
    };
    if let Some(c) = &s.client && !s.waiting_for_page && !s.uri.is_empty() {
        state::did_close(c, s);
    }
    crate::drawer::close_no_focus(s, tx);
    if s.split <= 0.0 {
        crate::toolbar::set_panes(s, crate::toolbar::Panes::Both, tx);
    }
    state::open_document(s, path, text);
    s.edit.focused = false;
    s.title_edit.set_caret(0);
    s.title_edit.focused = true;
    tx.focus("post-title", false);
    tx.scroll_to_y("writing", 0.0);
    request_pages(s);
    true
}

/// Creates a new draft page (`+` beside `Pages`), adds it to the header's links, closes the
/// drawer, opens it, and places the caret in the title field.
pub fn new_page(s: &mut State, tx: &mut Tx) -> bool {
    let Some(site) = site_root(s) else {
        crate::draft::flash(s, "Page not created", crate::draft::Tone::Warn, "Open a site to add a page.");
        return false;
    };
    if prepare_leave(s, Some(tx)).is_err() {
        return false;
    }
    let (path, text) = match create_new_page(&site) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("new page failed: {e}");
            crate::draft::flash(s, "Page not created", crate::draft::Tone::Warn, state::save_error_sentence(&e));
            return false;
        }
    };
    if let Some(c) = &s.client && !s.waiting_for_page && !s.uri.is_empty() {
        state::did_close(c, s);
    }
    crate::drawer::close_no_focus(s, tx);
    if s.split <= 0.0 {
        crate::toolbar::set_panes(s, crate::toolbar::Panes::Both, tx);
    }
    state::open_document(s, path.clone(), text);
    if let Some(url) = crate::links::page_url(&site, &path) {
        crate::links::queue(s, crate::links::Op::Add { label: state::display_title(s), url });
    }
    s.edit.focused = false;
    s.title_edit.set_caret(0);
    s.title_edit.focused = true;
    tx.focus("post-title", false);
    tx.scroll_to_y("writing", 0.0);
    request_pages(s);
    true
}

/// Duplicates the post at `path` beside it as a draft (`<name>-copy.md`, `<title> copy`), opens
/// it immediately, closes the drawer, and refreshes `rubric/pages`.
pub fn duplicate_post(s: &mut State, path: PathBuf, tx: &mut Tx) -> bool {
    let is_open = !s.waiting_for_page
        && !s.uri.is_empty()
        && state::unescaped(&state::file_uri(&path)) == state::unescaped(&s.uri);
    if prepare_leave(s, Some(tx)).is_err() {
        return false;
    }
    // If duplicating the open post and `prepare_leave` renamed it from `untitled*.md`, copy the
    // renamed file rather than the old path.
    let src_path = if is_open { s.path.clone() } else { path };
    let (copy_path, copy_text) = match duplicate(&src_path, None) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("duplicate {} failed: {e}", src_path.display());
            crate::draft::flash(s, "Post not duplicated", crate::draft::Tone::Warn, state::save_error_sentence(&e));
            return false;
        }
    };
    if let Some(c) = &s.client && !s.waiting_for_page && !s.uri.is_empty() {
        state::did_close(c, s);
    }
    crate::drawer::close_no_focus(s, tx);
    state::open_document(s, copy_path, copy_text);
    if s.split > 0.0 {
        tx.focus("editor", false);
    }
    tx.scroll_to_y("writing", 0.0);
    state::sync_draft_boxes(s, tx);
    request_pages(s);
    true
}

/// Renames a post's front-matter `title` only (keeping its filename/address), saves it, and
/// refreshes `rubric/pages`.
pub fn rename_post(s: &mut State, path: PathBuf, new_title: &str, tx: &mut Tx) -> bool {
    let clean = post::sanitize_single_line(new_title);
    let target_uri = state::file_uri(&path);
    let is_open = !s.waiting_for_page
        && !s.uri.is_empty()
        && state::unescaped(&target_uri) == state::unescaped(&s.uri);
    // A header link that read the old title takes the new one.
    let was = if is_open {
        state::display_title(s)
    } else {
        std::fs::read_to_string(&path).ok()
            .map(|raw| {
                let (p, body) = post::split(&raw);
                state::display_title_for(&path, &p, &body)
            })
            .unwrap_or_default()
    };
    let label = if clean.trim().is_empty() { "Untitled".to_string() } else { clean.trim().to_string() };
    let relabel = site_root(s)
        .and_then(|site| crate::links::page_url(&site, &path))
        .filter(|_| was != label)
        .map(|url| crate::links::Op::Rewrite { url: url.clone(), to: url, was: Some(was), label });
    if is_open {
        let Some(fm) = s.post.front_matter_mut() else {
            crate::draft::flash(s, "Post not renamed", crate::draft::Tone::Warn, "This post's front matter cannot be edited here.");
            return false;
        };
        fm.set_title(&clean);
        s.title_edit = TextEdit::new(clean.clone());
        let end = s.title_edit.text.len();
        s.title_edit.set_caret(end);
        state::details_changed(s, tx);
        if state::save(s)
            && let Some(op) = relabel
        {
            crate::links::queue(s, op);
        }
        let shown = state::display_title(s);
        if let Some(sp) = &mut s.site_pages
            && let Some(e) = sp.pages.iter_mut().find(|e| state::unescaped(&e.uri) == state::unescaped(&s.uri))
        {
            e.title = shown;
        }
        request_pages(s);
        return true;
    }
    match rename_title(&path, &clean) {
        Ok(Some(_)) => {
            if let Some(op) = relabel {
                crate::links::queue(s, op);
            }
            let shown = if clean.trim().is_empty() { "Untitled".to_string() } else { clean.trim().to_string() };
            if let Some(sp) = &mut s.site_pages
                && let Some(e) = sp.pages.iter_mut().find(|e| state::unescaped(&e.uri) == state::unescaped(&target_uri))
            {
                e.title = shown;
            }
            request_pages(s);
            true
        }
        Ok(None) => {
            crate::draft::flash(s, "Post not renamed", crate::draft::Tone::Warn, "This post's front matter cannot be edited here.");
            false
        }
        Err(e) => {
            eprintln!("rename {} failed: {e}", path.display());
            crate::draft::flash(s, "Post not renamed", crate::draft::Tone::Warn, state::save_error_sentence(&e));
            false
        }
    }
}

/// Picks the next document to open after deleting the currently open post: newest other post,
/// else home page, else any other listed page, else a fallback scan of `<site>/pages/`.
fn pick_after_delete(s: &State, site: &Path, deleted_uri: &[u8]) -> Option<PathBuf> {
    if let Some(sp) = &s.site_pages {
        let other_post = sp.pages.iter()
            .find(|p| p.kind == "post" && state::unescaped(&p.uri) != deleted_uri)
            .and_then(|p| state::uri_path(&p.uri));
        if other_post.is_some() {
            return other_post;
        }
        let home = sp.pages.iter()
            .find(|p| p.kind == "home" && state::unescaped(&p.uri) != deleted_uri)
            .and_then(|p| state::uri_path(&p.uri));
        if home.is_some() {
            return home;
        }
        let any = sp.pages.iter()
            .find(|p| state::unescaped(&p.uri) != deleted_uri)
            .and_then(|p| state::uri_path(&p.uri));
        if any.is_some() {
            return any;
        }
    }
    // Fallback when `s.site_pages` was not populated yet.
    let home = site.join("pages").join("_index.md");
    home.is_file().then_some(home)
}

/// Moves the post at `path` to `<site>/.rubric/trash/`, opens the newest other post (or home page)
/// if it was the open post, and asks `rubric/pages` again.
pub fn delete_post(s: &mut State, path: PathBuf, tx: &mut Tx) -> bool {
    let Some(site) = site_root(s) else {
        crate::draft::flash(s, "Post not deleted", crate::draft::Tone::Warn, "Open a site to delete a post.");
        return false;
    };
    let target_uri = state::file_uri(&path);
    let target_bytes = state::unescaped(&target_uri);
    let is_open = !s.waiting_for_page
        && !s.uri.is_empty()
        && target_bytes == state::unescaped(&s.uri);

    // The open post's writing reaches its file first, so the trash holds what was typed; a save
    // that fails or meets a change on disk deletes nothing.
    if is_open && (!state::clean(s) || s.save_error.is_some() || s.disk_conflict) && !state::save(s) {
        crate::draft::flash(s, "Post not deleted", crate::draft::Tone::Warn, "Its writing could not be saved first.");
        return false;
    }

    let next_path = if is_open { pick_after_delete(s, &site, &target_bytes) } else { None };

    if let Err(e) = trash(&site, &path) {
        eprintln!("trash {} failed: {e}", path.display());
        crate::draft::flash(s, "Post not deleted", crate::draft::Tone::Warn, state::save_error_sentence(&e));
        return false;
    }

    // Writing rescued for this post in `.rubric/unsaved/` goes to the trash with it.
    let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or("post").to_string();
    for kept in state::unsaved_copies(&path) {
        let _ = trash_as(&site, &kept, &format!("{stem}-unsaved"));
    }
    if is_open {
        s.unsaved_kept = None;
        s.unsaved_remove_on_save = None;
    }

    if let Some(sp) = &mut s.site_pages {
        sp.pages.retain(|e| state::unescaped(&e.uri) != target_bytes);
    }
    if let Some(url) = crate::links::page_url(&site, &path) {
        crate::links::queue(s, crate::links::Op::Remove { url });
    }

    if is_open {
        if let Some(c) = &s.client && !s.uri.is_empty() {
            state::did_close(c, s);
        }
        if let Some(next) = next_path
            && let Ok(text) = std::fs::read_to_string(&next)
        {
            state::open_document(s, next, text);
            tx.scroll_to_y("writing", 0.0);
            state::sync_draft_boxes(s, tx);
        } else {
            s.uri.clear();
            s.waiting_for_page = true;
        }
    }

    crate::drawer::sync_selection(s);
    request_pages(s);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_site(label: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rubric-posts-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join("pages/posts")).unwrap();
        std::fs::write(dir.join("rubric.md"), "").unwrap();
        dir
    }

    /// 03:00 UTC on 28 November 2026 is the evening of the 27th in New York. The time zone is
    /// read once per process, so the check runs in a child of this test binary with `TZ` set.
    #[test]
    fn a_new_posts_day_is_the_writers_own_not_utcs() {
        if std::env::var_os("RUBRIC_TZ_CHILD").is_some() {
            assert_eq!(local_day(1_795_834_800), "2026-11-27");
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "posts::tests::a_new_posts_day_is_the_writers_own_not_utcs", "--nocapture"])
            .env("RUBRIC_TZ_CHILD", "1")
            .env("TZ", "America/New_York")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
    }

    #[test]
    fn creates_untitled_then_untitled_2_with_today_and_draft() {
        let dir = temp_site("new");
        let (p1, t1) = create_new(&dir, "2026-11-27").unwrap();
        assert_eq!(p1.file_name().unwrap(), "untitled.md");
        assert_eq!(t1, "---\ntitle: \"\"\ndate: 2026-11-27\ndraft: true\n---\n\n");
        assert_eq!(std::fs::read_to_string(&p1).unwrap(), t1);

        let (p2, _) = create_new(&dir, "2026-11-27").unwrap();
        assert_eq!(p2.file_name().unwrap(), "untitled-2.md");
        let (p3, _) = create_new(&dir, "2026-11-27").unwrap();
        assert_eq!(p3.file_name().unwrap(), "untitled-3.md");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn slugs_fold_accents_marks_and_clashes_append_numbers() {
        assert_eq!(slug_from_title("Three days on the coast path"), "three-days-on-the-coast-path");
        assert_eq!(slug_from_title("Café & À propos — Été 2026!"), "cafe-a-propos-ete-2026");
        assert_eq!(slug_from_title("The lighthouse keeper's log"), "the-lighthouse-keepers-log");
        assert_eq!(slug_from_title("Łódź, Über & Straße"), "lodz-uber-strasse");
        assert_eq!(slug_from_title("!!!"), "");

        let dir = temp_site("slug-clash");
        let existing = dir.join("pages/posts/cafe-note.md");
        std::fs::write(&existing, "---\ntitle: Existing\n---\n").unwrap();

        let (p1, _) = create_new(&dir, "2026-11-27").unwrap();
        let (mut post, _) = post::split(&std::fs::read_to_string(&p1).unwrap());
        post.front_matter_mut().unwrap().set_title("Café, note!");
        let renamed = rename_untitled_on_leave(&p1, &post).unwrap().unwrap();
        assert_eq!(renamed.file_name().unwrap(), "cafe-note-2.md");
        assert!(!p1.exists());
        assert!(renamed.exists());

        // Leaving a second time does not rename again (no longer untitled*).
        post.front_matter_mut().unwrap().set_title("Different title");
        assert_eq!(rename_untitled_on_leave(&renamed, &post).unwrap(), None);

        // Non-draft untitled.md is not renamed.
        let (p2, _) = create_new(&dir, "2026-11-27").unwrap();
        let (mut post2, _) = post::split(&std::fs::read_to_string(&p2).unwrap());
        post2.front_matter_mut().unwrap().set_title("Published already");
        post2.front_matter_mut().unwrap().set_draft(false);
        assert_eq!(rename_untitled_on_leave(&p2, &post2).unwrap(), None);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_drops_the_address_keys_and_refuses_a_raw_post() {
        let dir = temp_site("dup-address");
        let src = dir.join("pages/posts/coast.md");
        std::fs::write(&src, "---\ntitle: Coast\nslug: the-coast\nurl: /coast/\naliases:\n  - /old-coast/\n  - /older/\ntags: [sea]\n---\n\nBody.\n").unwrap();
        let (_, text) = duplicate(&src, None).unwrap();
        assert!(!text.contains("slug:") && !text.contains("url:") && !text.contains("aliases:") && !text.contains("/old-coast/"), "{text:?}");
        assert!(text.contains("tags: [sea]\n") && text.contains("draft: true\n"));

        let raw = dir.join("pages/posts/raw.md");
        std::fs::write(&raw, "+++\ntitle = \"Raw\"\n+++\n\nBody.\n").unwrap();
        assert!(opens_raw(&raw));
        assert!(duplicate(&raw, None).is_err());
        assert!(!dir.join("pages/posts/raw-copy.md").exists());
        assert!(crate::drawer::post_menu_panel(true).rows.iter().all(|r| r.id() != Some("duplicate")));
        assert!(crate::drawer::post_menu_panel(false).rows.iter().any(|r| r.id() == Some("duplicate")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_creates_draft_copy_beside_original_preserving_other_front_matter() {
        let dir = temp_site("dup");
        let src = dir.join("pages/posts/coast.md");
        let orig = "---\n# keep\ntitle: \"Three days\"\ndate: 2026-06-12\nhide: [pager]\n---\n\nBody text.\n";
        std::fs::write(&src, orig).unwrap();

        let (c1, t1) = duplicate(&src, None).unwrap();
        assert_eq!(c1.file_name().unwrap(), "coast-copy.md");
        assert!(t1.contains("# keep\n"));
        assert!(t1.contains("title: \"Three days copy\"\n"));
        assert!(t1.contains("draft: true\n"));
        assert!(t1.contains("hide: [pager]\n"));
        assert!(t1.ends_with("\n\nBody text.\n"));

        let (c2, _) = duplicate(&src, None).unwrap();
        assert_eq!(c2.file_name().unwrap(), "coast-copy-2.md");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn trash_moves_exact_bytes_to_rubric_trash_and_removes_from_pages() {
        let dir = temp_site("trash");
        let src = dir.join("pages/posts/fog.md");
        let bytes = "---\ntitle: A week of fog\ndate: 2026-05-19\n---\n\nMist over the cliffs.\n";
        std::fs::write(&src, bytes).unwrap();

        let trashed = trash(&dir, &src).unwrap();
        assert!(!src.exists());
        assert_eq!(trashed, dir.join(".rubric/trash/fog.md"));
        assert_eq!(std::fs::read_to_string(&trashed).unwrap(), bytes);

        // Trashing another file with the same name never clobbers the first.
        std::fs::write(&src, "second copy\n").unwrap();
        let trashed2 = trash(&dir, &src).unwrap();
        assert_eq!(trashed2, dir.join(".rubric/trash/fog-2.md"));
        assert_eq!(std::fs::read_to_string(&trashed).unwrap(), bytes);
        assert_eq!(std::fs::read_to_string(&trashed2).unwrap(), "second copy\n");

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rename_title_rewrites_only_the_title_line() {
        let dir = temp_site("rename");
        let src = dir.join("pages/posts/walk.md");
        std::fs::write(&src, "---\n# comment\ntitle: Old title\ndate: 2026-06-12\nhide: [comments]\n---\n\nBody.\n").unwrap();

        let out = rename_title(&src, "New title").unwrap().unwrap();
        assert_eq!(out, "---\n# comment\ntitle: New title\ndate: 2026-06-12\nhide: [comments]\n---\n\nBody.\n");
        assert_eq!(std::fs::read_to_string(&src).unwrap(), out);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

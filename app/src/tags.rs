//! A site's tags in the drawer: pressing one shows only its posts, and `Rename` rewrites it in
//! every post that has it and in the header's links.

use std::path::Path;

use rune::Tx;

use crate::post;
use crate::state::{self, PageEntry, State, tag_slug};

/// Whether `entry` is a post carrying the tag `slug`.
pub fn carries(entry: &PageEntry, slug: &str) -> bool {
    entry.kind == "post" && entry.tags.iter().any(|t| tag_slug(t) == slug)
}

/// `tags` with the tag `slug` named `name` in its place; a tag the post already had under the new
/// name is not doubled.
pub fn retagged(tags: &[String], slug: &str, name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(tags.len());
    for t in tags {
        let next = if tag_slug(t) == slug { name.to_string() } else { t.clone() };
        if !out.iter().any(|o| tag_slug(o) == tag_slug(&next)) {
            out.push(next);
        }
    }
    out
}

/// Rewrites only the `tags` line of the post at `path` on disk. `Ok(false)` when its front matter
/// cannot be edited here.
pub fn retag_file(path: &Path, slug: &str, name: &str) -> std::io::Result<bool> {
    let raw = std::fs::read_to_string(path)?;
    let (mut p, body) = post::split(&raw);
    let Some(fm) = p.front_matter_mut() else { return Ok(false) };
    let next = retagged(&fm.details.tags, slug, name);
    if fm.set_tags(next) {
        crate::markdown::save(path, &p.join(&body))?;
    }
    Ok(true)
}

/// Renames the tag `slug` to `name` in every post that has it (the open one in its writing, the
/// rest on disk) and in the header's links, then asks `rubric/pages` again.
pub fn rename(s: &mut State, slug: &str, name: &str, tx: &mut Tx) -> bool {
    let name = post::sanitize_single_line(name).trim().to_string();
    let Some(old) = s.site_pages.as_ref().and_then(|sp| sp.tags.iter().find(|t| t.tag_slug() == Some(slug))).map(|t| t.title.clone()) else {
        return false;
    };
    if name.is_empty() || name == old {
        return false;
    }
    let paths: Vec<_> = s.site_pages.as_ref()
        .map(|sp| sp.pages.iter().filter(|e| carries(e, slug)).filter_map(|e| state::uri_path(&e.uri)).collect())
        .unwrap_or_default();
    let mut missed = false;
    let mut failed = false;
    for path in paths {
        let is_open = !s.waiting_for_page && !s.uri.is_empty() && s.path == path;
        if is_open {
            match s.post.front_matter_mut() {
                Some(fm) => {
                    let next = retagged(&fm.details.tags, slug, &name);
                    if fm.set_tags(next) {
                        state::details_changed(s, tx);
                        if !state::save(s) {
                            failed = true;
                        }
                    }
                }
                None => missed = true,
            }
            continue;
        }
        match retag_file(&path, slug, &name) {
            Ok(true) => {}
            Ok(false) => missed = true,
            Err(e) => {
                eprintln!("retag {} failed: {e}", path.display());
                failed = true;
            }
        }
    }
    let to = tag_slug(&name);
    crate::links::queue(s, crate::links::Op::Rewrite {
        url: crate::links::tag_url(slug),
        to: crate::links::tag_url(&to),
        was: Some(old),
        label: name,
    });
    if s.drawer.tag.as_deref() == Some(slug) {
        s.drawer.tag = Some(to);
    }
    if failed {
        crate::draft::flash(s, "Tag not renamed everywhere", crate::draft::Tone::Warn, "A post could not be saved.");
    } else if missed {
        crate::draft::flash(s, "Tag not renamed everywhere", crate::draft::Tone::Warn, "A post's front matter cannot be edited here.");
    }
    crate::posts::request_pages(s);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retagged_renames_by_slug_and_never_doubles() {
        let tags = vec!["Cooking".to_string(), "kids".to_string()];
        assert_eq!(retagged(&tags, "cooking", "Baking"), vec!["Baking", "kids"]);
        assert_eq!(retagged(&tags, "cooking", "Kids"), vec!["Kids"], "merged into a tag it already had");
        assert_eq!(retagged(&tags, "tech", "Technology"), tags, "a post without it is unchanged");
    }

    #[test]
    fn retag_file_changes_only_the_tags_line() {
        let dir = std::env::temp_dir().join(format!("rubric-tags-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.md");
        std::fs::write(&path, "---\n# mine\ntitle: A\ntags: [Raising kids, cooking]\ndate: 2026-11-01\n---\n\nBody.\n").unwrap();
        assert!(retag_file(&path, "raising-kids", "Parenting").unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "---\n# mine\ntitle: A\ntags: [Parenting, cooking]\ndate: 2026-11-01\n---\n\nBody.\n");
        std::fs::write(&path, "+++\ntitle = \"Raw\"\n+++\n").unwrap();
        assert!(!retag_file(&path, "raw", "x").unwrap(), "front matter it cannot edit is left alone");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

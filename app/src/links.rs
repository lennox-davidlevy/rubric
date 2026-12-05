//! The header's links kept in step with the site's pages and tags: a new page joins, a deleted
//! page leaves, a page whose file moves or whose title changes, and a renamed tag, are rewritten.
//! The server reads the links (`rubric/frame`) and works out the new `rubric.md`
//! (`rubric/frameEdit`); the app only says what changed, then writes the answer: into the open
//! text when `rubric.md` is the open document, else whole to disk.

use std::path::{Path, PathBuf};

use rune::TextEdit;
use serde_json::{Value, json};

use crate::state::{self, State};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub label: String,
    pub url: String,
}

/// One change to the header's links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// Joins at the end, unless a link to `url` is there already.
    Add { label: String, url: String },
    /// Every link to `url` goes.
    Remove { url: String },
    /// Every link to `url` points at `to` instead; its label becomes `label` when it read `was`,
    /// or always with no `was` (a new page's first name).
    Rewrite { url: String, to: String, was: Option<String>, label: String },
}

/// `url` as compared: with a leading and a trailing `/`.
fn same(a: &str, b: &str) -> bool {
    let norm = |u: &str| {
        let t = u.trim().trim_matches('/');
        if t.is_empty() { "/".to_string() } else { format!("/{t}/") }
    };
    norm(a) == norm(b)
}

/// `links` with `ops` applied in order.
pub fn apply(links: &[Link], ops: &[Op]) -> Vec<Link> {
    let mut out = links.to_vec();
    for op in ops {
        match op {
            Op::Add { label, url } => {
                if !out.iter().any(|l| same(&l.url, url)) {
                    out.push(Link { label: label.clone(), url: url.clone() });
                }
            }
            Op::Remove { url } => out.retain(|l| !same(&l.url, url)),
            Op::Rewrite { url, to, was, label } => {
                for l in out.iter_mut().filter(|l| same(&l.url, url)) {
                    l.url = to.clone();
                    if was.as_ref().is_none_or(|w| l.label == *w) {
                        l.label = label.clone();
                    }
                }
            }
        }
    }
    out
}

/// The address Hugo gives the page at `path` under `<site>/pages/`: `pages/about.md` is
/// `/about/`, `pages/posts/first.md` is `/posts/first/`, a folder's `_index.md` is the folder's.
pub fn page_url(site: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(site.join("pages")).ok()?;
    let mut parts: Vec<String> = rel.iter().map(|c| c.to_string_lossy().to_string()).collect();
    let last = parts.pop()?;
    let stem = last.strip_suffix(".md")?;
    if stem != "_index" && stem != "index" {
        parts.push(stem.to_string());
    }
    if parts.is_empty() {
        return Some("/".into());
    }
    Some(format!("/{}/", parts.join("/").to_lowercase()))
}

/// A site address as compared: no query or fragment, `%XX` decoded, lowercase, one leading `/`
/// and a trailing `/` unless its last segment has an extension (`/index.xml`). The server's
/// `normPath` (`src/core/links.ts`) is its twin.
pub fn norm_path(address: &str) -> String {
    let path = address.split(['?', '#']).next().unwrap_or("");
    let decoded = String::from_utf8_lossy(&state::unescaped(path)).to_lowercase();
    let mut out = String::from("/");
    for seg in decoded.split('/').filter(|s| !s.is_empty()) {
        out.push_str(seg);
        out.push('/');
    }
    let last = decoded.rsplit('/').next().unwrap_or("");
    if !last.is_empty() && last.contains('.') {
        out.pop();
    }
    out
}

/// A tag's address.
pub fn tag_url(slug: &str) -> String {
    format!("/tags/{slug}/")
}

/// What is waiting to reach the header, and the request in flight.
#[derive(Clone, Debug, Default)]
pub struct Sync {
    pub ops: Vec<Op>,
    frame_req: Option<i64>,
    edit_req: Option<i64>,
}

/// Queues `op` and starts the round to the server when none is in flight.
pub fn queue(s: &mut State, op: Op) {
    s.links.ops.push(op);
    kick(s);
}

/// Asks for the header's links when changes wait and nothing is in flight.
pub fn kick(s: &mut State) {
    if s.links.frame_req.is_some() || s.links.edit_req.is_some() || s.links.ops.is_empty() {
        return;
    }
    s.links.frame_req = state::request(s, "rubric/frame", json!({}));
}

/// Drops what waits (another site was opened).
pub fn reset(s: &mut State) {
    s.links = Sync::default();
}

/// Takes the server's answer when it is one of ours.
pub fn answered(s: &mut State, id: i64, result: &Result<Value, String>) -> bool {
    if s.links.frame_req == Some(id) {
        s.links.frame_req = None;
        let ops = std::mem::take(&mut s.links.ops);
        let Ok(v) = result else {
            eprintln!("rubric/frame failed");
            return true;
        };
        let links: Vec<Link> = v.get("links").and_then(Value::as_array).map(|a| a.iter().filter_map(|l| Some(Link {
            label: l.get("label")?.as_str()?.to_string(),
            url: l.get("url")?.as_str()?.to_string(),
        })).collect()).unwrap_or_default();
        let next = apply(&links, &ops);
        if next != links {
            let list: Vec<Value> = next.iter().map(|l| json!({ "label": l.label, "url": l.url })).collect();
            s.links.edit_req = state::request(s, "rubric/frameEdit", json!({ "part": "header", "links": list }));
        } else {
            kick(s);
        }
        return true;
    }
    if s.links.edit_req == Some(id) {
        s.links.edit_req = None;
        match result.as_ref().ok().and_then(|v| v.get("text")).and_then(Value::as_str) {
            Some(text) => {
                let text = text.to_string();
                write(s, &text);
            }
            None => eprintln!("rubric/frameEdit failed"),
        }
        kick(s);
        return true;
    }
    false
}

fn rubric_md(s: &State) -> Option<PathBuf> {
    crate::posts::site_root(s).map(|site| site.join("rubric.md"))
}

/// The new `rubric.md`: the open text when the app holds it, never the file under it; else the
/// file, whole, and only when it changes.
pub fn write(s: &mut State, text: &str) {
    write_titled(s, text, "Header not updated");
}

/// `write`, saying `failed` when the file cannot be written.
pub fn write_titled(s: &mut State, text: &str, failed: &str) {
    write_titled_keeping(s, text, failed, false);
}

/// `write_titled`; with `keep`, the panels open stay (a scope list chosen in). In the open text
/// it is one undo step, armed to be saved as typing is (`state::sent` sets `save_arm`, which the
/// next frame's `state::poll` turns into a save on the autosave delay).
pub fn write_titled_keeping(s: &mut State, text: &str, failed: &str, keep: bool) {
    let Some(path) = rubric_md(s) else { return };
    if !s.waiting_for_page && !s.uri.is_empty() && s.path == path {
        if state::full_text(s) == text {
            return;
        }
        let (post, body) = s.post.resplit(text);
        s.post = post;
        replace_all(&mut s.edit, &body);
        if keep {
            state::rewritten(s);
        } else {
            state::changed(s);
        }
        return;
    }
    if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
        return;
    }
    if let Err(e) = crate::markdown::save(&path, text) {
        eprintln!("write {} failed: {e}", path.display());
        crate::draft::flash(s, failed, crate::draft::Tone::Warn, state::save_error_sentence(&e));
    }
}

/// The whole text replaced as one undo step, the caret kept where it was as near as it can be.
pub fn replace_all(edit: &mut TextEdit, body: &str) {
    let caret = edit.range().1.min(body.len());
    let caret = body.floor_char_boundary(caret);
    edit.undo_group(|e| {
        let len = e.text.len();
        e.set_selection(0, len);
        e.insert(body);
        e.set_caret(caret);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(label: &str, url: &str) -> Link {
        Link { label: label.into(), url: url.into() }
    }

    #[test]
    fn a_new_page_joins_once_at_the_end() {
        let links = [l("Posts", "/posts/")];
        let add = Op::Add { label: "Untitled".into(), url: "/untitled/".into() };
        let got = apply(&links, &[add.clone(), add]);
        assert_eq!(got, vec![l("Posts", "/posts/"), l("Untitled", "/untitled/")]);
    }

    #[test]
    fn a_deleted_page_leaves_and_the_rest_keep_their_order() {
        let links = [l("About", "/about"), l("Posts", "/posts/"), l("Cooking", "/tags/cooking/")];
        let got = apply(&links, &[Op::Remove { url: "/about/".into() }]);
        assert_eq!(got, vec![l("Posts", "/posts/"), l("Cooking", "/tags/cooking/")]);
    }

    #[test]
    fn a_rewrite_moves_the_address_and_the_label_only_when_it_read_the_old_name() {
        let links = [l("Untitled", "/untitled/"), l("Kitchen", "/tags/cooking/")];
        let got = apply(&links, &[
            Op::Rewrite { url: "/untitled/".into(), to: "/about/".into(), was: None, label: "About".into() },
            Op::Rewrite { url: "/tags/cooking/".into(), to: "/tags/baking/".into(), was: Some("Cooking".into()), label: "Baking".into() },
        ]);
        assert_eq!(got, vec![l("About", "/about/"), l("Kitchen", "/tags/baking/")]);
    }

    #[test]
    fn addresses_compare_without_query_fragment_case_or_slash() {
        for (a, b) in [("/about", "/about/"), ("/About/#team", "/about/"), ("/posts/?page=2", "/posts/"), ("/", "/"), ("", "/"), ("/caf%C3%A9/", "/café/"), ("//a//b", "/a/b/")] {
            assert_eq!(norm_path(a), b, "{a}");
        }
        assert_eq!(norm_path("/index.xml"), "/index.xml");
        assert_eq!(norm_path("/files/Route.PDF?x"), "/files/route.pdf");
    }

    #[test]
    fn page_url_reads_the_file_as_hugo_does() {
        let site = Path::new("/s");
        assert_eq!(page_url(site, Path::new("/s/pages/about.md")).as_deref(), Some("/about/"));
        assert_eq!(page_url(site, Path::new("/s/pages/posts/First.md")).as_deref(), Some("/posts/first/"));
        assert_eq!(page_url(site, Path::new("/s/pages/_index.md")).as_deref(), Some("/"));
        assert_eq!(page_url(site, Path::new("/s/pages/notes/_index.md")).as_deref(), Some("/notes/"));
        assert_eq!(page_url(site, Path::new("/elsewhere/a.md")), None);
    }
}

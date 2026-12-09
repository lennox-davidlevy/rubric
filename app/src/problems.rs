//! Writing problems reported by the language server: underline ranges in ink,
//! local edit tracking (quiet on a line being typed until a fresh answer arrives), the problem
//! under the caret (its tip is `inline`'s), and one-edit fixes on click or the accept key (`Tab`).

use rune::{Color, Span, TextEdit};
use serde_json::Value;

use crate::position;
use crate::state::{self, State};

/// A single-edit fix supplied by the server in `Diagnostic.data.fix`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub title: String,
    /// UTF-8 byte range in `s.edit.text` replaced by `new_text`.
    pub start: usize,
    pub end: usize,
    pub new_text: String,
}

/// One writing problem in the open body text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// 0-based body line.
    pub line: u32,
    /// UTF-8 byte range in `s.edit.text` to underline.
    pub start: usize,
    pub end: usize,
    pub code: String,
    pub message: String,
    pub fix: Option<Fix>,
    /// True once the writer edits this line locally, until a fresh server answer arrives.
    pub suppressed: bool,
}

/// Diagnostic codes handled by dedicated UI (drafts, Jev errors, or ghost-text hints).
fn ignored_code(code: &str) -> bool {
    matches!(
        code,
        "new-part"
            | "drafting"
            | "draft-ready"
            | "draft-failed"
            | "altering"
            | "alter-ready"
            | "alter-failed"
            | "jev-error"
            | "unsettled"
            | "left-at-default"
            | "beyond-part"
    )
}

/// Parses writing problems from a shifted `textDocument/publishDiagnostics` payload.
pub fn parse(params: &Value, text: &str) -> Vec<Problem> {
    let Some(list) = params.get("diagnostics").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in list {
        let code = d.get("code").and_then(Value::as_str).unwrap_or("");
        if code.is_empty() || ignored_code(code) {
            continue;
        }
        let Some(message) = d.get("message").and_then(Value::as_str) else {
            continue;
        };
        let Some(range) = d.get("range") else {
            continue;
        };
        let Some(sl) = range.get("start").and_then(|p| p.get("line")).and_then(Value::as_u64) else {
            continue;
        };
        let Some(sc) = range.get("start").and_then(|p| p.get("character")).and_then(Value::as_u64) else {
            continue;
        };
        let Some(el) = range.get("end").and_then(|p| p.get("line")).and_then(Value::as_u64) else {
            continue;
        };
        let Some(ec) = range.get("end").and_then(|p| p.get("character")).and_then(Value::as_u64) else {
            continue;
        };
        let start = position::byte_at(text, sl as u32, sc as u32);
        let end = position::byte_at(text, el as u32, ec as u32);
        if start > end || end > text.len() {
            continue;
        }
        let fix = parse_fix(d, text);
        out.push(Problem {
            line: sl as u32,
            start,
            end,
            code: code.to_string(),
            message: message.to_string(),
            fix,
            suppressed: false,
        });
    }
    out.sort_by_key(|p| (p.line, p.start));
    out
}

fn parse_fix(d: &Value, text: &str) -> Option<Fix> {
    let f = d.get("data")?.get("fix")?;
    let title = f.get("title")?.as_str()?.to_string();
    let new_text = f.get("newText")?.as_str()?.to_string();
    let r = f.get("range")?;
    let sl = r.get("start")?.get("line")?.as_u64()? as u32;
    let sc = r.get("start")?.get("character")?.as_u64()? as u32;
    let el = r.get("end")?.get("line")?.as_u64()? as u32;
    let ec = r.get("end")?.get("character")?.as_u64()? as u32;
    let start = position::byte_at(text, sl, sc);
    let end = position::byte_at(text, el, ec);
    (start <= end && end <= text.len()).then_some(Fix { title, start, end, new_text })
}

/// Diagnostics that represent an opener being typed rather than a finished mistake:
/// kept quiet (no underline or tip) while the writer is still typing on that line.
fn quiet_while_typing(p: &Problem, typing_line: Option<u32>) -> bool {
    typing_line == Some(p.line)
        && (p.code == "stray-closer" || (p.code == "unfinished-part" && p.fix.is_none()))
}

/// Clears tracked problems and the typing-line guard when switching documents.
pub fn clear(s: &mut State) {
    s.problems.clear();
    s.problems_len = s.edit.text.len();
    s.problems_typing_line = None;
}

/// Applies an incoming shifted `textDocument/publishDiagnostics` notification to `s.problems`.
/// Drops notifications tagged with an older document version so an in-flight answer never
/// flickers an underline back onto a line being typed.
pub fn update(s: &mut State, params: &Value) {
    if params.get("uri").and_then(Value::as_str).map(state::unescaped) != Some(state::unescaped(&s.uri)) {
        return;
    }
    if let Some(ver) = params.get("version").and_then(Value::as_i64)
        && (ver as i32) < s.version
    {
        return;
    }
    s.problems = parse(params, &s.edit.text);
    s.problems_len = s.edit.text.len();
}

/// Shifts stored problem byte ranges after a local edit to `s.edit`, and suppresses any problem
/// on the edited line(s) so nothing is underlined under a line being typed until a fresh server
/// answer arrives. O(k) over the active problem list; zero work when there are no problems.
pub fn on_edit(s: &mut State) {
    let new_len = s.edit.text.len();
    let old_len = s.problems_len;
    s.problems_len = new_len;
    s.problems_typing_line = Some(position::line_char(&s.edit.text, s.edit.focus).0);
    if s.problems.is_empty() {
        return;
    }
    let delta = new_len as isize - old_len as isize;
    let Some((edit_start, edit_end_old, edit_end_new)) = edit_bounds(s.last_range, old_len, s.edit.range(), new_len) else {
        for p in &mut s.problems {
            p.suppressed = true;
        }
        return;
    };

    shift_for_edit(&mut s.problems, &s.edit, edit_start, edit_end_old, edit_end_new, delta);
}

/// The one edit that took the text from `old_len` bytes with the selection `before` to
/// `new_len` with the selection `after`: where it starts, where it ended in the old text and
/// where it ends in the new. None when the selections do not tell (more than one edit).
pub(crate) fn edit_bounds(before: (usize, usize), old_len: usize, after: (usize, usize), new_len: usize) -> Option<(usize, usize, usize)> {
    let (ra, rb) = before;
    let (old_a, old_b) = (ra.min(rb).min(old_len), ra.max(rb).min(old_len));
    let (ca, cb) = after;
    let delta = new_len as isize - old_len as isize;
    if ca == cb && cb >= old_a && (cb - old_a) as isize == delta + (old_b - old_a) as isize {
        Some((old_a, old_b, cb))
    } else if ca == cb && old_a == old_b && delta < 0 && cb as isize == old_a as isize + delta {
        Some((cb, old_a, cb))
    } else if ca == cb && old_a == old_b && delta < 0 && cb == old_a {
        let end_old = (old_a as isize - delta) as usize;
        (end_old <= old_len).then_some((old_a, end_old, old_a))
    } else {
        None
    }
}

fn shift_for_edit(
    problems: &mut [Problem],
    edit: &TextEdit,
    edit_start: usize,
    edit_end_old: usize,
    edit_end_new: usize,
    delta: isize,
) {
    let new_len = edit.text.len();
    let edited_line_start = edit.line_of_byte(edit_start.min(new_len));
    let edited_line_end = edit.line_of_byte(edit_end_new.min(new_len));
    let edited_span_start = edit.line_range(edited_line_start).start;
    let edited_span_end = edit.line_range(edited_line_end).end;

    for p in problems {
        if p.suppressed {
            continue;
        }
        if p.end < edit_start {
            if p.start >= edited_span_start && p.start <= edited_span_end {
                p.suppressed = true;
            } else if let Some(fix) = &mut p.fix {
                if !shift_fix(fix, edit_start, edit_end_old, delta, new_len)
                    || !edit.text.is_char_boundary(fix.start)
                    || !edit.text.is_char_boundary(fix.end)
                {
                    p.fix = None;
                }
            }
        } else if p.start >= edit_end_old {
            let ns = (p.start as isize + delta) as usize;
            let ne = (p.end as isize + delta) as usize;
            if ns > ne || ne > new_len || !edit.text.is_char_boundary(ns) || !edit.text.is_char_boundary(ne) {
                p.suppressed = true;
                continue;
            }
            p.start = ns;
            p.end = ne;
            if p.start >= edited_span_start && p.start <= edited_span_end {
                p.suppressed = true;
            } else {
                p.line = edit.line_of_byte(p.start) as u32;
                if let Some(fix) = &mut p.fix {
                    if !shift_fix(fix, edit_start, edit_end_old, delta, new_len)
                        || !edit.text.is_char_boundary(fix.start)
                        || !edit.text.is_char_boundary(fix.end)
                    {
                        p.fix = None;
                    }
                }
            }
        } else {
            p.suppressed = true;
        }
    }
}

fn shift_fix(fix: &mut Fix, edit_start: usize, edit_end_old: usize, delta: isize, new_len: usize) -> bool {
    if fix.end < edit_start {
        true
    } else if fix.start >= edit_end_old {
        let ns = fix.start as isize + delta;
        let ne = fix.end as isize + delta;
        if ns < 0 || ne < ns || ne as usize > new_len {
            return false;
        }
        fix.start = ns as usize;
        fix.end = ne as usize;
        true
    } else {
        false
    }
}

/// Appends ink underline spans for all non-suppressed problems.
pub fn underline_spans(problems: &[Problem], text: &str, typing_line: Option<u32>, color: Color, out: &mut Vec<Span>) {
    for p in problems {
        if p.suppressed || quiet_while_typing(p, typing_line) || p.start >= p.end || p.end > text.len() {
            continue;
        }
        if !text.is_char_boundary(p.start) || !text.is_char_boundary(p.end) {
            continue;
        }
        out.push(Span::new(p.start, p.end).underline(color));
    }
}

/// The problem whose underlined word holds the caret (at its start, inside it or at its end),
/// if any.
pub fn caret_problem(s: &State) -> Option<&Problem> {
    if s.problems.is_empty() {
        return None;
    }
    let caret = s.edit.focus;
    let line = position::line_char(&s.edit.text, caret).0;
    s.problems
        .iter()
        .find(|p| !p.suppressed && !quiet_while_typing(p, s.problems_typing_line) && p.line == line && p.start <= caret && caret <= p.end)
}

/// Applies the one-edit fix of the problem under the caret as a single undo step.
/// Returns `true` if a fix was applied.
pub fn apply_fix(s: &mut State) -> bool {
    let Some((problem_line, fix)) = caret_problem(s).and_then(|p| p.fix.clone().map(|f| (p.line, f))) else {
        return false;
    };
    let old_len = s.edit.text.len();
    if !apply_edit_to(&mut s.edit, &fix, problem_line) {
        return false;
    }
    let delta = s.edit.text.len() as isize - old_len as isize;
    shift_for_edit(&mut s.problems, &s.edit, fix.start, fix.end, fix.start + fix.new_text.len(), delta);
    // Suppress the fixed line immediately until the server's updated diagnostics arrive.
    for p in &mut s.problems {
        if p.line == problem_line {
            p.suppressed = true;
        }
    }
    s.problems_len = s.edit.text.len();
    s.last_range = s.edit.range();
    state::changed(s);
    true
}

fn apply_edit_to(edit: &mut TextEdit, fix: &Fix, problem_line: u32) -> bool {
    if fix.start > fix.end
        || fix.end > edit.text.len()
        || !edit.text.is_char_boundary(fix.start)
        || !edit.text.is_char_boundary(fix.end)
    {
        return false;
    }
    let old_caret = edit.focus;
    let edit_line = edit.line_of_byte(fix.start) as u32;
    edit.undo_group(|e| {
        e.set_selection(fix.start, fix.end);
        e.insert(&fix.new_text);
    });
    // When adding a closing `:::` on a line below the opener, keep the caret on the opener line.
    let new_caret = if edit_line != problem_line && old_caret <= fix.start {
        old_caret.min(edit.text.len())
    } else {
        (fix.start + fix.new_text.len()).min(edit.text.len())
    };
    edit.set_caret(new_caret);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_state(text: &str) -> State {
        State::open(std::path::PathBuf::from("/tmp/p.md"), text.to_string())
    }

    fn diag_params(uri: &str, version: Option<i32>, diags: Value) -> Value {
        match version {
            Some(v) => json!({ "uri": uri, "version": v, "diagnostics": diags }),
            None => json!({ "uri": uri, "diagnostics": diags }),
        }
    }

    #[test]
    fn parses_core_problems_and_ignores_draft_and_jev_codes() {
        let text = "::: quote size=huge\nWords.\n:::\n";
        let params = diag_params(
            "file:///tmp/p.md",
            None,
            json!([
                {
                    "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 19 } },
                    "severity": 2,
                    "code": "value-not-allowed",
                    "message": "size takes normal, large",
                    "data": { "fix": { "title": "Use normal", "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 19 } }, "newText": "normal" } }
                },
                {
                    "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 19 } },
                    "severity": 3,
                    "code": "new-part",
                    "message": "ignored"
                },
                {
                    "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 19 } },
                    "severity": 2,
                    "code": "jev-error",
                    "message": "ignored"
                }
            ]),
        );
        let list = parse(&params, text);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].code, "value-not-allowed");
        assert_eq!(&text[list[0].start..list[0].end], "huge");
        assert_eq!(list[0].fix.as_ref().unwrap().title, "Use normal");
    }

    #[test]
    fn drops_stale_version_notifications() {
        let mut s = sample_state("::: quote size=huge\n:::\n");
        s.version = 5;
        let stale = diag_params(
            &s.uri,
            Some(4),
            json!([{
                "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 19 } },
                "code": "value-not-allowed",
                "message": "size takes normal, large"
            }]),
        );
        update(&mut s, &stale);
        assert!(s.problems.is_empty(), "stale diagnostics must be ignored");

        let fresh = diag_params(
            &s.uri,
            Some(5),
            json!([{
                "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 19 } },
                "code": "value-not-allowed",
                "message": "size takes normal, large"
            }]),
        );
        update(&mut s, &fresh);
        assert_eq!(s.problems.len(), 1);
    }

    #[test]
    fn edit_above_shifts_ranges_and_edit_on_line_suppresses_it() {
        let mut s = sample_state("Intro.\n::: quote size=huge\nWords.\n:::\n");
        let params = diag_params(
            &s.uri,
            Some(s.version),
            json!([{
                "range": { "start": { "line": 1, "character": 15 }, "end": { "line": 1, "character": 19 } },
                "code": "value-not-allowed",
                "message": "size takes normal, large",
                "data": { "fix": { "title": "Use normal", "range": { "start": { "line": 1, "character": 15 }, "end": { "line": 1, "character": 19 } }, "newText": "normal" } }
            }]),
        );
        update(&mut s, &params);
        assert_eq!(&s.edit.text[s.problems[0].start..s.problems[0].end], "huge");

        // Insert a newline at the top (line 0): problem shifts down to line 2 with exact range.
        s.edit.set_caret(0);
        s.last_range = (0, 0);
        s.edit.insert("Top.\n");
        on_edit(&mut s);
        assert!(!s.problems[0].suppressed);
        assert_eq!(s.problems[0].line, 2);
        assert_eq!(&s.edit.text[s.problems[0].start..s.problems[0].end], "huge");
        let fix = s.problems[0].fix.as_ref().unwrap();
        assert_eq!(&s.edit.text[fix.start..fix.end], "huge");

        // Typing on line 2 suppresses the problem on line 2 until the server replies.
        let end_of_line2 = s.edit.line_range(2).end;
        s.edit.set_caret(end_of_line2);
        s.last_range = (end_of_line2, end_of_line2);
        s.edit.insert("x");
        on_edit(&mut s);
        assert!(s.problems[0].suppressed);
    }

    #[test]
    fn apply_fix_replaces_range_and_supports_undo() {
        let mut s = sample_state("::: quote size=huge\nWords.\n:::\n");
        let params = diag_params(
            &s.uri,
            Some(s.version),
            json!([{
                "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 19 } },
                "code": "value-not-allowed",
                "message": "size takes normal, large",
                "data": { "fix": { "title": "Use normal", "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 19 } }, "newText": "normal" } }
            }]),
        );
        update(&mut s, &params);
        s.edit.set_caret(16);
        assert!(apply_fix(&mut s));
        assert_eq!(s.edit.text, "::: quote size=normal\nWords.\n:::\n");
        assert!(s.problems[0].suppressed);
        s.edit.undo();
        assert_eq!(s.edit.text, "::: quote size=huge\nWords.\n:::\n");
    }

    #[test]
    fn add_closer_fix_inserts_below_and_keeps_caret_on_opener() {
        let mut s = sample_state("::: callout kind=note\nWatch out.\n");
        let params = diag_params(
            &s.uri,
            Some(s.version),
            json!([{
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 21 } },
                "code": "unclosed-block",
                "message": "No closing :::",
                "data": { "fix": { "title": "Add :::", "range": { "start": { "line": 1, "character": 10 }, "end": { "line": 1, "character": 10 } }, "newText": "\n:::" } }
            }]),
        );
        update(&mut s, &params);
        s.edit.set_caret(4);
        assert!(apply_fix(&mut s));
        assert_eq!(s.edit.text, "::: callout kind=note\nWatch out.\n:::\n");
        assert_eq!(s.edit.focus, 4, "caret stays on opener line");
    }
}

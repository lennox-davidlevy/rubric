//! A part's starter in the writing: the shape of what an empty block expects, drawn faded under
//! its opening line while the caret is at that line's end, and put in for real by Tab anywhere in
//! the block, as Neovim's `editors/nvim/lua/rubric/starters.lua` does. The server sends a page's
//! empty blocks and their starters whenever they change (`rubric/starters`).

use rune::TextEdit;
use serde_json::Value;

use crate::position;

/// One empty block and its part's starter, in the writing's own lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Starter {
    pub line: u32,
    pub close: u32,
    /// The opening line as it was sent, so a block that has moved into its place is never filled.
    pub opener: String,
    pub part: String,
    pub body: Vec<String>,
}

/// The starters in a `rubric/starters` notification, moved from file lines to the writing's by
/// `shift` (the front matter's lines); any inside the front matter are dropped.
pub fn parse(params: &Value, shift: u32) -> Vec<Starter> {
    let Some(list) = params.get("starters").and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|s| {
        let num = |k: &str| s.get(k).and_then(Value::as_u64).map(|n| n as u32);
        let line = num("line")?.checked_sub(shift)?;
        let close = num("close")?.checked_sub(shift)?;
        let body = s.get("body")?.as_array()?.iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
        Some(Starter {
            line,
            close,
            opener: s.get("opener")?.as_str()?.to_string(),
            part: s.get("part")?.as_str()?.to_string(),
            body,
        })
    }).collect()
}

fn line_count(text: &str) -> u32 {
    text.bytes().filter(|&b| b == b'\n').count() as u32 + 1
}

fn line_text(text: &str, line: u32) -> &str {
    let r = position::line_range(text, line);
    text[r].trim_end_matches('\r')
}

fn closer(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && t.bytes().all(|b| b == b':')
}

/// Whether the block `s` describes is still there and still empty.
pub fn still(text: &str, s: &Starter) -> bool {
    s.close > s.line
        && s.close < line_count(text)
        && line_text(text, s.line) == s.opener
        && closer(line_text(text, s.close))
        && (s.line + 1..s.close).all(|l| line_text(text, l).trim().is_empty())
}

/// The starter of the empty block the caret is in, its opening line and closer included.
pub fn at<'a>(text: &str, caret: usize, starters: &'a [Starter]) -> Option<&'a Starter> {
    let (line, _) = position::line_char(text, caret);
    starters.iter().find(|s| (s.line..=s.close).contains(&line) && still(text, s))
}

/// The starter to draw: the caret at the end of an empty block's opening line.
pub fn shown<'a>(text: &str, caret: usize, starters: &'a [Starter]) -> Option<&'a Starter> {
    let (line, _) = position::line_char(text, caret);
    let r = position::line_range(text, line);
    if caret != r.end && !(caret + 1 == r.end && text[r.clone()].ends_with('\r')) {
        return None;
    }
    starters.iter().find(|s| s.line == line && still(text, s))
}

/// The lines drawn for `s`, each with its opening line's indent.
pub fn lines(text: &str, s: &Starter) -> Vec<String> {
    let opener = line_text(text, s.line);
    let indent = &opener[..opener.len() - opener.trim_start_matches([' ', '\t']).len()];
    s.body.iter().map(|l| if l.is_empty() { String::new() } else { format!("{indent}{l}") }).collect()
}

/// Puts `s`'s starter inside its block in place of the empty lines there, one undo step, with the
/// caret at the end of what was put in. Does nothing when the block has changed.
pub fn fill(edit: &mut TextEdit, s: &Starter) -> bool {
    if !still(&edit.text, s) {
        return false;
    }
    let eol = if edit.text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = lines(&edit.text, s).join(eol);
    let from = position::line_range(&edit.text, s.line).end;
    let to = position::line_range(&edit.text, s.close).start;
    let put = format!("{eol}{body}{eol}");
    edit.undo_group(|e| {
        e.set_selection(from, to);
        e.insert(&put);
        e.set_caret(from + put.len() - eol.len());
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn steps(line: u32, close: u32) -> Starter {
        Starter {
            line,
            close,
            opener: "::: steps".into(),
            part: "steps".into(),
            body: vec!["### The first step".into(), "".into(), "What to do.".into()],
        }
    }

    #[test]
    fn parse_moves_lines_past_the_front_matter_and_drops_any_inside_it() {
        let params = json!({ "uri": "file:///x.md", "starters": [
            { "line": 5, "close": 6, "opener": "::: steps", "part": "steps", "body": ["### The first step"] },
            { "line": 1, "close": 2, "opener": "::: quote", "part": "quote", "body": ["Words."] },
        ], "own": [] });
        let got = parse(&params, 4);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].line, got[0].close, got[0].part.as_str()), (1, 2, "steps"));
    }

    #[test]
    fn shown_only_at_the_end_of_the_opening_line_of_a_still_empty_block() {
        let text = "Intro\n::: steps\n:::\nafter";
        let list = [steps(1, 2)];
        assert!(shown(text, 15, &list).is_some(), "the caret at the end of `::: steps`");
        assert!(shown(text, 8, &list).is_none(), "mid-line");
        assert!(shown(text, 3, &list).is_none(), "another line");
        assert!(at(text, 17, &list).is_some(), "Tab on the closer still fills");
    }

    #[test]
    fn tab_puts_the_starter_in_with_the_caret_after_it() {
        let mut e = TextEdit::new("Intro\n::: steps\n:::\nafter");
        e.set_caret(15);
        assert!(fill(&mut e, &steps(1, 2)));
        assert_eq!(e.text, "Intro\n::: steps\n### The first step\n\nWhat to do.\n:::\nafter");
        let caret = e.range().1;
        assert_eq!(&e.text[..caret], "Intro\n::: steps\n### The first step\n\nWhat to do.");
        e.undo();
        assert_eq!(e.text, "Intro\n::: steps\n:::\nafter", "one undo takes it back");
    }

    #[test]
    fn empty_lines_inside_are_replaced_and_the_indent_kept() {
        let mut e = TextEdit::new("  ::: steps\n\n\n  :::");
        let s = Starter { opener: "  ::: steps".into(), ..steps(0, 3) };
        assert!(fill(&mut e, &s));
        assert_eq!(e.text, "  ::: steps\n  ### The first step\n\n  What to do.\n  :::");
    }

    #[test]
    fn a_typed_character_leaves_no_starter_behind() {
        let list = [steps(1, 3)];
        let mut e = TextEdit::new("Intro\n::: steps\n\n:::");
        assert!(shown(&e.text, 15, &list).is_some());
        // Typed inside the block.
        e.set_caret(16);
        e.insert("x");
        assert!(at(&e.text, 17, &list).is_none());
        assert!(shown(&e.text, 15, &list).is_none());
        assert!(!fill(&mut e, &list[0]), "Tab fills nothing once the block holds writing");
        // Typed on the opening line.
        let mut e = TextEdit::new("Intro\n::: steps\n\n:::");
        e.set_caret(15);
        e.insert("s");
        assert!(shown(&e.text, 16, &list).is_none());
        assert!(at(&e.text, 16, &list).is_none());
    }
}

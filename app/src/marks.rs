//! The drafting tools' and publishing hosts' own marks (`app/marks/<name>.svg`, named as the server names the tool;
//! where each came from and its license in `marks/SOURCES.md`). Each is one flat shape in a
//! 24-unit box, compiled in and drawn in the text's color. A tool with none draws Lucide's
//! `square-terminal`; the stand-in drafter draws `flask-conical`.

use std::sync::LazyLock;

use rune::Icon;

/// Each mark's file, by the tool's or host's name.
const FILES: &[(&str, &str)] = &[
    ("anthropic", include_str!("../marks/anthropic.svg")),
    ("antigravity", include_str!("../marks/antigravity.svg")),
    ("aws", include_str!("../marks/aws.svg")),
    ("claude", include_str!("../marks/claude.svg")),
    ("cloudflare", include_str!("../marks/cloudflare.svg")),
    ("codex", include_str!("../marks/codex.svg")),
    ("gemini", include_str!("../marks/gemini.svg")),
    ("github", include_str!("../marks/github.svg")),
    ("gitlab", include_str!("../marks/gitlab.svg")),
    ("grok", include_str!("../marks/grok.svg")),
    ("meta", include_str!("../marks/meta.svg")),
    ("netlify", include_str!("../marks/netlify.svg")),
    ("ollama", include_str!("../marks/ollama.svg")),
    ("openai", include_str!("../marks/openai.svg")),
    ("opencode", include_str!("../marks/opencode.svg")),
    ("pi", include_str!("../marks/pi.svg")),
    ("render", include_str!("../marks/render.svg")),
    ("vercel", include_str!("../marks/vercel.svg")),
];

/// The value of `name="…"` in an SVG tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[at..].split('"').next()
}

/// A mark file's elements as an icon body: inside a group carrying the root's paint (one color,
/// the text's), its title left out. None for a file that is not one flat shape: one that names
/// a color of its own, or holds a gradient or a mask.
pub fn body(svg: &str) -> Option<String> {
    let open = svg.find("<svg")?;
    let start = open + svg[open..].find('>')? + 1;
    let end = svg.rfind("</svg>")?;
    let root = &svg[open..start];
    let mut inner = svg[start..end].to_string();
    if let (Some(a), Some(b)) = (inner.find("<title>"), inner.find("</title>")) {
        inner.replace_range(a..b + "</title>".len(), "");
    }
    if inner.contains("Gradient") || inner.contains("<mask") || inner.contains("fill=\"#") || inner.contains("url(") {
        return None;
    }
    let rule = attr(root, "fill-rule").map_or(String::new(), |r| format!(" fill-rule=\"{r}\""));
    Some(format!(r#"<g fill="currentColor"{rule}>{inner}</g>"#))
}

static MARKS: LazyLock<Vec<(&'static str, &'static Icon)>> = LazyLock::new(|| {
    FILES.iter().filter_map(|(tool, svg)| {
        let body: &'static str = Box::leak(body(svg)?.into_boxed_str());
        let name: &'static str = Box::leak(format!("mark-{tool}").into_boxed_str());
        Some((*tool, &*Box::leak(Box::new(Icon { name, view: 24.0, body }))))
    }).collect()
});

/// The mark of the tool the server names `tool`, else Lucide's `square-terminal`.
pub fn of(tool: &str) -> &'static Icon {
    MARKS.iter().find(|(t, _)| *t == tool).map_or(&crate::icons::SQUARE_TERMINAL, |(_, ic)| *ic)
}

/// The stand-in drafter's mark.
pub fn stand_in() -> &'static Icon {
    &crate::icons::FLASK_CONICAL
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mark file is one flat shape and draws: a body Rune cannot read draws nothing.
    #[test]
    fn every_mark_is_one_flat_shape_and_draws() {
        for (tool, svg) in FILES {
            assert!(body(svg).is_some(), "{tool} is not one flat shape");
            let ic = of(tool);
            assert_eq!(ic.name, format!("mark-{tool}"));
            let px = rune::text::icon::icon_coverage(ic, 48);
            assert!(px.iter().filter(|&&a| a > 0).count() > 48, "{tool} draws nothing");
        }
    }

    #[test]
    fn a_tool_with_no_mark_draws_a_terminal_and_a_colored_file_is_refused() {
        assert_eq!(of("someone-new").name, "lucide-square-terminal");
        assert!(body(r##"<svg viewBox="0 0 24 24"><path fill="#D97757" d="M0 0h24v24H0z"/></svg>"##).is_none());
        assert!(body(r#"<svg viewBox="0 0 24 24"><defs><linearGradient id="a"/></defs><path fill="url(#a)" d="M0 0h24v24H0z"/></svg>"#).is_none());
    }
}

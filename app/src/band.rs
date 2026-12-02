//! The strip above the page: `Draft` while the open post's front matter says `draft: true`, and
//! `Sample` while the theme picker shows the sample post. The app draws it, not the page, so it follows the Draft switch in
//! the frame it is pressed, never reaches a catalog or `rubric build`, and keeps its size at every
//! page zoom and width.

use rune::{El, Icon, Transition, icon, row, text};

use crate::fonts;
use crate::state::State;
use crate::theme::Palette;

/// The strip's height in points, its hairline included.
pub const HEIGHT: f32 = 28.0;

/// The strip's left and right padding, in points.
pub const PAD: f32 = 12.0;

/// The text over the page and its icon, if any: `Sample` while the theme picker shows the
/// sample post or Parts a part's preview, as drawn, with no icon; `Draft` for a post whose front
/// matter says `draft: true`.
pub fn label(s: &State) -> Option<(&'static str, Option<&'static Icon>)> {
    if crate::site_theme::showing_sample(s) || crate::parts::showing_preview(s) {
        return Some(("Sample", None));
    }
    s.post.details().is_some_and(|d| d.draft).then_some(("Draft", Some(&crate::icons::PENCIL_LINE)))
}

/// The page pane less the strip, when it shows: what the web view is given.
pub fn below(s: &State, pane: [f32; 4]) -> [f32; 4] {
    // A pane too short for both keeps the page whole; the web view must never be 0 high.
    if label(s).is_none() || pane[3] < HEIGHT + 1.0 {
        return pane;
    }
    [pane[0], pane[1] + HEIGHT, pane[2], pane[3] - HEIGHT]
}

/// The strip across its parent: `glyph` and `label` in the interface's body size on the ground
/// color from the pane's left edge, a hairline under them.
pub fn view(label: &str, glyph: Option<&'static Icon>, p: &Palette) -> El {
    let mut band = row().key("page-band").absolute(0.0, 0.0).w_full().h(HEIGHT).gap(6.0).center_y()
        .fill(p.ground)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .px(PAD)
        .pb(1.0)
        .transition(Transition::none())
        .instant_changes();
    if let Some(glyph) = glyph {
        band = band.child(icon(glyph, crate::icons::BAND).key("page-band-icon").color(p.ink2));
    }
    band.child(text(label.to_string()).key("page-band-text").font(fonts::ui(400.0)).color(p.ink2))
}

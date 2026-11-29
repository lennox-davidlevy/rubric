//! The strip above the page: `Draft` while the open post's front matter says `draft: true`, and
//! the theme picker's `Sample`. The app draws it, not the page, so it follows the Draft switch in
//! the frame it is pressed, never reaches a catalog or `rubric build`, and keeps its size at every
//! page zoom and width.

use rune::{El, Transition, row, text};

use crate::fonts;
use crate::state::State;
use crate::theme::Palette;

/// The strip's height in points, its hairline included.
pub const HEIGHT: f32 = 28.0;

/// The text over the page, if any: `Draft` for a post whose front matter says `draft: true`.
pub fn label(s: &State) -> Option<&'static str> {
    s.post.details().is_some_and(|d| d.draft).then_some("Draft")
}

/// The page pane less the strip, when it shows: what the web view is given.
pub fn below(s: &State, pane: [f32; 4]) -> [f32; 4] {
    // A pane too short for both keeps the page whole; the web view must never be 0 high.
    if label(s).is_none() || pane[3] < HEIGHT + 1.0 {
        return pane;
    }
    [pane[0], pane[1] + HEIGHT, pane[2], pane[3] - HEIGHT]
}

/// The strip across its parent (`w` is its width, for the inset): `label` in the caption font on the ground color, a hairline under
/// it, the text inset as the page's writing is (7% of the width).
pub fn view(label: &str, w: f32, p: &Palette) -> El {
    let inset = (w * 0.07).round();
    row().key("page-band").absolute(0.0, 0.0).w_full().h(HEIGHT).center_y()
        .fill(p.ground)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .px(inset)
        .pb(1.0)
        .transition(Transition::none())
        .instant_changes()
        .child(text(label.to_string()).key("page-band-text").font(fonts::caption(500.0)).color(p.ink2))
}

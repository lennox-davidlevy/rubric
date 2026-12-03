//! The strip above the page: `Draft` while the open post's front matter says `draft: true`, and
//! `Sample` while the theme picker shows the sample post. The app draws it, not the page, so it follows the Draft switch in
//! the frame it is pressed, never reaches a catalog or `rubric build`, and keeps its size at every
//! page zoom and width.

use rune::{El, Icon, Transition, el, icon, row, text};

use crate::fonts;
use crate::state::State;
use crate::theme::Palette;

/// The strip's height in points, its hairline included.
pub const HEIGHT: f32 = 28.0;

/// The strip's left and right padding, in points.
pub const PAD: f32 = 12.0;

/// The strip's words.
pub const DRAFT: &str = "Draft";
pub const SAMPLE: &str = "Sample";

/// The text over the page and its icon: `Sample` with `eye` while the theme picker shows the
/// sample post or Parts a part's preview; `Draft` with `pencil-line` for a post whose front
/// matter says `draft: true`.
pub fn label(s: &State) -> Option<(&'static str, Option<&'static Icon>)> {
    if crate::site_theme::showing_sample(s) || crate::parts::showing_preview(s) {
        return Some((SAMPLE, Some(&crate::icons::EYE)));
    }
    s.post.details().is_some_and(|d| d.draft).then_some((DRAFT, Some(&crate::icons::PENCIL_LINE)))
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
/// color from the pane's left edge, a hairline under them. `Draft` is in `ink`, with what it
/// means at the right; `Sample` in `ink2`.
pub fn view(label: &str, glyph: Option<&'static Icon>, p: &Palette) -> El {
    let draft = label == DRAFT;
    let ink = if draft { p.ink } else { p.ink2 };
    let mut band = row().key("page-band").absolute(0.0, 0.0).w_full().h(HEIGHT).gap(6.0).center_y()
        .fill(p.ground)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .px(PAD)
        .pb(1.0)
        .transition(Transition::none())
        .instant_changes();
    if let Some(glyph) = glyph {
        band = band.child(icon(glyph, crate::icons::BAND).key("page-band-icon").color(ink));
    }
    band = band.child(text(label.to_string()).key("page-band-text").font(fonts::ui(400.0)).color(ink));
    if draft {
        band = band.child(el().grow(1.0))
            .child(text("Left out of Publish").key("page-band-note").font(fonts::caption(400.0)).color(p.ink2));
    }
    band
}

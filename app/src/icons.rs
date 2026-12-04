//! Every icon the app draws: Lucide (https://lucide.dev), `lucide-static` 1.84.0, ISC license
//! (`icons.LICENSE` beside this file). Each body is the icon's SVG elements copied unchanged
//! from the package's `icons/<name>.svg`, inside a group carrying the root's paint: no fill,
//! `currentColor` strokes 1.5 units wide in the 24-unit box (thinner than Lucide's 2), round
//! caps and joins. Nothing is
//! fetched at run time. To add one, copy its elements from the same version.

use rune::Icon;

/// An icon's size in points, by the place it is drawn. One size and so one stroke width a place:
/// a 24-unit Lucide icon drawn at `n` points has strokes `n / 16` points wide: 1 at 16. Each is even, as
/// every button holding one is, so the icon sits on whole points in its button's middle.
pub const TOOLBAR: f32 = 16.0;
pub const DRAWER: f32 = 16.0;
pub const PANEL: f32 = 16.0;
pub const STATUS: f32 = 14.0;
/// A draft's status at its line.
pub const LINE_STATUS: f32 = 14.0;
pub const SETTINGS_WINDOW: f32 = 14.0;
/// The New site tile on the Sites screen.
pub const TILE: f32 = 24.0;
/// The Draft strip above the page.
pub const BAND: f32 = 14.0;
/// The theme picker's field, its Retry and its check.
pub const PICKER: f32 = 14.0;

macro_rules! lucide {
    ($(#[$doc:meta])* $name:ident, $id:literal, $body:literal) => {
        $(#[$doc])*
        pub static $name: Icon = Icon {
            name: concat!("lucide-", $id),
            view: 24.0,
            body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#, $body, "</g>"),
        };
    };
}

lucide!(
    /// Settings.
    SETTINGS,
    "settings",
    r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915" /><circle cx="12" cy="12" r="3" />"#
);

lucide!(
    /// Parts: a screen of tiles.
    LAYOUT_GRID,
    "layout-grid",
    r#"<rect width="7" height="7" x="3" y="3" rx="1" /><rect width="7" height="7" x="14" y="3" rx="1" /><rect width="7" height="7" x="14" y="14" rx="1" /><rect width="7" height="7" x="3" y="14" rx="1" />"#
);

lucide!(
    /// The site's name and address, at the drawer's top.
    SETTINGS_2,
    "settings-2",
    r#"<path d="M14 17H5" /><path d="M19 7h-9" /><circle cx="17" cy="17" r="3" /><circle cx="7" cy="7" r="3" />"#
);

lucide!(
    /// The Draft strip above the page.
    PENCIL_LINE,
    "pencil-line",
    r#"<path d="M13 21h8" /><path d="m15 5 4 4" /><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" />"#
);

lucide!(
    /// The drawer of posts and pages.
    PANEL_LEFT,
    "panel-left",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" /><path d="M9 3v18" />"#
);

lucide!(
    /// View, and both panes.
    COLUMNS_2,
    "columns-2",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" /><path d="M12 3v18" />"#
);

lucide!(
    /// The writing alone.
    FILE_TEXT,
    "file-text",
    r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z" /><path d="M14 2v5a1 1 0 0 0 1 1h5" /><path d="M10 9H8" /><path d="M16 13H8" /><path d="M16 17H8" />"#
);

lucide!(
    /// The page alone.
    APP_WINDOW,
    "app-window",
    r#"<rect x="2" y="4" width="20" height="16" rx="2" /><path d="M10 4v4" /><path d="M2 8h20" /><path d="M6 4v4" />"#
);

lucide!(
    /// Desktop width.
    MONITOR,
    "monitor",
    r#"<rect width="20" height="14" x="2" y="3" rx="2" /><line x1="8" x2="16" y1="21" y2="21" /><line x1="12" x2="12" y1="17" y2="21" />"#
);

lucide!(
    /// Phone width.
    SMARTPHONE,
    "smartphone",
    r#"<rect x="6" y="2" width="12" height="20" rx="2" ry="2" /><path d="M12 18h.01" />"#
);

lucide!(
    /// View's popover, beside its icon.
    CHEVRON_DOWN,
    "chevron-down",
    r#"<path d="m6 9 6 6 6-6" />"#
);

lucide!(
    /// Back from Sites; the previous month.
    CHEVRON_LEFT,
    "chevron-left",
    r#"<path d="m15 18-6-6 6-6" />"#
);

lucide!(
    /// Open in browser.
    EXTERNAL_LINK,
    "external-link",
    r#"<path d="M15 3h6v6" /><path d="M10 14 21 3" /><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />"#
);

lucide!(
    /// Close a window.
    X,
    "x",
    r#"<path d="M18 6 6 18" /><path d="m6 6 12 12" />"#
);

lucide!(
    /// New post, a new site, and zoom in.
    PLUS,
    "plus",
    r#"<path d="M5 12h14" /><path d="M12 5v14" />"#
);

lucide!(
    /// Zoom out.
    MINUS,
    "minus",
    r#"<path d="M5 12h14" />"#
);

lucide!(
    /// A post's or a site's menu.
    ELLIPSIS,
    "ellipsis",
    r#"<circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" /><circle cx="5" cy="12" r="1" />"#
);

lucide!(
    /// The folder a site was published to, opened.
    FOLDER_OPEN,
    "folder-open",
    r#"<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2" />"#
);

lucide!(
    /// A folder: choose one, or open one.
    FOLDER,
    "folder",
    r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />"#
);

lucide!(
    /// Show the key.
    EYE,
    "eye",
    r#"<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0" /><circle cx="12" cy="12" r="3" />"#
);

lucide!(
    /// Change the key.
    PENCIL,
    "pencil",
    r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" /><path d="m15 5 4 4" />"#
);

lucide!(
    /// Remove the key.
    TRASH_2,
    "trash-2",
    r#"<path d="M10 11v6" /><path d="M14 11v6" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" /><path d="M3 6h18" /><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />"#
);

lucide!(
    /// Change a post's cover.
    IMAGE,
    "image",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" ry="2" /><circle cx="9" cy="9" r="2" /><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" />"#
);

lucide!(
    /// Stop a draft.
    SQUARE,
    "square",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" />"#
);

lucide!(
    /// Retry a save, reload from disk.
    ROTATE_CW,
    "rotate-cw",
    r#"<path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" /><path d="M21 3v5h-5" />"#
);

lucide!(
    /// Keep a draft.
    CHECK,
    "check",
    r#"<path d="M20 6 9 17l-5-5" />"#
);


lucide!(
    /// The Date field's month.
    CALENDAR,
    "calendar",
    r#"<path d="M8 2v3" /><path d="M16 2v3" /><rect x="3" y="3" width="18" height="18" rx="2" /><path d="M3 9h18" />"#
);

lucide!(
    /// The next month.
    CHEVRON_RIGHT,
    "chevron-right",
    r#"<path d="m9 18 6-6-6-6" />"#
);

lucide!(
    /// The stand-in drafter, `Test`.
    FLASK_CONICAL,
    "flask-conical",
    r#"<path d="M14 2v6a2 2 0 0 0 .245.96l5.51 10.08A2 2 0 0 1 18 22H6a2 2 0 0 1-1.755-2.96l5.51-10.08A2 2 0 0 0 10 8V2" /><path d="M6.453 15h11.094" /><path d="M8.5 2h7" />"#
);

lucide!(
    /// A drafting tool with no mark of its own.
    SQUARE_TERMINAL,
    "square-terminal",
    r#"<path d="m7 11 2-2-2-2" /><path d="M11 13h4" /><rect width="18" height="18" x="3" y="3" rx="2" ry="2" />"#
);

lucide!(
    /// The drafter's model filter.
    SEARCH,
    "search",
    r#"<path d="m21 21-4.34-4.34" /><circle cx="11" cy="11" r="8" />"#
);

lucide!(
    /// A Draft row's note: the drafter can be changed.
    SLIDERS_HORIZONTAL,
    "sliders-horizontal",
    r#"<path d="M10 5H3" /><path d="M12 19H3" /><path d="M14 3v4" /><path d="M16 17v4" /><path d="M21 12h-9" /><path d="M21 19h-5" /><path d="M21 5h-7" /><path d="M8 10v4" /><path d="M8 12H3" />"#
);

lucide!(
    /// The site's theme, in the drawer's foot.
    PALETTE,
    "palette",
    r#"<path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z" /><circle cx="13.5" cy="6.5" r=".5" fill="currentColor" /><circle cx="17.5" cy="10.5" r=".5" fill="currentColor" /><circle cx="6.5" cy="12.5" r=".5" fill="currentColor" /><circle cx="8.5" cy="7.5" r=".5" fill="currentColor" />"#
);

lucide!(
    /// The theme picker's field, while the list is ordered by fit.
    ARROW_DOWN_WIDE_NARROW,
    "arrow-down-wide-narrow",
    r#"<path d="m3 16 4 4 4-4" /><path d="M7 20V4" /><path d="M11 4h10" /><path d="M11 8h7" /><path d="M11 12h4" />"#
);

lucide!(
    /// Layout: what is around the writing, at the drawer's foot.
    PANELS_TOP_LEFT,
    "panels-top-left",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" /><path d="M3 9h18" /><path d="M9 21V9" />"#
);

lucide!(
    /// A header link's grip, dragged to order.
    GRIP_VERTICAL,
    "grip-vertical",
    r#"<circle cx="9" cy="12" r="1" /><circle cx="9" cy="5" r="1" /><circle cx="9" cy="19" r="1" /><circle cx="15" cy="12" r="1" /><circle cx="15" cy="5" r="1" /><circle cx="15" cy="19" r="1" />"#
);

lucide!(
    /// A tag, in the header's links.
    TAG,
    "tag",
    r#"<path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z" /><circle cx="7.5" cy="7.5" r=".5" fill="currentColor" />"#
);

lucide!(
    /// An outside address, in the header's links.
    LINK,
    "link",
    r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />"#
);

lucide!(
    /// Edit rubric.md, in Layout's bar.
    FILE_PEN_LINE,
    "file-pen-line",
    r#"<path d="M14.364 13.634a2 2 0 0 0-.506.854l-.837 2.87a.5.5 0 0 0 .62.62l2.87-.837a2 2 0 0 0 .854-.506l4.013-4.009a1 1 0 0 0-3.004-3.004z" /><path d="M14.487 7.858A1 1 0 0 1 14 7V2" /><path d="M20 19.645V20a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l2.516 2.516" /><path d="M8 18h1" />"#
);

lucide!(
    /// Sites, at the drawer's top.
    LIBRARY,
    "library",
    r#"<path d="m16 6 4 14" /><path d="M12 6v14" /><path d="M8 8v12" /><path d="M4 4v16" />"#
);

lucide!(
    /// A zoom back to 100%, in the View popover.
    ROTATE_CCW,
    "rotate-ccw",
    r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" /><path d="M3 3v5h5" />"#
);

lucide!(
    /// A `:::` line becoming its part, in the key sheet.
    ARROW_RIGHT,
    "arrow-right",
    r#"<path d="M5 12h14" /><path d="m12 5 7 7-7 7" />"#
);

lucide!(
    /// A draft running, at its line.
    LOADER_CIRCLE,
    "loader-circle",
    r#"<path d="M21 12a9 9 0 1 1-6.219-8.56" />"#
);

lucide!(
    /// A draft that failed, at its line.
    CIRCLE_ALERT,
    "circle-alert",
    r#"<circle cx="12" cy="12" r="10" /><line x1="12" x2="12" y1="8" y2="12" /><line x1="12" x2="12.01" y1="16" y2="16" />"#
);

lucide!(
    /// Publish: never published, or nothing new since a publish before this run.
    GLOBE,
    "globe",
    r#"<circle cx="12" cy="12" r="10" /><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" /><path d="M2 12h20" />"#
);

lucide!(
    /// Publish: published in this run, nothing new since.
    GLOBE_CHECK,
    "globe-check",
    r#"<path d="m15 6 2 2 4-4" /><path d="M2 12h20A10 10 0 1 1 12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 4-10" />"#
);

lucide!(
    /// Publish: changes since the last publish.
    GLOBE_PLUS,
    "globe-plus",
    r#"<path d="M15.929 10.563A14.5 14.5 0 0112 22a1 1 0 010-20 15 15 0 01.68.768" /><path d="M19 2v6" /><path d="M21.92 10.734A10 10 0 0112 22a14.5 14.5 0 010-20 10 10 0 011.266.08" /><path d="M22 12H2" /><path d="M22 5h-6" />"#
);

/// The icon named `name` (`lucide-<name>`), for a row that names its icon.
pub fn named(name: &str) -> Option<&'static Icon> {
    ALL.iter().copied().find(|ic| ic.name == name)
}

/// Every icon above, for the test that each draws.
pub const ALL: &[&Icon] = &[&SETTINGS, &LAYOUT_GRID, &SETTINGS_2, &PENCIL_LINE, &PANEL_LEFT, &COLUMNS_2, &FILE_TEXT, &APP_WINDOW, &MONITOR, &SMARTPHONE, &CHEVRON_DOWN, &CHEVRON_LEFT, &EXTERNAL_LINK, &X, &PLUS, &MINUS, &ELLIPSIS, &FOLDER, &FOLDER_OPEN, &EYE, &PENCIL, &TRASH_2, &IMAGE, &SQUARE, &ROTATE_CW, &CHECK, &CALENDAR, &CHEVRON_RIGHT, &FLASK_CONICAL, &SQUARE_TERMINAL, &SEARCH, &SLIDERS_HORIZONTAL, &PALETTE, &ARROW_DOWN_WIDE_NARROW, &PANELS_TOP_LEFT, &GRIP_VERTICAL, &TAG, &LINK, &FILE_PEN_LINE, &LIBRARY, &ROTATE_CCW, &ARROW_RIGHT, &LOADER_CIRCLE, &CIRCLE_ALERT, &GLOBE, &GLOBE_CHECK, &GLOBE_PLUS];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon draws ink, and ink only inside its box with room for the stroke: a body Rune
    /// cannot read would draw nothing, and one clipped at its edge would lose a stroke.
    #[test]
    fn every_icon_draws_inside_its_box() {
        for ic in ALL {
            let n = 48;
            let px = rune::text::icon::icon_coverage(ic, n as u32);
            assert!(px.iter().any(|&a| a > 0), "{} draws nothing", ic.name);
            let edge = (0..n).flat_map(|i| [(i, 0), (i, n - 1), (0, i), (n - 1, i)]);
            for (x, y) in edge {
                assert_eq!(px[y * n + x], 0, "{} touches its edge at {x},{y}", ic.name);
            }
        }
    }

    /// Every icon is Lucide's, and none is named twice.
    #[test]
    fn every_icon_is_lucides_and_named_once() {
        let mut names: Vec<_> = ALL.iter().map(|ic| ic.name).collect();
        assert!(names.iter().all(|n| n.starts_with("lucide-")));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len());
    }
}


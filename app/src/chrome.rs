//! The pieces every outer screen is built from, once (the design's `Chrome` board): the side
//! screen's bar and its icon buttons, a row with its reserved trailing column, a group's heading,
//! the segmented control, the three buttons and a window's bar. They draw and name; whoever uses
//! one adds what a press does.

use rune::{Cursor, El, Icon, Tx, col, el, icon, row, text};

use crate::fonts;
use crate::theme::Palette;

/// The side screen's bar: its height and inset.
pub const BAR: f32 = 44.0;
pub const BAR_INSET: f32 = 8.0;
/// A ghost icon button, square.
pub const ICON_BUTTON: f32 = 28.0;
/// A row, and a row with a second line.
pub const ROW: f32 = 30.0;
pub const ROW2: f32 = 44.0;
/// The trailing column every row keeps, for `···` and ›.
pub const TRAIL: f32 = 56.0;
/// A group's heading, and the room above every heading but the first.
pub const HEAD: f32 = 26.0;
pub const HEAD_ABOVE: f32 = 10.0;
/// The segmented control.
pub const SEG: f32 = 26.0;
/// A word button.
pub const BUTTON: f32 = 28.0;
/// A window's bar.
pub const WINDOW_BAR: f32 = 36.0;

/// The side screen's bar: `left` (a name, a field or a segmented control) taking the room, then
/// the icon buttons, `×` last.
pub fn bar(key: &str, left: El, buttons: Vec<El>) -> El {
    let mut b = row().key(key.to_string()).w_full().h(BAR).px(BAR_INSET).gap(4.0).center_y()
        .child(row().grow(1.0).min_w(0.0).center_y().child(left));
    for button in buttons {
        b = b.child(button);
    }
    b
}

/// A ghost icon button, filled while `lit` (hovered, pressed or its screen open).
pub fn icon_button(key: &str, label: &str, glyph: &'static Icon, lit: bool, c: &Palette) -> El {
    row().key(key.to_string()).w(ICON_BUTTON).h(ICON_BUTTON).radius(6.0).center()
        .role("button")
        .label(label.to_string())
        .fill(if lit { c.hover } else { c.hover.alpha(0.0) })
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true)
        .child(icon(glyph, crate::icons::PANEL).color(if lit { c.ink } else { c.ink2 }))
}

/// The `×` that closes a screen or a window: never circled.
pub fn close(key: &str, lit: bool, c: &Palette) -> El {
    icon_button(key, "Close", &crate::icons::X, lit, c)
}

/// A group's name, at the bottom of its 26 points, with room above it unless `first`.
pub fn heading(key: &str, name: &str, first: bool, c: &Palette) -> El {
    let h = row().key(key.to_string()).w_full().h(HEAD).items_end().px(10.0).pb(4.0)
        .child(text(name.to_string()).font(fonts::small(400.0)).color(c.ink3));
    if first { h } else { h.mt(HEAD_ABOVE) }
}

/// A row: 30 high (44 with a second line), its words 10 in, one fill for hover, focus and
/// selected. Its children go in order; end it with `trailing`.
pub fn row_box(key: &str, two_lines: bool, on: bool, c: &Palette) -> El {
    row().key(key.to_string()).w_full().h(if two_lines { ROW2 } else { ROW }).pl(10.0).pr(6.0).gap(10.0).center_y().radius(6.0)
        .fill(if on { c.hover } else { c.hover.alpha(0.0) })
}

/// A row's words: the name, and under it the second line in 12 `ink2` when there is one.
pub fn row_words(name: El, second: Option<El>) -> El {
    let mut words = col().grow(1.0).min_w(0.0).gap(1.0).child(name);
    if let Some(s) = second {
        words = words.child(s);
    }
    words
}

/// The 56-point column at a row's end, always kept so edges line up: two 28-point slots, for
/// `···` and ›.
pub fn trailing(first: Option<El>, second: Option<El>) -> El {
    let slot = |e: Option<El>| row().w(ICON_BUTTON).h(ICON_BUTTON).center().child(e.unwrap_or_else(el));
    row().w(TRAIL).h(ICON_BUTTON).child(slot(first)).child(slot(second))
}

/// An icon in a row's trailing column, in `ink3`.
pub fn trailing_icon(glyph: &'static Icon, c: &Palette) -> El {
    icon(glyph, crate::icons::PICKER).color(c.ink3)
}

/// One choice of a segmented control: its words, and an icon before them.
#[derive(Clone, Copy)]
pub struct Choice<'a> {
    pub label: &'a str,
    pub glyph: Option<&'static Icon>,
}

impl<'a> Choice<'a> {
    pub fn words(label: &'a str) -> Choice<'a> {
        Choice { label, glyph: None }
    }
    pub fn with(label: &'a str, glyph: &'static Icon) -> Choice<'a> {
        Choice { label, glyph: Some(glyph) }
    }
}

/// The key of a segmented control's choice: the control's key and the choice's words.
pub fn segment_key(key: &str, label: &str) -> String {
    format!("{key}-{}", label.to_lowercase().replace(' ', "-"))
}

/// A segmented control: 26 high, 2 padding, each choice as wide as its words and 12 a side, the
/// chosen one on `pop` in a hairline. `fill`: it fills the row it is in, as in a panel row.
pub fn segmented<S: 'static>(key: &str, choices: &[Choice], on: usize, fill: bool, c: &Palette, press: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static) -> El {
    let mut segs = row().key(key.to_string()).h(SEG).padding(2.0).gap(2.0).radius(6.0).fill(c.hover);
    // Left-aligned under what it belongs to, as wide as its words, even in a column.
    segs = if fill { segs.grow(1.0).min_w(0.0) } else { segs.self_start() };
    for (n, choice) in choices.iter().enumerate() {
        let picked = n == on;
        let ink = if picked { c.ink } else { c.ink2 };
        let mut seg = row().key(segment_key(key, choice.label)).h_full().px(12.0).gap(6.0).justify_center().center_y().radius(4.0)
            .role("button")
            .label(choice.label.to_string())
            .fill(if picked { c.pop } else { c.pop.alpha(0.0) })
            .border(1.0, if picked { c.line } else { c.line.alpha(0.0) })
            .cursor(Cursor::Pointer)
            .preserve_focus_on_press(true);
        if fill {
            seg = seg.grow(1.0).min_w(0.0);
        }
        if let Some(g) = choice.glyph {
            seg = seg.child(icon(g, crate::icons::PICKER).color(ink));
        }
        let press = press.clone();
        segs = segs.child(
            seg.child(text(choice.label.to_string()).font(fonts::caption(400.0)).color(ink))
                .on_press(move |s: &mut S, tx: &mut rune::Tx| press(s, n, tx)),
        );
    }
    segs
}

/// The one primary button of a surface: filled `ink`, its words in `bg`; dimmed and taking no
/// press while not `ready`.
pub fn primary(key: &str, label: &str, ready: bool, c: &Palette) -> El {
    let b = row().key(key.to_string()).h(BUTTON).px(12.0).center_y().radius(6.0)
        .role("button")
        .label(label.to_string())
        .fill(if ready { c.ink } else { c.ink.alpha(0.35) })
        .border(1.0, if ready { c.ink } else { c.ink.alpha(0.0) })
        .preserve_focus_on_press(true)
        .child(text(label.to_string()).font(fonts::ui(400.0)).color(c.bg));
    if ready { b.cursor(Cursor::Pointer) } else { b.disabled(true) }
}

/// A secondary button: outlined in `line` on `pop`, with an icon before its words when given.
pub fn secondary(key: &str, label: &str, glyph: Option<&'static Icon>, c: &Palette) -> El {
    let mut b = row().key(key.to_string()).h(BUTTON).px(12.0).gap(6.0).center_y().radius(6.0)
        .role("button")
        .label(label.to_string())
        .fill(c.pop)
        .border(1.0, c.line)
        .cursor(Cursor::Pointer)
        .preserve_focus_on_press(true);
    if let Some(g) = glyph {
        b = b.child(icon(g, crate::icons::PICKER).color(c.ink));
    }
    b.child(text(label.to_string()).font(fonts::ui(400.0)).color(c.ink))
}

/// A window's bar: 36 high, its title centered, the ghost `×` at its right when given. It moves
/// the window.
pub fn window_bar(key: &str, title: &str, close: Option<El>, c: &Palette) -> El {
    let mut b = row().key(key.to_string()).w_full().h(WINDOW_BAR).pr(4.0).center_y().fill(c.pop)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.line)
        .window_drag()
        .child(row().absolute(0.0, 0.0).w_full().h_full().justify_center().center_y()
            .child(text(title.to_string()).key(format!("{key}-title")).font(fonts::ui(400.0)).color(c.ink)))
        .child(el().grow(1.0));
    if let Some(x) = close {
        b = b.child(x.no_window_drag());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A segmented control is as wide as its words, not the row's width, unless it fills a row.
    #[test]
    fn a_segmented_control_is_as_wide_as_its_words() {
        use rune::{Env, Runtime};
        fn view(_: &u8, _: &mut rune::Cx<u8>) -> El {
            let p = crate::theme::Look::load(None, Some("paper".into()), None).palette;
            col().w(600.0).h(200.0)
                .child(segmented::<u8>("short", &[Choice::words("On"), Choice::words("Off")], 0, false, &p, |_, _, _| {}))
                .child(segmented::<u8>("long", &[Choice::words("Writing"), Choice::words("Both"), Choice::words("Page")], 1, false, &p, |_, _, _| {}))
                .child(row().w(400.0).child(segmented::<u8>("filled", &[Choice::words("On"), Choice::words("Off")], 0, true, &p, |_, _, _| {})))
        }
        let mut rt = Runtime::with_text(0u8, view, (600.0, 200.0), Env::new(false, 1.0), crate::fonts::text_system());
        rt.frame(0.0);
        let w = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect[2]).unwrap();
        assert!(w("short") < w("long"), "wider words, a wider control");
        assert!(w("long") < 300.0, "never the pane's width");
        assert_eq!(w("filled"), 400.0, "in a row it fills the row");
    }
}

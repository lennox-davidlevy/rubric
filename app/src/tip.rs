//! Tips, drawn by the app: a control's name, and no key (David, 2026-11-29: the keys live in
//! the shortcut table and the menus' rows, not beside a name). Rune's own `.help` centered the
//! name's line box, and Instrument Sans's lowercase letters sit below its middle (the findings,
//! sitting 11), so the padding under a row is a point more than over it.
//!
//! A control is wrapped by [`with`]: the pointer resting on it 0.4 s names it in [`Tips`], and
//! [`layer`], drawn last in the window's view, draws its tip anchored beside it. Rune places the
//! tip on the side asked for, flips it when there is no room, and keeps it inside the window.
//! A press anywhere hides it, as leaving the control does.

use std::time::Duration;

use rune::{Align, El, Side, Spring, col, row, text};

use crate::fonts;
use crate::theme::Palette;

/// How long the pointer rests on a control before its tip shows.
pub const DELAY: Duration = Duration::from_millis(400);
/// Points between a control and its tip.
pub const GAP: f32 = 4.0;
/// A row's height: the name's line.
const LINE: f32 = 16.0;

/// One control's tip: rows of a name, on a side of the control.
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub rows: Vec<String>,
    pub side: Side,
}

impl Tip {
    /// A tip of `name`, under its control.
    pub fn new(name: impl Into<String>) -> Tip {
        Tip { rows: vec![name.into()], side: Side::Bottom }
    }
    /// The control's key. A tip shows no key, so this names it at the call site and no more;
    /// the key itself acts through the shortcut table.
    pub fn key(self, _k: impl Into<String>) -> Tip {
        self
    }
    /// [`Tip::key`], when there is one.
    pub fn key_opt(self, _k: Option<impl Into<String>>) -> Tip {
        self
    }
    /// Another row under the last.
    pub fn row(mut self, name: impl Into<String>) -> Tip {
        self.rows.push(name.into());
        self
    }
    pub fn side(mut self, side: Side) -> Tip {
        self.side = side;
        self
    }
    /// The tip's words, a row a line: for the tests and the trace.
    pub fn text(&self) -> String {
        self.rows.join("\n")
    }
}

/// The control the pointer rests on, if its tip shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tips {
    pub over: Option<(String, Tip)>,
}

/// A window's state that holds its tips.
pub trait HasTips: 'static {
    fn tips(&mut self) -> &mut Tips;
}

/// The key of the element a control is wrapped in, which its tip is anchored to.
pub fn anchor(id: &str) -> String {
    format!("tip-at-{id}")
}

/// `control` with a tip, `id` naming it in the window. The wrapper takes the control's size.
pub fn with<S: HasTips>(control: El, id: impl Into<String>, tip: Tip) -> El {
    wrap::<S>(row(), control, id.into(), tip)
}

/// [`with`], for a control that grows to fill its row.
pub fn with_grow<S: HasTips>(control: El, id: impl Into<String>, tip: Tip) -> El {
    wrap::<S>(row().grow(1.0).h_full(), control, id.into(), tip)
}

fn wrap<S: HasTips>(wrapper: El, control: El, id: String, tip: Tip) -> El {
    wrapper.key(anchor(&id))
        .hover_delays(DELAY, Duration::ZERO)
        .on_hover_change(move |s: &mut S, on, tx| {
            tx.color_motion(Spring::NONE);
            let tips = s.tips();
            if on {
                tips.over = Some((id.clone(), tip.clone()));
            } else if tips.over.as_ref().is_some_and(|(at, _)| *at == id) {
                tips.over = None;
            }
        })
        .child(control)
}

/// Points above a tip's first row.
const PAD_TOP: f32 = 4.0;
/// Points under its last row, so the lowercase letters' middle is the tip's middle.
const PAD_BOTTOM: f32 = 6.0;
/// Points between rows.
const ROW_GAP: f32 = 4.0;

/// A tip's height as laid out: its padding and rows.
pub fn height(tip: &Tip) -> f32 {
    PAD_TOP + LINE * tip.rows.len() as f32 + ROW_GAP * (tip.rows.len().saturating_sub(1)) as f32 + PAD_BOTTOM
}

/// The tip that shows, anchored beside its control; drawn last so it is over everything.
///
/// Beside its control (Left or Right), its middle is its control's middle wherever the control
/// is. Rune keeps an anchored element 8 points inside the window, which moved a tip by a
/// control near the top or bottom edge off its line (the status line's, 17 points from the
/// bottom, sat 4 points high). So the element Rune places beside the control has no height
/// (one point when the tip's height is odd, to keep it on whole points), and the tip hangs
/// centered from it; only a control within 8 points of the edge moves it. Above or below its
/// control, Rune keeps it inside the window as before.
pub fn layer<S: HasTips>(tips: &Tips, p: &Palette) -> Option<El> {
    let (id, tip) = tips.over.as_ref()?;
    let mut c = col().key("tip").pt(PAD_TOP).pb(PAD_BOTTOM).px(9.0).gap(ROW_GAP).radius(6.0)
        .fill(p.pop).border(1.0, p.line)
        .on_any_press(|s: &mut S, _, _, _| s.tips().over = None);
    for name in &tip.rows {
        c = c.child(text(name.clone()).font(fonts::caption(400.0).lh(LINE)).color(p.ink));
    }
    Some(match tip.side {
        Side::Left | Side::Right => {
            let hang = height(tip) % 2.0;
            row().key("tip-beside").h(hang).items_center()
                .anchored(anchor(id), tip.side, Align::Center, GAP)
                .anchored_round()
                .child(c)
        }
        Side::Top | Side::Bottom => c.anchored(anchor(id), tip.side, Align::Center, GAP).anchored_round(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_shows_its_names_and_no_key() {
        let t = Tip::new("Zoom out").key("Ctrl+-").row("Actual size").key("Ctrl+0");
        assert_eq!(t.text(), "Zoom out\nActual size");
        assert_eq!(Tip::new("Sites").key_opt(Some("Ctrl+Shift+O")).text(), "Sites");
    }
}

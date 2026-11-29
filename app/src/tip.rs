//! Tips, drawn by the app: a control's name and its key cap on one center line. Rune's own
//! `.help` centers the name's line box and the cap's box, and Instrument Sans's lowercase
//! letters sit below the middle of its line box, so its cap read high (the findings, sitting 11).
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
/// A row's height: the key cap's, and the name's line.
const LINE: f32 = 16.0;
/// How far the cap sits below the name's line box, so its middle is the middle of the name's
/// lowercase letters (Instrument Sans at 12 points: their middle is about 1 point under the
/// line box's).
const CAP_DROP: f32 = 1.0;

/// One control's tip: rows of a name and its keys (most have one), on a side of the control.
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub rows: Vec<(String, Vec<String>)>,
    pub side: Side,
}

impl Tip {
    /// A tip of `name`, under its control.
    pub fn new(name: impl Into<String>) -> Tip {
        Tip { rows: vec![(name.into(), Vec::new())], side: Side::Bottom }
    }
    /// A key, in a cap after the last row's name.
    pub fn key(mut self, k: impl Into<String>) -> Tip {
        if let Some(r) = self.rows.last_mut() {
            r.1.push(k.into());
        }
        self
    }
    /// A key when there is one.
    pub fn key_opt(self, k: Option<impl Into<String>>) -> Tip {
        match k {
            Some(k) => self.key(k),
            None => self,
        }
    }
    /// Another row under the last.
    pub fn row(mut self, name: impl Into<String>) -> Tip {
        self.rows.push((name.into(), Vec::new()));
        self
    }
    pub fn side(mut self, side: Side) -> Tip {
        self.side = side;
        self
    }
    /// The tip's words and keys, a row a line: for the tests and the trace.
    pub fn text(&self) -> String {
        self.rows.iter().map(|(n, k)| std::iter::once(n.as_str()).chain(k.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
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

/// [`with`], for a control as wide as its column.
pub fn with_full<S: HasTips>(control: El, id: impl Into<String>, tip: Tip) -> El {
    wrap::<S>(row().w_full(), control, id.into(), tip)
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
/// Points under its last row: 5 with a cap, 6 without, so the lowercase letters' middle, and
/// the cap's, are the tip's middle.
const fn pad_bottom(keyed: bool) -> f32 {
    if keyed { 5.0 } else { 6.0 }
}
/// Points between rows.
const ROW_GAP: f32 = 4.0;

/// A tip's height as laid out: its padding and rows, a row with a cap `CAP_DROP` taller.
pub fn height(tip: &Tip) -> f32 {
    let keyed = tip.rows.iter().any(|(_, k)| !k.is_empty());
    let rows: f32 = tip.rows.iter().map(|(_, k)| if k.is_empty() { LINE } else { LINE + CAP_DROP }).sum();
    PAD_TOP + rows + ROW_GAP * (tip.rows.len().saturating_sub(1)) as f32 + pad_bottom(keyed)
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
    let keyed = tip.rows.iter().any(|(_, k)| !k.is_empty());
    let mut c = col().key("tip").pt(PAD_TOP).pb(pad_bottom(keyed)).px(9.0).gap(ROW_GAP).radius(6.0)
        .fill(p.pop).border(1.0, p.line)
        .on_any_press(|s: &mut S, _, _, _| s.tips().over = None);
    for (name, keys) in &tip.rows {
        let mut r = row().gap(8.0).items_start()
            .child(text(name.clone()).font(fonts::caption(400.0).lh(LINE)).color(p.ink));
        if !keys.is_empty() {
            let mut caps = row().gap(4.0).mt(CAP_DROP);
            for k in keys {
                caps = caps.child(row().h(LINE).min_w(LINE).px(5.0).radius(4.0).fill(p.hover).center()
                    .child(text(k.clone()).font(fonts::key()).color(p.ink2)));
            }
            r = r.child(caps);
        }
        c = c.child(r);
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
    fn a_tips_text_is_its_rows_names_and_keys() {
        let t = Tip::new("Zoom out").key("Ctrl+-").row("Actual size").key("Ctrl+0");
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0].1, ["Ctrl+-"]);
        assert_eq!(t.rows[1].1, ["Ctrl+0"]);
        assert!(Tip::new("View").key_opt(None::<String>).rows[0].1.is_empty());
    }
}

//! The page on offscreen Chromium (CEF), drawn by Rune (docs/app-chromium.md). Started with
//! `RUBRIC_PAGE=chromium` in a build with the `chromium` feature; WebKit stays the default.
//!
//! What needs no CEF lives here and is always built, so plain `cargo test` covers it: key and
//! cursor translation (`input`), the GPU backend and the fall back to CPU frames (`choice`), the
//! frame slots' bookkeeping (`pool`) and the per-app profile folder (`profile`).

pub mod choice;
pub mod input;
pub mod pool;
pub mod profile;

#[cfg(all(feature = "chromium", target_os = "linux"))]
mod frames;
#[cfg(all(feature = "chromium", target_os = "linux"))]
mod page;
#[cfg(all(feature = "chromium", target_os = "linux"))]
pub use page::{Page, attach, shutdown};

use std::sync::OnceLock;

/// Input for the page from its Rune element, in the page's points.
#[derive(Clone, Debug)]
pub enum Input {
    Move { x: f32, y: f32, mods: rune::Mods, pressed: bool },
    Leave,
    Button { x: f32, y: f32, button: rune::PointerButton, up: bool, clicks: u32, mods: rune::Mods },
    /// `precise`: a touchpad's, in points, rather than a wheel's notches.
    Wheel { x: f32, y: f32, dx: f32, dy: f32, mods: rune::Mods, precise: bool },
    Key(rune::KeyEvent, bool),
    /// The input method's composition so far, with its selection in UTF-16 units; empty ends it.
    Compose(String, Option<(u32, u32)>),
    Commit(String),
    Focus(bool),
}

/// Whether `RUBRIC_PAGE` asks for Chromium.
pub fn wanted() -> bool {
    std::env::var("RUBRIC_PAGE").is_ok_and(|v| v == "chromium")
}

static WAKER: OnceLock<rune::Waker> = OnceLock::new();

/// `AppSpec::setup`: the waker the page's surfaces use when a frame arrives.
pub fn set_waker<S>(_: &mut S, waker: rune::Waker) {
    let _ = WAKER.set(waker);
}

/// The waker from `set_waker`, once the app has started.
pub fn waker() -> Option<rune::Waker> {
    WAKER.get().cloned()
}

/// A byte range in `text` as UTF-16 units, for Chromium's input method calls.
pub fn utf16_range(text: &str, range: (usize, usize)) -> (u32, u32) {
    let at = |b: usize| text.get(..b.min(text.len())).map_or(0, |t| t.encode_utf16().count()) as u32;
    (at(range.0), at(range.1))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_byte_range_becomes_utf16_units() {
        assert_eq!(super::utf16_range("日本語", (3, 6)), (1, 2));
        assert_eq!(super::utf16_range("a😀b", (5, 6)), (3, 4), "the emoji is two units");
        assert_eq!(super::utf16_range("ab", (9, 9)), (2, 2), "past the end clamps");
    }
}

//! Rune's keys and Chromium's cursors, translated each way. Plain data, so the tests need no CEF.

use rune::{Cursor, Key, KeyEvent, Mods};

// CEF's `cef_event_flags_t`.
pub const SHIFT: u32 = 1 << 1;
pub const CONTROL: u32 = 1 << 2;
pub const ALT: u32 = 1 << 3;
pub const LEFT_MOUSE: u32 = 1 << 4;
pub const MIDDLE_MOUSE: u32 = 1 << 5;
pub const RIGHT_MOUSE: u32 = 1 << 6;

/// CEF's modifier flags for Rune's.
pub fn flags(m: Mods) -> u32 {
    (if m.shift { SHIFT } else { 0 }) | (if m.ctrl { CONTROL } else { 0 }) | (if m.alt { ALT } else { 0 })
}

/// CEF's key event types (`cef_key_event_type_t`) this sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    /// A key going down, before any character it makes (`KEYEVENT_RAWKEYDOWN`).
    RawDown,
    Up,
    /// A character typed (`KEYEVENT_CHAR`).
    Char,
}

/// One key event for CEF: its kind, Windows key code, UTF-16 character and modifier flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CefKey {
    pub kind: KeyKind,
    pub code: i32,
    pub ch: u16,
    pub mods: u32,
}

/// The Windows virtual-key code for a named key, or for the character a key makes.
fn vk(key: &Key) -> Option<i32> {
    Some(match key {
        Key::Enter => 0x0D,
        Key::Backspace => 0x08,
        Key::Tab => 0x09,
        Key::Escape => 0x1B,
        Key::Delete => 0x2E,
        Key::Insert => 0x2D,
        Key::Left => 0x25,
        Key::Up => 0x26,
        Key::Right => 0x27,
        Key::Down => 0x28,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::ContextMenu => 0x5D,
        Key::Function(n) if (1..=24).contains(n) => 0x6F + *n as i32,
        Key::Text(t) => {
            let mut chars = t.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            char_vk(c)?
        }
        Key::Command(c) => char_vk(*c)?,
        _ => return None,
    })
}

/// The key code of the US key that types `c`: letters and digits are their own, the rest the
/// `VK_OEM_*` keys they sit on.
fn char_vk(c: char) -> Option<i32> {
    Some(match c {
        'a'..='z' => c.to_ascii_uppercase() as i32,
        'A'..='Z' | '0'..='9' => c as i32,
        ' ' => 0x20,
        ';' | ':' => 0xBA,
        '=' | '+' => 0xBB,
        ',' | '<' => 0xBC,
        '-' | '_' => 0xBD,
        '.' | '>' => 0xBE,
        '/' | '?' => 0xBF,
        '`' | '~' => 0xC0,
        '[' | '{' => 0xDB,
        '\\' | '|' => 0xDC,
        ']' | '}' => 0xDD,
        '\'' | '"' => 0xDE,
        _ => return None,
    })
}

/// The CEF events for a Rune key going down (`down`) or up. A typed character is a key down,
/// its character (each UTF-16 unit of text the input method gives at once) and, later, a key up;
/// a chord (`Key::Command`) and a named key are a key down and up, and Enter also types its
/// character so forms submit. Empty for keys the page has no use for (modifiers alone, media).
pub fn key_events(ev: &KeyEvent, down: bool) -> Vec<CefKey> {
    let mods = flags(ev.mods);
    let code = vk(&ev.key);
    let edge = |code: i32| CefKey { kind: if down { KeyKind::RawDown } else { KeyKind::Up }, code, ch: 0, mods };
    match &ev.key {
        Key::Text(text) => {
            let mut out = Vec::new();
            if let Some(code) = code {
                out.push(edge(code));
            }
            if down {
                out.extend(text.encode_utf16().map(|unit| CefKey { kind: KeyKind::Char, code: unit as i32, ch: unit, mods }));
            }
            out
        }
        Key::Command(_) => code.map(|c| vec![edge(c)]).unwrap_or_default(),
        named => {
            let Some(code) = code else { return Vec::new() };
            let mut out = vec![edge(code)];
            if down && matches!(named, Key::Enter) {
                out.push(CefKey { kind: KeyKind::Char, code: 0x0D, ch: 0x0D, mods });
            }
            out
        }
    }
}

/// Rune's cursor for Chromium's (`cef_cursor_type_t`): the hand, text, grabbing, resizing and
/// not-allowed shapes; the arrow for anything else.
pub fn cursor(cef_type: i32) -> Cursor {
    match cef_type {
        2 => Cursor::Pointer,
        3 | 30 => Cursor::Text,
        41 => Cursor::Grab,
        42 => Cursor::Grabbing,
        29 => Cursor::Move,
        35 | 38 => Cursor::NotAllowed,
        6 | 13 | 15 => Cursor::ResizeEw,
        7 | 10 | 14 => Cursor::ResizeNs,
        8 | 12 | 16 => Cursor::ResizeNesw,
        9 | 11 | 17 => Cursor::ResizeNwse,
        18 => Cursor::ResizeColumn,
        19 => Cursor::ResizeRow,
        _ => Cursor::Default,
    }
}

/// Whole pixels to scroll for a wheel move of `dx`, `dy` points, with what was left over from
/// the moves before in `rest`: a touchpad's small moves add up instead of each rounding to 0.
pub fn wheel_steps(rest: &mut [f32; 2], dx: f32, dy: f32) -> [i32; 2] {
    let mut steps = [0; 2];
    for (i, d) in [dx, dy].into_iter().enumerate() {
        // A turn back drops what was left the other way.
        if d != 0.0 && rest[i] != 0.0 && d.signum() != rest[i].signum() {
            rest[i] = 0.0;
        }
        let total = rest[i] + d;
        steps[i] = total.trunc() as i32;
        rest[i] = total - steps[i] as f32;
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn a_typed_letter_is_a_key_down_its_character_and_a_key_up() {
        let shift = Mods { shift: true, ..Mods::default() };
        assert_eq!(
            key_events(&ev(Key::Text("W".into()), shift), true),
            vec![
                CefKey { kind: KeyKind::RawDown, code: 0x57, ch: 0, mods: SHIFT },
                CefKey { kind: KeyKind::Char, code: 0x57, ch: 0x57, mods: SHIFT },
            ],
        );
        assert_eq!(key_events(&ev(Key::Text("W".into()), shift), false), vec![CefKey { kind: KeyKind::Up, code: 0x57, ch: 0, mods: SHIFT }]);
        // Space types a space.
        let space = key_events(&ev(Key::Text(" ".into()), Mods::default()), true);
        assert_eq!(space.iter().map(|k| (k.kind, k.code)).collect::<Vec<_>>(), vec![(KeyKind::RawDown, 0x20), (KeyKind::Char, 0x20)]);
    }

    #[test]
    fn text_with_no_key_of_its_own_is_characters_only_one_per_utf16_unit() {
        // An accented letter and text the input method commits at once: no key down or up.
        let e = key_events(&ev(Key::Text("é".into()), Mods::default()), true);
        assert_eq!(e, vec![CefKey { kind: KeyKind::Char, code: 0xE9, ch: 0xE9, mods: 0 }]);
        let emoji = key_events(&ev(Key::Text("日😀".into()), Mods::default()), true);
        assert_eq!(emoji.len(), 3, "a surrogate pair is two units");
        assert!(emoji.iter().all(|k| k.kind == KeyKind::Char));
        assert!(key_events(&ev(Key::Text("é".into()), Mods::default()), false).is_empty());
    }

    #[test]
    fn chords_carry_control_and_the_letters_key_with_no_character() {
        let ctrl = Mods { cmd: true, ctrl: true, ..Mods::default() };
        for (c, code) in [('c', 0x43), ('x', 0x58), ('v', 0x56), ('a', 0x41), ('-', 0xBD)] {
            assert_eq!(key_events(&ev(Key::Command(c), ctrl), true), vec![CefKey { kind: KeyKind::RawDown, code, ch: 0, mods: CONTROL }], "{c}");
            assert_eq!(key_events(&ev(Key::Command(c), ctrl), false)[0].kind, KeyKind::Up);
        }
        let ctrl_shift_alt = Mods { cmd: true, ctrl: true, shift: true, alt: true, ..Mods::default() };
        assert_eq!(key_events(&ev(Key::Command('z'), ctrl_shift_alt), true)[0].mods, CONTROL | SHIFT | ALT);
    }

    #[test]
    fn named_keys_are_their_windows_codes_and_enter_also_types() {
        let shift = Mods { shift: true, ..Mods::default() };
        assert_eq!(key_events(&ev(Key::Tab, shift), true), vec![CefKey { kind: KeyKind::RawDown, code: 0x09, ch: 0, mods: SHIFT }]);
        assert_eq!(key_events(&ev(Key::Left, Mods::default()), true)[0].code, 0x25);
        assert_eq!(key_events(&ev(Key::Function(5), Mods::default()), true)[0].code, 0x74);
        assert_eq!(
            key_events(&ev(Key::Enter, Mods::default()), true),
            vec![
                CefKey { kind: KeyKind::RawDown, code: 0x0D, ch: 0, mods: 0 },
                CefKey { kind: KeyKind::Char, code: 0x0D, ch: 0x0D, mods: 0 },
            ],
        );
        assert_eq!(key_events(&ev(Key::Enter, Mods::default()), false), vec![CefKey { kind: KeyKind::Up, code: 0x0D, ch: 0, mods: 0 }]);
        assert!(key_events(&ev(Key::BrowserBack, Mods::default()), true).is_empty());
    }

    #[test]
    fn chromium_cursors_become_runes_and_anything_else_the_arrow() {
        assert_eq!(cursor(0), Cursor::Default);
        assert_eq!(cursor(2), Cursor::Pointer);
        assert_eq!(cursor(3), Cursor::Text);
        assert_eq!(cursor(41), Cursor::Grab);
        assert_eq!(cursor(38), Cursor::NotAllowed);
        assert_eq!(cursor(15), Cursor::ResizeEw);
        assert_eq!(cursor(14), Cursor::ResizeNs);
        assert_eq!(cursor(18), Cursor::ResizeColumn);
        assert_eq!(cursor(4), Cursor::Default, "wait");
        assert_eq!(cursor(45), Cursor::Default, "custom");
    }

    #[test]
    fn small_wheel_moves_add_up_and_a_turn_back_starts_afresh() {
        let mut rest = [0.0; 2];
        let moved: i32 = (0..10).map(|_| wheel_steps(&mut rest, 0.0, 0.4)[1]).sum();
        assert_eq!(moved, 4, "ten moves of 0.4 scroll 4 pixels, not 0");
        assert_eq!(wheel_steps(&mut rest, 0.0, -0.9), [0, 0], "turning back drops the leftover");
        assert_eq!(wheel_steps(&mut rest, 0.0, -0.2), [0, -1]);
        assert_eq!(wheel_steps(&mut rest, -120.0, 0.0), [-120, 0], "a wheel notch passes whole");
    }
}

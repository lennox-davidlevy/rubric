//! The writing: the closing `:::` under a new opener, and the editor's keys.

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::state::State;

/// After `:::` alone on a line, typing a space puts `:::` on the line below at the same indent,
/// unless the `:::` already there is free to close it (Neovim's `close_directive`,
/// `editors/nvim/lua/rubric/init.lua`). Called from the field's key handler for a typed space,
/// so the space and the closer are one undo step; returns whether it typed the space.
pub fn closer(edit: &mut TextEdit) -> bool {
    let (a, b) = edit.range();
    if a != b {
        return false;
    }
    let row = edit.line_of_byte(a);
    let line = edit.line_range(row);
    let text = &edit.text[line.clone()];
    let indent = &text[..text.len() - text.trim_start_matches([' ', '\t']).len()];
    if a != line.end || &text[indent.len()..] != ":::" {
        return false;
    }
    let below = (line.end < edit.text.len()).then(|| &edit.text[edit.line_range(row + 1)]);
    let close = format!("{indent}:::");
    let add = below != Some(close.as_str()) || open_blocks(&edit.text, row) > 0;
    let typed = if add { format!(" \n{close}") } else { " ".to_string() };
    edit.undo_group(|e| {
        e.set_selection(a, a);
        e.insert(&typed);
        e.set_caret(a + 1);
    });
    true
}

/// How many blocks are open above line `row` (0-based, exclusive): each `:::` opener adds one
/// and each bare `:::` closes the innermost; code fences are skipped. The theme line opens
/// nothing. Neovim also skips parts that take nothing inside, which the server names in
/// `rubric/alone`; the slice ignores that notification, so such a line counts as an opener.
pub fn open_blocks(text: &str, row: usize) -> usize {
    let mut depth: usize = 0;
    let mut fence: Option<(u8, usize)> = None;
    for l in text.split('\n').take(row) {
        let t = l.trim_start_matches([' ', '\t']);
        let mark = fence_mark(t);
        if let Some((ch, n)) = fence {
            if let Some((c, m)) = mark && c == ch && m >= n && t.trim_end().bytes().all(|b| b == ch) {
                fence = None;
            }
        } else if mark.is_some() {
            fence = mark;
        } else if let Some(after) = colons(t) {
            let after = after.trim_start();
            if after.trim_end().is_empty() {
                depth = depth.saturating_sub(1);
            } else if !(after == "theme" || after.starts_with("theme ") || after.starts_with("theme\t")) {
                depth += 1;
            }
        }
    }
    depth
}

/// What follows three or more colons at the start of `t`.
fn colons(t: &str) -> Option<&str> {
    let n = t.bytes().take_while(|&b| b == b':').count();
    (n >= 3).then(|| &t[n..])
}

fn fence_mark(t: &str) -> Option<(u8, usize)> {
    let ch = *t.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let n = t.bytes().take_while(|&b| b == ch).count();
    (n >= 3).then_some((ch, n))
}

/// A panel's field: the panel's keys first, then the field's own editing.
pub fn field_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use crate::panel::Taken;
    crate::trace::say(|| format!("key    field  {:?} {:?}", ev.key, ev.mods));
    // Keys reaching the field mean it has them, however it got them (a press on it).
    s.field_live = true;
    s.held = None;
    match crate::look::key(s, ev, tx) {
        Taken::Typing => false,
        // The panel closed; the key is not typed into a field that is gone.
        Taken::Passed => {
            tx.focus("editor", false);
            crate::state::schedule_save(s, tx);
            crate::state::sync_draft_boxes(s, tx);
            true
        }
        _ => {
            crate::state::schedule_save(s, tx);
            crate::state::sync_draft_boxes(s, tx);
            true
        }
    }
}

/// Window-wide key handler (`AppSpec::on_key`): handles Sites, the open drawer, open panels, and window
/// shortcuts even when the writing pane is hidden (page-only view) and no field has focus.
pub fn window_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.jev_key_sheet.is_some() {
        if ev.key == Key::Escape {
            crate::state::key_sheet_later(s, tx);
            return true;
        }
        if crate::toolbar::shortcut(ev) == Some(crate::toolbar::Shortcut::CloseWindow) {
            return crate::toolbar::key(s, ev, tx);
        }
        return false;
    }
    if crate::site_theme::key(s, ev, tx) {
        return true;
    }
    if crate::rubric::key(s, ev, tx) {
        return true;
    }
    if crate::parts::key(s, ev, tx) {
        return true;
    }
    if crate::sites::key(s, ev, tx) {
        return true;
    }
    if crate::drawer::key(s, ev, tx) {
        return true;
    }
    if crate::look::key(s, ev, tx) != crate::panel::Taken::Passed {
        crate::state::schedule_save(s, tx);
        crate::state::sync_draft_boxes(s, tx);
        return true;
    }
    if crate::toolbar::key(s, ev, tx) {
        return true;
    }
    if crate::draft::status_key(s, ev) {
        return true;
    }
    false
}

/// The title field's key handler: runs drawer, open panels, and window shortcuts first; Return
/// or Down at the title's end moves the caret to the writing's start; never inserts a line break.
pub fn title_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    crate::trace::say(|| format!("key    title  {:?} {:?}", ev.key, ev.mods));
    if crate::sites::key(s, ev, tx) {
        return true;
    }
    if crate::drawer::key(s, ev, tx) {
        return true;
    }
    if crate::look::key(s, ev, tx) != crate::panel::Taken::Passed {
        crate::state::schedule_save(s, tx);
        crate::state::sync_draft_boxes(s, tx);
        return true;
    }
    if crate::toolbar::key(s, ev, tx) {
        return true;
    }
    if crate::draft::status_key(s, ev) {
        return true;
    }
    if ev.key == Key::Tab {
        return true;
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        if ev.key == Key::Enter {
            s.edit.set_caret(0);
            tx.focus("editor", false);
            crate::state::moved(s);
            return true;
        }
        let end = s.title_edit.text.len();
        if ev.key == Key::Down && !ev.mods.shift && s.title_edit.range() == (end, end) {
            s.edit.set_caret(0);
            tx.focus("editor", false);
            crate::state::moved(s);
            return true;
        }
    }
    false
}

/// A key as the Vim engine reads it: bare keys, Tab, and Ctrl with a letter (the engine leaves
/// Tab and every Ctrl chord but `Ctrl+r` alone unless a `vimrc` maps it). Shifted arrows and
/// other chords stay the field's or the window's.
pub fn vim_input(ev: &KeyEvent) -> Option<crate::vim::Input> {
    use crate::vim::Input as I;
    let m = ev.mods;
    if m.alt {
        return None;
    }
    if m.cmd || m.ctrl {
        return match ev.key {
            Key::Command(c) if !m.shift && c.is_ascii_alphabetic() => Some(I::Ctrl(c.to_ascii_lowercase())),
            _ => None,
        };
    }
    Some(match &ev.key {
        Key::Escape => I::Esc,
        Key::Text(t) => {
            let mut c = t.chars();
            match (c.next(), c.next()) {
                (Some(ch), None) => I::Char(ch),
                _ => return None,
            }
        }
        Key::Backspace if !m.shift => I::Backspace,
        Key::Enter if !m.shift => I::Enter,
        Key::Delete if !m.shift => I::Delete,
        Key::Left if !m.shift => I::Left,
        Key::Right if !m.shift => I::Right,
        Key::Up if !m.shift => I::Up,
        Key::Down if !m.shift => I::Down,
        Key::Home if !m.shift => I::Home,
        Key::Tab if !m.shift => I::Tab,
        Key::End if !m.shift => I::End,
        _ => return None,
    })
}

/// The writing's Vim layer: whether it took the key. Outside Insert every typed key is taken,
/// so none reaches the text. Clipboard chords (`Ctrl+C`/`X`/`V`) and `p`/`P` outside Insert sync
/// with the OS clipboard even while the field is `read_only`.
fn vim_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let command = crate::state::vim_command(s);
    if command && (ev.mods.cmd || ev.mods.ctrl) && !ev.mods.alt {
        match ev.key {
            Key::Command('v') if !s.vim.has_command_map(&crate::vim::Input::Ctrl('v')) => {
                tx.read_clipboard(|s: &mut State, content, tx| {
                    let out = s.vim.paste_direct(&mut s.edit, content.text());
                    vim_out(s, out, tx);
                });
                return true;
            }
            Key::Command('c') if !s.vim.has_command_map(&crate::vim::Input::Ctrl('c')) => {
                if let Some(text) = s.vim.copy_selection(&s.edit) {
                    tx.copy(text);
                }
                return true;
            }
            Key::Command('x') if !s.vim.has_command_map(&crate::vim::Input::Ctrl('x')) => {
                let out = s.vim.cut_selection(&mut s.edit);
                vim_out(s, out, tx);
                return true;
            }
            _ => {}
        }
    }
    let Some(k) = vim_input(ev) else {
        return command && matches!(ev.key, Key::Text(_)) && !ev.mods.cmd && !ev.mods.ctrl;
    };
    if let Some((after, count)) = s.vim.wants_paste(&k) {
        s.vim.begin_paste();
        tx.read_clipboard(move |s: &mut State, content, tx| {
            let out = s.vim.paste_clip(&mut s.edit, content.text(), after, count);
            vim_out(s, out, tx);
        });
        return true;
    }
    let now = (tx.clock() * 1000.0) as u64;
    let out = s.vim.key(&mut s.edit, k, now);
    // Keys a map holds are played when its time is up, if no other key comes first.
    if let Some(due) = s.vim.due() {
        tx.wake_after(std::time::Duration::from_millis(due.saturating_sub(now)));
    }
    vim_out(s, out, tx);
    out.took
}

/// What the Vim engine did, told to the app: any yanked/deleted text goes to the OS clipboard,
/// and a changed text is saved and sent.
pub fn vim_out(s: &mut State, out: crate::vim::Out, tx: &mut Tx) {
    if let Some(text) = s.vim.take_copied() {
        tx.copy(text);
    }
    if out.changed {
        crate::state::changed(s);
        crate::state::schedule_save(s, tx);
        crate::state::sync_draft_boxes(s, tx);
    } else if out.took {
        crate::state::moved(s);
    }
}

/// The field's key handler, before focus navigation and the field's own editing. Tab is
/// always consumed, so focus never leaves the writing.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    crate::trace::say(|| format!("key    editor {:?} {:?}", ev.key, ev.mods));
    if crate::sites::key(s, ev, tx) {
        return true;
    }
    if crate::drawer::key(s, ev, tx) {
        return true;
    }
    // An open panel takes its keys first; any other key closes it and is the editor's.
    if crate::look::key(s, ev, tx) != crate::panel::Taken::Passed {
        crate::state::schedule_save(s, tx);
        crate::state::sync_draft_boxes(s, tx);
        return true;
    }
    if crate::toolbar::key(s, ev, tx) {
        return true;
    }
    // Vim keys, after panels and window shortcuts and before the line's own keys, so `Ctrl+r`
    // is Redo outside Insert. Tab and the rest go on below in every mode.
    if s.vim_on && vim_key(s, ev, tx) {
        return true;
    }
    // The status line's action has its key (for a `new:` line).
    if crate::draft::status_key(s, ev) {
        return true;
    }
    // Up or Backspace at the writing's start goes to the end of the title line.
    if s.post.is_managed()
        && !ev.mods.shift
        && !ev.mods.cmd
        && !ev.mods.ctrl
        && !ev.mods.alt
        && s.edit.range() == (0, 0)
        && matches!(ev.key, Key::Up | Key::Backspace)
    {
        let end = s.title_edit.text.len();
        s.title_edit.set_caret(end);
        tx.focus("post-title", false);
        return true;
    }
    // The `vimrc` is plain text: Tab opens no menu there, and no part is closed.
    if ev.key == Key::Tab && s.post.is_vimrc() {
        return true;
    }
    if ev.key == Key::Tab {
        crate::state::tab(s, tx);
        crate::state::schedule_save(s, tx);
        crate::state::sync_draft_boxes(s, tx);
        return true;
    }
    if !ev.mods.cmd && !ev.mods.ctrl && !s.post.is_vimrc() && matches!(&ev.key, Key::Text(t) if t == " ") && closer(&mut s.edit) {
        crate::state::changed(s);
        crate::state::schedule_save(s, tx);
        crate::state::sync_draft_boxes(s, tx);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end_of(text: &str, line: usize) -> TextEdit {
        let mut e = TextEdit::new(text);
        let r = e.line_range(line);
        e.set_caret(r.end);
        e
    }

    #[test]
    fn an_opener_on_an_empty_line_gets_a_closer_and_keeps_the_caret() {
        let mut e = at_end_of("a\n:::\nb", 1);
        assert!(closer(&mut e));
        assert_eq!(e.text, "a\n::: \n:::\nb");
        assert_eq!(e.range(), (6, 6), "the caret is after the space on the opener");
    }

    #[test]
    fn the_closer_keeps_the_indent() {
        let mut e = at_end_of("  :::", 0);
        assert!(closer(&mut e));
        assert_eq!(e.text, "  ::: \n  :::");
    }

    #[test]
    fn a_free_closer_below_is_used_and_none_is_added() {
        let mut e = at_end_of(":::\n:::", 0);
        assert!(closer(&mut e));
        assert_eq!(e.text, "::: \n:::");
    }

    #[test]
    fn inside_a_block_the_closer_below_is_that_blocks_so_another_is_added() {
        let mut e = at_end_of("::: quote\n:::\n:::", 1);
        assert!(closer(&mut e));
        assert_eq!(e.text, "::: quote\n::: \n:::\n:::");
    }

    #[test]
    fn no_closer_mid_line_or_after_words_or_with_a_selection() {
        for (text, caret) in [(":::", 1), ("::: a", 5), ("x :::", 5), ("::::", 4)] {
            let mut e = TextEdit::new(text);
            e.set_caret(caret);
            assert!(!closer(&mut e), "{text:?} at {caret}");
            assert_eq!(e.text, text);
        }
        let mut e = TextEdit::new(":::");
        e.set_selection(0, 3);
        assert!(!closer(&mut e));
    }

    #[test]
    fn one_undo_takes_back_the_space_and_the_closer() {
        let mut e = at_end_of("a\n:::", 1);
        assert!(closer(&mut e));
        e.undo();
        assert_eq!(e.text, "a\n:::");
    }

    #[test]
    fn open_blocks_skips_fences_and_the_theme_line() {
        assert_eq!(open_blocks("::: theme paper\n::: quote\n```\n:::\n```\n", 5), 1);
        assert_eq!(open_blocks("::: quote\n:::\n", 2), 0);
    }
}

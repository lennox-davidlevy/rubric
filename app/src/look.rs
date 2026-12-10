//! The list of app themes in a panel (Ctrl+T or Ctrl+,; Cmd on the Mac): moving draws the app in the theme
//! under the focus, Return keeps it, Esc goes back to the one before. And the routing of keys
//! to whatever panel is open.

use rune::{Key, KeyEvent, Spring, Tx};

use crate::panel::{self, Item, Panel, Row, Taken};
use crate::state::{self, State};
use crate::theme::Mode;

pub const THEMES: &str = "themes";
/// The list's first row: light or dark.
pub const MODE: &str = "mode";
const WIDTH: f32 = 250.0;

/// The key that opens and closes the list of themes: Cmd+T (Ctrl+T off the Mac).
pub fn themes_key(ev: &KeyEvent) -> bool {
    matches!(crate::toolbar::shortcut(ev), Some(crate::toolbar::Shortcut::Themes))
}

/// Opens the list with the theme drawn now under the focus.
pub fn open_themes(s: &mut State, tx: &mut Tx) {
    close_panels(s);
    show_themes(s);
    reveal(s, tx);
}

/// The list of themes as the only panel.
pub fn show_themes(s: &mut State) {
    let mode = Row::Seg {
        id: MODE.into(),
        label: "Mode".into(),
        choices: vec!["Light".into(), "Dark".into()],
        on: usize::from(s.look.mode == Mode::Dark),
    };
    let rows = std::iter::once(mode).chain(s.look.themes.iter().map(|e| {
        let item = Item::new(e.name.clone(), e.label()).check(e.name == s.look.name);
        let item = if e.own { item.note(crate::draft::CUSTOM) } else { item };
        // A theme with one mode is dimmed in the other.
        Row::Item(if e.has(s.look.mode) { item } else { item.off() })
    }));
    let mut p = Panel::new(THEMES, "Themes", WIDTH, rows.collect()).as_list();
    p.wraps = true;
    p.focus(&s.look.name);
    s.theme_before = Some((s.look.name.clone(), s.look.mode, s.look.follow_system));
    s.panels = vec![p];
}

/// The key of the element that draws a row.
pub fn row_key(panel: &str, row: &str) -> String {
    format!("row-{panel}-{row}")
}

/// Scrolls the row with the focus into its panel's view.
fn reveal(s: &State, tx: &mut Tx) {
    if let Some(p) = s.panels.last()
        && let Some(id) = p.active_id()
    {
        tx.scroll_into_view(row_key(&p.id, id));
    }
}

/// A key while a panel is open, and what the panel made of it (`Passed` with none open). From
/// the editor's key handler and from the panel's field.
pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> Taken {
    let Some(top) = s.panels.last().map(|p| p.id.clone()) else { return Taken::Passed };
    // What a panel changes shows at once: the row lit, a theme drawn.
    tx.color_motion(Spring::NONE);
    // A panel that opened by itself takes only its own keys; the rest are the writing's.
    if crate::inline::owns(&top) {
        return crate::inline::key(s, ev, tx);
    }
    // The drafter's chooser takes its own keys.
    if s.panels.last().is_some_and(|p| p.chooser.is_some()) {
        return crate::draft::chooser_key(s, ev, tx);
    }
    // The Date field's month has the keys while it is open.
    if top == crate::post::PANEL && let Some(taken) = crate::post::picker_key(s, ev, tx) {
        return taken;
    }
    // The key that opens the list of themes closes it.
    if top == THEMES && themes_key(ev) {
        close_panels(s);
        return Taken::Closed;
    }
    // The key that opens the Post panel closes it.
    if top == crate::post::PANEL && crate::toolbar::shortcut(ev) == Some(crate::toolbar::Shortcut::PostDetails) {
        crate::post::close(s, tx);
        return Taken::Closed;
    }
    // Pane, zoom and width shortcuts while the View popover is open update it in place
    // without closing it.
    if top == crate::toolbar::VIEW
        && let Some(sc) = crate::toolbar::shortcut(ev)
        && matches!(
            sc,
            crate::toolbar::Shortcut::BothPanes
                | crate::toolbar::Shortcut::WritingOnly
                | crate::toolbar::Shortcut::PageOnly
                | crate::toolbar::Shortcut::TogglePageWidth
                | crate::toolbar::Shortcut::WritingZoomOut
                | crate::toolbar::Shortcut::WritingZoomIn
                | crate::toolbar::Shortcut::WritingZoomReset
                | crate::toolbar::Shortcut::PageZoomOut
                | crate::toolbar::Shortcut::PageZoomIn
                | crate::toolbar::Shortcut::PageZoomReset
        )
    {
        crate::toolbar::key(s, ev, tx);
        return Taken::Moved;
    }
    // Return on the mode keeps the theme drawn, as on its row.
    if top == THEMES && ev.key == rune::Key::Enter && !ev.mods.cmd && !ev.mods.shift && !ev.mods.alt && s.panels.last().and_then(Panel::active_id) == Some(MODE) {
        let taken = Taken::Chose(s.look.name.clone());
        act(s, &top, taken.clone(), tx);
        return taken;
    }
    // A field row without the keys: typing on it, or Return, gives it the keys.
    if on_field(s) && !s.field_live && let Some(taken) = wake_field(s, ev, tx) {
        return taken;
    }
    let was_field = s.field_live;
    let peeking = s.panels.iter().any(|p| p.id == crate::draft::NEAR);
    let before = (s.panels.len(), s.panels.last().map(|p| p.active));
    let taken = panel::key(&mut s.panels, ev, &s.field.text, s.field_live);
    // A key that moved nothing (Down on the last row) tells no one.
    if taken == Taken::Moved && before == (s.panels.len(), s.panels.last().map(|p| p.active)) {
        return taken;
    }
    // A key that closed the panels closed the near list's look too.
    if s.panels.is_empty() && peeking && matches!(taken, Taken::Passed | Taken::Closed) {
        crate::draft::closed(s, true);
    } else {
        act(s, &top, taken.clone(), tx);
    }
    if taken != Taken::Typing {
        sync_field(s);
    }
    // Return in a field leaves it, as moving off it does.
    if matches!(taken, Taken::Submitted(..)) && s.field_live {
        s.field_live = false;
        hold(s);
    }
    follow(s, was_field, tx);
    taken
}

/// The field typed in is the top panel's row with the focus: a field taking the focus starts
/// from its row's value, and one left goes back to it. A field row reached by the keys or the
/// pointer does not have the keys until it is typed on, given Return or pressed: the writing
/// keeps them, so crossing a field moves no focus between two text inputs (which resets the
/// window's input method each time; see the findings).
pub fn sync_field(s: &mut State) {
    let at = s.panels.last().and_then(|p| match p.row() {
        Some(Row::Field { id, value, .. }) => Some(((p.id.clone(), id.clone()), value.clone())),
        _ => None,
    });
    if s.date_typed.is_some() && at.as_ref().map(|(k, _)| k) != s.field_of.as_ref() {
        crate::post::leave_date(s);
    }
    match at {
        Some((key, value)) if s.field_of.as_ref() != Some(&key) => {
            s.field = rune::TextEdit::new(value);
            let end = s.field.text.len();
            s.field.set_caret(end);
            s.field_of = Some(key);
            s.field_live = false;
        }
        Some(_) => {}
        None => {
            s.field_of = None;
            s.field_live = false;
        }
    }
    hold(s);
}

/// While a field row without the keys has the focus, a copy of the writing as it is: text the
/// input method commits to the writing then goes to the field instead (`typed_on_field`).
fn hold(s: &mut State) {
    if on_field(s) && !s.field_live {
        if s.held.as_ref().is_none_or(|h| h.text != s.edit.text) {
            s.held = Some(s.edit.clone());
        }
    } else {
        s.held = None;
    }
}

/// The top panel's row with the focus is a field.
fn on_field(s: &State) -> bool {
    matches!(s.panels.last().and_then(Panel::row), Some(Row::Field { .. }))
}

/// The field's text changed: whoever reads it as it is typed reads it, and a prompt's row keeps
/// it (its box grows with it). A prompt's words go on one line, so it holds no line break.
pub fn field_typed(s: &mut State, tx: &mut Tx) {
    crate::insert::typed(s, tx);
    crate::post::typed(s, tx);
    let Some(p) = s.panels.last_mut() else { return };
    let Some(Row::Field { prompt: true, value, .. }) = p.rows.get_mut(p.active) else { return };
    if s.field.text.contains(['\n', '\r']) {
        s.field.text = crate::post::sanitize_single_line(&s.field.text);
        let end = s.field.text.len();
        s.field.set_caret(end);
    }
    value.clone_from(&s.field.text);
}

/// The field gets the keys.
pub fn give_field(s: &mut State, tx: &mut Tx) {
    s.field_live = true;
    s.held = None;
    tx.focus("panel-field", false);
}

/// A key on a field row without the keys: a typed character, Backspace or Return gives the field
/// the keys, the character typed into it. None for any other key.
fn wake_field(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> Option<Taken> {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return None;
    }
    match &ev.key {
        Key::Text(t) => {
            s.field.insert(t);
            give_field(s, tx);
            field_typed(s, tx);
            Some(Taken::Typing)
        }
        Key::Backspace => {
            let end = s.field.text.len();
            if let Some(start) = s.field.text[..end].char_indices().next_back().map(|(i, _)| i) {
                s.field.set_selection(start, end);
                s.field.insert("");
            }
            give_field(s, tx);
            field_typed(s, tx);
            Some(Taken::Typing)
        }
        Key::Enter if !ev.mods.shift => {
            give_field(s, tx);
            Some(Taken::Moved)
        }
        _ => None,
    }
}

/// The writing changed while a field row without the keys had the focus: what the input method
/// committed was meant for the field. The writing goes back as it was, history and all, and the
/// text goes to the field, which gets the keys. False when the change was something else.
pub fn typed_on_field(s: &mut State, tx: &mut Tx) -> bool {
    if s.field_live || !on_field(s) {
        return false;
    }
    let Some(held) = s.held.take() else { return false };
    let (a, b) = held.range();
    let (was, now) = (&held.text, &s.edit.text);
    let tail = was.len() - b;
    let fits = now.len() >= a + tail && now.is_char_boundary(a) && now.is_char_boundary(now.len() - tail)
        && now[..a] == was[..a] && now[now.len() - tail..] == was[b..];
    if !fits {
        return false;
    }
    let typed = now[a..now.len() - tail].to_string();
    s.edit = held;
    s.field.insert(&typed);
    give_field(s, tx);
    field_typed(s, tx);
    true
}

/// A field that had the keys and is no longer the row with the focus gives them back to the
/// writing. Reaching a field gives it nothing.
fn follow(s: &mut State, was_field: bool, tx: &mut Tx) {
    if was_field && !(s.field_live && on_field(s)) {
        s.field_live = false;
        if !s.drawer.open && !s.sites.open && !s.site_settings.open && !s.rubric.open && !s.parts.open {
            tx.focus("editor", false);
        }
    }
}

/// What the panel `id` answered.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    if taken == Taken::Moved {
        moved(s, id);
        reveal(s, tx);
        return;
    }
    if id == THEMES {
        themes(s, taken);
    } else if id == crate::toolbar::VIEW {
        crate::toolbar::act(s, taken, tx);
    } else if id == crate::post::PANEL || id == crate::post::LEAVE {
        crate::post::act_in(s, id, taken, tx);
    } else if crate::drawer::owns_panel(id) {
        crate::drawer::act(s, id, taken, tx);
    } else if crate::rubric::owns_panel(id) {
        crate::rubric::act(s, id, taken, tx);
    } else if crate::parts::owns_panel(id) {
        crate::parts::act(s, id, taken, tx);
    } else if crate::site_theme::owns_panel(id) {
        crate::site_theme::act(s, id, taken, tx);
    } else if id == crate::sites::TILE_MENU {
        crate::sites::act(s, taken, tx);
    } else if crate::inline::owns(id) {
        crate::inline::act(s, id, taken, tx);
    } else {
        crate::draft::act(s, id, taken, tx);
    }
}

/// The focus moved to another row of the panel `id`, by a key or the pointer.
fn moved(s: &mut State, id: &str) {
    if id == THEMES {
        if let Some(name) = s.panels.last().and_then(|p| p.active_id()).filter(|n| *n != MODE).map(str::to_string) {
            state::show_theme(s, &name);
        }
    } else if crate::inline::owns(id) {
        crate::inline::moved(s, id);
    } else {
        crate::draft::moved(s, id);
    }
}

fn themes(s: &mut State, taken: Taken) {
    match taken {
        Taken::Set(id, on) if id == MODE => {
            let mode = if on == 1 { Mode::Dark } else { Mode::Light };
            // A theme drawn that lacks the mode stays drawn until another is chosen.
            match s.look.themes.iter().find(|e| e.name == s.look.name).is_none_or(|e| e.has(mode)) {
                true => s.look.set_mode(mode),
                false => s.look.mode = mode,
            }
            s.spans = state::spans(s);
            mark_modes(s);
        }
        Taken::Chose(name) => {
            s.look.follow_system = false;
            state::show_theme(s, &name);
            // Kept with the mode it is drawn in.
            if let Some(m) = s.look.themes.iter().find(|e| e.name == name).and_then(|e| e.only()) {
                s.look.mode = m;
            }
            if let Err(e) = s.look.keep() {
                eprintln!("theme not kept: {e}");
            }
            s.theme_before = None;
            s.panels.clear();
            state::sync_settings(s);
        }
        Taken::Closed | Taken::Passed => restore(s),
        _ => {}
    }
}

/// The list's rows after the mode changed: a theme without it dimmed, and the focus on the
/// first row that can be chosen if its own cannot.
fn mark_modes(s: &mut State) {
    let mode = s.look.mode;
    let Some(p) = s.panels.iter_mut().find(|p| p.id == THEMES) else { return };
    for r in &mut p.rows {
        if let Row::Item(i) = r {
            i.off = !s.look.themes.iter().find(|e| e.name == i.id).is_none_or(|e| e.has(mode));
        }
    }
    if !p.rows.get(p.active).is_some_and(Row::takes_focus) {
        p.active = p.rows.iter().position(Row::takes_focus).unwrap_or(0);
    }
}

/// The theme list closed without a choice: the theme before it comes back.
fn restore(s: &mut State) {
    if let Some((name, mode, follow_system)) = s.theme_before.take() {
        s.look.follow_system = follow_system;
        s.look.mode = mode;
        state::show_theme(s, &name);
    }
}

/// Closes every panel as Esc would, its owner told.
pub fn close_panels(s: &mut State) {
    // Text typed in the Date field is read as the panel goes.
    crate::post::leave_date(s);
    s.date_picker = None;
    // The next panel to open hangs from its own line.
    s.anchor = None;
    s.anchor_wait = false;
    let Some(id) = s.panels.first().map(|p| p.id.clone()) else {
        crate::toolbar::sync_cover(s);
        return;
    };
    let peeking = s.panels.iter().any(|p| p.id == crate::draft::NEAR);
    let looking = s.panels.iter().any(|p| matches!(p.id.as_str(), crate::insert::LIST | crate::insert::SIMILAR | crate::insert::GROUP));
    s.panels.clear();
    crate::toolbar::sync_cover(s);
    s.field_of = None;
    s.field_live = false;
    s.held = None;
    s.chooser_filter_live = false;
    if id == THEMES {
        restore(s);
    } else if id == crate::toolbar::VIEW {
        // View popover holds no server state.
    } else if id == crate::post::PANEL {
        s.cover_fallback = false;
    } else if crate::drawer::owns_panel(&id) {
        s.drawer.menu = None;
    } else if id == crate::sites::TILE_MENU {
        s.sites.menu_tile = None;
    } else if crate::inline::owns(&id) {
        // Built again from where the caret is.
    } else if crate::insert::owns(&id) {
        crate::insert::closed(s, looking);
        crate::draft::closed(s, false);
    } else {
        crate::draft::closed(s, peeking);
    }
}

/// A press outside the panels: each closes as Esc closes it, the top first (a take shown goes
/// back, a field's words are dropped), and what Esc only steps back from closes too.
pub fn outside(s: &mut State, tx: &mut Tx) {
    let esc = KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() };
    while !s.panels.is_empty() {
        let n = s.panels.len();
        key(s, &esc, tx);
        if s.panels.len() >= n {
            close_panels(s);
        }
    }
}

/// The pointer is over a row: it takes the focus, and the owner hears of it as a move.
pub fn hovered(s: &mut State, depth: usize, i: usize, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    let Some(p) = s.panels.get_mut(depth) else { return };
    if p.active == i || !p.rows.get(i).is_some_and(Row::takes_focus) {
        return;
    }
    p.active = i;
    let id = p.id.clone();
    if depth + 1 == s.panels.len() {
        let was_field = s.field_live;
        moved(s, &id);
        sync_field(s);
        follow(s, was_field, tx);
    }
}

/// A press on a row: an item is chosen, a segment set.
pub fn pressed(s: &mut State, depth: usize, i: usize, segment: Option<usize>, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    // A row that cannot be chosen does nothing.
    if !s.panels.get(depth).and_then(|p| p.rows.get(i)).is_some_and(Row::takes_focus) {
        return;
    }
    let was_field = s.field_live;
    // A second panel open beside: a press on the first goes back to it.
    while s.panels.len() > depth + 1 {
        back(s, tx);
    }
    let Some(p) = s.panels.get_mut(depth) else { return };
    p.active = i;
    let id = p.id.clone();
    let taken = match (&mut p.rows[i], segment) {
        (Row::Item(item), _) => Taken::Chose(item.id.clone()),
        (Row::Seg { id, on, .. }, Some(n)) if *on != n => {
            *on = n;
            Taken::Set(id.clone(), n)
        }
        // An icon acts even when it is the one chosen: Both panes puts the divider back at half.
        (Row::Icons { id, on, .. }, Some(n)) => {
            *on = n;
            Taken::Set(id.clone(), n)
        }
        (Row::Field { .. }, _) => {
            sync_field(s);
            give_field(s, tx);
            return;
        }
        (Row::Warn { id, .. }, _) => Taken::Chose(id.clone()),
        _ => return,
    };
    act(s, &id, taken, tx);
    sync_field(s);
    follow(s, was_field, tx);
    keys_home(s, tx);
    state::schedule_save(s, tx);
    state::sync_draft_boxes(s, tx);
}

/// After a press in a panel the keys go where they would after a key: the field that has them,
/// or the writing.
fn keys_home(s: &State, tx: &mut Tx) {
    if !s.field_live && !s.drawer.open && !s.sites.open && !s.site_settings.open && s.split > 0.0 {
        tx.focus("editor", false);
    }
}

/// A press on a stepper's `-` (`-1`), `+` (`1`), or reset (`0`) control.
pub fn step_pressed(s: &mut State, depth: usize, i: usize, delta: i8, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    while s.panels.len() > depth + 1 {
        back(s, tx);
    }
    let Some(p) = s.panels.get_mut(depth) else { return };
    let Some(Row::Step { id, can_dec, can_inc, .. }) = p.rows.get(i) else { return };
    if (delta < 0 && !*can_dec) || (delta > 0 && !*can_inc) {
        return;
    }
    let (pid, rid) = (p.id.clone(), id.clone());
    p.active = i;
    act(s, &pid, Taken::Step(rid, delta), tx);
    keys_home(s, tx);
}

/// A press on an item's chip: the chip's panel.
pub fn chip_pressed(s: &mut State, depth: usize, i: usize, tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
    while s.panels.len() > depth + 1 {
        back(s, tx);
    }
    let Some(p) = s.panels.get_mut(depth) else { return };
    let Some(Row::Item(item)) = p.rows.get(i) else { return };
    let (pid, iid) = (p.id.clone(), item.id.clone());
    p.active = i;
    act(s, &pid, Taken::Chip(iid), tx);
    keys_home(s, tx);
}

/// The row back from a second panel drawn in the first's place.
pub fn back(s: &mut State, tx: &mut Tx) {
    if s.panels.len() > 1 {
        let id = s.panels.last().map(|p| p.id.clone()).unwrap_or_default();
        s.panels.pop();
        s.chooser_filter_live = false;
        act(s, &id, Taken::Back, tx);
        tx.focus("editor", false);
    }
}

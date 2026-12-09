//! The app's panel: rows, controls and a field in one surface at a line of the writing, as the
//! design draws its menus (`RubricWindow.dc.html`, the `I`, `S`, `H`, `G`, `F`, `T` and `X`
//! rows). Plain data with no Rune in it but keys, so the tests need no window. Whoever opened a
//! panel acts on what `key` answers; `view` draws it.

use rune::{Key, KeyEvent};

/// A row's height in points, as the design's.
pub const ITEM: f32 = 30.0;
pub const SEP: f32 = 9.0;
pub const HEAD: f32 = 26.0;
pub const SEG: f32 = 32.0;
pub const STEP: f32 = 32.0;
pub const FIELD: f32 = 36.0;
pub const TITLE: f32 = 28.0;
/// A text row's line: caption type and its leading.
pub const TEXT_LINE: f32 = 16.0;
pub const WARN: f32 = 56.0;
/// The surface's padding and border, the gap to the line, between two panels, and what a
/// panel keeps clear of the pane's edges.
pub const PAD: f32 = 4.0;
pub const BORDER: f32 = 1.0;
pub const GAP: f32 = 6.0;
pub const MARGIN: f32 = 8.0;
/// The most rows a list shows at once, under its field or heading; the rest scroll.
pub const LIST_ROWS: f32 = 12.0;
/// A prompt's panel (what to change, what a new part is): wide enough for a sentence a line.
pub const PROMPT_WIDTH: f32 = 340.0;
/// A prompt's box: as tall as this many lines at the least, and at the most before it scrolls.
pub const PROMPT_LINES: (f32, f32) = (3.0, 6.0);
/// A prompt's box padding, left and right (`PROMPT_PAD.0`) and top and bottom (`.1`).
pub const PROMPT_PAD: (f32, f32) = (9.0, 7.0);

/// A key held with Cmd (Ctrl off the Mac), and Shift/Alt when set, or a bare key when `bare`,
/// that chooses a row from anywhere in its panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub key: Key,
    pub shift: bool,
    pub alt: bool,
    pub bare: bool,
}

impl Chord {
    pub fn cmd(key: Key) -> Chord {
        Chord { key, shift: false, alt: false, bare: false }
    }

    pub fn cmd_shift(key: Key) -> Chord {
        Chord { key, shift: true, alt: false, bare: false }
    }

    pub fn cmd_alt(key: Key) -> Chord {
        Chord { key, shift: false, alt: true, bare: false }
    }

    pub fn bare(key: Key) -> Chord {
        Chord { key, shift: false, alt: false, bare: true }
    }

    pub fn matches(&self, ev: &KeyEvent) -> bool {
        if self.bare {
            !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift && ev.key == self.key
        } else {
            ev.mods.cmd && ev.mods.alt == self.alt && ev.mods.shift == self.shift && ev.key == self.key
        }
    }

    /// "⌘↩" on the Mac, "Ctrl+Enter" elsewhere (or "Esc" for a bare key).
    pub fn label(&self) -> String {
        let mac = cfg!(target_os = "macos");
        if self.bare {
            return match &self.key {
                Key::Escape => "Esc".to_string(),
                Key::Enter => if mac { "↩".to_string() } else { "Enter".to_string() },
                other => format!("{other:?}"),
            };
        }
        let key = match &self.key {
            Key::Enter => if mac { "↩".to_string() } else { "Enter".to_string() },
            Key::Delete | Key::Backspace => if mac { "⌫".to_string() } else { "Delete".to_string() },
            Key::Command(c) => c.to_ascii_uppercase().to_string(),
            other => format!("{other:?}"),
        };
        match (mac, self.alt, self.shift) {
            (true, false, false) => format!("⌘{key}"),
            (true, false, true) => format!("⇧⌘{key}"),
            (true, true, false) => format!("⌥⌘{key}"),
            (true, true, true) => format!("⌥⇧⌘{key}"),
            (false, false, false) => format!("Ctrl+{key}"),
            (false, false, true) => format!("Ctrl+Shift+{key}"),
            (false, true, false) => format!("Ctrl+Alt+{key}"),
            (false, true, true) => format!("Ctrl+Alt+Shift+{key}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    /// Words after the label, in the second color.
    pub note: Option<String>,
    /// The note is a value: in the third color.
    pub quiet: bool,
    /// The drafter's model, quiet at the row's right ("Opus"); pressed, the drafter's panel.
    pub chip: Option<String>,
    /// The chip drawn as this icon (a name in `icons::named`), `chip` its name and tip.
    pub chip_icon: Option<&'static str>,
    /// The chip drawn as a drafter's note: its tool's mark, its model and its effort's bars.
    pub note_of: Option<crate::draft::Note>,
    pub key: Option<Chord>,
    /// The one chosen.
    pub check: bool,
    /// Opens another panel.
    pub more: bool,
    /// Removes something: drawn in the failed color.
    pub danger: bool,
    /// Cannot be chosen: drawn dim, passed over by the keys and the pointer.
    pub off: bool,
    /// An icon before the label (a name in `icons::named`).
    pub icon: Option<&'static str>,
}

impl Item {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Item {
        Item { id: id.into(), label: label.into(), ..Item::default() }
    }
    pub fn note(mut self, n: impl Into<String>) -> Item {
        self.note = Some(n.into());
        self
    }
    /// A value at the row's right, in the third color.
    pub fn value(mut self, v: impl Into<String>) -> Item {
        self.note = Some(v.into());
        self.quiet = true;
        self
    }
    /// The drafter: its tool's mark, its model's name and its effort's bars at the row's right.
    /// No tip: the row already shows it (David, R4).
    pub fn drafter(mut self, d: &crate::draft::Note) -> Item {
        self.chip = Some(d.name.clone());
        self.note_of = Some(d.clone());
        self
    }

    pub fn chip(mut self, c: impl Into<String>) -> Item {
        self.chip = Some(c.into());
        self
    }
    /// A chip drawn as an icon, its name in its tip.
    pub fn chip_icon(mut self, icon: &'static str, name: impl Into<String>) -> Item {
        self.chip = Some(name.into());
        self.chip_icon = Some(icon);
        self
    }
    pub fn key(mut self, k: Key) -> Item {
        self.key = Some(Chord::cmd(k));
        self
    }
    pub fn key_chord(mut self, c: Chord) -> Item {
        self.key = Some(c);
        self
    }
    pub fn check(mut self, on: bool) -> Item {
        self.check = on;
        self
    }
    pub fn more(mut self) -> Item {
        self.more = true;
        self
    }
    pub fn danger(mut self) -> Item {
        self.danger = true;
        self
    }
    pub fn off(mut self) -> Item {
        self.off = true;
        self
    }
    pub fn icon(mut self, name: &'static str) -> Item {
        self.icon = Some(name);
        self
    }
}

/// One icon of a `Row::Icons`: its id (which names its icon to the view), its name and key.
#[derive(Clone, Debug, PartialEq)]
pub struct IconChoice {
    pub id: String,
    pub name: String,
    pub key: Option<Chord>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Item(Item),
    /// A hairline between groups.
    Sep,
    /// A group's name, and a note at its right.
    Head { name: String, note: String },
    /// A choice of a few: Left and Right change it.
    Seg { id: String, label: String, choices: Vec<String>, on: usize },
    /// A choice of a few with no label, each its name after its icon if it has one. Left and
    /// Right change it, as a `Seg`.
    Icons { id: String, choices: Vec<IconChoice>, on: usize },
    /// A numeric/named stepper (`−  100%  +` with a reset key): Left/Right step, Return resets.
    Step {
        id: String,
        label: String,
        value: String,
        /// True when not at its resting default (drawn in `ink` instead of `ink2`).
        changed: bool,
        can_dec: bool,
        can_inc: bool,
        /// The reset key, in both buttons' tips.
        key: Option<Chord>,
        /// The `−` and `+` keys, in their tips.
        dec_key: Option<Chord>,
        inc_key: Option<Chord>,
    },
    /// A line of text, typed in `State::field` while it has the focus; `value` is what it
    /// shows otherwise, and what the field starts with. A `prompt` (what a drafter is asked)
    /// wraps in a box that grows with its words, `PROMPT_LINES` tall, and keeps `value` in step
    /// with what is typed; any other field is one line.
    Field { id: String, label: Option<String>, placeholder: String, value: String, prompt: bool },
    Title(String),
    Text(String),
    /// What is wrong with the row above, in the failed color, and its one fix, a button that
    /// Return or a press takes (`Not a date`, `Use 29 November`).
    Warn { id: String, name: String, fix: String },
}

/// A row's height in a panel `width` wide: a text row as tall as the lines it wraps to.
pub fn row_height(r: &Row, width: f32) -> f32 {
    match r {
        Row::Text(t) => text_height(t, width),
        Row::Field { prompt: true, value, .. } => prompt_height(value, width),
        _ => r.height(),
    }
}

/// A prompt's words' room in a panel `width` wide: the panel's padding and border, the row's
/// 2 points a side, the box's border and padding, and a few points for the caret.
pub fn prompt_room(width: f32) -> f32 {
    (width - 2.0 * (PAD + BORDER) - 2.0 * 2.0 - 2.0 * BORDER - 2.0 * PROMPT_PAD.0 - 4.0).max(1.0)
}

/// How many lines a prompt's box shows for `words` in a panel `width` wide: as many as they
/// wrap to, within `PROMPT_LINES`.
pub fn prompt_lines(words: &str, width: f32) -> f32 {
    let line = crate::fonts::ui(400.0).line_px();
    let h = if words.is_empty() { line } else { rune::text::measure(words, &[], crate::fonts::ui(400.0), Some(prompt_room(width))).1 };
    (h / line).round().clamp(PROMPT_LINES.0, PROMPT_LINES.1)
}

/// A prompt's box: its lines, padding and border.
pub fn prompt_box(words: &str, width: f32) -> f32 {
    prompt_lines(words, width) * crate::fonts::ui(400.0).line_px() + 2.0 * PROMPT_PAD.1 + 2.0 * BORDER
}

/// A prompt's row: its box and 3 points over and under it.
pub fn prompt_height(words: &str, width: f32) -> f32 {
    prompt_box(words, width) + 6.0
}

/// A text row's height in a panel `width` wide: one line, or as many as the words wrap to.
pub fn text_height(t: &str, width: f32) -> f32 {
    let room = (width - 2.0 * (PAD + BORDER) - 20.0).max(1.0);
    let w = crate::draft::caption_width(t);
    // Words wrap short of the full width, so a second line comes a little early.
    let lines = if w <= room { 1.0 } else { (w / (room * 0.9)).ceil() };
    4.0 + lines * TEXT_LINE + 8.0
}

impl Row {
    pub fn height(&self) -> f32 {
        match self {
            Row::Item(_) => ITEM,
            Row::Sep => SEP,
            Row::Head { .. } => HEAD,
            Row::Seg { .. } | Row::Icons { .. } => SEG,
            Row::Step { .. } => STEP,
            Row::Field { prompt: true, value, .. } => prompt_height(value, PROMPT_WIDTH),
            Row::Field { .. } => FIELD,
            Row::Title(_) => TITLE,
            Row::Text(t) => text_height(t, 250.0),
            Row::Warn { .. } => WARN,
        }
    }

    /// Rows the keys and the pointer stop on.
    pub fn takes_focus(&self) -> bool {
        match self {
            Row::Item(i) => !i.off,
            Row::Seg { .. } | Row::Icons { .. } | Row::Step { .. } | Row::Field { .. } | Row::Warn { .. } => true,
            _ => false,
        }
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Row::Item(i) => Some(&i.id),
            Row::Seg { id, .. } | Row::Icons { id, .. } | Row::Step { id, .. } | Row::Field { id, .. } | Row::Warn { id, .. } => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// What the panel is, for whoever acts on it.
    pub id: String,
    /// What a panel that replaces this one in a narrow pane shows as its way back.
    pub name: String,
    pub rows: Vec<Row>,
    /// The row with the focus: an index into `rows`.
    pub active: usize,
    pub width: f32,
    /// The row of the panel under it that opened this one.
    pub from: Option<usize>,
    /// Down on the last row goes to the first, Up on the first to the last.
    pub wraps: bool,
    /// A list: at most `LIST_ROWS` rows tall under its leading rows (a field, a heading), the
    /// rest scrolling.
    pub list: bool,
    /// The drafter's chooser, drawn in the menu's place under a row back to it (`name`), in
    /// place of rows.
    pub chooser: Option<Box<crate::chooser::Chooser>>,
}

impl Panel {
    pub fn new(id: impl Into<String>, name: impl Into<String>, width: f32, rows: Vec<Row>) -> Panel {
        let active = rows.iter().position(Row::takes_focus).unwrap_or(0);
        Panel { id: id.into(), name: name.into(), rows, active, width, from: None, wraps: false, list: false, chooser: None }
    }

    /// Its drawn width: its own, widened to hold a drafter's note whole beside its row's label,
    /// up to the chooser's width.
    pub fn drawn_width(&self) -> f32 {
        let need = self.rows.iter().filter_map(|r| match r {
            Row::Item(i) => i.note_of.as_ref().map(|n| {
                let more = if i.more { 8.0 + 6.0 } else { 0.0 };
                2.0 * (PAD + BORDER) + 10.0 + crate::draft::ui_width(&i.label, 13.0).ceil() + 2.0 * 8.0 + n.width() + more + 8.0
            }),
            _ => None,
        }).fold(0.0, f32::max);
        self.width.max(need.min(crate::chooser::WIDTH))
    }

    /// A list: at most `LIST_ROWS` rows tall under its leading rows, the rest scrolling.
    pub fn as_list(mut self) -> Panel {
        self.list = true;
        self
    }

    /// How many rows stay put over a list's scrolling rows: those before its first item (a
    /// field, a heading, the list of themes' mode). None for a panel that is no list.
    pub fn lead(&self) -> usize {
        if !self.list {
            return 0;
        }
        self.rows.iter().position(|r| matches!(r, Row::Item(_))).unwrap_or(self.rows.len())
    }

    /// The row with the focus, if it takes it.
    pub fn row(&self) -> Option<&Row> {
        self.rows.get(self.active).filter(|r| r.takes_focus())
    }

    /// Puts the focus on the row with `id`.
    pub fn focus(&mut self, id: &str) -> bool {
        match self.rows.iter().position(|r| r.takes_focus() && r.id() == Some(id)) {
            Some(i) => {
                self.active = i;
                true
            }
            None => false,
        }
    }

    pub fn active_id(&self) -> Option<&str> {
        self.row().and_then(Row::id)
    }

    /// The rows' heights, the padding and the border; a list's rows under its lead at most
    /// `LIST_ROWS` items tall.
    pub fn height(&self) -> f32 {
        let height = |r: &Row| row_height(r, self.width);
        if self.chooser.is_some() {
            return ITEM + SEP + crate::chooser::BODY + 2.0 * (PAD + BORDER);
        }
        let lead = self.lead();
        let fixed: f32 = self.rows[..lead].iter().map(height).sum();
        let mut rest: f32 = self.rows[lead..].iter().map(height).sum();
        if self.list {
            rest = rest.min(LIST_ROWS * ITEM);
        }
        fixed + rest + 2.0 * (PAD + BORDER)
    }

    /// The top of row `i`, from the panel's top.
    pub fn row_top(&self, i: usize) -> f32 {
        BORDER + PAD + self.rows.iter().take(i).map(|r| row_height(r, self.width)).sum::<f32>()
    }

    pub(crate) fn step(&mut self, down: bool) -> bool {
        let takes = |&i: &usize| self.rows[i].takes_focus();
        let found = if down {
            (self.active + 1..self.rows.len()).find(takes).or_else(|| self.wraps.then(|| (0..self.active).find(takes)).flatten())
        } else {
            (0..self.active).rev().find(takes).or_else(|| self.wraps.then(|| (self.active + 1..self.rows.len()).rev().find(takes)).flatten())
        };
        match found {
            Some(i) => {
                self.active = i;
                true
            }
            None => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Taken {
    /// The focus moved to another row, or the key changed nothing and stays the panel's.
    Moved,
    Chose(String),
    /// A `Seg` took the choice at this index.
    Set(String, usize),
    /// A `Step` stepped by `-1` (smaller), `1` (larger), or `0` (reset).
    Step(String, i8),
    /// Return in a field, with its text.
    Submitted(String, String),
    /// Esc on a second panel: it closed and the first has the focus.
    Back,
    Closed,
    /// Right on an item with a chip: the chip's panel.
    Chip(String),
    /// The field's own editing takes it.
    Typing,
    /// Not the panel's key: it closes and the editor takes it.
    Passed,
}

/// A key in the top panel of `stack`: Up and Down, and Tab and Shift+Tab, over the rows that
/// take the focus; Left and Right change a `Seg`; Return chooses an `Item` or submits a
/// `Field` (`text` is the field's); a row's own key chooses it from anywhere in the panel; Esc
/// goes back one panel, then closes; typing in a `Field` that is `live` (has the keys) stays
/// there; any other key closes the panels and is the editor's. Tab never chooses: it is the
/// key that opens a menu, and a second Tab must not act.
pub fn key(stack: &mut Vec<Panel>, ev: &KeyEvent, text: &str, live: bool) -> Taken {
    let depth = stack.len();
    let Some(panel) = stack.last_mut() else { return Taken::Passed };
    let in_field = live && matches!(panel.row(), Some(Row::Field { .. }));
    let on_prompt = matches!(panel.row(), Some(Row::Field { prompt: true, .. }));
    if ev.mods.cmd {
        let chosen = panel.rows.iter().find_map(|r| match r {
            Row::Item(i) if !i.off && i.key.as_ref().is_some_and(|k| k.matches(ev)) => Some(Taken::Chose(i.id.clone())),
            Row::Step { id, key: Some(k), .. } if k.matches(ev) => Some(Taken::Step(id.clone(), 0)),
            _ => None,
        });
        if let Some(taken) = chosen {
            return taken;
        }
        // Cut, copy, paste and select-all in a field are the field's.
        if in_field && matches!(&ev.key, Key::Command('a' | 'c' | 'v' | 'x' | 'z')) {
            return Taken::Typing;
        }
        stack.clear();
        return Taken::Passed;
    }
    match &ev.key {
        Key::Escape => {
            stack.pop();
            if stack.is_empty() { Taken::Closed } else { Taken::Back }
        }
        // In a prompt with the keys, Up and Down move between its lines.
        Key::Up | Key::Down if in_field && on_prompt => Taken::Typing,
        Key::Up | Key::Down if !ev.mods.shift => {
            panel.step(ev.key == Key::Down);
            Taken::Moved
        }
        Key::Tab => {
            panel.step(!ev.mods.shift);
            Taken::Moved
        }
        // A field is one line: Shift+Return breaks none, and closes nothing.
        Key::Enter if ev.mods.shift && matches!(panel.row(), Some(Row::Field { .. })) => Taken::Moved,
        Key::Enter if !ev.mods.shift => match panel.row().cloned() {
            Some(Row::Item(i)) => Taken::Chose(i.id),
            Some(Row::Warn { id, .. }) => Taken::Chose(id),
            Some(Row::Step { id, .. }) => Taken::Step(id, 0),
            // Return takes the icon chosen again (Both panes puts the divider back at half).
            Some(Row::Icons { id, on, .. }) => Taken::Set(id, on),
            Some(Row::Field { id, .. }) => Taken::Submitted(id, text.to_string()),
            _ => Taken::Moved,
        },
        Key::Left | Key::Right if !ev.mods.shift && !in_field => {
            let right = ev.key == Key::Right;
            match &mut panel.rows[panel.active] {
                Row::Icons { id, choices, on, .. } => {
                    let next = if right { (*on + 1).min(choices.len().saturating_sub(1)) } else { on.saturating_sub(1) };
                    if next == *on {
                        return Taken::Moved;
                    }
                    *on = next;
                    Taken::Set(id.clone(), next)
                }
                Row::Seg { id, choices, on, .. } => {
                    let next = if right { (*on + 1).min(choices.len().saturating_sub(1)) } else { on.saturating_sub(1) };
                    if next == *on {
                        return Taken::Moved;
                    }
                    *on = next;
                    Taken::Set(id.clone(), next)
                }
                Row::Step { id, can_dec, can_inc, .. } => {
                    if right && *can_inc {
                        Taken::Step(id.clone(), 1)
                    } else if !right && *can_dec {
                        Taken::Step(id.clone(), -1)
                    } else {
                        Taken::Moved
                    }
                }
                // Left on a second panel goes back to the first.
                _ if !right && depth > 1 => {
                    stack.pop();
                    Taken::Back
                }
                // Right on a row that opens another panel opens it.
                Row::Item(i) if right && i.more => Taken::Chose(i.id.clone()),
                // Right on a row with a chip opens the chip's panel.
                Row::Item(i) if right && i.chip.is_some() => Taken::Chip(i.id.clone()),
                // On a field without the keys: nothing to move in.
                Row::Field { .. } => Taken::Moved,
                _ => {
                    stack.clear();
                    Taken::Passed
                }
            }
        }
        _ if in_field => Taken::Typing,
        _ => {
            stack.clear();
            Taken::Passed
        }
    }
}

/// Where each shown panel goes, `[x, y, w, h]` in window points, and whether the second took
/// the first's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub rects: Vec<[f32; 4]>,
    /// The second panel is drawn where the first was, with a row back to it.
    pub replaced: bool,
}

/// A panel's place for a line at `line` (`[x, y, w, h]`, the caret's) in the writing pane
/// `pane`: under the line, or above it when it does not fit there, its left edge at the line's
/// unless that would cross the pane's right edge, as tall as the room allows (its rows scroll).
/// A second panel goes beside the first at the row that opened it; when the pane is too
/// narrow for both it takes the first's place. Nothing leaves the pane: the page is a native
/// window over everything right of it.
pub fn place(mut line: [f32; 4], pane: [f32; 4], stack: &[Panel]) -> Placed {
    let Some(first) = stack.first() else { return Placed { rects: Vec::new(), replaced: false } };
    let (left, top) = (pane[0] + MARGIN, pane[1] + MARGIN);
    let (right, bottom) = (pane[0] + pane[2] - MARGIN, pane[1] + pane[3] - MARGIN);
    // A line scrolled out of the pane hangs the panel from the pane's nearest edge.
    line[1] = line[1].min(pane[1] + pane[3] - line[3]).max(pane[1]);
    let fit = |w: f32| w.min(right - left).max(0.0);
    let x_at = |x: f32, w: f32| x.min(right - w).max(left);
    let w1 = fit(first.drawn_width());
    let x1 = x_at(line[0], w1);
    let (below, above) = (bottom - (line[1] + line[3] + GAP), line[1] - GAP - top);
    let h = first.height();
    let (y1, h1) = if h <= below || below >= above {
        (line[1] + line[3] + GAP, h.min(below.max(0.0)))
    } else {
        let h1 = h.min(above.max(0.0));
        (line[1] - GAP - h1, h1)
    };
    let mut rects = vec![[x1, y1, w1, h1]];
    let Some(second) = stack.get(1) else { return Placed { rects, replaced: false } };
    let w2 = fit(second.drawn_width());
    if x1 + w1 + GAP + w2 <= right {
        let at = second.from.map_or(0.0, |i| first.row_top(i) - BORDER - PAD);
        let h2 = second.height().min(bottom - top);
        let y2 = (y1 + at).min(bottom - h2).max(top);
        rects.push([x1 + w1 + GAP, y2, w2, h2]);
        return Placed { rects, replaced: false };
    }
    // Too narrow for both: the second, with a row back, where the first was.
    let h2 = (second.height() + ITEM).min(bottom - top);
    let y2 = if y1 + h2 <= bottom { y1 } else { (y1 + h1 - h2).max(top) };
    Placed { rects: vec![[x_at(x1, w2), y2, w2, h2]], replaced: true }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn panel() -> Panel {
        Panel::new("p", "Part", 250.0, vec![
            Row::Title("Quote".into()),
            Row::Item(Item::new("keep", "Keep").key(Key::Enter)),
            Row::Sep,
            Row::Head { name: "Look".into(), note: String::new() },
            Row::Seg { id: "size".into(), label: "Size".into(), choices: vec!["Normal".into(), "Large".into()], on: 0 },
            Row::Field { id: "words".into(), label: None, placeholder: "words".into(), value: String::new(), prompt: false },
            Row::Item(Item::new("remove", "Remove").danger()),
        ])
    }

    fn ev(key: Key) -> KeyEvent {
        KeyEvent { key, mods: Mods::default() }
    }

    fn cmd(key: Key) -> KeyEvent {
        KeyEvent { key, mods: Mods { cmd: true, ..Mods::default() } }
    }

    fn active(s: &[Panel]) -> Option<String> {
        s.last().and_then(|p| p.active_id().map(str::to_string))
    }

    fn prompt(words: &str) -> Row {
        Row::Field { id: "words".into(), label: None, placeholder: String::new(), value: words.into(), prompt: true }
    }

    #[test]
    fn a_prompt_is_three_lines_at_the_least_and_six_at_the_most() {
        let lines = |w: &str| prompt_lines(w, PROMPT_WIDTH);
        assert_eq!(lines(""), 3.0);
        let five = "a kitten that walks in and out of the picture, ".repeat(4);
        assert!(lines(&five) > 3.0 && lines(&five) < 6.0, "{}", lines(&five));
        assert_eq!(lines(&five.repeat(5)), 6.0);
        assert!(row_height(&prompt(&five), PROMPT_WIDTH) > row_height(&prompt(""), PROMPT_WIDTH));
    }

    #[test]
    fn shift_return_on_a_field_breaks_nothing_and_closes_nothing() {
        let mut s = vec![Panel::new("p", "Change", PROMPT_WIDTH, vec![prompt("torn"), Row::Sep, Row::Item(Item::new("go", "Go"))])];
        let shift_return = KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } };
        for live in [false, true] {
            assert_eq!(key(&mut s, &shift_return, "torn", live), Taken::Moved);
            assert_eq!(s.len(), 1);
        }
        // In the prompt with the keys, Up and Down are its own; without them, they move.
        assert_eq!(key(&mut s, &ev(Key::Down), "torn", true), Taken::Typing);
        assert_eq!(active(&s).as_deref(), Some("words"));
        key(&mut s, &ev(Key::Down), "torn", false);
        assert_eq!(active(&s).as_deref(), Some("go"));
    }

    #[test]
    fn up_and_down_stop_only_on_rows_that_take_the_focus_and_at_the_ends() {
        let mut s = vec![panel()];
        assert_eq!(active(&s).as_deref(), Some("keep"), "the title is passed over");
        let order: Vec<_> = (0..5).map(|_| {
            key(&mut s, &ev(Key::Down), "", true);
            active(&s).unwrap()
        }).collect();
        assert_eq!(order, ["size", "words", "remove", "remove", "remove"]);
        for _ in 0..5 {
            key(&mut s, &ev(Key::Up), "", true);
        }
        assert_eq!(active(&s).as_deref(), Some("keep"));
    }

    #[test]
    fn a_panel_that_wraps_goes_from_its_last_row_to_its_first_and_back() {
        let mut s = vec![panel()];
        s[0].wraps = true;
        s[0].focus("remove");
        assert_eq!(key(&mut s, &ev(Key::Down), "", false), Taken::Moved);
        assert_eq!(active(&s).as_deref(), Some("keep"), "the title is passed over");
        key(&mut s, &ev(Key::Up), "", false);
        assert_eq!(active(&s).as_deref(), Some("remove"));
        let mut one = vec![Panel::new("p", "P", 200.0, vec![Row::Item(Item::new("a", "A")), Row::Item(Item::new("b", "B").off())])];
        one[0].wraps = true;
        key(&mut one, &ev(Key::Down), "", false);
        assert_eq!(active(&one).as_deref(), Some("a"), "a row that is off is passed over");
    }

    #[test]
    fn tab_moves_as_down_and_shift_tab_as_up_and_neither_chooses() {
        let mut s = vec![panel()];
        assert_eq!(key(&mut s, &ev(Key::Tab), "", false), Taken::Moved);
        assert_eq!(active(&s).as_deref(), Some("size"));
        let back = KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } };
        assert_eq!(key(&mut s, &back, "", false), Taken::Moved);
        assert_eq!(key(&mut s, &back, "", false), Taken::Moved, "at the top it stays");
        assert_eq!(active(&s).as_deref(), Some("keep"));
        s[0].focus("words");
        assert_eq!(key(&mut s, &ev(Key::Tab), "typed", true), Taken::Moved, "a field with the keys is left");
        assert_eq!(active(&s).as_deref(), Some("remove"));
    }

    #[test]
    fn a_field_without_the_keys_takes_no_typing() {
        let mut s = vec![panel()];
        s[0].focus("words");
        assert_eq!(key(&mut s, &ev(Key::Left), "", false), Taken::Moved);
        assert_eq!(key(&mut s, &ev(Key::Down), "", false), Taken::Moved);
        assert_eq!(active(&s).as_deref(), Some("remove"));
    }

    #[test]
    fn an_item_that_is_off_takes_no_focus() {
        let mut s = vec![Panel::new("p", "P", 200.0, vec![
            Row::Item(Item::new("a", "A").off()),
            Row::Item(Item::new("b", "B")),
            Row::Item(Item::new("c", "C").off()),
        ])];
        assert_eq!(active(&s).as_deref(), Some("b"), "the first that can be chosen");
        key(&mut s, &ev(Key::Down), "", true);
        key(&mut s, &ev(Key::Up), "", true);
        assert_eq!(active(&s).as_deref(), Some("b"));
        assert!(!s[0].focus("c"));
    }

    #[test]
    fn left_and_right_change_a_seg_and_stop_at_its_ends() {
        let mut s = vec![panel()];
        s[0].focus("size");
        assert_eq!(key(&mut s, &ev(Key::Left), "", true), Taken::Moved);
        assert_eq!(key(&mut s, &ev(Key::Right), "", true), Taken::Set("size".into(), 1));
        assert_eq!(key(&mut s, &ev(Key::Right), "", true), Taken::Moved);
        assert!(matches!(&s[0].rows[4], Row::Seg { on: 1, .. }));
        assert_eq!(key(&mut s, &ev(Key::Left), "", true), Taken::Set("size".into(), 0));
    }

    #[test]
    fn return_chooses_an_item_and_submits_a_field() {
        let mut s = vec![panel()];
        assert_eq!(key(&mut s, &ev(Key::Enter), "", true), Taken::Chose("keep".into()));
        s[0].focus("words");
        assert_eq!(key(&mut s, &ev(Key::Enter), "torn edge", true), Taken::Submitted("words".into(), "torn edge".into()));
    }

    #[test]
    fn a_rows_own_key_chooses_it_from_another_row() {
        let mut s = vec![panel()];
        s[0].focus("remove");
        assert_eq!(key(&mut s, &cmd(Key::Enter), "", true), Taken::Chose("keep".into()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn typing_in_a_field_stays_there_and_elsewhere_it_closes_the_panel() {
        let mut s = vec![panel()];
        s[0].focus("words");
        for k in [Key::Text("a".into()), Key::Backspace, Key::Left, Key::Right, Key::Home] {
            assert_eq!(key(&mut s, &ev(k), "", true), Taken::Typing);
        }
        assert_eq!(key(&mut s, &cmd(Key::Command('v')), "", true), Taken::Typing);
        s[0].focus("keep");
        assert_eq!(key(&mut s, &ev(Key::Text("a".into())), "", true), Taken::Passed);
        assert!(s.is_empty());
        let mut s = vec![panel()];
        assert_eq!(key(&mut s, &cmd(Key::Command('s')), "", true), Taken::Passed, "Ctrl+S is the editor's");
        assert!(s.is_empty());
    }

    #[test]
    fn esc_goes_back_one_panel_then_closes() {
        let mut s = vec![panel(), Panel::new("more", "More", 200.0, vec![Row::Item(Item::new("a", "A"))])];
        assert_eq!(key(&mut s, &ev(Key::Escape), "", true), Taken::Back);
        assert_eq!(s.len(), 1);
        assert_eq!(key(&mut s, &ev(Key::Escape), "", true), Taken::Closed);
        assert!(s.is_empty());
    }

    #[test]
    fn left_on_a_second_panel_goes_back_and_right_on_more_opens() {
        let more = Panel::new("first", "First", 200.0, vec![Row::Item(Item::new("plain", "Plain")), Row::Item(Item::new("deeper", "Deeper").more())]);
        let mut s = vec![more.clone(), Panel::new("second", "Second", 200.0, vec![Row::Item(Item::new("a", "A"))])];
        assert_eq!(key(&mut s, &ev(Key::Left), "", true), Taken::Back);
        assert_eq!(s.len(), 1);
        s[0].focus("deeper");
        assert_eq!(key(&mut s, &ev(Key::Right), "", true), Taken::Chose("deeper".into()));
        assert_eq!(s.len(), 1, "the owner opens what comes next");
    }

    const PANE: [f32; 4] = [0.0, 40.0, 700.0, 660.0];

    fn small() -> Panel {
        Panel::new("s", "Small", 250.0, vec![Row::Item(Item::new("a", "A")), Row::Item(Item::new("b", "B")), Row::Item(Item::new("c", "C"))])
    }

    fn inside(r: [f32; 4], pane: [f32; 4]) -> bool {
        r[0] >= pane[0] + MARGIN && r[1] >= pane[1] + MARGIN && r[0] + r[2] <= pane[0] + pane[2] - MARGIN + 0.01 && r[1] + r[3] <= pane[1] + pane[3] - MARGIN + 0.01
    }

    #[test]
    fn under_the_line_when_there_is_room_and_above_it_near_the_bottom() {
        let p = place([100.0, 200.0, 2.0, 29.0], PANE, &[small()]);
        assert_eq!(p.rects[0], [100.0, 235.0, 250.0, small().height()]);
        let p = place([100.0, 640.0, 2.0, 29.0], PANE, &[small()]);
        let r = p.rects[0];
        assert_eq!(r[1] + r[3], 640.0 - GAP, "ends just above the line");
        assert!(inside(r, PANE), "{r:?}");
    }

    #[test]
    fn a_panel_taller_than_the_room_is_cut_to_it() {
        let long = Panel::new("l", "Long", 250.0, (0..40).map(|i| Row::Item(Item::new(i.to_string(), "x"))).collect());
        let r = place([100.0, 300.0, 2.0, 29.0], PANE, &[long]).rects[0];
        assert!(r[3] < 40.0 * ITEM && inside(r, PANE), "{r:?}");
    }

    fn long(n: usize) -> Panel {
        let rows = std::iter::once(Row::Field { id: "find".into(), label: None, placeholder: String::new(), value: String::new(), prompt: false })
            .chain((0..n).map(|i| Row::Item(Item::new(i.to_string(), "x"))));
        Panel::new("l", "Long", 250.0, rows.collect()).as_list()
    }

    #[test]
    fn a_list_is_at_most_twelve_rows_under_its_field() {
        assert_eq!(long(40).height(), FIELD + 12.0 * ITEM + 2.0 * (PAD + BORDER));
        assert_eq!(long(3).height(), FIELD + 3.0 * ITEM + 2.0 * (PAD + BORDER), "a short one is as tall as its rows");
        let mut menu = long(40);
        menu.list = false;
        assert_eq!(menu.height(), FIELD + 40.0 * ITEM + 2.0 * (PAD + BORDER), "a menu is as tall as its rows");
    }

    #[test]
    fn a_list_with_too_little_room_under_its_line_goes_above_it_whole() {
        let h = long(40).height();
        // 157 points under the line, 446 above.
        let r = place([100.0, 500.0, 2.0, 29.0], PANE, &[long(40)]).rects[0];
        assert_eq!(r[3], h, "not made shorter");
        assert_eq!(r[1] + r[3], 500.0 - GAP, "above the line");
        assert!(inside(r, PANE), "{r:?}");
    }

    #[test]
    fn a_second_panel_goes_beside_the_first_at_its_row() {
        let mut second = small();
        second.from = Some(2);
        let p = place([20.0, 100.0, 2.0, 29.0], PANE, &[small(), second]);
        assert!(!p.replaced);
        let (a, b) = (p.rects[0], p.rects[1]);
        assert_eq!(b[0], a[0] + a[2] + GAP);
        assert_eq!(b[1], a[1] + 2.0 * ITEM, "level with the row that opened it");
        assert!(inside(b, PANE));
    }

    #[test]
    fn in_a_narrow_pane_the_second_takes_the_firsts_place() {
        let narrow = [0.0, 40.0, 380.0, 660.0];
        let mut second = small();
        second.from = Some(1);
        let first = place([20.0, 100.0, 2.0, 29.0], narrow, &[small()]).rects[0];
        let p = place([20.0, 100.0, 2.0, 29.0], narrow, &[small(), second.clone()]);
        assert!(p.replaced);
        assert_eq!(p.rects.len(), 1);
        let r = p.rects[0];
        assert_eq!((r[0], r[1]), (first[0], first[1]));
        assert_eq!(r[3], second.height() + ITEM, "with a row back");
        assert!(inside(r, narrow));
    }

    #[test]
    fn inside_the_pane_at_its_right_edge_and_when_it_is_narrower_than_the_panel() {
        let r = place([680.0, 100.0, 2.0, 29.0], PANE, &[small()]).rects[0];
        assert!(inside(r, PANE), "{r:?}");
        let tiny = [0.0, 40.0, 200.0, 660.0];
        let r = place([150.0, 100.0, 2.0, 29.0], tiny, &[small()]).rects[0];
        assert_eq!(r[2], 200.0 - 2.0 * MARGIN);
        assert!(inside(r, tiny), "{r:?}");
    }

    #[test]
    fn a_stepper_row_steps_left_and_right_stops_at_ends_and_resets_on_return_or_chord() {
        let reset = Chord::cmd_alt(Key::Command('0'));
        let make = |can_dec: bool, can_inc: bool| {
            vec![Panel::new("v", "View", 252.0, vec![Row::Step {
                id: "page-zoom".into(),
                label: "Page".into(),
                value: "100%".into(),
                changed: false,
                can_dec,
                can_inc,
                key: Some(reset.clone()),
                dec_key: None,
                inc_key: None,
            }])]
        };
        let mut s = make(true, true);
        assert_eq!(key(&mut s, &ev(Key::Left), "", false), Taken::Step("page-zoom".into(), -1));
        assert_eq!(key(&mut s, &ev(Key::Right), "", false), Taken::Step("page-zoom".into(), 1));
        assert_eq!(key(&mut s, &ev(Key::Enter), "", false), Taken::Step("page-zoom".into(), 0));
        let alt_zero = KeyEvent { key: Key::Command('0'), mods: Mods { cmd: true, ctrl: true, alt: true, ..Mods::default() } };
        assert_eq!(key(&mut s, &alt_zero, "", false), Taken::Step("page-zoom".into(), 0));

        let mut at_min = make(false, true);
        assert_eq!(key(&mut at_min, &ev(Key::Left), "", false), Taken::Moved);
        assert_eq!(key(&mut at_min, &ev(Key::Right), "", false), Taken::Step("page-zoom".into(), 1));

        let mut at_max = make(true, false);
        assert_eq!(key(&mut at_max, &ev(Key::Right), "", false), Taken::Moved);
        assert_eq!(key(&mut at_max, &ev(Key::Left), "", false), Taken::Step("page-zoom".into(), -1));
    }
}

//! The drafter's chooser: one element, drawn at the caret in place of a line's menu and in
//! Settings under `Drafting` (`docs/app-shell.md`, sitting 12). Tools at the left, each with its
//! mark; the chosen tool's models at the right, scrolling inside a set height, with a filter
//! over them only when they do not all fit; under them the effort as a meter and its step's
//! name. In a narrow pane the tools are a row of marks above the models.
//!
//! [`Chooser`] is plain data with its keys (`key`), so the tests need no window. Each window
//! keeps one, builds it from what it knows, and acts on what a key or a press answers ([`Act`]),
//! through [`Owner`].

use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, Side, Spring, TextEdit, Tx, col, el, icon, row, text, text_input};

use crate::draft::{Tool, readable};
use crate::fonts;
use crate::theme::Palette;
use crate::tip::{self, HasTips, Tip};

/// The chooser's width when there is room for both columns.
pub const WIDTH: f32 = 432.0;
/// The tools' column.
pub const TOOLS: f32 = 156.0;
/// A row: a tool, a model.
pub const ROW: f32 = 30.0;
/// The body's set height: eight tools and the padding around them.
pub const BODY: f32 = 8.0 * ROW + 2.0 * PAD;
const PAD: f32 = 4.0;
/// The filter's row.
pub const FILTER: f32 = 36.0;
/// The effort's row under the models, with its hairline.
pub const EFFORT: f32 = 41.0;
/// The row of marks in a narrow pane, with its hairline.
pub const MARKS: f32 = 41.0;
/// A bar of the meter in the chooser, as drawn.
pub const BAR_W: f32 = 8.0;
/// A bar's pressable width (its height is the effort's row).
pub const BAR_HIT: f32 = 16.0;

/// Where the keys are in the chooser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    #[default]
    Tools,
    Filter,
    Models,
    Effort,
}

/// What the keys and the pointer have lit: the zone with the keys, the tool and the model lit
/// (the model an index into the filtered list).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nav {
    pub zone: Zone,
    pub tool_at: usize,
    pub model_at: usize,
}

/// What a key or a press in the chooser asks of its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The lit row or zone changed; nothing chosen.
    Moved,
    /// Look at a tool: its models shown, nothing chosen.
    Tool(String),
    Model(String),
    Effort(String),
    /// The filter's own editing takes the key.
    Typing,
    /// Esc, or `‹`: back to the menu (at the caret) or nothing (Settings).
    Back,
    /// Not the chooser's key.
    Pass,
    /// The pointer moved onto a row.
    Hover(Zone, usize),
    /// A press on the filter: it takes the keys.
    Filter,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chooser {
    /// The tools the server names, one not installed dimmed.
    pub tools: Vec<Tool>,
    /// The chosen tool.
    pub tool: String,
    /// The tool looked at, whose models are shown; empty for the chosen tool. Looking chooses
    /// nothing: only a model pressed does.
    pub shown: String,
    /// The shown tool's models; none while they load.
    pub models: Option<Vec<String>>,
    /// The chosen model, ticked only while its tool is shown.
    pub model: Option<String>,
    /// Where the keys start in a tool looked at: its list's first row (`first_of`).
    pub first: Option<String>,
    /// The chosen model's efforts, least first; none until the tool's models and the model's
    /// steps are known, so another tool's are never drawn.
    pub steps: Option<Vec<String>>,
    pub effort: Option<String>,
    /// What is typed in the filter.
    pub filter: String,
    pub nav: Nav,
    /// The tools as a row of marks above the models.
    pub narrow: bool,
    /// The stand-in drafts: its row only, nothing to choose.
    pub stand_in: bool,
    /// What the models' place says when the tool lists none ("No site open", an error).
    pub empty: Option<String>,
}

/// Which bars of a meter of `steps` are filled for `effort`: the chosen step and those under it.
/// None when the model has no steps (no meter); none filled when no effort is set (the tool's
/// own default, which the app cannot know).
pub fn fill(steps: &[String], effort: Option<&str>) -> Option<Vec<bool>> {
    if steps.is_empty() {
        return None;
    }
    let k = effort.and_then(|e| steps.iter().position(|s| s == e)).map_or(0, |i| i + 1);
    Some((0..steps.len()).map(|i| i < k).collect())
}

/// Where the keys start in a tool looked at: the top of its list, whatever it offers first or
/// was last chosen there. None while its models load.
pub fn first_of(models: Option<&Vec<String>>) -> Option<String> {
    models.and_then(|l| l.first().cloned())
}

/// Efforts from least to most, as the server orders them.
const ORDER: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

fn rank(e: &str) -> usize {
    ORDER.iter().position(|x| *x == e).unwrap_or(ORDER.len())
}

/// The effort a model starts with when chosen: none stays none (the tool's own default holds
/// for every model); one it offers stays; one it lacks becomes its nearest step, the lower on a
/// tie; and a model with no steps takes none.
pub fn effort_for(steps: &[String], effort: Option<&str>) -> Option<String> {
    let e = effort?;
    if steps.iter().any(|s| s == e) {
        return Some(e.to_string());
    }
    steps.iter().min_by_key(|s| (rank(s).abs_diff(rank(e)), rank(s))).cloned()
}

impl Chooser {
    /// The tool whose models are shown.
    pub fn shown(&self) -> &str {
        if self.shown.is_empty() { &self.tool } else { &self.shown }
    }

    /// Another tool than the chosen one is looked at.
    pub fn looking(&self) -> bool {
        self.shown() != self.tool
    }

    /// The model ticked: the chosen one, while its tool is shown.
    pub fn ticked(&self) -> Option<&str> {
        if self.looking() { None } else { self.model.as_deref() }
    }

    /// The model the keys start on in the shown tool.
    pub fn start_model(&self) -> Option<&String> {
        if self.looking() { self.first.as_ref() } else { self.model.as_ref() }
    }

    /// The models that match the filter, by any part of `provider/model`, with their index in
    /// the whole list.
    pub fn filtered(&self) -> Vec<&String> {
        let f = self.filter.trim().to_lowercase();
        self.models.iter().flatten().filter(|m| f.is_empty() || m.to_lowercase().contains(&f)).collect()
    }

    /// Room for the models' rows, without the filter.
    fn room(&self) -> f32 {
        BODY - 2.0 * PAD - EFFORT - if self.narrow { MARKS } else { 0.0 }
    }

    /// The filter shows only when the tool's models do not all fit.
    pub fn shows_filter(&self) -> bool {
        self.models.as_ref().is_some_and(|m| m.len() as f32 * ROW > self.room())
    }

    /// The meter's bars, or none; none while another tool is looked at.
    pub fn meter(&self) -> Option<Vec<bool>> {
        if self.looking() {
            return None;
        }
        self.steps.as_deref().and_then(|s| fill(s, self.effort.as_deref()))
    }

    /// The zones the keys can be in, in Tab's order.
    fn zones(&self) -> Vec<Zone> {
        let mut z = vec![Zone::Tools];
        if self.shows_filter() {
            z.push(Zone::Filter);
        }
        if !self.filtered().is_empty() {
            z.push(Zone::Models);
        }
        if self.meter().is_some() {
            z.push(Zone::Effort);
        }
        z
    }

    /// Where the keys start: on the shown tool's start model when the models are known, else
    /// on the tools.
    pub fn start(&mut self) {
        let shown = self.shown().to_string();
        self.nav.tool_at = self.tools.iter().position(|t| t.name == shown).unwrap_or(0);
        let list = self.filtered();
        match self.start_model().and_then(|m| list.iter().position(|x| *x == m)) {
            Some(i) => {
                self.nav.model_at = i;
                self.nav.zone = Zone::Models;
            }
            None if !list.is_empty() => {
                self.nav.model_at = 0;
                self.nav.zone = Zone::Models;
            }
            None => self.nav.zone = Zone::Tools,
        }
    }

    /// The lit zone and rows kept inside what is shown now (a filter typed, a tool's list come).
    pub fn settle(&mut self) {
        let n = self.filtered().len();
        self.nav.model_at = self.nav.model_at.min(n.saturating_sub(1));
        self.nav.tool_at = self.nav.tool_at.min(self.tools.len().saturating_sub(1));
        if !self.zones().contains(&self.nav.zone) {
            self.nav.zone = if self.nav.zone == Zone::Effort && n > 0 { Zone::Models } else if self.shows_filter() && self.nav.zone == Zone::Models { Zone::Filter } else { Zone::Tools };
        }
    }

    /// A key in the chooser.
    pub fn key(&mut self, ev: &KeyEvent) -> Act {
        let zone = self.nav.zone;
        if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
            if zone == Zone::Filter && ev.mods.cmd && matches!(&ev.key, Key::Command('a' | 'c' | 'v' | 'x' | 'z')) {
                return Act::Typing;
            }
            return Act::Pass;
        }
        match &ev.key {
            Key::Escape => return Act::Back,
            Key::Tab => {
                let zones = self.zones();
                let at = zones.iter().position(|z| *z == zone).unwrap_or(0);
                let next = if ev.mods.shift { (at + zones.len() - 1) % zones.len() } else { (at + 1) % zones.len() };
                self.nav.zone = zones[next];
                return Act::Moved;
            }
            _ => {}
        }
        let (down, up) = if self.narrow && zone == Zone::Tools { (Key::Right, Key::Left) } else { (Key::Down, Key::Up) };
        match zone {
            Zone::Tools => {
                if ev.key == down || ev.key == up {
                    let fwd = ev.key == down;
                    let n = self.tools.len();
                    let mut i = self.nav.tool_at;
                    while (fwd && i + 1 < n) || (!fwd && i > 0) {
                        i = if fwd { i + 1 } else { i - 1 };
                        if self.tools[i].installed {
                            self.nav.tool_at = i;
                            // The keys moving to a tool show its models.
                            return Act::Tool(self.tools[i].name.clone());
                        }
                    }
                    return Act::Moved;
                }
                match &ev.key {
                    Key::Enter => match self.tools.get(self.nav.tool_at) {
                        Some(t) if t.installed && t.name != self.shown() => Act::Tool(t.name.clone()),
                        Some(t) if t.installed => self.into_models(),
                        _ => Act::Moved,
                    },
                    Key::Right | Key::Down => self.into_models(),
                    // Left from the tools is the way back, as on any second panel.
                    Key::Left => Act::Back,
                    Key::Up => Act::Moved,
                    Key::Text(_) | Key::Backspace if self.shows_filter() => {
                        self.nav.zone = Zone::Filter;
                        Act::Typing
                    }
                    _ => Act::Pass,
                }
            }
            Zone::Filter => match &ev.key {
                Key::Down => {
                    if !self.filtered().is_empty() {
                        self.nav.zone = Zone::Models;
                        self.nav.model_at = 0;
                    }
                    Act::Moved
                }
                Key::Up => {
                    if self.narrow {
                        self.nav.zone = Zone::Tools;
                    }
                    Act::Moved
                }
                Key::Enter => match self.filtered().get(self.nav.model_at) {
                    Some(m) => Act::Model((*m).clone()),
                    None => Act::Moved,
                },
                _ => Act::Typing,
            },
            Zone::Models => {
                let n = self.filtered().len();
                match &ev.key {
                    Key::Down if self.nav.model_at + 1 < n => {
                        self.nav.model_at += 1;
                        Act::Moved
                    }
                    Key::Down => {
                        if self.meter().is_some() {
                            self.nav.zone = Zone::Effort;
                        }
                        Act::Moved
                    }
                    Key::Up if self.nav.model_at > 0 => {
                        self.nav.model_at -= 1;
                        Act::Moved
                    }
                    Key::Up => {
                        if self.shows_filter() {
                            self.nav.zone = Zone::Filter;
                        } else if self.narrow {
                            self.nav.zone = Zone::Tools;
                        }
                        Act::Moved
                    }
                    Key::Left if !self.narrow => {
                        self.nav.zone = Zone::Tools;
                        Act::Moved
                    }
                    Key::Enter => match self.filtered().get(self.nav.model_at) {
                        Some(m) => Act::Model((*m).clone()),
                        None => Act::Moved,
                    },
                    Key::Text(_) | Key::Backspace if self.shows_filter() => {
                        self.nav.zone = Zone::Filter;
                        Act::Typing
                    }
                    Key::Left | Key::Right => Act::Moved,
                    _ => Act::Pass,
                }
            }
            Zone::Effort => {
                let Some(steps) = self.steps.clone().filter(|s| !s.is_empty()) else { return Act::Moved };
                let at = self.effort.as_ref().and_then(|e| steps.iter().position(|s| s == e));
                match &ev.key {
                    Key::Left | Key::Right => {
                        let next = match (at, ev.key == Key::Right) {
                            (None, true) => Some(0),
                            (None, false) => None,
                            (Some(i), true) => Some((i + 1).min(steps.len() - 1)),
                            (Some(i), false) => Some(i.saturating_sub(1)),
                        };
                        match next {
                            Some(i) if Some(i) != at => Act::Effort(steps[i].clone()),
                            _ => Act::Moved,
                        }
                    }
                    Key::Up => {
                        self.nav.zone = if self.filtered().is_empty() { Zone::Tools } else { Zone::Models };
                        Act::Moved
                    }
                    Key::Down | Key::Enter => Act::Moved,
                    _ => Act::Pass,
                }
            }
        }
    }

    fn into_models(&mut self) -> Act {
        if self.shows_filter() {
            self.nav.zone = Zone::Filter;
        } else if !self.filtered().is_empty() {
            self.nav.zone = Zone::Models;
            self.nav.model_at = self.start_model().and_then(|m| self.filtered().iter().position(|x| *x == m)).unwrap_or(0);
        }
        Act::Moved
    }
}

/// A window that draws a chooser: it acts on what the chooser answers and holds its filter.
pub trait Owner: HasTips {
    fn act(s: &mut Self, a: Act, tx: &mut Tx);
    fn filter(s: &mut Self) -> &mut TextEdit;
    /// A key while the filter has the keys; true when taken.
    fn filter_key(s: &mut Self, ev: &KeyEvent, tx: &mut Tx) -> bool;
    /// The filter's text changed.
    fn filtered(s: &mut Self, tx: &mut Tx);
}

/// The key of the element that draws a model's row: its tool and its name, so one tool's rows
/// never turn into another's.
pub fn model_key(prefix: &str, tool: &str, model: &str) -> String {
    format!("{prefix}-model-{tool}-{model}")
}

/// The filter's input's key.
pub fn filter_key(prefix: &str) -> String {
    format!("{prefix}-filter")
}

/// The models' scroll's key.
pub fn scroll_key(prefix: &str) -> String {
    format!("{prefix}-models-scroll")
}

/// The meter at its two sizes: in a Draft row's note, and in the chooser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Row,
    Chooser,
}

fn bar(size: Size) -> (f32, f32, f32) {
    match size {
        Size::Row => (3.0, 10.0, 2.0),
        Size::Chooser => (BAR_W, 14.0, 2.0),
    }
}

/// The width of a meter of `n` bars.
pub fn meter_width(n: usize, size: Size) -> f32 {
    let (w, _, gap) = bar(size);
    n as f32 * w + n.saturating_sub(1) as f32 * gap
}

/// `bars` as equal bars, filled in ink, the rest in the hairline's color.
pub fn meter(p: &Palette, bars: &[bool], size: Size) -> El {
    let (w, h, gap) = bar(size);
    let mut r = row().gap(gap).center_y();
    for &on in bars {
        r = r.child(el().w(w).h(h).radius(1.0).fill(if on { p.ink } else { p.line }));
    }
    r
}

/// The chooser's body, `h` tall: drawn the same in both windows. `prefix` keys its elements;
/// `filter` is the owner's filter text.
pub fn view<S: Owner>(c: &Chooser, p: &Palette, filter: &TextEdit, h: f32, prefix: &str) -> El {
    let kit = crate::kit(p);
    let lit = |z: Zone| c.nav.zone == z;
    // The tools: a column of rows with marks and names, or in a narrow pane a row of marks.
    let mut tools = if c.narrow { row().w_full().h(MARKS - 1.0).px(PAD).gap(2.0).center_y() } else { col().w(TOOLS).h_full().padding(PAD) };
    for (i, t) in c.tools.iter().enumerate() {
        let chosen = t.name == c.tool;
        let shown = t.name == c.shown();
        let keyed = lit(Zone::Tools) && c.nav.tool_at == i;
        let ink = if t.installed { p.ink } else { p.ink3 };
        // In the row of marks the chosen tool's is ink and the others the second color.
        let mark_ink = if !t.installed { p.ink3 } else if c.narrow && !chosen { p.ink2 } else { p.ink };
        let mark = icon(crate::marks::of(&t.name), 16.0).color(mark_ink);
        let base = if c.narrow {
            row().w(32.0).h(ROW).center()
        } else {
            row().w_full().h(ROW).px(8.0).gap(8.0).center_y()
        };
        let mut r = base.key(format!("{prefix}-tool-{}", t.name)).radius(5.0)
            .fill(if shown || keyed { p.hover } else { p.pop.alpha(0.0) })
            .child(mark);
        if c.narrow && chosen {
            // The chosen tool's mark has a 2-point ink bar under it; the others none.
            r = r.child(el().key(format!("{prefix}-tool-bar-{}", t.name)).absolute(8.0, ROW - 5.0).w(16.0).h(2.0).radius(1.0).fill(p.ink));
        }
        if !c.narrow {
            r = r.child(text(t.label.clone()).font(fonts::ui(400.0)).color(ink).truncate().shrink());
            if chosen {
                // The chosen tool ends with the check its chosen model has.
                r = r.child(el().grow(1.0)).child(icon(&crate::icons::CHECK, 14.0).key(format!("{prefix}-tool-check")).color(p.ink));
            }
        }
        if t.installed {
            let name = t.name.clone();
            r = r.cursor(Cursor::Pointer)
                .on_pointer_move_local(move |s: &mut S, _, tx| S::act(s, Act::Hover(Zone::Tools, i), tx))
                .on_press(move |s: &mut S, tx: &mut rune::Tx| S::act(s, Act::Tool(name.clone()), tx));
        }
        tools = tools.child(if c.narrow { tip::with::<S>(r, format!("{prefix}-tool-{}", t.name), Tip::new(t.label.clone())) } else { r });
    }

    // The models.
    let mut models = col().grow(1.0).min_w(0.0).h_full().padding(PAD);
    if c.shows_filter() {
        let input = text_input(filter, fonts::ui(400.0))
            .key(filter_key(prefix))
            .label("Filter")
            .single_line()
            .grow(1.0)
            .min_w(0.0)
            .color(p.ink)
            .caret(p.accent, p.accent.alpha(0.25))
            .on_edit(|s: &mut S| S::filter(s))
            .on_input_change(|s: &mut S, tx| S::filtered(s, tx))
            .on_input_key(|s: &mut S, ev, tx| S::filter_key(s, ev, tx));
        models = models.child(
            row().w_full().h(FILTER).pb(6.0).child(
                row().key(format!("{prefix}-filter-box")).w_full().h(30.0).px(9.0).gap(6.0).center_y().radius(6.0).fill(p.pane).border(1.0, p.line)
                    .child(icon(&crate::icons::SEARCH, 14.0).color(p.ink3))
                    .child(input)
                    .on_press(|s: &mut S, tx: &mut rune::Tx| S::act(s, Act::Filter, tx)),
            ),
        );
    }
    let mut list = col().w_full();
    match &c.models {
        None => list = list.child(quiet(p, "Loading").key(format!("{prefix}-models-loading"))),
        Some(_) => {
            let shown = c.filtered();
            if shown.is_empty() {
                let words = if !c.filter.trim().is_empty() { "No match" } else { c.empty.as_deref().unwrap_or("Default model") };
                list = list.child(quiet(p, words).key(format!("{prefix}-models-none")));
            }
            for (i, m) in shown.into_iter().enumerate() {
                let chosen = c.ticked() == Some(m.as_str());
                // While the filter is typed in, the row Return chooses is lit too.
                let keyed = (lit(Zone::Models) || lit(Zone::Filter)) && c.nav.model_at == i;
                let mut name = row().grow(1.0).min_w(0.0).center_y();
                name = match m.split_once('/') {
                    Some((provider, rest)) => name
                        .child(text(format!("{provider}/")).font(fonts::ui(400.0)).color(p.ink2))
                        .child(text(rest.to_string()).font(fonts::ui(400.0)).color(p.ink).truncate().shrink()),
                    None => name.child(text(readable(m)).font(fonts::ui(400.0)).color(p.ink).truncate().shrink()),
                };
                let mut r = row().key(model_key(prefix, c.shown(), m)).w_full().h(ROW).px(8.0).gap(8.0).center_y().radius(5.0)
                    .fill(if keyed { p.hover } else { p.pop.alpha(0.0) })
                    .cursor(Cursor::Pointer)
                    .child(name);
                if chosen {
                    r = r.child(icon(&crate::icons::CHECK, 14.0).key(format!("{prefix}-model-check")).color(p.ink));
                }
                let pick = m.clone();
                list = list.child(
                    r.on_pointer_move_local(move |s: &mut S, _, tx| S::act(s, Act::Hover(Zone::Models, i), tx))
                        .on_press(move |s: &mut S, tx: &mut rune::Tx| S::act(s, Act::Model(pick.clone()), tx)),
                );
            }
        }
    }
    let vp = col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).instant_changes().child(list);
    models = models.child(crate::scroll_bar(&kit, &scroll_key(prefix), vp).w_full().grow(1.0).min_h(0.0));

    // The effort: the meter and its step's name, once the model's steps are known.
    let mut effort = row().key(format!("{prefix}-effort")).w_full().h(EFFORT - 1.0).px(8.0).gap(8.0).center_y();
    if let (Some(bars), Some(steps)) = (c.meter(), c.steps.as_ref()) {
        // Each bar takes a press across its 16 points and the row's height; the shade behind
        // them is the keys' (`BAR_HIT` each, so the bars sit 8 points apart).
        let n = bars.len() as f32;
        let mut m = row().key(format!("{prefix}-meter")).h(EFFORT - 1.0).center_y()
            .child(el().absolute(0.0, (EFFORT - 1.0 - 26.0) / 2.0).w(n * BAR_HIT).h(26.0).radius(5.0)
                .fill(if lit(Zone::Effort) { p.hover } else { p.pop.alpha(0.0) }));
        for (i, (on, step)) in bars.iter().zip(steps).enumerate() {
            let pick = step.clone();
            let bar = row().key(format!("{prefix}-bar-{i}")).w(BAR_HIT).h(EFFORT - 1.0).center().cursor(Cursor::Pointer)
                .child(el().w(BAR_W).h(14.0).radius(1.5).fill(if *on { p.ink } else { p.line }))
                .on_press(move |s: &mut S, tx: &mut rune::Tx| S::act(s, Act::Effort(pick.clone()), tx));
            m = m.child(tip::with::<S>(bar, format!("{prefix}-bar-{i}"), Tip::new(step.clone()).side(Side::Top)));
        }
        let name = c.effort.clone().filter(|e| steps.contains(e)).unwrap_or_else(|| "default".into());
        effort = effort
            .child(text("Effort").font(fonts::caption(400.0)).color(p.ink2))
            .child(m)
            .child(text(name).key(format!("{prefix}-effort-name")).font(fonts::caption(400.0)).color(p.ink2));
    }
    models = models.child(el().w_full().h(1.0).fill(p.line)).child(effort);

    let body = if c.narrow {
        col().w_full().h(h).child(tools).child(el().w_full().h(1.0).fill(p.line)).child(models)
    } else {
        row().w_full().h(h).child(tools).child(el().w(1.0).h_full().fill(p.line)).child(models)
    };
    body.key(format!("{prefix}-chooser")).instant_changes()
}

fn quiet(p: &Palette, words: &str) -> El {
    row().w_full().h(ROW).px(8.0).center_y().child(text(words.to_string()).font(fonts::ui(400.0)).color(p.ink3))
}

/// What a press or a hover lit, kept in `c`; any other act is the owner's.
pub fn lit(c: &mut Chooser, a: &Act, tx: &mut Tx) -> bool {
    tx.color_motion(Spring::NONE);
    match a {
        Act::Hover(Zone::Tools, i) => {
            c.nav.zone = Zone::Tools;
            c.nav.tool_at = *i;
            true
        }
        Act::Hover(Zone::Models, i) => {
            c.nav.zone = Zone::Models;
            c.nav.model_at = *i;
            true
        }
        Act::Hover(..) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn ev(key: Key) -> KeyEvent {
        KeyEvent { key, mods: Mods::default() }
    }

    fn steps(n: usize) -> Vec<String> {
        ["none", "low", "medium", "high", "xhigh"][..n].iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_meter_fills_the_chosen_step_and_those_under_it() {
        assert_eq!(fill(&steps(2), Some("low")), Some(vec![true, true]));
        assert_eq!(fill(&steps(3), Some("low")), Some(vec![true, true, false]));
        assert_eq!(fill(&steps(4), Some("medium")), Some(vec![true, true, true, false]));
        assert_eq!(fill(&steps(5), Some("xhigh")), Some(vec![true; 5]));
        assert_eq!(fill(&steps(5), Some("none")), Some(vec![true, false, false, false, false]));
        assert_eq!(fill(&[], Some("low")), None, "a model with no steps has no meter");
        assert_eq!(fill(&steps(3), None), Some(vec![false; 3]), "no effort set: the tool's default, none filled");
        assert_eq!(fill(&steps(3), Some("max")), Some(vec![false; 3]), "an effort the model lacks fills none");
    }

    #[test]
    fn a_model_keeps_the_effort_it_offers_takes_its_nearest_otherwise_and_none_stays_none() {
        assert_eq!(effort_for(&steps(3), Some("medium")).as_deref(), Some("medium"));
        assert_eq!(effort_for(&steps(3), Some("xhigh")).as_deref(), Some("medium"), "the nearest");
        assert_eq!(effort_for(&["low", "high"].map(String::from), Some("medium")).as_deref(), Some("low"), "the lower on a tie");
        assert_eq!(effort_for(&steps(5), None), None, "the tool's default stays");
        assert_eq!(effort_for(&[], Some("high")), None);
    }

    fn tools() -> Vec<Tool> {
        vec![
            Tool { name: "claude".into(), label: "Claude Code".into(), installed: true },
            Tool { name: "codex".into(), label: "Codex".into(), installed: false },
            Tool { name: "opencode".into(), label: "OpenCode".into(), installed: true },
        ]
    }

    fn many() -> Chooser {
        let models: Vec<String> = (0..40).map(|i| format!("{}/model-{i}", if i % 2 == 0 { "openai" } else { "anthropic" })).collect();
        let mut c = Chooser { tools: tools(), tool: "opencode".into(), models: Some(models), model: Some("anthropic/model-7".into()), steps: Some(steps(4)), effort: Some("low".into()), ..Chooser::default() };
        c.start();
        c
    }

    #[test]
    fn the_filter_shows_only_when_the_models_do_not_all_fit_and_narrows_them_on_any_part() {
        let three = Chooser { tools: tools(), tool: "claude".into(), models: Some(vec!["opus".into(), "sonnet".into(), "haiku".into()]), ..Chooser::default() };
        assert!(!three.shows_filter());
        let mut c = many();
        assert!(c.shows_filter());
        c.filter = "ANTHROPIC/".into();
        assert_eq!(c.filtered().len(), 20);
        c.filter = "model-3".into();
        let shown = c.filtered();
        assert_eq!(shown.len(), 11);
        assert!(shown.iter().all(|m| m.contains("model-3")));
        assert!(c.shows_filter(), "the filter stays while it narrows the list");
        c.filter = "nothing like it".into();
        assert!(c.filtered().is_empty());
    }

    #[test]
    fn return_in_the_filter_chooses_the_lit_match_and_down_walks_the_matches() {
        let mut c = many();
        c.nav.zone = Zone::Filter;
        c.filter = "model-3".into();
        c.settle();
        assert_eq!(c.key(&ev(Key::Text("x".into()))), Act::Typing);
        assert_eq!(c.key(&ev(Key::Down)), Act::Moved);
        assert_eq!(c.nav.zone, Zone::Models);
        c.key(&ev(Key::Down));
        assert_eq!(c.key(&ev(Key::Enter)), Act::Model(c.filtered()[1].clone()));
    }

    #[test]
    fn tab_goes_from_tools_to_filter_to_models_to_effort_and_round() {
        let mut c = many();
        c.nav.zone = Zone::Tools;
        let mut seen = Vec::new();
        for _ in 0..4 {
            c.key(&ev(Key::Tab));
            seen.push(c.nav.zone);
        }
        assert_eq!(seen, [Zone::Filter, Zone::Models, Zone::Effort, Zone::Tools]);
    }

    #[test]
    fn the_keys_moving_to_a_tool_look_at_it_and_pass_over_one_not_installed() {
        let mut c = many();
        c.nav = Nav { zone: Zone::Tools, tool_at: 0, model_at: 0 };
        assert_eq!(c.key(&ev(Key::Down)), Act::Tool("opencode".into()), "Codex is not installed");
        assert_eq!(c.nav.tool_at, 2);
        assert_eq!(c.key(&ev(Key::Up)), Act::Tool("claude".into()));
        assert_eq!(c.key(&ev(Key::Up)), Act::Moved, "at the top");
    }

    #[test]
    fn a_tool_looked_at_ticks_nothing_and_draws_no_meter_and_its_keys_start_on_its_first() {
        let mut c = many();
        c.tool = "claude".into();
        c.shown = "opencode".into();
        c.first = Some("openai/model-12".into());
        assert!(c.looking());
        assert_eq!((c.ticked(), c.meter()), (None, None));
        c.start();
        assert_eq!((c.nav.tool_at, c.filtered()[c.nav.model_at].as_str()), (2, "openai/model-12"));
        c.shown = "claude".into();
        assert!(!c.looking());
        assert_eq!(c.ticked(), Some("anthropic/model-7"));
    }

    #[test]
    fn left_and_right_step_the_effort_and_stop_at_its_ends() {
        let mut c = many();
        c.nav.zone = Zone::Effort;
        assert_eq!(c.steps.as_deref(), Some(&["none", "low", "medium", "high"].map(String::from)[..]));
        assert_eq!(c.key(&ev(Key::Right)), Act::Effort("medium".into()));
        c.effort = Some("high".into());
        assert_eq!(c.key(&ev(Key::Right)), Act::Moved, "at the top");
        c.effort = Some("none".into());
        assert_eq!(c.key(&ev(Key::Left)), Act::Moved, "at the bottom");
        c.effort = None;
        assert_eq!(c.key(&ev(Key::Right)), Act::Effort("none".into()), "from the default, the first step");
    }

    #[test]
    fn while_the_models_load_there_is_no_effort_to_step() {
        let mut c = Chooser { tools: tools(), tool: "opencode".into(), models: None, steps: None, effort: Some("low".into()), ..Chooser::default() };
        c.start();
        assert_eq!(c.meter(), None);
        for _ in 0..4 {
            c.key(&ev(Key::Tab));
            assert_eq!(c.nav.zone, Zone::Tools, "nothing else to go to");
        }
    }

    #[test]
    fn in_a_narrow_pane_left_and_right_walk_the_marks_and_down_goes_to_the_models() {
        let mut c = many();
        c.narrow = true;
        c.nav = Nav { zone: Zone::Tools, tool_at: 0, model_at: 0 };
        c.key(&ev(Key::Right));
        assert_eq!(c.nav.tool_at, 2);
        c.key(&ev(Key::Down));
        assert_eq!(c.nav.zone, Zone::Filter);
        c.key(&ev(Key::Up));
        assert_eq!(c.nav.zone, Zone::Tools);
    }

    #[test]
    fn esc_goes_back_and_a_ctrl_key_passes() {
        let mut c = many();
        assert_eq!(c.key(&ev(Key::Escape)), Act::Back);
        let ctrl_s = KeyEvent { key: Key::Command('s'), mods: Mods { cmd: true, ..Mods::default() } };
        assert_eq!(c.key(&ctrl_s), Act::Pass);
    }
}

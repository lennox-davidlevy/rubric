//! A `::: new: words` line: its draft's status, the panels Tab opens on it, and what their
//! choices ask of the server, as Neovim's `editors/nvim/lua/rubric/drafts.lua` does. One
//! request does everything, `rubric/draft`; with no action it answers the line's view. The
//! panels are the design's `menu`, `draft-running`, `draft-ready`, `takes`, `draft-failed`,
//! `new-part` and `reroll-notes` (`RubricWindow.dc.html`).

use rune::{Key, KeyEvent, TextEdit, Tx};
use serde_json::{Value, json};

use crate::panel::{Chord, Item, Panel, Row, Taken};
use crate::position;
use crate::state::{self, State};

/// How long a line about something that just happened stays, in ms.
pub const FLASH_MS: u64 = 4000;

/// The panels' ids: the line's menu, and the second panels it opens.
pub const MENU: &str = "draft";
pub const NEAR: &str = "near";
pub const TAKES: &str = "takes";
pub const DRAFTER: &str = "drafter";
pub const NOTES: &str = "notes";

/// Where a `new:` line's draft is, from the server's diagnostics.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    None { earlier: u32, no_tool: bool },
    Drafting { started_ms: u64, shown: Option<String> },
    Altering { started_ms: u64 },
    AlterReady,
    AlterFailed { message: Option<String> },
    Ready { name: String, settings: Vec<String> },
    Failed { message: Option<String> },
}

/// How the line and its status are colored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Dim,
    /// The text's own color: something done.
    Ink,
    Accent,
    Warn,
}

impl Status {
    pub fn tone(&self) -> Tone {
        match self {
            Status::None { no_tool: true, .. } => Tone::Warn,
            Status::None { .. } => Tone::Dim,
            Status::Drafting { .. } | Status::Altering { .. } | Status::Ready { .. } | Status::AlterReady => Tone::Accent,
            Status::Failed { .. } | Status::AlterFailed { .. } => Tone::Warn,
        }
    }
}

/// Each `new:` line's status in a `textDocument/publishDiagnostics`: the server's four codes
/// for it, from the source "rubric", and nothing else.
pub fn statuses(params: &Value) -> Vec<(u32, Status)> {
    let Some(list) = params.get("diagnostics").and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|d| {
        if d.get("source").and_then(Value::as_str) != Some("rubric") {
            return None;
        }
        let line = d.get("range")?.get("start")?.get("line")?.as_u64()? as u32;
        let data = d.get("data");
        let text = |k: &str| data.and_then(|v| v.get(k)).and_then(Value::as_str).map(str::to_string);
        let num = |k: &str| data.and_then(|v| v.get(k)).and_then(Value::as_u64);
        let flag = |k: &str| data.and_then(|v| v.get(k)).and_then(Value::as_bool).unwrap_or(false);
        let status = match d.get("code")?.as_str()? {
            "new-part" => Status::None {
                earlier: num("earlier").unwrap_or(0) as u32,
                no_tool: flag("noTool"),
            },
            "drafting" => Status::Drafting { started_ms: num("started").unwrap_or(0), shown: text("shown") },
            "draft-ready" => Status::Ready {
                name: text("name")?,
                settings: data.and_then(|v| v.get("settings")).and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|s| s.get("name")?.as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
            },
            "draft-failed" => Status::Failed { message: text("message") },
            _ => return None,
        };
        Some((line, status))
    }).collect()
}

/// Each figure line whose picture is being altered, and when it started, from the server's
/// `altering` notes.
pub fn altering(params: &Value) -> Vec<(u32, u64)> {
    let Some(list) = params.get("diagnostics").and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|d| {
        if d.get("source").and_then(Value::as_str) != Some("rubric") || d.get("code").and_then(Value::as_str) != Some("altering") {
            return None;
        }
        let line = d.get("range")?.get("start")?.get("line")?.as_u64()? as u32;
        Some((line, d.get("data").and_then(|v| v.get("started")).and_then(Value::as_u64).unwrap_or(0)))
    }).collect()
}

/// Each figure line with a ready or failed picture alteration, from the server's
/// `alter-ready` and `alter-failed` notes.
pub fn alter_marks(params: &Value) -> Vec<(u32, Status)> {
    let Some(list) = params.get("diagnostics").and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|d| {
        if d.get("source").and_then(Value::as_str) != Some("rubric") {
            return None;
        }
        let line = d.get("range")?.get("start")?.get("line")?.as_u64()? as u32;
        let data = d.get("data");
        let status = match d.get("code")?.as_str()? {
            "alter-ready" => Status::AlterReady,
            "alter-failed" => Status::AlterFailed {
                message: data.and_then(|v| v.get("message")).and_then(Value::as_str).map(str::to_string),
            },
            _ => return None,
        };
        Some((line, status))
    }).collect()
}

/// "Altering · 0:42": a figure's picture being altered, and for how long.
pub fn altering_label(started_ms: u64, now_ms: u64) -> String {
    if timer_hidden(std::env::var("RUBRIC_DRAFT_TIMER").ok().as_deref()) {
        return "Altering".into();
    }
    format!("Altering · {}", clock(now_ms.saturating_sub(started_ms)))
}

/// When the picture of the caret's figure line started being altered, if it is.
pub fn caret_altering(s: &State) -> Option<u64> {
    let (line, _) = caret_line(s);
    s.altering.iter().find(|(l, _)| *l == line).map(|(_, t)| *t)
}

/// Parses `jev-error` diagnostics from `textDocument/publishDiagnostics`, returning
/// `(line, kind, message)`.
pub fn jev_errors(params: &Value) -> Vec<(u32, state::JevErrorKind, String)> {
    let Some(list) = params.get("diagnostics").and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|d| {
        if d.get("source").and_then(Value::as_str) != Some("rubric") {
            return None;
        }
        if d.get("code").and_then(Value::as_str) != Some("jev-error") {
            return None;
        }
        let line = d.get("range")?.get("start")?.get("line")?.as_u64()? as u32;
        let msg = d.get("message")?.as_str()?.to_string();
        let kind = match d.get("data").and_then(|v| v.get("kind")).and_then(Value::as_str) {
            Some("missing") => state::JevErrorKind::Missing,
            Some("refused") => state::JevErrorKind::Refused,
            Some("unreachable") => state::JevErrorKind::Unreachable,
            _ if msg.contains("TYPESAFE_API_KEY is not set") => state::JevErrorKind::Missing,
            _ if msg.contains("refused the key") || msg.contains("HTTP 401") || msg.contains("HTTP 403") => state::JevErrorKind::Refused,
            _ => state::JevErrorKind::Unreachable,
        };
        Some((line, kind, msg))
    }).collect()
}

/// What follows `new:` on a line that opens a new part (`^\s*:::+\s*new:`, as the Lua), trimmed.
pub fn new_words(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let after = t.trim_start_matches(':');
    (t.len() - after.len() >= 3).then(|| after.trim_start().strip_prefix("new:")).flatten().map(str::trim)
}

pub fn is_new_line(line: &str) -> bool {
    new_words(line).is_some()
}

/// What the writer sees for a site's own part, or a theme file of their own: the server's `own`.
pub const CUSTOM: &str = "Custom";

/// "tide-table" reads "Tide table"; words read with a capital.
pub fn readable(name: &str) -> String {
    let words = name.replace(['-', '_'], " ");
    let mut c = words.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Seconds as the design writes them: "0:14".
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// What the status line under the writing says: a label in the state's color, one fact, and
/// zero, one, or two actions (each optionally with a key).
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// The actions are a draft's (`Draft`, `Stop`, `Keep`, `Reroll`, `Retry`): drawn as words.
    pub words: bool,
    pub label: String,
    pub tone: Tone,
    pub fact: String,
    pub actions: Vec<(String, Option<Chord>)>,
}

/// A draft's action by its id: its word, the same on the line, the bottom line and the menus,
/// and its key. `retry` drafts again, as `reroll` does.
pub fn action(id: &str) -> Option<(String, Option<Chord>)> {
    let (label, key) = match id {
        "build" => ("Draft", Key::Enter),
        "stop" => ("Stop", Key::Command('.')),
        "keep" => ("Keep", Key::Enter),
        "reroll" => ("Reroll", Key::Command('r')),
        "retry" => ("Retry", Key::Command('r')),
        // The line's menu (Reroll with notes…, Reroll, Takes, Cancel), drawn as `···`.
        "more" => return Some(("More".into(), None)),
        _ => return None,
    };
    Some((label.into(), Some(Chord::cmd(key))))
}

/// The actions a draft in `status` offers, by id, in the order they are drawn.
pub fn actions(status: &Status) -> &'static [&'static str] {
    match status {
        Status::None { no_tool: true, .. } => &["settings"],
        Status::None { .. } => &["build"],
        Status::Drafting { .. } => &["stop"],
        Status::Altering { .. } => &[],
        Status::Ready { .. } | Status::AlterReady => &["keep", "more"],
        Status::Failed { .. } | Status::AlterFailed { .. } => &["retry"],
    }
}

/// What a `new:` line's status says, and the ids of its actions.
pub fn says(status: &Status, now_ms: u64) -> (Said, &'static [&'static str]) {
    said(status, now_ms)
}

/// Whether the elapsed clock (`· 0:42`) is shown beside `Drafting`: on by default, off when
/// `RUBRIC_DRAFT_TIMER` is `0`, `false`, `off`, or `no`.
pub fn timer_hidden(val: Option<&str>) -> bool {
    val.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

/// "Drafting · 0:42": a draft running, and for how long (or just "Drafting" when
/// `RUBRIC_DRAFT_TIMER=0`).
pub fn drafting(started_ms: u64, now_ms: u64) -> String {
    if timer_hidden(std::env::var("RUBRIC_DRAFT_TIMER").ok().as_deref()) {
        return "Drafting".into();
    }
    format!("Drafting · {}", clock(now_ms.saturating_sub(started_ms)))
}

/// What the status of a draft says: its state and actions, and only a failure's reason, since
/// the line above it already shows what is drafted.
fn said(status: &Status, now_ms: u64) -> (Said, &'static [&'static str]) {
    let ids = actions(status);
    if matches!(status, Status::None { no_tool: true, .. }) {
        return (
            Said {
                words: false,
                label: "No drafting tool".into(),
                tone: Tone::Warn,
                fact: String::new(),
                actions: vec![("Settings".into(), Some(crate::toolbar::chord(crate::toolbar::Shortcut::Settings)))],
            },
            ids,
        );
    }
    let (label, fact) = match status {
        Status::None { .. } => ("Not started".to_string(), String::new()),
        Status::Drafting { started_ms, .. } => (drafting(*started_ms, now_ms), String::new()),
        Status::Altering { started_ms } => (altering_label(*started_ms, now_ms), String::new()),
        Status::Ready { .. } | Status::AlterReady => ("Ready".into(), String::new()),
        Status::Failed { message } | Status::AlterFailed { message } => ("Failed".into(), message.as_deref().map_or_else(|| "No reason given".into(), readable)),
    };
    (Said { words: true, label, tone: status.tone(), fact, actions: ids.iter().filter_map(|id| action(id)).collect() }, ids)
}

/// What the status of a placed part's take or new variant says, once one is on the way.
pub fn says_for_part(status: &Status, now_ms: u64) -> Option<(Said, &'static [&'static str])> {
    if matches!(status, Status::None { .. }) {
        return None;
    }
    Some(said(status, now_ms))
}

/// The fields of the server's `DraftView` the app reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub words: String,
    /// "drafting", "ready", "failed", or none.
    pub status: Option<String>,
    pub name: Option<String>,
    pub message: Option<String>,
    /// A finished draft still drawn while another is made.
    pub shown: Option<String>,
    pub earlier: u32,
    pub near: Vec<Near>,
    /// The writer's default drafter, in a few words ("opus, low").
    pub drafter: Option<String>,
    /// The tool that runs the writer's default drafter, as the writer reads it ("Claude Code").
    pub drafter_tool: Option<String>,
    /// The writer's default drafter in parts, for a Draft row's note.
    pub drafter_note: Option<Drafter>,
    /// The take on screen, from 1, of `takes` finished ones.
    pub take: Option<u32>,
    pub takes: u32,
    /// Each take, oldest first, when there are two or more.
    pub list: Vec<Take>,
    /// On a placed part's line: the part whose takes these are.
    pub of: Option<String>,
    /// The takes are of a new variant of this part.
    pub new_variant: Option<String>,
    /// The words after the line's `:`.
    pub change: Option<String>,
    /// True when no drafting tool is installed.
    pub no_tool: bool,
    /// A `new:` line's ready take: its settings.
    pub settings: Vec<crate::part::Setting>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub name: String,
    pub description: String,
    pub own: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Take {
    /// What drafted it.
    pub by: Option<String>,
    /// What a reroll asked it to change.
    pub change: Option<String>,
}

impl View {
    pub fn parse(v: &Value) -> Option<View> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let num = |k: &str| v.get(k).and_then(Value::as_u64).map(|n| n as u32);
        Some(View {
            words: text("words")?,
            status: text("status"),
            name: text("name"),
            message: text("message"),
            shown: text("shown"),
            earlier: num("earlier").unwrap_or(0),
            near: v.get("near").and_then(Value::as_array).map(|a| a.iter().filter_map(|n| Some(Near {
                name: n.get("name")?.as_str()?.to_string(),
                description: n.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                own: n.get("own").and_then(Value::as_bool).unwrap_or(false),
            })).collect()).unwrap_or_default(),
            drafter: text("drafter"),
            drafter_tool: text("drafterTool"),
            drafter_note: v.get("drafterNote").and_then(Drafter::parse),
            take: num("take"),
            takes: num("takes").unwrap_or(0),
            list: v.get("list").and_then(Value::as_array).map(|a| a.iter().map(|t| Take {
                by: t.get("by").and_then(Value::as_str).map(str::to_string),
                change: t.get("change").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_string),
            }).collect()).unwrap_or_default(),
            of: text("of"),
            new_variant: text("newVariant"),
            change: v.get("change").and_then(|c| c.get("words")).and_then(Value::as_str).map(str::to_string),
            no_tool: v.get("noTool").and_then(Value::as_bool).unwrap_or(false),
            settings: v.get("settings").and_then(Value::as_array).map(|a| a.iter().filter_map(crate::part::Setting::parse).collect()).unwrap_or_default(),
        })
    }
}

/// A drafter for one line, chosen in the chip's panel: rides on its next build or reroll.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// A drafter in parts, as the server says it (a line's `drafterNote`, `note` in the answers
/// to `rubric/drafter` and `rubric/setDrafter`): its tool, model, effort and the model's
/// efforts least first; or the stand-in, which has none of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drafter {
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub efforts: Vec<String>,
    pub stand_in: bool,
}

impl Drafter {
    pub fn parse(v: &Value) -> Option<Drafter> {
        if v.get("standIn").and_then(Value::as_bool) == Some(true) {
            return Some(Drafter { stand_in: true, ..Drafter::default() });
        }
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Drafter {
            harness: text("harness")?,
            model: text("model"),
            effort: text("effort"),
            efforts: v.get("efforts").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            stand_in: false,
        })
    }
}

/// What a Draft row's note starts with: the tool's own mark, or the stand-in's.
#[derive(Clone, Debug, PartialEq)]
pub enum NoteMark {
    Tool(String),
    StandIn,
}

/// A drafter as a Draft row's note shows it: the tool's mark, the model's name, and the effort
/// as bars. No meter when the model has no steps, or when no effort is set: the tool's own
/// default, which the app cannot know.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub mark: NoteMark,
    pub name: String,
    pub bars: Option<Vec<bool>>,
}

/// A Draft row's note's mark and its sliders, in points.
pub const NOTE_MARK: f32 = 14.0;
const NOTE_PAD: f32 = 6.0;
const NOTE_GAP: f32 = 6.0;

impl Note {
    /// Its drawn width: the padding, the mark, the whole name, the bars and the sliders.
    pub fn width(&self) -> f32 {
        let bars = self.bars.as_ref().map_or(0.0, |b| NOTE_GAP + crate::chooser::meter_width(b.len(), crate::chooser::Size::Row));
        2.0 * NOTE_PAD + NOTE_MARK + NOTE_GAP + ui_width(&self.name, 11.5).ceil() + bars + NOTE_GAP + NOTE_MARK
    }

    /// The model's name, else the tool's as `tools` name it.
    fn of_parts(harness: &str, model: Option<&str>, effort: Option<&str>, steps: &[String], tools: &[Tool]) -> Note {
        let tool = tools.iter().find(|t| t.name == harness).map_or_else(|| tool_name(harness).to_string(), |t| t.label.clone());
        Note {
            mark: NoteMark::Tool(harness.to_string()),
            name: model.map_or(tool, model_name),
            bars: effort.and_then(|e| crate::chooser::fill(steps, Some(e))),
        }
    }

    /// The server's drafter.
    pub fn of(d: &Drafter, tools: &[Tool]) -> Note {
        if d.stand_in {
            return Note { mark: NoteMark::StandIn, name: STAND_IN.into(), bars: None };
        }
        Note::of_parts(&d.harness, d.model.as_deref(), d.effort.as_deref(), &d.efforts, tools)
    }

    /// One chosen for a line, with its model's steps when known.
    pub fn of_choice(c: &Choice, tools: &[Tool], steps: Option<&[String]>) -> Note {
        Note::of_parts(&c.harness, c.model.as_deref(), c.effort.as_deref(), steps.unwrap_or(&[]), tools)
    }

    /// From the server's short name alone ("opus, low", or the stand-in's "Test"), for a view
    /// that has no parts: the model's name and no meter.
    pub fn of_short(short: &str) -> Note {
        let first = short.split(", ").next().unwrap_or(short);
        if first == STAND_IN {
            return Note { mark: NoteMark::StandIn, name: STAND_IN.into(), bars: None };
        }
        Note { mark: NoteMark::Tool(String::new()), name: readable(first), bars: None }
    }
}

/// A model's name on a Draft row: `provider/model` as its model, as the tool spells it; a
/// short name readably ("Sonnet").
pub fn model_name(model: &str) -> String {
    match model.rsplit_once('/') {
        Some((_, m)) => m.to_string(),
        None => readable(model),
    }
}

/// The name the stand-in drafter gives itself.
pub const STAND_IN: &str = "Test";

impl Choice {
    /// "Opus · low".
    pub fn chip(&self) -> String {
        let who = self.model.clone().unwrap_or_else(|| tool_name(&self.harness).to_string());
        match &self.effort {
            Some(e) => format!("{} · {e}", readable(&who)),
            None => readable(&who),
        }
    }

    pub fn json(&self) -> Value {
        let mut v = json!({ "harness": self.harness });
        if let Some(m) = &self.model {
            v["model"] = json!(m);
        }
        if let Some(e) = &self.effort {
            v["effort"] = json!(e);
        }
        v
    }
}

/// The server's short name for its default drafter ("opus, low, tools") as a chip.
pub fn chip_of(short: &str) -> String {
    readable(&short.split(", ").collect::<Vec<_>>().join(" · "))
}

fn tool_name(harness: &str) -> &str {
    match harness {
        "claude" => "Claude Code",
        "opencode" => "OpenCode",
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        "pi" => "Pi",
        other => other,
    }
}

/// A drafting tool, as `rubric/harnesses` names it: its name, its shown name and whether it is
/// installed. A tool the server adds needs nothing in the app.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub label: String,
    pub installed: bool,
}

impl Tool {
    /// Every tool in a `rubric/harnesses` answer; one without a shown name reads as its name.
    pub fn list(v: &Value) -> Vec<Tool> {
        v.as_array().map(|a| a.iter().filter_map(|t| {
            let name = t.get("name")?.as_str()?.to_string();
            let label = t.get("label").and_then(Value::as_str).map_or_else(|| readable(&name), str::to_string);
            Some(Tool { name, label, installed: t.get("version").is_some_and(|v| !v.is_null()) })
        }).collect()).unwrap_or_default()
    }

    /// The two tools before the server says, all taken as installed.
    pub fn known() -> Vec<Tool> {
        [("claude", "Claude Code"), ("opencode", "OpenCode")]
            .map(|(name, label)| Tool { name: name.into(), label: label.into(), installed: true })
            .to_vec()
    }
}

/// What a tool offers, kept from its `rubric/drafter` answers: its models, the efforts it
/// offers with no model asked, and the model it offers first. Choosing the tool again draws its
/// list whole, ticked, at once, and an answer that says the same draws nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub models: Vec<String>,
    pub efforts: Vec<String>,
    pub suggested: Option<String>,
    /// Each model's efforts, least first.
    pub steps: std::collections::HashMap<String, Vec<String>>,
}

/// An answer's `steps`: each model's efforts.
pub fn steps_of(v: &Value) -> std::collections::HashMap<String, Vec<String>> {
    v.get("steps").and_then(Value::as_object).map(|o| o.iter().map(|(m, l)| {
        (m.clone(), l.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default())
    }).collect()).unwrap_or_default()
}

impl Kept {
    /// An answer's models, efforts and suggestion; none for an answer with an error.
    pub fn parse(v: &Value) -> Option<Kept> {
        if v.get("error").is_some() {
            return None;
        }
        let list = |k: &str| v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>());
        Some(Kept {
            models: list("models")?,
            efforts: list("efforts").unwrap_or_default(),
            suggested: v.get("suggested").and_then(Value::as_str).map(str::to_string),
            steps: steps_of(v),
        })
    }

    /// Keeps `answer` for `tool` in `kept`. The efforts come from an answer asked with no
    /// model: a model's own efforts are not the tool's.
    pub fn keep(kept: &mut std::collections::HashMap<String, Kept>, tool: &str, answer: Kept, asked_model: bool) {
        let entry = kept.entry(tool.to_string()).or_default();
        let efforts = if asked_model && !entry.efforts.is_empty() { std::mem::take(&mut entry.efforts) } else { answer.efforts };
        let steps = if answer.steps.is_empty() { std::mem::take(&mut entry.steps) } else { answer.steps };
        *entry = Kept { efforts, steps, ..answer };
    }

    /// The model and effort a tool starts with when chosen: the model it offers first, else
    /// its first; the effort as `chooser::effort_for` keeps it for that model.
    pub fn pick(&self, effort: Option<&str>) -> (Option<String>, Option<String>) {
        let model = self.suggested.clone().filter(|m| self.models.contains(m)).or_else(|| self.models.first().cloned());
        let steps = self.steps_for(model.as_deref()).unwrap_or(&self.efforts);
        (model, crate::chooser::effort_for(steps, effort))
    }

    /// A model's efforts, least first; with no model, the tool's own. None when not known.
    pub fn steps_for(&self, model: Option<&str>) -> Option<&Vec<String>> {
        match model {
            Some(m) => self.steps.get(m),
            None => Some(&self.efforts),
        }
    }
}

/// What `rubric/drafter` answers for the drafter's panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    /// The writer's default.
    pub default: Choice,
    /// The tool whose models and efforts these are.
    pub tool: String,
    pub models: Vec<String>,
    pub efforts: Vec<String>,
    /// Each model's efforts, least first.
    pub steps: std::collections::HashMap<String, Vec<String>>,
}

impl Offer {
    pub fn parse(v: &Value) -> Option<Offer> {
        let list = |k: &str| v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let harness = text("harness")?;
        Some(Offer {
            tool: harness.clone(),
            default: Choice { harness, model: text("model"), effort: text("effort") },
            models: list("models"),
            efforts: list("efforts"),
            steps: steps_of(v),
        })
    }
}

/// The line whose menu is open, what the server said of it, and what the open panels need.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub view: View,
    pub asked: Asked,
    /// The take shown when the list of takes opened, for Esc to go back to.
    pub take_before: Option<u32>,
    /// `rubric/harnesses`: each tool and whether it is installed.
    pub tools: Option<Vec<Tool>>,
    pub offer: Option<Offer>,
    /// The last `rubric/drafter` asked for the panel: its id, and the tool asked about (none for
    /// the drafter's own). An answer to an earlier one is dropped.
    pub offer_for: Option<(i64, Option<String>, bool)>,
    /// On a placed part's line: the part, its settings and values.
    pub part: Option<crate::part::Part>,
}

/// What a request was about: the line as it read when it was sent, so its answer goes to the
/// line that reads so now, wherever typing has moved it (`find`).
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub line: u32,
    pub text: String,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// The line's view, to open its menu.
    Look,
    /// A draft started (build, reroll, restore): answered with the view, or an error.
    Build,
    /// Keep, cancel, stop, use: answered with the line to put in place.
    Act,
    /// Another take on screen: answered with the view.
    Take,
    /// `rubric/harnesses` and `rubric/drafter`, for the drafter's panel.
    Tools,
    Offer,
    /// `rubric/part` for Tab on a `:::` line: the part it places, or none. True when Tab took
    /// a pick that asks for a change, which opens Change… at once.
    Part(bool),
    /// The drafts of a placed part's line, to open its menu.
    PartLook(bool),
    /// A setting's change: answered with the line.
    Set,
    /// `rubric/parts`, for Insert part…: the words the list is for.
    Parts,
    /// `rubric/part` for the settings offered as a setting is typed (`inline`).
    Complete,
    /// `rubric/alter`: a figure's picture's takes, or the line to put in place.
    Alter,
}

pub fn params(action: Option<&str>, uri: &str, line: u32) -> Value {
    match action {
        Some(a) => json!({ "uri": uri, "line": line, "action": a }),
        None => json!({ "uri": uri, "line": line }),
    }
}

/// Where the line that read `text` at `line` is now: there, or the first line reading so.
pub fn find(now: &str, line: u32, text: &str) -> Option<u32> {
    if now.split('\n').nth(line as usize) == Some(text) {
        return Some(line);
    }
    now.split('\n').position(|l| l == text).map(|i| i as u32)
}

/// Puts the answer's `replace` in place of the line asked about. With `drop` (the block's
/// closer, counted from the line asked), a closer there goes too, with the block's empty
/// lines; writing in the block stays. One undo step. False when nothing changed.
pub fn replace(edit: &mut TextEdit, asked: &Asked, answer: &Value) -> bool {
    let Some(new) = answer.get("replace").and_then(Value::as_str) else { return false };
    let Some(at) = find(&edit.text, asked.line, &asked.text) else { return false };
    let line = position::line_range(&edit.text, at);
    let cut = answer.get("drop").and_then(Value::as_u64).and_then(|drop| {
        let drop = at + (drop as u32).checked_sub(asked.line)?;
        let below = position::line_range(&edit.text, drop);
        let t = edit.text[below.clone()].trim();
        let closer = t.len() >= 3 && t.bytes().all(|b| b == b':');
        if !closer || drop <= at || below.start >= edit.text.len() {
            return None;
        }
        let inside = position::line_range(&edit.text, at + 1).start;
        let from = if edit.text[inside..below.start].trim().is_empty() { inside } else { below.start };
        // The lines go with their newline; the last line takes the one before it.
        Some(if below.end < edit.text.len() { (from, below.end + 1) } else { (from - 1, below.end) })
    });
    let caret = edit.focus;
    let grown = new.len() as isize - line.len() as isize;
    let end = line.start + new.len();
    let caret = match cut {
        _ if caret <= line.end && caret >= line.start => end,
        _ if caret < line.start => caret,
        Some((from, to)) if caret >= to => (caret - (to - from)).wrapping_add_signed(grown),
        Some((from, _)) if caret > from => end,
        _ => caret.wrapping_add_signed(grown),
    };
    let new = new.to_string();
    edit.undo_group(|e| {
        if let Some((from, to)) = cut {
            e.set_selection(from, to);
            e.insert("");
        }
        e.set_selection(line.start, line.end);
        e.insert(&new);
        e.set_caret(caret);
    });
    true
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The caret's line and its text.
pub fn caret_line(s: &State) -> (u32, &str) {
    let line = position::line_char(&s.edit.text, s.edit.focus).0;
    (line, &s.edit.text[position::line_range(&s.edit.text, line)])
}

/// The status of the `new:` line at `line`, as the server last said.
pub fn status_of(s: &State, line: u32) -> Status {
    let base = s.drafts.iter().find(|(l, _)| *l == line).map_or(
        Status::None { earlier: 0, no_tool: false },
        |(_, st)| st.clone(),
    );
    match base {
        Status::None { earlier, no_tool } => Status::None { earlier, no_tool: no_tool || state::no_drafting_tool(s) },
        other => other,
    }
}

/// The caret's `new:` line with words, or its placed part with a take or a new variant on
/// the way: its status and its action's id.
fn caret_status(s: &State) -> Option<(u32, String, Said, &'static [&'static str])> {
    let (line, text) = caret_line(s);
    let (said, ids) = match new_words(text) {
        Some(words) if words.is_empty() => return None,
        Some(_) => says(&status_of(s, line), s.now_ms),
        None if crate::part::names_something(text) => {
            if let Some((_, st)) = s.alter_marks.iter().find(|(l, _)| *l == line) {
                said(st, s.now_ms)
            } else {
                says_for_part(&status_of(s, line), s.now_ms)?
            }
        }
        None => return None,
    };
    Some((line, text.to_string(), said, ids))
}

/// What the bottom of the writing pane (or the window's foot in page-only view) says: a failed
/// save or disk conflict takes precedence over drafts, flashes, and page status.
pub fn line(s: &State) -> Option<Said> {
    if s.site_failed {
        return Some(Said { words: false,
            label: "Site not started".into(),
            tone: Tone::Warn,
            fact: "Its server did not answer.".into(),
            actions: vec![("Retry".into(), None)],
        });
    }
    if let Some(msg) = &s.save_error {
        return Some(Said { words: false,
            label: "Not saved".into(),
            tone: Tone::Warn,
            fact: msg.clone(),
            actions: vec![("Retry".into(), Some(crate::toolbar::chord(crate::toolbar::Shortcut::Save)))],
        });
    }
    if s.disk_conflict {
        return Some(Said { words: false,
            label: "Post changed on disk".into(),
            tone: Tone::Warn,
            fact: "Another program changed this file.".into(),
            actions: vec![("Reload".into(), None), ("Overwrite".into(), None)],
        });
    }
    if s.unsaved_kept.is_some() {
        return Some(Said { words: false,
            label: "Unsaved writing kept".into(),
            tone: Tone::Warn,
            fact: "Writing from an earlier close was saved aside.".into(),
            actions: vec![("Open".into(), None), ("Discard".into(), None)],
        });
    }
    if let Some((said, _)) = &s.flash {
        return Some(said.clone());
    }
    if s.page_life.stopped {
        return Some(Said { words: false, label: "Page stopped".into(), tone: Tone::Warn, fact: String::new(), actions: vec![("Reload".into(), Some(reload_chord()))] });
    }
    if let Some(started) = caret_altering(s) {
        return Some(Said { words: false, label: altering_label(started, s.now_ms), tone: Tone::Accent, fact: String::new(), actions: Vec::new() });
    }
    if let Some(said) = caret_jev_error(s) {
        return Some(said);
    }
    if let Some((_, _, said, _)) = caret_status(s) {
        return Some(said);
    }
    persistent_jev_status(s)
}

/// True when Tab takes the fix of the problem under the caret: it has one, and the caret is on
/// no `new:` line or part with a draft, whose menu Tab opens.
pub fn problem_status_active(s: &State) -> bool {
    caret_status(s).is_none() && crate::problems::caret_problem(s).is_some_and(|p| p.fix.is_some())
}

/// Persistent Jev status shown on every line when the key was refused or dismissed with `Later`.
fn persistent_jev_status(s: &State) -> Option<Said> {
    if s.jev_refused {
        return Some(Said { words: false,
            label: "Jev key refused".into(),
            tone: Tone::Warn,
            fact: String::new(),
            actions: vec![("Settings".into(), Some(crate::toolbar::chord(crate::toolbar::Shortcut::Settings)))],
        });
    }
    if s.jev_key_source.as_deref() == Some("none") && s.jev_key_sheet.is_none() && !s.decider_local {
        return Some(Said { words: false,
            label: "No Jev key".into(),
            tone: Tone::Warn,
            fact: "Parts are not suggested.".into(),
            actions: vec![("Settings".into(), Some(crate::toolbar::chord(crate::toolbar::Shortcut::Settings)))],
        });
    }
    None
}

/// What a `jev-error` diagnostic on the caret's line says in the status line: `"No Jev key"`,
/// `"Jev key refused"`, or `"Could not reach Jev"`.
fn caret_jev_error(s: &State) -> Option<Said> {
    let (line, _) = caret_line(s);
    let (_, kind, msg) = s.jev_errors.iter().find(|(l, _, _)| *l == line)?;
    match kind {
        state::JevErrorKind::Missing => Some(Said { words: false,
            label: "No Jev key".into(),
            tone: Tone::Warn,
            fact: "Parts are not suggested.".into(),
            actions: vec![("Settings".into(), Some(crate::toolbar::chord(crate::toolbar::Shortcut::Settings)))],
        }),
        state::JevErrorKind::Refused => Some(Said { words: false,
            label: "Jev key refused".into(),
            tone: Tone::Warn,
            fact: String::new(),
            actions: vec![("Settings".into(), Some(crate::toolbar::chord(crate::toolbar::Shortcut::Settings)))],
        }),
        state::JevErrorKind::Unreachable => {
            let detail = msg.strip_prefix("could not reach Jev: ").unwrap_or(msg).trim();
            Some(Said { words: false,
                label: "Could not reach Jev".into(),
                tone: Tone::Warn,
                fact: readable(detail),
                actions: Vec::new(),
            })
        }
    }
}

/// The status line's actions drawn as icons (the design's): Stop, Retry, Reload and Keep.
pub fn status_icon(name: &str) -> Option<&'static rune::Icon> {
    match name {
        "Stop" => Some(&crate::icons::SQUARE),
        "Retry" | "Reload" => Some(&crate::icons::ROTATE_CW),
        "Keep" => Some(&crate::icons::CHECK),
        _ => None,
    }
}

/// Whether the status line claims a full-width strip at the window's foot in page-only view.
pub fn wide_status(s: &State) -> bool {
    s.site_failed
        || s.save_error.is_some()
        || s.disk_conflict
        || s.unsaved_kept.is_some()
        || s.page_life.stopped
        || s.flash.as_ref().is_some_and(|(said, _)| said.tone == Tone::Warn)
}

/// Reload on a stopped page: Cmd+Shift+R (read from `toolbar::SHORTCUTS`).
fn reload_chord() -> Chord {
    crate::toolbar::chord(crate::toolbar::Shortcut::ReloadPage)
}

pub fn flash(s: &mut State, label: impl Into<String>, tone: Tone, fact: impl Into<String>) {
    s.now_ms = now_ms();
    s.flash = Some((Said { words: false, label: label.into(), tone, fact: fact.into(), actions: Vec::new() }, s.now_ms + FLASH_MS));
    state::wake(s);
}

pub fn failed(s: &mut State, why: impl Into<String>) {
    flash(s, "Failed", Tone::Warn, readable(&why.into()));
}

/// Once a second while a draft runs or a flash shows: the seconds go up, the flash goes.
/// False when nothing it shows changed.
pub fn tick(s: &mut State) -> bool {
    s.now_ms = now_ms();
    let had = s.flash.is_some();
    if s.flash.as_ref().is_some_and(|f| f.1 <= s.now_ms) {
        s.flash = None;
    }
    let drafting = s.drafts.iter().any(|(_, st)| matches!(st, Status::Drafting { .. })) || !s.altering.is_empty();
    if drafting {
        refresh_menu(s);
    }
    if !drafting && s.flash.is_none() && let Some(t) = &s.ticker {
        t.rest();
    }
    drafting || had
}

/// A line in the writing with a draft state: its edge bar and right-end label.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub line: u32,
    pub start: usize,
    pub end: usize,
    pub status: Status,
}

/// Every line in the writing that gets a draft edge and label: `new:` lines with words, and a
/// placed part's line while its take or variant drafts, is ready or failed. Skips code fences.
pub fn marks(s: &State) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    let mut start = 0;
    for (n, line) in s.edit.text.split('\n').enumerate() {
        let end = start + line.len();
        let rest = line.trim_start_matches([' ', '\t']);
        let fmark = fence_of(rest);
        if let Some((ch, m)) = fence {
            if let Some((c, k)) = fmark && c == ch && k >= m && rest.trim_end().bytes().all(|b| b == ch) {
                fence = None;
            }
        } else if let Some(f) = fmark {
            fence = Some(f);
        } else {
            let n = n as u32;
            if new_words(line).is_some_and(|w| !w.is_empty()) {
                out.push(Mark { line: n, start, end, status: status_of(s, n) });
            } else if crate::part::names_something(line)
                && let Some((_, st)) = s.drafts.iter().find(|(l, st)| *l == n && !matches!(st, Status::None { .. }))
            {
                out.push(Mark { line: n, start, end, status: st.clone() });
            } else if let Some((_, started)) = s.altering.iter().find(|(l, _)| *l == n) {
                out.push(Mark { line: n, start, end, status: Status::Altering { started_ms: *started } });
            } else if let Some((_, st)) = s.alter_marks.iter().find(|(l, _)| *l == n) {
                out.push(Mark { line: n, start, end, status: st.clone() });
            }
        }
        start = end + 1;
    }
    out
}

fn fence_of(rest: &str) -> Option<(u8, usize)> {
    let ch = *rest.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let n = rest.bytes().take_while(|&b| b == ch).count();
    (n >= 3).then_some((ch, n))
}

/// The state's words at the right end of a draft's line, before its actions: none before a
/// draft (its `Draft` says it); shares the bottom line's clock.
pub fn mark_label(status: &Status, now_ms: u64) -> String {
    match status {
        Status::None { no_tool: true, .. } => "No drafting tool".into(),
        Status::None { .. } => String::new(),
        Status::Drafting { started_ms, .. } => drafting(*started_ms, now_ms),
        Status::Altering { .. } => String::new(),
        Status::Ready { .. } | Status::AlterReady => "Ready".into(),
        Status::Failed { message } | Status::AlterFailed { message } => message.as_deref().map_or_else(|| "Failed".into(), readable),
    }
}

/// The color of a draft line's edge bar and right-end label.
pub fn mark_color(status: &Status, p: &crate::theme::Palette) -> rune::Color {
    match status {
        Status::None { no_tool: true, .. } => p.fail,
        Status::None { .. } => p.ink3,
        Status::Drafting { .. } | Status::Altering { .. } | Status::Ready { .. } | Status::AlterReady => p.accent,
        Status::Failed { .. } | Status::AlterFailed { .. } => p.fail,
    }
}

/// Width of a line of writing in points at writing zoom `scale`, measured with the compiled-in
/// Literata face.
pub fn writing_width(line: &str, scale: f32) -> f32 {
    thread_local! {
        static TEXT: std::cell::RefCell<rune::text::TextSystem> = std::cell::RefCell::new(crate::fonts::text_system());
    }
    TEXT.with(|t| t.borrow_mut().measure(line, crate::fonts::writing_at(scale), 1.0).0)
}

type Widths = (rune::text::TextSystem, std::collections::HashMap<(u32, String), f32>);

/// Width of `label` in the interface's face at `size` points and regular weight, cached by
/// string so idle views measure nothing.
pub fn ui_width(label: &str, size: f32) -> f32 {
    thread_local! {
        static CACHE: std::cell::RefCell<Widths> =
            std::cell::RefCell::new((crate::fonts::text_system(), std::collections::HashMap::new()));
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let k = (size.to_bits(), label.to_string());
        if let Some(&w) = c.1.get(&k) {
            return w;
        }
        let w = c.0.measure(label, rune::TextStyle::new(size, 400.0), 1.0).0;
        if c.1.len() < 256 {
            c.1.insert(k, w);
        }
        w
    })
}

/// Width of a 12-point caption label, cached by string so idle/scrolling views measure nothing.
pub fn caption_width(label: &str) -> f32 {
    thread_local! {
        static CACHE: std::cell::RefCell<(rune::text::TextSystem, std::collections::HashMap<String, f32>)> =
            std::cell::RefCell::new((crate::fonts::text_system(), std::collections::HashMap::new()));
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(&w) = c.1.get(label) {
            return w;
        }
        let w = c.0.measure(label, crate::fonts::caption(400.0), 1.0).0;
        if c.1.len() < 128 {
            c.1.insert(label.to_string(), w);
        }
        w
    })
}

/// The server's notes for a document: the `new:` lines' statuses and their colors.
pub fn diagnostics(s: &mut State, params: &Value) {
    // The server escapes fewer characters in a path than the app does: compared unescaped.
    if params.get("uri").and_then(Value::as_str).map(state::unescaped) != Some(state::unescaped(&s.uri)) {
        return;
    }
    s.drafts = statuses(params);
    let was_altering = !s.altering.is_empty();
    s.altering = altering(params);
    s.alter_marks = alter_marks(params);
    s.jev_errors = jev_errors(params);
    if s.jev_errors.iter().any(|(_, k, _)| *k == state::JevErrorKind::Refused) {
        s.jev_refused = true;
    }
    s.now_ms = now_ms();
    s.spans = state::spans(s);
    s.draft_marks = marks(s);
    // The open menu follows its line: a draft that finished shows Keep, not Stop.
    if let Some(open) = &mut s.view
        && let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text)
        && let Some((_, st)) = s.drafts.iter().find(|(l, _)| *l == line)
    {
        let (status, name) = match st {
            Status::None { .. } => (None, None),
            Status::Drafting { .. } | Status::Altering { .. } => (Some("drafting"), None),
            Status::Ready { name, .. } => (Some("ready"), Some(name.clone())),
            Status::AlterReady => (Some("ready"), None),
            Status::Failed { .. } | Status::AlterFailed { .. } => (Some("failed"), None),
        };
        if open.view.status.as_deref() != status {
            open.view.status = status.map(str::to_string);
            if name.is_some() {
                open.view.name = name;
            }
            if let Status::Failed { message } = st {
                open.view.message = message.clone();
            }
            refresh_menu(s);
        }
    }
    if s.drafts.iter().any(|(_, st)| matches!(st, Status::Drafting { .. })) || !s.altering.is_empty() {
        state::wake(s);
    }
    // A take that finished while the figure's menu was open: it shows Keep.
    if was_altering && s.altering.is_empty() {
        crate::part::refresh_alter(s);
    }
}

/// `rubric/drafted`: a draft finished or failed. Said for 4 s unless the caret's line is the
/// one it is for, whose own status says it.
pub fn drafted(s: &mut State, params: &Value) {
    if let Some(uri) = params.get("uri").and_then(Value::as_str)
        && state::unescaped(uri) != state::unescaped(&s.uri)
    {
        return;
    }
    let words = params.get("words").and_then(Value::as_str).unwrap_or("");
    if new_words(caret_line(s).1) == Some(words) {
        return;
    }
    let name = params.get("name").and_then(Value::as_str);
    match params.get("status").and_then(Value::as_str) {
        Some("ready") => flash(s, "Ready", Tone::Accent, readable(name.unwrap_or(words))),
        Some("failed") => flash(s, format!("{} failed", readable(words)), Tone::Warn, params.get("message").and_then(Value::as_str).map(readable).unwrap_or_default()),
        _ => {}
    }
}

pub fn send(s: &mut State, method: &str, what: What, line: u32, text: String, params: Value) -> Option<i64> {
    let id = state::request(s, method, params)?;
    let now = std::time::Instant::now();
    s.pending.insert(id, Asked { line, text, what });
    s.sent_at.insert(id, now);
    if s.looked.get().is_some() && s.looked_sent.is_none() {
        s.looked_sent = Some(now);
    }
    Some(id)
}

/// Tab on a `new:` line: asks for its view, whose answer opens the menu. False on any other line.
pub fn tab(s: &mut State) -> bool {
    let (line, text) = caret_line(s);
    if !is_new_line(text) {
        return false;
    }
    let text = text.to_string();
    state::start_look(s);
    let params = params(None, &s.uri, line);
    send(s, "rubric/draft", What::Look, line, text, params);
    true
}

/// The drafter chosen for the line that reads `text`, if one was.
pub fn choice_for<'a>(s: &'a State, text: &str) -> Option<&'a Choice> {
    s.choice.as_ref().filter(|(t, _)| t == text).map(|(_, c)| c)
}

/// The drafter the line's row names: the one chosen for it, else the writer's default.
pub fn chip(s: &State, open: &Open) -> Option<Note> {
    let tools = open.tools.as_deref().unwrap_or(&s.settings_tools);
    if let Some(c) = choice_for(s, &open.asked.text) {
        return Some(Note::of_choice(c, tools, steps_for(s, open, &c.harness, c.model.as_deref()).map(Vec::as_slice)));
    }
    open.view.drafter_note.as_ref().map(|d| Note::of(d, tools)).or_else(|| open.view.drafter.as_deref().map(Note::of_short))
}

/// A tool's model's efforts, least first, from what is kept or the panel's last answer; none
/// when not known.
fn steps_for<'a>(s: &'a State, open: &'a Open, tool: &str, model: Option<&str>) -> Option<&'a Vec<String>> {
    s.tool_models.get(tool).and_then(|k| k.steps_for(model)).or_else(|| {
        let o = open.offer.as_ref().filter(|o| o.tool == tool)?;
        match model {
            Some(m) => o.steps.get(m),
            None => Some(&o.efforts),
        }
    })
}

/// The line's first panel, by where its draft is: its rows, title and width.
pub fn menu_rows(view: &View, chip: Option<&Note>) -> (Vec<Row>, f32) {
    let with_chip = |i: Item| match chip {
        Some(c) => i.drafter(c),
        None => i,
    };
    let reroll = || Row::Item(with_chip(Item::new("reroll", "Reroll").key(Key::Command('r'))));
    let notes = || Row::Item(Item::new("notes", "Reroll with changes…").more());
    let cancel = || Row::Item(Item::new("cancel", "Cancel"));
    match view.status.as_deref() {
        Some("drafting") => {
            // The status line says it drafts, and for how long.
            (vec![Row::Item(Item::new("stop", "Stop").key(Key::Command('.')))], 220.0)
        }
        Some("ready") => {
            let mut rows = vec![Row::Item(Item::new("keep", "Keep").key(Key::Enter)), reroll(), notes()];
            if view.takes >= 2 {
                rows.push(Row::Item(Item::new("takes", format!("Takes ({})", view.takes)).more()));
            }
            if !view.settings.is_empty() {
                rows.push(Row::Sep);
                rows.extend(view.settings.iter().map(crate::part::Setting::drafted_row));
            }
            rows.extend([Row::Sep, cancel()]);
            (rows, 250.0)
        }
        Some("failed") => {
            let name = readable(view.name.as_deref().unwrap_or(&view.words));
            let why = view.message.as_deref().map_or_else(|| "No reason given".into(), readable);
            let retry = Row::Item(with_chip(Item::new("retry", "Retry").key(Key::Command('r'))));
            (vec![Row::Title(format!("{name} failed")), Row::Text(why), retry, notes(), Row::Sep, cancel()], 270.0)
        }
        _ => {
            let mut rows = if view.no_tool {
                vec![Row::Item(Item::new("settings", "Settings").note("No drafting tool"))]
            } else {
                vec![Row::Item(with_chip(Item::new("build", "Draft").key(Key::Enter)))]
            };
            if !view.near.is_empty() {
                rows.push(Row::Item(Item::new("near", format!("Similar parts ({})", view.near.len())).more()));
            }
            if view.earlier > 0 {
                rows.push(Row::Item(Item::new("restore", format!("Earlier takes ({})", view.earlier))));
            }
            (rows, 250.0)
        }
    }
}

fn menu_panel(s: &State, open: &Open) -> Option<Panel> {
    if open.part.is_some() {
        return crate::part::panel(s, open);
    }
    if open.view.words.is_empty() {
        return None;
    }
    let (rows, width) = menu_rows(&open.view, chip(s, open).as_ref());
    Some(Panel::new(MENU, readable(&open.view.words), width, rows))
}

/// The line's menu drawn again from what is known now, its focus kept on the same row.
pub fn refresh_menu(s: &mut State) {
    let Some(open) = &s.view else { return };
    // A line of words' menu: only its chip changes.
    if s.panels.first().is_some_and(|p| p.id == crate::insert::WORDS) {
        let chip = chip(s, open);
        for r in &mut s.panels[0].rows {
            if let Row::Item(i) = r
                && i.id == "draft"
            {
                i.chip = chip.as_ref().map(|c| c.name.clone());
                i.note_of = chip.clone();
            }
        }
        return;
    }
    if !s.panels.first().is_some_and(|p| p.id == MENU || p.id == crate::part::PART) {
        return;
    }
    let Some(mut fresh) = menu_panel(s, open) else { return };
    if let Some(id) = s.panels[0].active_id().map(str::to_string) {
        fresh.focus(&id);
    }
    if let Some(second) = s.panels.get(1)
        && let Some(from) = second.from.and_then(|i| s.panels[0].rows.get(i)).and_then(Row::id).map(str::to_string)
    {
        let at = fresh.rows.iter().position(|r| r.id() == Some(&from));
        // The row that opened the second panel is gone: the second goes with it.
        match at {
            Some(i) => s.panels[1].from = Some(i),
            None => s.panels.truncate(1),
        }
    }
    s.panels[0] = fresh;
}

/// An answer to a request this module sent.
pub fn answered(s: &mut State, id: i64, asked: Asked, result: Result<Value, String>) {
    let said = s.said_on.remove(&id);
    let done = result.as_ref().is_ok_and(|v| v.get("error").is_none());
    answer(s, id, asked, result);
    if let (Some((label, fact)), true) = (said, done) {
        flash(s, label, Tone::Ink, fact);
    }
    crate::look::sync_field(s);
}

fn answer(s: &mut State, id: i64, asked: Asked, result: Result<Value, String>) {
    // The settings offered as a setting is typed: no answer is a failure to show.
    if crate::inline::is_mine(&asked) {
        return crate::inline::answered(s, id, result);
    }
    if asked.what == What::Set {
        s.setting = false;
    }
    let answer = match result {
        Ok(v) => v,
        Err(e) => {
            if s.part_wait.as_ref().is_some_and(|w| w.part_id == id || w.draft_id == id) {
                s.part_wait = None;
            }
            return failed(s, e);
        }
    };
    if let Some(e) = answer.get("error").and_then(Value::as_str) {
        if s.part_wait.as_ref().is_some_and(|w| w.part_id == id || w.draft_id == id) {
            s.part_wait = None;
        }
        return failed(s, e);
    }
    match asked.what {
        What::Look => {
            // Only for the line the caret is still on, reading as it did.
            let (line, text) = caret_line(s);
            if text != asked.text || find(&s.edit.text, asked.line, &asked.text) != Some(line) {
                return;
            }
            let Some(view) = View::parse(&answer) else { return };
            s.drafter = view.drafter.clone().or(s.drafter.take());
            s.drafter_tool = view.drafter_tool.clone().or(s.drafter_tool.take());
            s.drafter_note = view.drafter_note.clone().or(s.drafter_note.take());
            let open = Open { view, asked, take_before: None, tools: None, offer: None, offer_for: None, part: None };
            let anchor = state::keep_anchor(s);
            crate::look::close_panels(s);
            s.anchor = anchor;
            if let Some(p) = menu_panel(s, &open) {
                s.panels = vec![p];
                s.view = Some(open);
            }
        }
        What::Build => {}
        What::Act => {
            // A part kept: the site has another, so the settings offered are asked again.
            if answer.get("part").is_some() {
                crate::inline::forget(s);
            }
            // A frame part kept in rubric.md: the whole text, as one undo step.
            if let Some(text) = answer.get("text").and_then(Value::as_str) {
                if crate::rubric::in_rubric(s) && s.post.block().is_none() && text != s.edit.text {
                    crate::links::replace_all(&mut s.edit, text);
                    state::changed(s);
                }
            } else if replace(&mut s.edit, &asked, &answer) {
                state::changed(s);
            }
            // A new part kept: its name, and that the site has it now.
            if is_new_line(&asked.text)
                && let Some(name) = answer.get("part").and_then(|p| p.get("name")).and_then(Value::as_str)
            {
                flash(s, "Kept", Tone::Ink, format!("{}, added to {CUSTOM} parts", readable(name)));
            }
        }
        What::Part(_) | What::PartLook(_) | What::Set | What::Parts => crate::part::answered(s, id, asked, answer),
        What::Alter => crate::part::altered(s, asked, answer),
        What::Complete => {}
        What::Take => {
            let Some(open) = s.view.as_mut().filter(|o| o.asked.text == asked.text) else { return };
            let Some(view) = View::parse(&answer) else { return };
            open.view = view;
            // The check stays on the take chosen when Takes opened; only the focus moves.
            let chosen = open.take_before;
            if let Some(p) = s.panels.iter_mut().find(|p| p.id == TAKES) {
                for (n, r) in p.rows.iter_mut().enumerate() {
                    if let Row::Item(i) = r {
                        i.check = chosen == Some(n as u32 + 1);
                    }
                }
            }
        }
        What::Tools => {
            let Some(open) = s.view.as_mut().filter(|o| o.asked.text == asked.text) else { return };
            open.tools = Some(Tool::list(&answer));
            drafter_panel(s);
        }
        What::Offer => {
            let Some(open) = s.view.as_mut().filter(|o| o.asked.text == asked.text) else { return };
            let Some((_, tool, asked_model)) = open.offer_for.clone().filter(|(at, ..)| *at == id) else { return };
            let Some(mut offer) = Offer::parse(&answer) else { return };
            // The server names its own drafter; the models are the tool's asked about.
            if let Some(tool) = tool {
                offer.tool = tool;
            }
            if let Some(kept) = Kept::parse(&answer) {
                Kept::keep(&mut s.tool_models, &offer.tool, kept, asked_model);
            }
            // The same as drawn already: nothing to draw.
            if s.view.as_ref().is_some_and(|o| o.offer.as_ref() == Some(&offer)) {
                return;
            }
            // A model chosen before its steps were known: an effort it lacks becomes its nearest.
            if let Some((text, c)) = s.choice.as_mut()
                && *text == asked.text
                && c.harness == offer.tool
                && let Some(st) = c.model.as_ref().and_then(|m| s.tool_models.get(&offer.tool)?.steps.get(m))
            {
                c.effort = crate::chooser::effort_for(st, c.effort.as_deref());
            }
            if let Some(open) = s.view.as_mut() {
                open.offer = Some(offer);
            }
            drafter_panel(s);
            // A tool's models come after it was pressed: the keys' starting model in view.
            s.chooser_reveal = true;
            refresh_menu(s);
        }
    }
}

/// The menu's line is gone (the panels closed): a part being looked at leaves the page.
pub fn closed(s: &mut State, peeking: bool) {
    s.prompt_back = None;
    if peeking {
        peek(s, None);
    }
    s.view = None;
}

/// The page draws `part` on the menu's line, or with none, the line as it is.
pub fn peek(s: &State, part: Option<&str>) {
    let Some(open) = &s.view else { return };
    let line = find(&s.edit.text, open.asked.line, &open.asked.text).unwrap_or(open.asked.line);
    state::notify(s, "rubric/peek", json!({ "uri": s.uri, "line": line, "part": part }));
}

/// The focus moved in the panel `id`: in Similar parts the page draws that part; in Takes the
/// page shows that take.
pub fn moved(s: &mut State, id: &str) {
    let active = s.panels.last().and_then(Panel::active_id).map(str::to_string);
    match (id, active) {
        (NEAR, Some(part)) => peek(s, Some(&part)),
        (TAKES, Some(take)) => {
            if let Some(n) = take.strip_prefix("take-").and_then(|n| n.parse::<u32>().ok()) {
                ask_take(s, n);
            }
        }
        _ => crate::insert::moved(s, id),
    }
}

fn ask_take(s: &mut State, to: u32) {
    let Some(open) = &s.view else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else { return };
    let mut p = params(Some("take"), &s.uri, line);
    p["to"] = json!(to);
    let text = open.asked.text.clone();
    send(s, "rubric/draft", What::Take, line, text, p);
}

/// Sends `action` for the line that read `text` at `line`, with `extra` beside it; build and
/// reroll carry the drafter chosen for the line.
pub fn ask(s: &mut State, action: &str, what: What, line: u32, text: String, extra: Value) -> Option<i64> {
    let mut p = params(Some(action), &s.uri, line);
    if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        p.extend(e.clone());
    }
    if matches!(action, "build" | "reroll")
        && let Some(c) = choice_for(s, &text)
    {
        p["drafter"] = c.json();
    }
    send(s, "rubric/draft", what, line, text, p)
}

/// Sends `action` as `ask` does, and says `label` and `fact` once the server has done it.
pub fn ask_then_say(s: &mut State, action: &str, line: u32, text: String, extra: Value, label: &str, fact: String) {
    if let Some(id) = ask(s, action, What::Act, line, text, extra) {
        s.said_on.insert(id, (label.to_string(), fact));
    }
}

/// Does the action `id` on the line, as its menu row or its key on the status line does.
fn perform(s: &mut State, id: &str, line: u32, text: String) {
    match id {
        "build" => ask(s, "build", What::Build, line, text, json!({})),
        "reroll" | "retry" => ask(s, "reroll", What::Build, line, text, json!({ "change": "" })),
        "restore" => ask(s, "restore", What::Build, line, text, json!({})),
        "stop" | "cancel" => ask(s, id, What::Act, line, text, json!({})),
        "keep" => ask(s, "keep", What::Act, line, text, json!({ "global": false })),
        _ => None,
    };
}

/// The status line's key: Retry on a failed save, Reload on a stopped page, or on a `new:` line
/// with no panel open: Cmd+Enter drafts or keeps, Cmd+R rerolls, Cmd+. stops.
pub fn status_key(s: &mut State, ev: &KeyEvent) -> bool {
    if s.save_error.is_some() && crate::toolbar::shortcut(ev) == Some(crate::toolbar::Shortcut::Save) {
        state::save(s);
        return true;
    }
    if s.page_life.stopped && crate::toolbar::shortcut(ev) == Some(crate::toolbar::Shortcut::ReloadPage) {
        state::reload_page(s);
        return true;
    }
    if s.save_error.is_some() || s.disk_conflict || s.unsaved_kept.is_some() || !(s.panels.is_empty() || crate::inline::showing(s)) {
        return false;
    }
    let Some((line, text, said, ids)) = caret_status(s) else { return false };
    if s.flash.is_some() {
        return false;
    }
    if let Some(n) = said.actions.iter().position(|(_, k)| k.as_ref().is_some_and(|k| k.matches(ev))) {
        act_on(s, ids[n], line, text);
        return true;
    }
    // A ready draft's (or ready altered image's) Reroll is in its menu, and its key still works.
    let is_ready = matches!(status_of(s, line), Status::Ready { .. })
        || s.alter_marks.iter().any(|(l, st)| *l == line && matches!(st, Status::AlterReady));
    if is_ready && action("reroll").and_then(|(_, k)| k).is_some_and(|k| k.matches(ev)) {
        act_on(s, "reroll", line, text);
        return true;
    }
    false
}

/// A draft's action `id` on `line` reading `text`, from its key, the bottom line or the line.
fn act_on(s: &mut State, id: &str, line: u32, text: String) {
    if id == "settings" {
        state::open_settings(s);
    } else if s.alter_marks.iter().any(|(l, _)| *l == line) {
        let p = match id {
            "keep" => json!({ "uri": s.uri, "line": line, "action": "keep", "asNew": false }),
            "reroll" | "retry" => json!({ "uri": s.uri, "line": line, "action": "reroll" }),
            "cancel" | "stop" => json!({ "uri": s.uri, "line": line, "action": "cancel" }),
            _ => return,
        };
        send(s, "rubric/alter", What::Alter, line, text, p);
    } else {
        perform(s, id, line, text);
    }
}

/// A press on a draft's action at its own line: the line's status, whatever line the caret is
/// on, which stays where it is.
pub fn line_pressed(s: &mut State, line: u32, id: &str, tx: &mut Tx) {
    tx.color_motion(rune::Spring::NONE);
    let r = position::line_range(&s.edit.text, line);
    if r.start >= s.edit.text.len() && line > 0 {
        return;
    }
    let text = s.edit.text[r].to_string();
    if id == "more" {
        more(s, line, tx);
    } else {
        act_on(s, id, line, text);
    }
    tx.focus("editor", false);
}

/// `···`: the line's menu, as Tab opens it, with the caret moved onto the line when it is
/// elsewhere.
fn more(s: &mut State, line: u32, tx: &mut Tx) {
    if caret_line(s).0 != line {
        let end = position::line_range(&s.edit.text, line).end;
        s.edit.set_caret(end);
        state::moved(s);
    }
    state::open_line_menu(s, false, tx);
}

/// A press on action `idx` of the status line.
pub fn status_pressed(s: &mut State, idx: usize, tx: &mut Tx) {
    if s.site_failed {
        if idx == 0 {
            state::retry_site(s);
        }
        return;
    }
    if s.save_error.is_some() {
        if idx == 0 {
            state::save(s);
        }
        return;
    }
    if s.disk_conflict {
        match idx {
            0 => {
                if state::reload_from_disk(s) {
                    state::sync_draft_boxes(s, tx);
                }
            }
            1 => {
                state::overwrite_to_disk(s);
            }
            _ => {}
        }
        return;
    }
    if s.unsaved_kept.is_some() {
        match idx {
            0 => {
                if state::open_unsaved_kept(s, tx) {
                    state::sync_draft_boxes(s, tx);
                }
            }
            1 => {
                state::discard_unsaved_kept(s);
            }
            _ => {}
        }
        return;
    }
    if s.flash.is_some() {
        return;
    }
    if s.page_life.stopped {
        if idx == 0 {
            state::reload_page(s);
        }
        return;
    }
    if let Some(said) = caret_jev_error(s) {
        if idx == 0 && !said.actions.is_empty() {
            state::open_settings(s);
        }
        return;
    }
    if let Some((line, text, _, ids)) = caret_status(s) {
        match ids.get(idx) {
            Some(&"more") => more(s, line, tx),
            Some(id) => act_on(s, id, line, text),
            None => {}
        }
        return;
    }
    if idx == 0 && persistent_jev_status(s).is_some() {
        state::open_settings(s);
    }
}

/// What a draft panel (`id`) answered.
pub fn act(s: &mut State, id: &str, taken: Taken, tx: &mut Tx) {
    if crate::part::owns(id) {
        return crate::part::act(s, id, taken, tx);
    }
    if crate::insert::owns(id) {
        return crate::insert::act(s, id, taken, tx);
    }
    let Some(open) = s.view.clone() else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else {
        s.panels.clear();
        return closed(s, false);
    };
    let text = open.asked.text.clone();
    // Asked and done: the panels close.
    let done = |s: &mut State| {
        let peeking = s.panels.iter().any(|p| p.id == NEAR);
        s.panels.clear();
        closed(s, peeking);
    };
    match (id, taken) {
        (MENU, Taken::Chose(row)) => match row.as_str() {
            "near" => {
                let rows = open.view.near.iter().map(|n| {
                    let note = if n.own { format!("{CUSTOM} · {}", n.description) } else { n.description.clone() };
                    Row::Item(Item::new(n.name.clone(), readable(&n.name)).note(note))
                }).collect();
                second(s, Panel::new(NEAR, "Similar parts", 264.0, rows).as_list(), "near");
                moved(s, NEAR);
            }
            "notes" => open_notes(s, &open, String::new()),
            "takes" => {
                let shown = open.view.take;
                let rows = open.view.list.iter().enumerate().map(|(n, t)| {
                        let n = n as u32 + 1;
                        let note = match (&t.by, &t.change) {
                            (Some(by), Some(c)) => format!("{} · “{c}”", chip_of(by)),
                            (Some(by), None) => chip_of(by),
                            (None, Some(c)) => format!("“{c}”"),
                            (None, None) => String::new(),
                        };
                        Row::Item(Item::new(format!("take-{n}"), format!("Take {n}")).note(note).check(shown == Some(n)))
                    })
                    .collect();
                if let Some(o) = &mut s.view {
                    o.take_before = shown;
                }
                second(s, Panel::new(TAKES, "Takes", 250.0, rows).as_list(), "takes");
                if let Some(n) = shown {
                    s.panels[1].focus(&format!("take-{n}"));
                }
            }
            "settings" => {
                done(s);
                state::open_settings(s);
            }
            other => {
                perform(s, other, line, text);
                done(s);
            }
        },
        (MENU | NOTES, Taken::Chip(_)) => open_drafter(s),
        (MENU, Taken::Closed | Taken::Passed) => closed(s, false),
        (NEAR, Taken::Chose(part)) => {
            // The part stays on the page until the answer's line draws it.
            s.panels.clear();
            s.view = None;
            send(s, "rubric/draft", What::Act, line, text, {
                let mut p = params(Some("use"), &s.uri, line);
                p["part"] = json!(part);
                p
            });
        }
        (NEAR, Taken::Back) => peek(s, None),
        (NEAR, Taken::Closed | Taken::Passed) => closed(s, true),
        (TAKES, Taken::Chose(_)) => {
            // Stays on the take shown: back to the menu.
            s.panels.truncate(1);
            if let Some(o) = &mut s.view {
                o.take_before = None;
            }
            tx.focus("editor", false);
        }
        (TAKES, Taken::Back) => {
            if let Some(n) = open.take_before {
                ask_take(s, n);
            }
            if let Some(o) = &mut s.view {
                o.take_before = None;
            }
        }
        (TAKES, Taken::Closed | Taken::Passed) => closed(s, false),
        (NOTES, Taken::Submitted(..) | Taken::Chose(_)) => {
            let words = crate::post::sanitize_single_line(&s.field.text).trim().to_string();
            ask(s, "reroll", What::Build, line, text, json!({ "change": words }));
            done(s);
        }
        (NOTES, Taken::Closed | Taken::Passed) => closed(s, false),
        (DRAFTER, Taken::Closed | Taken::Passed) => closed(s, false),
        (DRAFTER, Taken::Back) => back_to_prompt(s),
        _ => {}
    }
}

/// Reroll with changes: what to change (`words`), then "Reroll" with the drafter.
fn open_notes(s: &mut State, open: &Open, words: String) {
    s.field = TextEdit::new(&words);
    let reroll = Item::new("reroll", "Reroll").key(Key::Enter);
    let reroll = match chip(s, open) {
        Some(c) => reroll.drafter(&c),
        None => reroll,
    };
    let rows = vec![
        Row::Field { id: "notes".into(), label: None, placeholder: "What to change".into(), value: words, prompt: true },
        Row::Sep,
        Row::Item(reroll),
    ];
    second(s, Panel::new(NOTES, "Reroll with changes", crate::panel::PROMPT_WIDTH, rows), "notes");
}

/// The chooser left (its back row, Esc, or a model or effort taken): the prompt it took the
/// place of, with its words, and the drafter as chosen now on its row.
fn back_to_prompt(s: &mut State) {
    let Some((id, _, words)) = s.prompt_back.take() else { return };
    if s.panels.len() != 1 {
        return;
    }
    if id == crate::part::CHANGE {
        crate::part::open_change(s, Some(words));
    } else if id == NOTES {
        let Some(open) = s.view.clone() else { return };
        open_notes(s, &open, words);
    }
    crate::look::sync_field(s);
}

/// The chooser opened from a prompt goes back to it: the same as its back row.
fn leave_chooser(s: &mut State, tx: &mut Tx) {
    s.panels.truncate(1);
    s.chooser_filter_live = false;
    tx.focus("editor", false);
}

/// Opens `p` beside the menu at the row `from`, in place of any second panel.
pub fn second(s: &mut State, mut p: Panel, from: &str) {
    s.panels.truncate(1);
    p.from = s.panels[0].rows.iter().position(|r| r.id() == Some(from));
    s.panels.push(p);
}

/// The chip was pressed, or Right on its row: the drafter's panel, once the server said what
/// it offers.
pub fn open_drafter(s: &mut State) {
    let Some(open) = &s.view else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else { return };
    let text = open.asked.text.clone();
    let c = choice_for(s, &text).cloned();
    // From a prompt: its words wait for the chooser to go back to them.
    s.prompt_back = s.panels.get(1).filter(|p| p.id == crate::part::CHANGE || p.id == NOTES).and_then(|p| {
        p.rows.iter().find_map(|r| match r {
            Row::Field { prompt: true, value, .. } => Some((p.id.clone(), p.name.clone(), value.clone())),
            _ => None,
        })
    });
    s.panels.truncate(1);
    if let Some(o) = &mut s.view {
        o.tools = None;
        o.offer = None;
    }
    send(s, "rubric/harnesses", What::Tools, line, text.clone(), json!({}));
    let tool = c.as_ref().map(|c| c.harness.clone());
    let asked_model = c.as_ref().is_some_and(|c| c.model.is_some());
    let p = c.map_or_else(|| json!({}), |c| json!({ "harness": c.harness, "model": c.model }));
    let id = send(s, "rubric/drafter", What::Offer, line, text, p);
    if let Some(o) = &mut s.view {
        o.offer_for = id.map(|id| (id, tool, asked_model));
    }
}

/// Asks what the chosen tool (and model) offers.
fn ask_offer(s: &mut State, c: &Choice, line: u32, text: &str) {
    let mut p = json!({ "harness": c.harness });
    if let Some(m) = &c.model {
        p["model"] = json!(m);
    }
    let id = send(s, "rubric/drafter", What::Offer, line, text.to_string(), p);
    if let Some(o) = &mut s.view {
        o.offer_for = id.map(|id| (id, Some(c.harness.clone()), c.model.is_some()));
    }
}

/// The chooser, in the menu's place, once the server named its tools; drawn again as choices
/// and answers change it, keeping what the keys have lit and what the filter holds.
fn drafter_panel(s: &mut State) {
    let Some(open) = &s.view else { return };
    let Some(tools) = open.tools.clone() else { return };
    if !s.panels.first().is_some_and(|p| p.id == MENU || p.id == crate::part::PART || p.id == crate::insert::WORDS) {
        return;
    }
    // Opening, it waits for the first answer. What the line drafts with: its own choice as it
    // is, else the writer's default; never the default's effort under the line's choice.
    let Some(c) = choice_for(s, &open.asked.text).cloned().or_else(|| open.offer.as_ref().map(|o| o.default.clone())) else { return };
    // The tool looked at, kept from the chooser drawn; else the chosen one.
    let old = s.panels.get(1).and_then(|q| q.chooser.as_deref());
    let shown = old.map(|o| o.shown.clone()).filter(|t| *t != c.harness).unwrap_or_default();
    let looked = if shown.is_empty() { c.harness.clone() } else { shown.clone() };
    // The offer, when it is the shown tool's; never the last tool's models under this one.
    let offer = open.offer.as_ref().filter(|o| o.tool == looked);
    let kept = s.tool_models.get(&looked);
    let models = offer.map(|o| o.models.clone()).or_else(|| kept.map(|k| k.models.clone()));
    let steps = steps_for(s, open, &c.harness, c.model.as_deref()).cloned();
    // In a tool looked at, the keys start on its list's first row.
    let first = if shown.is_empty() { None } else { crate::chooser::first_of(models.as_ref()) };
    let narrow = narrow(s);
    let mut fresh = crate::chooser::Chooser { tools, tool: c.harness.clone(), shown, models, model: c.model.clone(), first, steps, effort: c.effort.clone(), narrow, ..Default::default() };
    // The row whose note opened it names the way back.
    let back = s.panels.iter().flat_map(|p| p.rows.iter()).find_map(|r| match r {
        Row::Item(i) if i.note_of.is_some() => Some(i.label.clone()),
        _ => None,
    }).unwrap_or_else(|| "Draft".into());
    // From a prompt, the way back is to it.
    let back = s.prompt_back.as_ref().map_or(back, |(_, name, _)| name.clone());
    let beside = s.panels.get(1).is_some_and(|p| p.chooser.is_none());
    match s.panels.get_mut(1).and_then(|q| q.chooser.as_mut()) {
        Some(old) => {
            fresh.nav = old.nav.clone();
            fresh.filter = old.filter.clone();
            fresh.settle();
            **old = fresh;
        }
        // Another panel beside the menu (the prompt gone back to): an answer that comes late
        // does not take its place.
        None if beside => {}
        None => {
            fresh.start();
            s.chooser_filter = TextEdit::new("");
            s.chooser_filter_live = false;
            s.chooser_reveal = true;
            let mut p = Panel::new(DRAFTER, back, crate::chooser::WIDTH, Vec::new());
            p.chooser = Some(Box::new(fresh));
            s.panels.truncate(1);
            s.panels.push(p);
        }
    }
}

/// The chooser's tools as a row of marks: the pane has no room for both columns.
fn narrow(s: &State) -> bool {
    s.pane[2] - 2.0 * crate::panel::MARGIN < crate::chooser::WIDTH
}

/// The chooser at the caret, if it is open.
fn chooser_mut(s: &mut State) -> Option<&mut crate::chooser::Chooser> {
    s.panels.get_mut(1).filter(|p| p.id == DRAFTER).and_then(|p| p.chooser.as_deref_mut())
}

/// A key while the chooser is open, from the writing or from its filter.
pub fn chooser_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> Taken {
    use crate::chooser::Act;
    let narrow = narrow(s);
    let filter_had = s.chooser_filter_live;
    let Some(c) = chooser_mut(s) else { return Taken::Passed };
    c.narrow = narrow;
    let zone_before = c.nav.zone;
    let act = c.key(ev);
    let zone = c.nav.zone;
    // From a prompt, Return on a model or on the effort takes it and goes back to the prompt.
    let plain = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift;
    let confirm = s.prompt_back.is_some()
        && (matches!(act, Act::Model(_)) || (zone_before == crate::chooser::Zone::Effort && ev.key == Key::Enter && plain));
    let taken = match act {
        Act::Typing if filter_had => return Taken::Typing,
        // Typed while the writing had the keys: into the filter, which takes them.
        Act::Typing => {
            match &ev.key {
                Key::Text(t) => s.chooser_filter.insert(t),
                Key::Backspace => {
                    let end = s.chooser_filter.text.len();
                    if let Some(start) = s.chooser_filter.text[..end].char_indices().next_back().map(|(i, _)| i) {
                        s.chooser_filter.set_selection(start, end);
                        s.chooser_filter.insert("");
                    }
                }
                _ => {}
            }
            filter_changed(s, tx);
            Taken::Moved
        }
        Act::Back => {
            leave_chooser(s, tx);
            back_to_prompt(s);
            return Taken::Back;
        }
        Act::Pass => {
            crate::look::close_panels(s);
            return Taken::Passed;
        }
        Act::Moved => Taken::Moved,
        other => {
            chooser_act(s, other, tx);
            Taken::Moved
        }
    };
    if confirm {
        leave_chooser(s, tx);
        back_to_prompt(s);
        return Taken::Back;
    }
    follow_zone(s, zone, tx);
    reveal_lit(s, tx);
    taken
}

/// The filter has the keys while its zone is lit, the writing otherwise.
fn follow_zone(s: &mut State, zone: crate::chooser::Zone, tx: &mut Tx) {
    let on = zone == crate::chooser::Zone::Filter;
    if on != s.chooser_filter_live {
        s.chooser_filter_live = on;
        if on {
            tx.focus(crate::chooser::filter_key(PREFIX), false);
        } else {
            tx.focus("editor", false);
        }
    }
}

/// The lit model in view.
fn reveal_lit(s: &mut State, tx: &mut Tx) {
    let Some(c) = chooser_mut(s) else { return };
    if c.nav.zone == crate::chooser::Zone::Models
        && let Some(m) = c.filtered().get(c.nav.model_at)
    {
        tx.scroll_into_view(crate::chooser::model_key(PREFIX, c.shown(), m));
    }
}

impl crate::chooser::Owner for State {
    fn act(s: &mut State, a: crate::chooser::Act, tx: &mut Tx) {
        use crate::chooser::Act;
        // From a prompt, a model or an effort pressed is taken and the prompt comes back.
        let confirm = s.prompt_back.is_some() && matches!(a, Act::Model(_) | Act::Effort(_));
        chooser_act(s, a, tx);
        if confirm && s.panels.get(1).is_some_and(|p| p.id == DRAFTER) {
            leave_chooser(s, tx);
            back_to_prompt(s);
        }
    }

    fn filter(s: &mut State) -> &mut TextEdit {
        &mut s.chooser_filter
    }

    fn filter_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
        // Keys reaching the filter mean it has them, however it got them (a press on it).
        s.chooser_filter_live = true;
        match crate::look::key(s, ev, tx) {
            Taken::Typing => false,
            Taken::Passed => {
                tx.focus("editor", false);
                true
            }
            _ => true,
        }
    }

    fn filtered(s: &mut State, tx: &mut Tx) {
        filter_changed(s, tx);
    }
}

/// The chooser's elements' keys at the caret.
pub const PREFIX: &str = "drafter";

/// The filter's text changed: the list narrows, the first match lit, the list at its top.
pub fn filter_changed(s: &mut State, tx: &mut Tx) {
    let text = s.chooser_filter.text.clone();
    let Some(c) = chooser_mut(s) else { return };
    c.filter = text;
    c.nav.model_at = 0;
    c.nav.zone = crate::chooser::Zone::Filter;
    c.settle();
    follow_zone(s, crate::chooser::Zone::Filter, tx);
    tx.scroll_to_y(crate::chooser::scroll_key(PREFIX), 0.0);
}

/// A press, a hover or a key's choice in the chooser at the caret. A tool pressed, or moved to
/// with the keys, is only looked at: its models shown, nothing chosen. A model pressed chooses
/// it and its tool for the line, at once; the chooser stays.
pub fn chooser_act(s: &mut State, act: crate::chooser::Act, tx: &mut Tx) {
    use crate::chooser::{Act, Zone, effort_for};
    if let Some(c) = chooser_mut(s)
        && crate::chooser::lit(c, &act, tx)
    {
        let zone = c.nav.zone;
        follow_zone(s, zone, tx);
        return;
    }
    let Some(open) = s.view.clone() else { return };
    let Some(line) = find(&s.edit.text, open.asked.line, &open.asked.text) else { return };
    let text = open.asked.text.clone();
    let mut c = choice_for(s, &text).cloned().or_else(|| open.offer.as_ref().map(|o| o.default.clone())).unwrap_or_default();
    match act {
        Act::Filter => {
            if let Some(ch) = chooser_mut(s) {
                ch.nav.zone = Zone::Filter;
            }
            follow_zone(s, Zone::Filter, tx);
            return;
        }
        Act::Tool(tool) => {
            let shown = chooser_mut(s).map(|ch| ch.shown().to_string());
            if shown.as_deref() == Some(tool.as_str()) || !open.tools.as_ref().is_some_and(|t| t.iter().any(|t| t.name == tool && t.installed)) {
                return;
            }
            // Its list whole at once when kept; else `Loading` until its answer comes. The
            // line's choice and the Draft row stay as they are.
            s.chooser_filter = TextEdit::new("");
            if let Some(ch) = chooser_mut(s) {
                ch.shown = if tool == ch.tool { String::new() } else { tool.clone() };
                ch.filter.clear();
            }
            if !s.tool_models.contains_key(&tool) {
                ask_offer(s, &Choice { harness: tool, model: None, effort: None }, line, &text);
            }
            drafter_panel(s);
            if let Some(ch) = chooser_mut(s) {
                let zone = ch.nav.zone;
                ch.start();
                ch.nav.zone = zone;
                ch.settle();
            }
            reveal_chosen(s, tx);
            return;
        }
        Act::Model(model) => {
            // Chosen in the tool shown: that tool and model, the effort the nearest step the
            // model has to the one held (kept as it is until its steps are known).
            let tool = chooser_mut(s).map_or_else(|| c.harness.clone(), |ch| ch.shown().to_string());
            let steps = steps_for(s, &open, &tool, Some(&model)).cloned();
            c.effort = steps.as_ref().map_or(c.effort.clone(), |st| effort_for(st, c.effort.as_deref()));
            c.harness = tool.clone();
            c.model = Some(model.clone());
            s.choice = Some((text.clone(), c.clone()));
            if let Some(ch) = chooser_mut(s) {
                ch.shown.clear();
            }
            // Steps not kept for it (an older answer): asked.
            if steps.is_none() {
                ask_offer(s, &c, line, &text);
            }
        }
        Act::Effort(effort) => {
            c.effort = Some(effort);
            s.choice = Some((text.clone(), c.clone()));
        }
        _ => return,
    }
    drafter_panel(s);
    if let Some(ch) = chooser_mut(s) {
        ch.nav.tool_at = ch.tools.iter().position(|t| t.name == ch.tool).unwrap_or(0);
        ch.settle();
    }
    refresh_menu(s);
    reveal_chosen(s, tx);
}

/// The model the keys start on in the shown tool in view: the chosen one; a tool looked at
/// opens at its list's top.
pub fn reveal_chosen(s: &mut State, tx: &mut Tx) {
    let Some(c) = chooser_mut(s) else { return };
    if c.looking() {
        tx.scroll_to_y(crate::chooser::scroll_key(PREFIX), 0.0);
    } else if let Some(m) = c.start_model() {
        tx.scroll_into_view(crate::chooser::model_key(PREFIX, c.shown(), m));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(code: &str, line: u32, data: Value) -> Value {
        json!({ "source": "rubric", "code": code, "range": { "start": { "line": line, "character": 0 }, "end": { "line": line, "character": 9 } }, "message": "m", "data": data })
    }

    #[test]
    fn find_keeps_a_line_at_the_end_and_follows_a_moved_one() {
        assert_eq!(find("Hello\n\nmore\n\n", 4, ""), Some(4), "the empty last line, not the first empty one");
        assert_eq!(find("", 0, ""), Some(0));
        assert_eq!(find("a\n", 1, ""), Some(1));
        assert_eq!(find("a\nb", 5, ""), None, "past the end reads nothing");
        assert_eq!(find("new\na\nb", 1, "b"), Some(2), "a line that moved is found where it went");
    }

    #[test]
    fn statuses_reads_the_four_codes_and_nothing_else() {
        let params = json!({ "uri": "file:///p.md", "diagnostics": [
            note("new-part", 1, json!({ "status": "none", "earlier": 2 })),
            note("drafting", 4, json!({ "status": "drafting", "started": 1000, "shown": "tide-clock" })),
            note("draft-ready", 7, json!({ "status": "ready", "name": "tide-clock", "settings": [{ "name": "pace", "values": ["slow"] }] })),
            note("draft-failed", 9, json!({ "status": "failed", "message": "no part" })),
            note("unknown-part", 11, json!({})),
            { "source": "other", "code": "drafting", "range": { "start": { "line": 12, "character": 0 } }, "message": "m" },
        ] });
        assert_eq!(statuses(&params), vec![
            (1, Status::None { earlier: 2, no_tool: false }),
            (4, Status::Drafting { started_ms: 1000, shown: Some("tide-clock".into()) }),
            (7, Status::Ready { name: "tide-clock".into(), settings: vec!["pace".into()] }),
            (9, Status::Failed { message: Some("no part".into()) }),
        ]);
    }

    #[test]
    fn new_lines_are_told_as_the_lua_pattern_tells_them() {
        for l in ["::: new: a clock", "  :::: new:", ":::new: x"] {
            assert!(is_new_line(l), "{l:?}");
        }
        for l in ["::: a new: clock", ":: new: x", "new: x"] {
            assert!(!is_new_line(l), "{l:?}");
        }
        assert_eq!(new_words(":::  new:  a tide clock "), Some("a tide clock"));
    }

    #[test]
    fn the_status_counts_the_time_and_offers_one_action_by_state() {
        let (drafting, id) = says(&Status::Drafting { started_ms: 1_000, shown: None }, 75_400);
        assert!(drafting.label.contains("1:14"), "{drafting:?}");
        assert!(drafting.fact.is_empty(), "the bar does not repeat the words while drafting: {drafting:?}");
        assert_eq!(id, ["stop"]);
        let ids: Vec<_> = [Status::None { earlier: 0, no_tool: false }, Status::Ready { name: "x".into(), settings: vec![] }, Status::Failed { message: Some("no part".into()) }]
            .iter().map(|st| says(st, 0).1.to_vec()).collect();
        assert_eq!(ids, [vec!["build"], vec!["keep", "more"], vec!["retry"]]);
        let words: Vec<_> = ids.iter().flatten().filter_map(|id| action(id).map(|a| a.0)).collect();
        assert_eq!(words, ["Draft", "Keep", "More", "Retry"], "one word for each action everywhere");
        let (failed, _) = says(&Status::Failed { message: Some("no part".into()) }, 0);
        assert_eq!((failed.tone, failed.fact.as_str()), (Tone::Warn, "No part"), "the reason is the fact");
        assert_eq!(says(&Status::None { earlier: 0, no_tool: false }, 0).0.tone, Tone::Dim);
        for st in [Status::None { earlier: 0, no_tool: false }, Status::Ready { name: "tide-clock".into(), settings: vec![] }] {
            assert!(says(&st, 0).0.fact.is_empty(), "the bar does not repeat the words or the part: {st:?}");
        }
    }

    fn view(v: Value) -> View {
        View::parse(&v).unwrap()
    }

    fn ids(view: &View) -> Vec<String> {
        menu_rows(view, Some(&Note::of_short("opus, low"))).0.iter().filter_map(|r| r.id().map(str::to_string)).collect()
    }

    #[test]
    fn the_menu_follows_where_the_draft_is() {
        assert_eq!(ids(&view(json!({ "words": "a clock" }))), ["build"]);
        let near = json!([{ "name": "quote", "description": "A quote", "own": false }]);
        assert_eq!(ids(&view(json!({ "words": "a clock", "near": near, "earlier": 2 }))), ["build", "near", "restore"]);
        assert_eq!(ids(&view(json!({ "words": "a clock", "status": "drafting" }))), ["stop"]);
        assert_eq!(ids(&view(json!({ "words": "a clock", "status": "ready", "name": "clock", "take": 1, "takes": 1 }))), ["keep", "reroll", "notes", "cancel"]);
        assert_eq!(ids(&view(json!({ "words": "a clock", "status": "ready", "name": "clock", "take": 2, "takes": 2 }))), ["keep", "reroll", "notes", "takes", "cancel"], "Takes from two");
        assert_eq!(ids(&view(json!({ "words": "a clock", "status": "failed", "message": "no" }))), ["retry", "notes", "cancel"]);
    }

    #[test]
    fn the_chip_is_on_draft_and_reroll() {
        let chips = |v: Value| -> Vec<String> {
            menu_rows(&view(v), Some(&Note::of_short("opus, low"))).0.iter().filter_map(|r| match r {
                Row::Item(i) if i.chip.is_some() => Some(i.id.clone()),
                _ => None,
            }).collect()
        };
        assert_eq!(chips(json!({ "words": "a" })), ["build"]);
        assert_eq!(chips(json!({ "words": "a", "status": "ready" })), ["reroll"]);
        assert_eq!(chip_of("opus, low, tools"), "Opus · low · tools");
        assert_eq!(Choice { harness: "claude".into(), model: Some("sonnet".into()), effort: Some("high".into()) }.chip(), "Sonnet · high");
    }

    fn five() -> Vec<String> {
        ["low", "medium", "high", "xhigh", "max"].map(String::from).to_vec()
    }

    #[test]
    fn a_draft_rows_note_is_the_tools_mark_the_model_and_the_effort_as_bars() {
        let d = Drafter::parse(&json!({ "harness": "claude", "model": "sonnet", "effort": "medium", "efforts": five() })).unwrap();
        let n = Note::of(&d, &Tool::known());
        assert_eq!((n.mark.clone(), n.name.as_str()), (NoteMark::Tool("claude".into()), "Sonnet"));
        assert_eq!(n.bars, Some(vec![true, true, false, false, false]));
        // A model with no steps: no meter.
        let none = Drafter::parse(&json!({ "harness": "opencode", "model": "ollama/small", "effort": null, "efforts": [] })).unwrap();
        assert_eq!(Note::of(&none, &Tool::known()).bars, None);
        // No effort set, the tool's own default: no meter, since the app cannot know its level.
        let default = Drafter::parse(&json!({ "harness": "claude", "model": "opus", "effort": null, "efforts": five() })).unwrap();
        assert_eq!(Note::of(&default, &Tool::known()).bars, None);
        // No model: the tool's name, as the server names it.
        let codex = Tool::list(&json!([{ "name": "codex", "label": "Codex CLI", "version": "1" }]));
        let tool_only = Note::of_choice(&Choice { harness: "codex".into(), model: None, effort: None }, &codex, None);
        assert_eq!((tool_only.mark, tool_only.name.as_str()), (NoteMark::Tool("codex".into()), "Codex CLI"));
        // A choice for one line, with its model's steps when known.
        let chosen = Note::of_choice(&Choice { harness: "opencode".into(), model: Some("openai/gpt-6.1-sol".into()), effort: Some("high".into()) }, &Tool::known(), Some(&["none", "low", "high", "xhigh"].map(String::from)));
        assert_eq!(chosen.bars, Some(vec![true, true, true, false]));
        assert_eq!(chosen.name, "gpt-6.1-sol", "a provider's model reads as the model, as the tool spells it");
        // The stand-in: its flask and `Test`, never a model, no meter.
        let stand_in = Note::of(&Drafter::parse(&json!({ "standIn": true })).unwrap(), &Tool::known());
        assert_eq!((stand_in.mark, stand_in.name.as_str(), stand_in.bars), (NoteMark::StandIn, "Test", None));
        assert_eq!(Note::of_short("Test, tools").mark, NoteMark::StandIn);
    }

    fn asked(line: u32, text: &str) -> Asked {
        Asked { line, text: text.into(), what: What::Act }
    }

    #[test]
    fn the_answer_goes_to_the_line_where_it_is_now() {
        let mut e = TextEdit::new("a\nb\nc\n\n::: new: a clock\ninside\n:::\nafter");
        assert!(replace(&mut e, &asked(1, "::: new: a clock"), &json!({ "replace": "::: clock" })));
        assert_eq!(e.text, "a\nb\nc\n\n::: clock\ninside\n:::\nafter");
    }

    #[test]
    fn drop_takes_the_closer_and_the_empty_lines_and_one_undo_restores_them() {
        let text = "x\n::: new: a rule\n\n:::\nafter";
        let mut e = TextEdit::new(text);
        e.set_caret(text.len());
        // Asked when the line was at 0 and its closer at 2; it is one lower now.
        assert!(replace(&mut e, &asked(0, "::: new: a rule"), &json!({ "replace": "::: rule", "drop": 2 })));
        assert_eq!(e.text, "x\n::: rule\nafter");
        assert_eq!(e.focus, e.text.len(), "the caret stays at the end of the text");
        e.undo();
        assert_eq!(e.text, text);
    }

    #[test]
    fn drop_keeps_what_is_written_in_the_block() {
        let mut e = TextEdit::new("::: new: a rule\nkept\n:::");
        assert!(replace(&mut e, &asked(0, "::: new: a rule"), &json!({ "replace": "::: rule", "drop": 2 })));
        assert_eq!(e.text, "::: rule\nkept");
    }

    #[test]
    fn nothing_changes_when_the_line_is_gone_or_the_answer_has_no_line() {
        let mut e = TextEdit::new("::: new: another\n:::");
        assert!(!replace(&mut e, &asked(0, "::: new: a rule"), &json!({ "replace": "::: rule" })));
        assert!(!replace(&mut e, &asked(0, "::: new: another"), &json!({ "part": "x" })));
        assert_eq!(e.text, "::: new: another\n:::");
    }

    #[test]
    fn the_caret_on_the_line_ends_at_its_end() {
        let mut e = TextEdit::new("::: new: a clock\n:::");
        e.set_caret(16);
        replace(&mut e, &asked(0, "::: new: a clock"), &json!({ "replace": "::: a clock" }));
        assert_eq!(e.range(), (11, 11));
    }

    #[test]
    fn altering_notes_name_their_lines_and_start() {
        let p = serde_json::json!({ "diagnostics": [
            { "source": "rubric", "code": "altering", "range": { "start": { "line": 4 } }, "data": { "started": 1000 } },
            { "source": "rubric", "code": "drafting", "range": { "start": { "line": 6 } } } ] });
        assert_eq!(altering(&p), [(4, 1000)]);
        assert!(altering_label(1000, 13_000).contains("0:12"));
    }
}
